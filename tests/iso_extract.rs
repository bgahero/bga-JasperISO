mod common;

use common::*;
use std::fs;
use std::sync::atomic::AtomicBool;
use bga_jasper_iso::extract::{extract, ExtractOptions};
use bga_jasper_iso::iso::{DiscLayout, IsoImage, OFFSET_XGD2, OFFSET_XGD3};
use bga_jasper_iso::Error;

fn sample_tree() -> Vec<Node> {
    vec![
        Node::file("default.xex", xex2_bytes(5000)),
        Node::file("readme.txt", b"hello xbox".to_vec()),
        Node::dir(
            "media",
            vec![
                Node::file("b.bin", vec![1, 2, 3, 4]),
                Node::file("a.bin", vec![9, 8, 7]),
                Node::dir(
                    "nested",
                    vec![Node::file("deep.dat", vec![0xAB; 3000])],
                ),
            ],
        ),
        Node::file("zeta.dat", b"z".to_vec()),
        Node::file("alpha.dat", b"a".to_vec()),
    ]
}

fn open_sample(layout_offset: u64, name: &str) -> (std::path::PathBuf, IsoImage) {
    let path = temp_iso(name);
    write_image(
        &path,
        &ImageSpec {
            partition_offset: layout_offset,
            children: sample_tree(),
            ..Default::default()
        },
    );
    let image = IsoImage::open(&path, None).expect("open image");
    (path, image)
}

#[test]
fn detects_raw_xgd2_and_xgd3_layouts() {
    for (offset, layout, name) in [
        (OFFSET_RAW, DiscLayout::Raw, "raw"),
        (OFFSET_XGD2, DiscLayout::Xgd2, "xgd2"),
        (OFFSET_XGD3, DiscLayout::Xgd3, "xgd3"),
        (OFFSET_XGD1, DiscLayout::Xgd1, "xgd1"),
    ] {
        let path = temp_iso(name);
        write_image(
            &path,
            &ImageSpec {
                partition_offset: offset,
                children: sample_tree(),
                ..Default::default()
            },
        );
        let image = IsoImage::open(&path, None).unwrap();
        assert_eq!(image.volume().layout, layout, "layout for {name}");
        assert_eq!(image.volume().partition_offset, offset);
        let _ = fs::remove_file(&path);
    }
}

#[test]
fn lists_nested_directories_and_bst_siblings() {
    let (path, image) = open_sample(OFFSET_RAW, "list");
    let entries = image.list_entries().unwrap();
    let files: Vec<_> = entries
        .iter()
        .filter(|e| !e.is_dir)
        .map(|e| e.path.as_str())
        .collect();
    assert!(files.contains(&"default.xex"));
    assert!(files.contains(&"media/a.bin"));
    assert!(files.contains(&"media/b.bin"));
    assert!(files.contains(&"media/nested/deep.dat"));
    assert!(files.contains(&"alpha.dat"));
    assert!(files.contains(&"zeta.dat"));

    let info = image.info().unwrap();
    assert_eq!(info.file_count, 7);
    assert!(info.directory_count >= 2);
    let xex = info.default_xex.expect("default.xex header");
    assert_eq!(xex.magic, "XEX2");
    assert_eq!(xex.module_flags, 0x81);
    assert_eq!(xex.pe_offset, 0x2000);
    assert_eq!(xex.optional_header_count, 5);
    let _ = fs::remove_file(&path);
}

#[test]
fn extracts_full_tree_and_multi_sector_default_xex() {
    let (path, image) = open_sample(OFFSET_XGD3, "extract-all");
    let entries = image.list_entries().unwrap();
    let out = temp_dir("extract-all");
    let cancel = AtomicBool::new(false);
    let stats = extract(
        &image,
        &entries,
        &ExtractOptions {
            output_dir: out.clone(),
            overwrite: false,
            only: vec![],
            filter: None,
        },
        &cancel,
        |_| {},
    )
    .unwrap();
    assert_eq!(stats.files_written, 7);

    let extracted = fs::read(out.join("default.xex")).unwrap();
    assert_eq!(extracted, xex2_bytes(5000));
    assert_eq!(fs::read(out.join("media/nested/deep.dat")).unwrap(), vec![0xAB; 3000]);
    assert_eq!(fs::read(out.join("readme.txt")).unwrap(), b"hello xbox");
    let _ = fs::remove_file(&path);
    let _ = fs::remove_dir_all(&out);
}

#[test]
fn selective_extraction_only_and_filter() {
    let (path, image) = open_sample(OFFSET_XGD2, "select");
    let entries = image.list_entries().unwrap();
    let out = temp_dir("select");
    let cancel = AtomicBool::new(false);
    extract(
        &image,
        &entries,
        &ExtractOptions {
            output_dir: out.clone(),
            overwrite: false,
            only: vec!["default.xex".into()],
            filter: None,
        },
        &cancel,
        |_| {},
    )
    .unwrap();
    assert!(out.join("default.xex").is_file());
    assert!(!out.join("readme.txt").exists());

    let out2 = temp_dir("filter");
    extract(
        &image,
        &entries,
        &ExtractOptions {
            output_dir: out2.clone(),
            overwrite: false,
            only: vec![],
            filter: Some("media/".into()),
        },
        &cancel,
        |_| {},
    )
    .unwrap();
    assert!(out2.join("media/a.bin").is_file());
    assert!(out2.join("media/nested/deep.dat").is_file());
    assert!(!out2.join("default.xex").exists());

    let _ = fs::remove_file(&path);
    let _ = fs::remove_dir_all(&out);
    let _ = fs::remove_dir_all(&out2);
}

#[test]
fn rejects_path_traversal_names() {
    let path = temp_iso("traversal");
    write_image(
        &path,
        &ImageSpec {
            children: vec![Node::raw_file(b"../escape.txt", b"nope".to_vec())],
            ..Default::default()
        },
    );
    let image = IsoImage::open(&path, None).unwrap();
    let err = image.list_entries().unwrap_err();
    match err {
        Error::UnsafePath(_) => {}
        other => panic!("expected unsafe path, got {other}"),
    }
    let _ = fs::remove_file(&path);
}

#[test]
fn rejects_corrupt_header_and_cycles() {
    let bad = temp_iso("bad-magic");
    write_image(
        &bad,
        &ImageSpec {
            children: vec![Node::file("a.txt", b"a".to_vec())],
            corrupt_magic: true,
            ..Default::default()
        },
    );
    assert!(IsoImage::open(&bad, None).is_err());

    let cycle = temp_iso("cycle");
    write_image(
        &cycle,
        &ImageSpec {
            children: vec![Node::file("a.txt", b"a".to_vec())],
            cyclic_root: true,
            ..Default::default()
        },
    );
    let image = IsoImage::open(&cycle, None).unwrap();
    let err = image.list_entries().unwrap_err();
    match err {
        Error::CorruptDirectory(_) => {}
        other => panic!("expected corrupt directory, got {other}"),
    }

    let _ = fs::remove_file(&bad);
    let _ = fs::remove_file(&cycle);
}

#[test]
fn manual_offset_override_reads_xgd2() {
    let path = temp_iso("manual");
    write_image(
        &path,
        &ImageSpec {
            partition_offset: OFFSET_XGD2,
            children: vec![Node::file("default.xex", xex2_bytes(64))],
            ..Default::default()
        },
    );
    let image = IsoImage::open(&path, Some(OFFSET_XGD2)).unwrap();
    assert_eq!(image.volume().partition_offset, OFFSET_XGD2);
    let entries = image.list_entries().unwrap();
    assert_eq!(entries.iter().filter(|e| !e.is_dir).count(), 1);
    let _ = fs::remove_file(&path);
}

#[test]
fn sector_boundary_directory_entries_are_listed() {
    // Long names force at least one entry onto the next 2048-byte sector.
    let mut children = Vec::new();
    for i in 0..80 {
        let name = format!("file_{i:03}_{}", "n".repeat(40));
        children.push(Node::file(&name, format!("body-{i}").into_bytes()));
    }
    let path = temp_iso("boundary");
    write_image(
        &path,
        &ImageSpec {
            children,
            ..Default::default()
        },
    );
    let image = IsoImage::open(&path, None).unwrap();
    let entries = image.list_entries().unwrap();
    assert_eq!(entries.iter().filter(|e| !e.is_dir).count(), 80);
    let _ = fs::remove_file(&path);
}

#[test]
fn cli_info_list_and_extract() {
    let path = temp_iso("cli");
    write_image(
        &path,
        &ImageSpec {
            children: sample_tree(),
            ..Default::default()
        },
    );
    let bin = env!("CARGO_BIN_EXE_bga-JasperISO");

    let info = std::process::Command::new(bin)
        .args(["--info", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(info.status.success(), "{}", String::from_utf8_lossy(&info.stderr));
    let stdout = String::from_utf8_lossy(&info.stdout);
    assert!(stdout.contains("Raw XDVDFS"));
    assert!(stdout.contains("default.xex"));

    let list = std::process::Command::new(bin)
        .args(["--list", path.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(list.status.success(), "{}", String::from_utf8_lossy(&list.stderr));
    let json = String::from_utf8_lossy(&list.stdout);
    assert!(json.contains("media/nested/deep.dat"));

    let out = temp_dir("cli-out");
    let extract = std::process::Command::new(bin)
        .args([
            "--extract",
            path.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--only",
            "default.xex",
        ])
        .output()
        .unwrap();
    assert!(
        extract.status.success(),
        "{}",
        String::from_utf8_lossy(&extract.stderr)
    );
    assert_eq!(fs::read(out.join("default.xex")).unwrap(), xex2_bytes(5000));

    let _ = fs::remove_file(&path);
    let _ = fs::remove_dir_all(&out);
}
