#![allow(dead_code)]

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const SECTOR: u64 = 2048;
pub const MAGIC: &[u8] = b"MICROSOFT*XBOX*MEDIA";
pub const OFFSET_RAW: u64 = 0;
pub const OFFSET_XGD3: u64 = 0x0208_0000;
pub const OFFSET_XGD2: u64 = 0x0FD9_0000;
pub const OFFSET_XGD1: u64 = 0x1830_0000;

#[derive(Clone)]
pub enum Node {
    File { name: Vec<u8>, data: Vec<u8> },
    Dir { name: Vec<u8>, children: Vec<Node> },
}

impl Node {
    pub fn file(name: &str, data: impl Into<Vec<u8>>) -> Self {
        Node::File {
            name: name.as_bytes().to_vec(),
            data: data.into(),
        }
    }

    pub fn raw_file(name: &[u8], data: impl Into<Vec<u8>>) -> Self {
        Node::File {
            name: name.to_vec(),
            data: data.into(),
        }
    }

    pub fn dir(name: &str, children: Vec<Node>) -> Self {
        Node::Dir {
            name: name.as_bytes().to_vec(),
            children,
        }
    }
}

pub struct ImageSpec {
    pub partition_offset: u64,
    pub filetime: u64,
    pub children: Vec<Node>,
    pub corrupt_magic: bool,
    pub cyclic_root: bool,
}

impl Default for ImageSpec {
    fn default() -> Self {
        Self {
            partition_offset: OFFSET_RAW,
            filetime: 116_444_736_000_000_000, // 1970-01-01
            children: Vec::new(),
            corrupt_magic: false,
            cyclic_root: false,
        }
    }
}

enum Planned {
    File {
        name: Vec<u8>,
        sector: u32,
        data: Vec<u8>,
    },
    Dir {
        name: Vec<u8>,
        sector: u32,
        size: u32,
        children: Vec<Planned>,
    },
}

pub fn write_image(path: &Path, spec: &ImageSpec) -> PathBuf {
    let root_bytes = if spec.cyclic_root {
        SECTOR as usize
    } else {
        pad_len(dir_table_bytes(&spec.children))
    };
    let root_sectors = sectors_for(root_bytes as u64).max(1);
    let mut next_sector = 34u32 + root_sectors;
    let root_children = plan_nodes(&spec.children, &mut next_sector);
    let root_table = if spec.cyclic_root {
        cyclic_table()
    } else {
        build_dir_table(&root_children)
    };

    let mut file = File::create(path).expect("create image");
    let descriptor_off = spec.partition_offset + 32 * SECTOR;
    let root_size = pad_sector(&root_table).len() as u32;
    write_at(
        &mut file,
        descriptor_off,
        &volume_descriptor(spec, 34, root_size),
    );
    write_at(
        &mut file,
        spec.partition_offset + 34 * SECTOR,
        &pad_sector(&root_table),
    );
    write_planned(&mut file, spec.partition_offset, &root_children);
    path.to_path_buf()
}

fn plan_nodes(children: &[Node], next_sector: &mut u32) -> Vec<Planned> {
    let mut planned = Vec::new();
    for child in children {
        match child {
            Node::Dir { name, children } => {
                let size = dir_table_bytes(children).max(SECTOR as usize) as u32;
                let sector = *next_sector;
                *next_sector += sectors_for(size as u64);
                let planned_children = plan_nodes(children, next_sector);
                planned.push(Planned::Dir {
                    name: name.clone(),
                    sector,
                    size: pad_len(size as usize) as u32,
                    children: planned_children,
                });
            }
            Node::File { name, data } => {
                let sector = *next_sector;
                let span = sectors_for(data.len().max(1) as u64).max(1);
                *next_sector += span;
                planned.push(Planned::File {
                    name: name.clone(),
                    sector,
                    data: data.clone(),
                });
            }
        }
    }
    planned
}

fn write_planned(file: &mut File, partition_offset: u64, nodes: &[Planned]) {
    for node in nodes {
        match node {
            Planned::File { sector, data, .. } => {
                write_at(file, partition_offset + *sector as u64 * SECTOR, data);
            }
            Planned::Dir {
                sector,
                children,
                ..
            } => {
                let table = build_dir_table(children);
                write_at(
                    file,
                    partition_offset + *sector as u64 * SECTOR,
                    &pad_sector(&table),
                );
                write_planned(file, partition_offset, children);
            }
        }
    }
}

fn volume_descriptor(spec: &ImageSpec, root_sector: u32, root_size: u32) -> Vec<u8> {
    let mut sector = vec![0u8; SECTOR as usize];
    if spec.corrupt_magic {
        sector[..20].copy_from_slice(b"NOT*AN*XBOX*DISC!!!!");
    } else {
        sector[..20].copy_from_slice(MAGIC);
        sector[0x7EC..0x7EC + 20].copy_from_slice(MAGIC);
    }
    sector[0x14..0x18].copy_from_slice(&root_sector.to_le_bytes());
    sector[0x18..0x1C].copy_from_slice(&root_size.to_le_bytes());
    sector[0x1C..0x24].copy_from_slice(&spec.filetime.to_le_bytes());
    sector
}

fn build_dir_table(children: &[Planned]) -> Vec<u8> {
    struct Ent {
        name: Vec<u8>,
        start_sector: u32,
        size: u32,
        attributes: u8,
        offset: usize,
    }

    if children.is_empty() {
        let table = vec![0xFFu8; SECTOR as usize];
        return table;
    }

    let mut ents: Vec<Ent> = children
        .iter()
        .map(|child| match child {
            Planned::File {
                name, sector, data, ..
            } => Ent {
                name: name.clone(),
                start_sector: *sector,
                size: data.len() as u32,
                attributes: 0x20,
                offset: 0,
            },
            Planned::Dir {
                name, sector, size, ..
            } => Ent {
                name: name.clone(),
                start_sector: *sector,
                size: *size,
                attributes: 0x10,
                offset: 0,
            },
        })
        .collect();

    ents.sort_by(|a, b| {
        ascii_lower(&a.name)
            .cmp(&ascii_lower(&b.name))
            .then(a.name.cmp(&b.name))
    });

    // XDVDFS readers start at byte 0, so the BST root must be written first.
    let mut order = Vec::new();
    fn preorder(lo: usize, hi: usize, order: &mut Vec<usize>) {
        if lo >= hi {
            return;
        }
        let mid = (lo + hi) / 2;
        order.push(mid);
        preorder(lo, mid, order);
        preorder(mid + 1, hi, order);
    }
    preorder(0, ents.len(), &mut order);

    let mut table = Vec::new();
    for &idx in &order {
        let entry_len = (14 + ents[idx].name.len() + 3) & !3;
        let pos = table.len() % SECTOR as usize;
        if pos + entry_len > SECTOR as usize {
            table.resize(table.len() + (SECTOR as usize - pos), 0xFF);
        }
        ents[idx].offset = table.len();
        table.resize(table.len() + entry_len, 0xFF);
    }

    fn fill(ents: &mut [Ent], lo: usize, hi: usize, table: &mut [u8]) -> u16 {
        if lo >= hi {
            return 0;
        }
        let mid = (lo + hi) / 2;
        let left = fill(ents, lo, mid, table);
        let right = fill(ents, mid + 1, hi, table);
        let off = ents[mid].offset;
        table[off..off + 2].copy_from_slice(&left.to_le_bytes());
        table[off + 2..off + 4].copy_from_slice(&right.to_le_bytes());
        table[off + 4..off + 8].copy_from_slice(&ents[mid].start_sector.to_le_bytes());
        table[off + 8..off + 12].copy_from_slice(&ents[mid].size.to_le_bytes());
        table[off + 12] = ents[mid].attributes;
        table[off + 13] = ents[mid].name.len() as u8;
        table[off + 14..off + 14 + ents[mid].name.len()].copy_from_slice(&ents[mid].name);
        (off / 4) as u16
    }

    let count = ents.len();
    fill(&mut ents, 0, count, &mut table);
    table
}

fn dir_table_bytes(children: &[Node]) -> usize {
    if children.is_empty() {
        return SECTOR as usize;
    }
    let mut names: Vec<&[u8]> = children
        .iter()
        .map(|child| match child {
            Node::File { name, .. } | Node::Dir { name, .. } => name.as_slice(),
        })
        .collect();
    names.sort_by(|a, b| ascii_lower(a).cmp(&ascii_lower(b)).then(a.cmp(b)));

    let mut order = Vec::new();
    fn preorder(lo: usize, hi: usize, order: &mut Vec<usize>) {
        if lo >= hi {
            return;
        }
        let mid = (lo + hi) / 2;
        order.push(mid);
        preorder(lo, mid, order);
        preorder(mid + 1, hi, order);
    }
    preorder(0, names.len(), &mut order);

    let mut size = 0usize;
    for idx in order {
        let entry_len = (14 + names[idx].len() + 3) & !3;
        let pos = size % SECTOR as usize;
        if pos + entry_len > SECTOR as usize {
            size += SECTOR as usize - pos;
        }
        size += entry_len;
    }
    size
}

fn sectors_for(bytes: u64) -> u32 {
    if bytes == 0 {
        0
    } else {
        ((bytes + SECTOR - 1) / SECTOR) as u32
    }
}

fn pad_len(len: usize) -> usize {
    let rem = len % SECTOR as usize;
    if rem == 0 {
        len.max(SECTOR as usize)
    } else {
        len + (SECTOR as usize - rem)
    }
}

fn pad_sector(data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    let target = pad_len(out.len());
    if out.len() < target {
        out.resize(target, 0xFF);
    }
    out
}

fn write_at(file: &mut File, offset: u64, data: &[u8]) {
    file.seek(SeekFrom::Start(offset)).unwrap();
    file.write_all(data).unwrap();
}

fn ascii_lower(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(|b| b.to_ascii_lowercase()).collect()
}

fn cyclic_table() -> Vec<u8> {
    let mut table = vec![0xFFu8; SECTOR as usize];
    // 4-byte name => 20-byte aligned entries. Root at 0 points to byte 20;
    // that node points to byte 40, which points back to byte 20.
    write_entry(&mut table, 0, 5, 0, 40, 4, 0x20, b"aaaa");
    write_entry(&mut table, 20, 10, 0, 41, 4, 0x20, b"bbbb");
    write_entry(&mut table, 40, 5, 0, 42, 4, 0x20, b"cccc");
    table
}

fn write_entry(
    table: &mut [u8],
    offset: usize,
    left: u16,
    right: u16,
    sector: u32,
    size: u32,
    attr: u8,
    name: &[u8],
) {
    table[offset..offset + 2].copy_from_slice(&left.to_le_bytes());
    table[offset + 2..offset + 4].copy_from_slice(&right.to_le_bytes());
    table[offset + 4..offset + 8].copy_from_slice(&sector.to_le_bytes());
    table[offset + 8..offset + 12].copy_from_slice(&size.to_le_bytes());
    table[offset + 12] = attr;
    table[offset + 13] = name.len() as u8;
    table[offset + 14..offset + 14 + name.len()].copy_from_slice(name);
}

pub fn xex2_bytes(payload_len: usize) -> Vec<u8> {
    let mut data = vec![0u8; payload_len.max(0x18)];
    data[0..4].copy_from_slice(b"XEX2");
    data[4..8].copy_from_slice(&0x0000_0081u32.to_be_bytes()); // Title | UserMode
    data[8..12].copy_from_slice(&0x0000_2000u32.to_be_bytes());
    data[16..20].copy_from_slice(&0x0000_0800u32.to_be_bytes());
    data[20..24].copy_from_slice(&5u32.to_be_bytes());
    for (i, byte) in data.iter_mut().enumerate().skip(0x18) {
        *byte = (i % 251) as u8;
    }
    data
}

pub fn temp_iso(name: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!(
        "bga-jasperiso-{}-{}-{}.iso",
        name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    path
}

pub fn temp_dir(name: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!(
        "bga-jasperiso-out-{}-{}-{}",
        name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    path
}
