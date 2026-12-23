use crate::error::{Error, Result};
use crate::path_safety::decode_and_validate_name;
use crate::xex::{looks_like_xex, XexSummary, XEX_FIXED_HEADER_LEN};
use serde::Serialize;
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub const SECTOR_SIZE: u64 = 2048;
pub const VOLUME_SECTOR: u64 = 32;
pub const MAGIC: &[u8] = b"MICROSOFT*XBOX*MEDIA";
pub const MAGIC_LEN: usize = 20;
pub const TRAILING_MAGIC_OFFSET: usize = 0x7EC;
pub const MAX_DIRECTORY_BYTES: u32 = 64 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 1_000_000;
pub const MAX_DIR_DEPTH: usize = 256;

pub const OFFSET_RAW: u64 = 0x0;
pub const OFFSET_XGD3: u64 = 0x0208_0000;
pub const OFFSET_XGD2: u64 = 0x0FD9_0000;
pub const OFFSET_XGD1: u64 = 0x1830_0000;

const ATTR_DIRECTORY: u8 = 0x10;
const PAD_LINK: u16 = 0xFFFF;
const ENTRY_FIXED: usize = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum DiscLayout {
    Raw,
    Xgd1,
    Xgd2,
    Xgd3,
    Manual,
}

impl DiscLayout {
    pub fn label(self) -> &'static str {
        match self {
            DiscLayout::Raw => "Raw XDVDFS",
            DiscLayout::Xgd1 => "XGD1",
            DiscLayout::Xgd2 => "XGD2",
            DiscLayout::Xgd3 => "XGD3",
            DiscLayout::Manual => "Manual offset",
        }
    }

    fn from_offset(offset: u64) -> Self {
        match offset {
            OFFSET_RAW => DiscLayout::Raw,
            OFFSET_XGD1 => DiscLayout::Xgd1,
            OFFSET_XGD2 => DiscLayout::Xgd2,
            OFFSET_XGD3 => DiscLayout::Xgd3,
            _ => DiscLayout::Manual,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct VolumeInfo {
    pub layout: DiscLayout,
    pub partition_offset: u64,
    pub root_dir_sector: u32,
    pub root_dir_size: u32,
    pub creation_filetime: u64,
    pub creation_utc: String,
    pub trailing_magic_ok: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct IsoEntry {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub start_sector: u32,
    pub attributes: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xex: Option<XexSummary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IsoInfo {
    pub path: String,
    pub file_size: u64,
    pub volume: VolumeInfo,
    pub file_count: u64,
    pub directory_count: u64,
    pub total_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_xex: Option<XexSummary>,
}

#[derive(Debug, Clone)]
pub struct IsoImage {
    path: PathBuf,
    file_size: u64,
    volume: VolumeInfo,
}

impl IsoImage {
    pub fn open(path: impl AsRef<Path>, manual_offset: Option<u64>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let mut file = File::open(&path)?;
        let file_size = file.seek(SeekFrom::End(0))?;
        let volume = detect_volume(&mut file, file_size, manual_offset)?;
        Ok(Self {
            path,
            file_size,
            volume,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn file_size(&self) -> u64 {
        self.file_size
    }

    pub fn volume(&self) -> &VolumeInfo {
        &self.volume
    }

    pub fn list_entries(&self) -> Result<Vec<IsoEntry>> {
        let mut file = File::open(&self.path)?;
        list_entries(&mut file, self.file_size, &self.volume)
    }

    pub fn info(&self) -> Result<IsoInfo> {
        let entries = self.list_entries()?;
        summarize(self, &entries)
    }

    pub fn inspect_xex(&self, entry: &IsoEntry) -> Result<Option<XexSummary>> {
        if entry.is_dir || !looks_like_xex(&entry.path) {
            return Ok(None);
        }
        let mut file = File::open(&self.path)?;
        read_xex_summary(&mut file, self.file_size, &self.volume, entry)
    }
}

pub fn parse_offset(text: &str) -> Result<u64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(Error::InvalidOffset("empty value".into()));
    }
    let parsed = if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16)
    } else {
        trimmed.parse::<u64>()
    };
    parsed.map_err(|_| Error::InvalidOffset(format!("'{text}' is not a decimal or 0x hex integer")))
}

pub fn format_filetime(filetime: u64) -> String {
    const UNIX_EPOCH_FILETIME: u64 = 116_444_736_000_000_000;
    if filetime < UNIX_EPOCH_FILETIME {
        return format!("FILETIME {filetime}");
    }
    let unix_100ns = filetime - UNIX_EPOCH_FILETIME;
    let secs = (unix_100ns / 10_000_000) as i64;
    let millis = (unix_100ns % 10_000_000) / 10_000;
    match unix_to_utc(secs) {
        Some((y, m, d, hh, mm, ss)) => {
            format!("{y:04}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02}.{millis:03} UTC")
        }
        None => format!("FILETIME {filetime}"),
    }
}

fn unix_to_utc(secs: i64) -> Option<(i32, u32, u32, u32, u32, u32)> {
    if secs < 0 {
        return None;
    }
    let days = secs / 86_400;
    let tod = (secs % 86_400) as u32;
    let hh = tod / 3600;
    let mm = (tod % 3600) / 60;
    let ss = tod % 60;
    let (y, m, d) = civil_from_days(days)?;
    Some((y, m, d, hh, mm, ss))
}

/// Howard Hinnant's civil-from-days algorithm.
fn civil_from_days(days: i64) -> Option<(i32, u32, u32)> {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some((y as i32, m as u32, d as u32))
}

fn detect_volume(file: &mut File, file_size: u64, manual_offset: Option<u64>) -> Result<VolumeInfo> {
    if let Some(offset) = manual_offset {
        return read_volume_at(file, file_size, offset, DiscLayout::from_offset(offset)).map_err(
            |err| match err {
                Error::NotXboxIso => Error::InvalidHeader(format!(
                    "no MICROSOFT*XBOX*MEDIA magic at manual offset 0x{offset:X} + sector 32"
                )),
                other => other,
            },
        );
    }

    let candidates = [
        (OFFSET_RAW, DiscLayout::Raw),
        (OFFSET_XGD3, DiscLayout::Xgd3),
        (OFFSET_XGD2, DiscLayout::Xgd2),
        (OFFSET_XGD1, DiscLayout::Xgd1),
    ];

    let mut last_header_error = None;
    for (offset, layout) in candidates {
        match read_volume_at(file, file_size, offset, layout) {
            Ok(volume) => return Ok(volume),
            Err(Error::NotXboxIso) => {}
            Err(Error::InvalidHeader(msg)) => last_header_error = Some(msg),
            Err(other) => return Err(other),
        }
    }

    if let Some(msg) = last_header_error {
        Err(Error::InvalidHeader(msg))
    } else {
        Err(Error::NotXboxIso)
    }
}

fn read_volume_at(
    file: &mut File,
    file_size: u64,
    partition_offset: u64,
    layout: DiscLayout,
) -> Result<VolumeInfo> {
    let descriptor_offset = partition_offset
        .checked_add(VOLUME_SECTOR * SECTOR_SIZE)
        .ok_or_else(|| Error::InvalidHeader("partition offset overflow".into()))?;
    if descriptor_offset
        .checked_add(SECTOR_SIZE)
        .map(|end| end > file_size)
        .unwrap_or(true)
    {
        return Err(Error::NotXboxIso);
    }

    let mut sector = [0u8; SECTOR_SIZE as usize];
    file.seek(SeekFrom::Start(descriptor_offset))?;
    file.read_exact(&mut sector)?;

    if &sector[..MAGIC_LEN] != MAGIC {
        return Err(Error::NotXboxIso);
    }

    let trailing_magic_ok = sector.len() >= TRAILING_MAGIC_OFFSET + MAGIC_LEN
        && &sector[TRAILING_MAGIC_OFFSET..TRAILING_MAGIC_OFFSET + MAGIC_LEN] == MAGIC;

    let root_dir_sector = u32::from_le_bytes(sector[0x14..0x18].try_into().unwrap());
    let root_dir_size = u32::from_le_bytes(sector[0x18..0x1C].try_into().unwrap());
    let creation_filetime = u64::from_le_bytes(sector[0x1C..0x24].try_into().unwrap());

    if root_dir_size > MAX_DIRECTORY_BYTES {
        return Err(Error::InvalidHeader(format!(
            "root directory size {root_dir_size} exceeds {MAX_DIRECTORY_BYTES} bytes"
        )));
    }

    let root_abs = partition_offset
        .checked_add(root_dir_sector as u64 * SECTOR_SIZE)
        .ok_or_else(|| Error::InvalidHeader("root directory offset overflow".into()))?;
    if root_dir_size > 0 {
        let root_end = root_abs
            .checked_add(root_dir_size as u64)
            .ok_or_else(|| Error::InvalidHeader("root directory range overflow".into()))?;
        if root_end > file_size {
            return Err(Error::InvalidHeader(
                "root directory extends past the end of the image".into(),
            ));
        }
    }

    Ok(VolumeInfo {
        layout,
        partition_offset,
        root_dir_sector,
        root_dir_size,
        creation_filetime,
        creation_utc: format_filetime(creation_filetime),
        trailing_magic_ok,
    })
}

fn list_entries(file: &mut File, file_size: u64, volume: &VolumeInfo) -> Result<Vec<IsoEntry>> {
    let mut entries = Vec::new();
    let mut dir_stack = vec![(
        volume.root_dir_sector,
        volume.root_dir_size,
        String::new(),
        0usize,
    )];
    let mut visited_dirs = HashSet::new();
    let mut total_nodes = 0usize;

    while let Some((sector, size, prefix, depth)) = dir_stack.pop() {
        if depth > MAX_DIR_DEPTH {
            return Err(Error::CorruptDirectory(format!(
                "directory nesting deeper than {MAX_DIR_DEPTH}"
            )));
        }
        if !visited_dirs.insert(sector) {
            return Err(Error::CorruptDirectory(format!(
                "cyclic directory reference at sector {sector}"
            )));
        }

        let table = read_directory_table(file, file_size, volume.partition_offset, sector, size)?;
        let children = parse_directory_table(&table)?;
        total_nodes = total_nodes.saturating_add(children.len());
        if total_nodes > MAX_ENTRIES {
            return Err(Error::CorruptDirectory(format!(
                "more than {MAX_ENTRIES} directory entries"
            )));
        }

        // Push directories in reverse so the first child is processed next,
        // keeping a stable depth-first listing.
        let mut subdirs = Vec::new();
        for child in children {
            let path = if prefix.is_empty() {
                child.name.clone()
            } else {
                format!("{prefix}/{}", child.name)
            };
            let is_dir = child.attributes & ATTR_DIRECTORY != 0;
            if is_dir {
                entries.push(IsoEntry {
                    path: path.clone(),
                    is_dir: true,
                    size: child.size as u64,
                    start_sector: child.start_sector,
                    attributes: child.attributes,
                    xex: None,
                });
                if child.size > 0 {
                    subdirs.push((child.start_sector, child.size, path, depth + 1));
                }
            } else {
                let mut entry = IsoEntry {
                    path,
                    is_dir: false,
                    size: child.size as u64,
                    start_sector: child.start_sector,
                    attributes: child.attributes,
                    xex: None,
                };
                if looks_like_xex(&entry.path) {
                    entry.xex = read_xex_summary(file, file_size, volume, &entry).ok().flatten();
                }
                entries.push(entry);
            }
        }
        for sub in subdirs.into_iter().rev() {
            dir_stack.push(sub);
        }
    }

    entries.sort_by(|a, b| {
        a.path
            .to_ascii_lowercase()
            .cmp(&b.path.to_ascii_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(entries)
}

fn summarize(image: &IsoImage, entries: &[IsoEntry]) -> Result<IsoInfo> {
    let mut file_count = 0u64;
    let mut directory_count = 0u64;
    let mut total_bytes = 0u64;
    let mut default_xex = None;
    for entry in entries {
        if entry.is_dir {
            directory_count += 1;
        } else {
            file_count += 1;
            total_bytes = total_bytes.saturating_add(entry.size);
            if entry.path.eq_ignore_ascii_case("default.xex") {
                default_xex = entry.xex.clone();
            }
        }
    }
    Ok(IsoInfo {
        path: image.path.display().to_string(),
        file_size: image.file_size,
        volume: image.volume.clone(),
        file_count,
        directory_count,
        total_bytes,
        default_xex,
    })
}

fn read_directory_table(
    file: &mut File,
    file_size: u64,
    partition_offset: u64,
    sector: u32,
    size: u32,
) -> Result<Vec<u8>> {
    if size == 0 {
        return Ok(Vec::new());
    }
    if size > MAX_DIRECTORY_BYTES {
        return Err(Error::CorruptDirectory(format!(
            "directory table of {size} bytes exceeds the {MAX_DIRECTORY_BYTES} byte limit"
        )));
    }
    let abs = partition_offset
        .checked_add(sector as u64 * SECTOR_SIZE)
        .ok_or_else(|| Error::CorruptDirectory("directory offset overflow".into()))?;
    let end = abs
        .checked_add(size as u64)
        .ok_or_else(|| Error::CorruptDirectory("directory range overflow".into()))?;
    if end > file_size {
        return Err(Error::CorruptDirectory(
            "directory table extends past the end of the image".into(),
        ));
    }
    let mut buf = vec![0u8; size as usize];
    file.seek(SeekFrom::Start(abs))?;
    file.read_exact(&mut buf)?;
    Ok(buf)
}

#[derive(Debug)]
struct RawDirent {
    name: String,
    start_sector: u32,
    size: u32,
    attributes: u8,
}

fn parse_directory_table(table: &[u8]) -> Result<Vec<RawDirent>> {
    if table.is_empty() {
        return Ok(Vec::new());
    }
    if table.len() >= 2 && u16::from_le_bytes([table[0], table[1]]) == PAD_LINK {
        return Ok(Vec::new());
    }

    let mut stack = vec![0usize];
    let mut visited = HashSet::new();
    let mut out = Vec::new();

    while let Some(offset) = stack.pop() {
        if offset % 4 != 0 {
            return Err(Error::CorruptDirectory(format!(
                "entry offset {offset} is not 4-byte aligned"
            )));
        }
        if !visited.insert(offset) {
            return Err(Error::CorruptDirectory(format!(
                "cyclic left/right offset at byte {offset}"
            )));
        }
        if visited.len() > MAX_ENTRIES {
            return Err(Error::CorruptDirectory(
                "directory binary tree exceeds the entry limit".into(),
            ));
        }
        if offset
            .checked_add(ENTRY_FIXED)
            .map(|end| end > table.len())
            .unwrap_or(true)
        {
            return Err(Error::CorruptDirectory(format!(
                "entry at byte {offset} is outside the directory table"
            )));
        }

        let left = u16::from_le_bytes([table[offset], table[offset + 1]]);
        let right = u16::from_le_bytes([table[offset + 2], table[offset + 3]]);
        if left == PAD_LINK {
            return Err(Error::CorruptDirectory(format!(
                "tree pointer landed on padding at byte {offset}"
            )));
        }

        let start_sector = u32::from_le_bytes(table[offset + 4..offset + 8].try_into().unwrap());
        let size = u32::from_le_bytes(table[offset + 8..offset + 12].try_into().unwrap());
        let attributes = table[offset + 12];
        let name_len = table[offset + 13] as usize;
        if name_len == 0 {
            return Err(Error::CorruptDirectory(format!(
                "zero-length filename at byte {offset}"
            )));
        }
        let name_end = offset
            .checked_add(ENTRY_FIXED)
            .and_then(|v| v.checked_add(name_len))
            .ok_or_else(|| Error::CorruptDirectory("filename range overflow".into()))?;
        if name_end > table.len() {
            return Err(Error::CorruptDirectory(format!(
                "filename at byte {offset} extends past the directory table"
            )));
        }
        let name = decode_and_validate_name(&table[offset + ENTRY_FIXED..name_end])?;
        out.push(RawDirent {
            name,
            start_sector,
            size,
            attributes,
        });

        push_child(&mut stack, table.len(), right, offset)?;
        push_child(&mut stack, table.len(), left, offset)?;
    }

    Ok(out)
}

fn push_child(stack: &mut Vec<usize>, table_len: usize, link: u16, from: usize) -> Result<()> {
    if link == 0 {
        return Ok(());
    }
    if link == PAD_LINK {
        return Err(Error::CorruptDirectory(format!(
            "padding link used as a child pointer from byte {from}"
        )));
    }
    let child = (link as usize)
        .checked_mul(4)
        .ok_or_else(|| Error::CorruptDirectory("child offset overflow".into()))?;
    if child >= table_len {
        return Err(Error::CorruptDirectory(format!(
            "child offset {child} from byte {from} is outside the directory table"
        )));
    }
    stack.push(child);
    Ok(())
}

pub fn file_abs_offset(volume: &VolumeInfo, entry: &IsoEntry) -> Result<u64> {
    volume
        .partition_offset
        .checked_add(entry.start_sector as u64 * SECTOR_SIZE)
        .ok_or_else(|| Error::CorruptDirectory("file offset overflow".into()))
}

fn read_xex_summary(
    file: &mut File,
    file_size: u64,
    volume: &VolumeInfo,
    entry: &IsoEntry,
) -> Result<Option<XexSummary>> {
    if entry.size < XEX_FIXED_HEADER_LEN as u64 {
        return Ok(None);
    }
    let abs = file_abs_offset(volume, entry)?;
    let end = abs
        .checked_add(XEX_FIXED_HEADER_LEN as u64)
        .ok_or_else(|| Error::Xex("header range overflow".into()))?;
    if end > file_size {
        return Err(Error::Xex("XEX header extends past the end of the image".into()));
    }
    let readable = entry.size.min(file_size.saturating_sub(abs)).min(64 * 1024) as usize;
    let mut buf = vec![0u8; readable.max(XEX_FIXED_HEADER_LEN)];
    file.seek(SeekFrom::Start(abs))?;
    file.read_exact(&mut buf)?;
    match XexSummary::parse(&buf) {
        Ok(summary) => Ok(Some(summary)),
        Err(_) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_offset_accepts_hex_and_decimal() {
        assert_eq!(parse_offset("0x2080000").unwrap(), OFFSET_XGD3);
        assert_eq!(parse_offset("0").unwrap(), 0);
        assert_eq!(parse_offset("34078720").unwrap(), OFFSET_XGD3);
        assert!(parse_offset("nope").is_err());
    }

    #[test]
    fn filetime_formats_known_epoch() {
        // 1970-01-01 00:00:00 UTC
        let ft = 116_444_736_000_000_000;
        assert!(format_filetime(ft).starts_with("1970-01-01 00:00:00"));
    }
}
