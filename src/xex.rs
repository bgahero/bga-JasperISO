use crate::error::{Error, Result};
use serde::Serialize;

pub const XEX2_MAGIC: &[u8; 4] = b"XEX2";
pub const XEX1_MAGIC: &[u8; 4] = b"XEX1";
pub const XEX_FIXED_HEADER_LEN: usize = 0x18;

#[derive(Debug, Clone, Serialize)]
pub struct XexSummary {
    pub magic: String,
    pub module_flags: u32,
    pub module_flag_names: Vec<String>,
    pub pe_offset: u32,
    pub reserved: u32,
    pub security_offset: u32,
    pub optional_header_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_id: Option<u32>,
}

impl XexSummary {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < XEX_FIXED_HEADER_LEN {
            return Err(Error::Xex(format!(
                "need at least {XEX_FIXED_HEADER_LEN} bytes, got {}",
                bytes.len()
            )));
        }
        let magic = &bytes[0..4];
        if magic != XEX2_MAGIC && magic != XEX1_MAGIC {
            return Err(Error::Xex(format!(
                "unexpected magic {:02X}{:02X}{:02X}{:02X}",
                magic[0], magic[1], magic[2], magic[3]
            )));
        }
        let module_flags = u32::from_be_bytes(bytes[4..8].try_into().unwrap());
        let pe_offset = u32::from_be_bytes(bytes[8..12].try_into().unwrap());
        let reserved = u32::from_be_bytes(bytes[12..16].try_into().unwrap());
        let security_offset = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
        let optional_header_count = u32::from_be_bytes(bytes[20..24].try_into().unwrap());

        Ok(Self {
            magic: String::from_utf8_lossy(magic).into_owned(),
            module_flags,
            module_flag_names: decode_module_flags(module_flags),
            pe_offset,
            reserved,
            security_offset,
            optional_header_count,
            title_id: read_title_id(bytes, optional_header_count),
        })
    }

    pub fn one_line(&self) -> String {
        let flags = if self.module_flag_names.is_empty() {
            "none".to_string()
        } else {
            self.module_flag_names.join("|")
        };
        let mut line = format!(
            "{} flags=0x{:08X} ({}) pe_offset=0x{:X} optional_headers={}",
            self.magic, self.module_flags, flags, self.pe_offset, self.optional_header_count
        );
        if let Some(title_id) = self.title_id {
            line.push_str(&format!(" title_id=0x{title_id:08X}"));
        }
        line
    }
}

const EXECUTION_INFO_KEY: u32 = 0x0004_0006;

fn read_title_id(bytes: &[u8], optional_header_count: u32) -> Option<u32> {
    let count = optional_header_count.min(256) as usize;
    let table_end = XEX_FIXED_HEADER_LEN.checked_add(count.checked_mul(8)?)?;
    if bytes.len() < table_end {
        return None;
    }
    for index in 0..count {
        let base = XEX_FIXED_HEADER_LEN + index * 8;
        let key = u32::from_be_bytes(bytes[base..base + 4].try_into().ok()?);
        let value = u32::from_be_bytes(bytes[base + 4..base + 8].try_into().ok()?);
        if key != EXECUTION_INFO_KEY {
            continue;
        }
        let info = value as usize;
        let title_at = info.checked_add(12)?;
        if title_at + 4 > bytes.len() {
            return None;
        }
        return Some(u32::from_be_bytes(bytes[title_at..title_at + 4].try_into().ok()?));
    }
    None
}

fn decode_module_flags(flags: u32) -> Vec<String> {
    const BITS: &[(u32, &str)] = &[
        (0x0000_0001, "Title"),
        (0x0000_0002, "ExportsToTitle"),
        (0x0000_0004, "SystemDebugger"),
        (0x0000_0008, "DllModule"),
        (0x0000_0010, "ModulePatch"),
        (0x0000_0020, "FullPatch"),
        (0x0000_0040, "DeltaPatch"),
        (0x0000_0080, "UserMode"),
    ];
    BITS.iter()
        .filter(|(bit, _)| flags & bit != 0)
        .map(|(_, name)| (*name).to_string())
        .collect()
}

pub fn looks_like_xex(path: &str) -> bool {
    path.rsplit(['/', '\\'])
        .next()
        .map(|name| name.to_ascii_lowercase().ends_with(".xex"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_xex2_header() {
        let mut buf = [0u8; 0x18];
        buf[0..4].copy_from_slice(b"XEX2");
        buf[4..8].copy_from_slice(&0x0000_0081u32.to_be_bytes());
        buf[8..12].copy_from_slice(&0x0000_1000u32.to_be_bytes());
        buf[16..20].copy_from_slice(&0x0000_0800u32.to_be_bytes());
        buf[20..24].copy_from_slice(&7u32.to_be_bytes());
        let summary = XexSummary::parse(&buf).unwrap();
        assert_eq!(summary.magic, "XEX2");
        assert_eq!(summary.module_flags, 0x81);
        assert_eq!(summary.pe_offset, 0x1000);
        assert_eq!(summary.optional_header_count, 7);
        assert!(summary.module_flag_names.contains(&"Title".to_string()));
        assert!(summary.module_flag_names.contains(&"UserMode".to_string()));
        assert_eq!(summary.title_id, None);
    }

    #[test]
    fn parses_execution_info_title_id() {
        let mut buf = vec![0u8; 0x80];
        buf[0..4].copy_from_slice(b"XEX2");
        buf[4..8].copy_from_slice(&0x0000_0081u32.to_be_bytes());
        buf[20..24].copy_from_slice(&1u32.to_be_bytes());
        buf[24..28].copy_from_slice(&0x0004_0006u32.to_be_bytes());
        buf[28..32].copy_from_slice(&0x0000_0040u32.to_be_bytes());
        buf[0x4C..0x50].copy_from_slice(&0x4D53_07D1u32.to_be_bytes());
        let summary = XexSummary::parse(&buf).unwrap();
        assert_eq!(summary.title_id, Some(0x4D53_07D1));
    }
}
