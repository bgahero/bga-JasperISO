<div align="center">

<img src="assets/icon.png" alt="bga-JasperISO Logo" width="140" />

# bga-JasperISO

**Native Rust Windows GUI & CLI for XDVDFS / XGD1 / XGD2 / XGD3 Disc Images**

*Streaming multi-gigabyte extraction • Zero RAM bloat • Auto-detects partitions • Extracts `default.xex` & full trees*

[![Rust](https://img.shields.io/badge/Rust-1.83%2B-orange?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Windows%20x64-0078D4?style=for-the-badge&logo=windows&logoColor=white)](#build-from-source)
[![UI](https://img.shields.io/badge/GUI-egui%20%2F%20eframe-22D3EE?style=for-the-badge)](#gui-mode)
[![License: MIT](https://img.shields.io/badge/License-MIT-3B82F6?style=for-the-badge)](LICENSE)
[![Build & Release](https://img.shields.io/github/actions/workflow/status/bgahero/bga-JasperISO/build.yml?style=for-the-badge&label=Windows%20CI)](.github/workflows/build.yml)

[1-Click Install](#-1-click-install-windows) • [Features](#-features) • [Supported Layouts](#-supported-disc-layouts) • [GUI Mode](#-gui-mode) • [CLI Cookbook](#-cli-cookbook) • [Build from Source](#-build-from-source) • [Architecture](#-architecture)

</div>

---

## ⚡ 1-Click Install (Windows)

No Rust toolchain or build step needed — grab the ready-to-run portable `bga-JasperISO.exe` from the latest GitHub Release.

### Option 1 — Direct 1-Click `.exe` Download

[![Download bga-JasperISO.exe](https://img.shields.io/badge/Download-bga--JasperISO.exe-2EA043?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/bgahero/bga-JasperISO/releases/latest/download/bga-JasperISO.exe)

- **[⬇ Download `bga-JasperISO.exe`](https://github.com/bgahero/bga-JasperISO/releases/latest/download/bga-JasperISO.exe)** — portable single file, no installation and no Rust required. Double-click it to open the GUI, or run it from a terminal for CLI commands.
- **[📦 All releases](https://github.com/bgahero/bga-JasperISO/releases/latest)** — release notes and downloadable assets.

### Option 2 — 1-Line PowerShell Installer

Open **PowerShell** and paste:

```powershell
irm https://raw.githubusercontent.com/bgahero/bga-JasperISO/main/install.ps1 | iex
```

This installs the latest release to `%LOCALAPPDATA%\Programs\bga-JasperISO\` (per-user, no admin rights needed) and creates **Desktop** and **Start Menu** shortcuts. Re-run the same command at any time to update to the newest release.

---

## ✨ Overview

**Xbox 360 ISO Extractor** is a standalone, pure-Rust desktop application and CLI for inspecting and extracting Xbox and Xbox 360 disc images. It handles 7–8 GB ISOs smoothly using **1 MB streaming buffered I/O** (never loading the whole image into memory) and compiles to a single portable Windows `.exe` with only standard Windows system DLLs.

> [!IMPORTANT]
> This tool is a general-purpose XDVDFS filesystem reader/extractor for your own disc image backups and archival workflows.

---

## 🚀 Features

| Capability | Details |
| :--- | :--- |
| **Auto Partition Detection** | Automatically locates `MICROSOFT*XBOX*MEDIA` at sector 32 across Raw XDVDFS, XGD1, XGD2, and XGD3 images, plus manual hex offset override. |
| **Safe Iterative BST Parser** | Walks XDVDFS binary search trees iteratively—no recursion stack overflows, and cyclic or out-of-range offsets are rejected cleanly. |
| **Streaming Extraction** | Copies files in 1 MB chunks on a background worker with live progress reporting and instant cancellation. |
| **Path Safety** | Blocks path traversal (`..`), absolute paths, and invalid/reserved Windows filenames before writing anything to disk. |
| **XEX2 Header Inspector** | Displays basic `XEX2` header metadata when inspecting `default.xex` and other `.xex` executables. |
| **Dual Mode (GUI + CLI)** | Launch with no arguments for the dark `egui` interface, or script batch inspections and extractions from the terminal. |

---

## 💿 Supported Disc Layouts

| Format | Partition Offset | Magic Check (`+ 32 × 2048`) |
| :--- | :---: | :--- |
| **Raw XDVDFS** (extracted partition) | `0x00000000` | `MICROSOFT*XBOX*MEDIA` |
| **XGD3** (Xbox 360) | `0x02080000` | `MICROSOFT*XBOX*MEDIA` |
| **XGD2** (Xbox 360) | `0x0FD90000` | `MICROSOFT*XBOX*MEDIA` |
| **XGD1** (Original Xbox) | `0x18300000` | `MICROSOFT*XBOX*MEDIA` |
| **Custom** | `--offset <hex>` | Manual override |

---

## 🖥️ GUI Mode

Launch `bga-JasperISO.exe` with no arguments:

1. **Drag and drop** an `.iso` onto the window or click **Browse ISO**.
2. Review the detected partition layout, file count, total extracted size, and `.xex` metadata.
3. Search or filter the file tree (e.g. jump straight to `default.xex`), pick an output folder, and click **Extract All** or **Extract Selected**.
4. Track live progress in the status bar or click **Cancel** at any time without freezing the window.

---

## 💻 CLI Cookbook

```powershell
# Inspect ISO format, partition offset, file count, and total size
bga-JasperISO.exe --info game.iso

# List every file in the image (plain text or machine-readable JSON)
bga-JasperISO.exe --list game.iso
bga-JasperISO.exe --list game.iso --json

# Extract the entire ISO to a folder
bga-JasperISO.exe --extract game.iso --out .\extracted

# Extract a single file such as default.xex
bga-JasperISO.exe --extract game.iso --out .\extracted --only default.xex

# Extract only files matching a path substring, overwriting existing files
bga-JasperISO.exe --extract game.iso --out .\extracted --filter media/ --overwrite

# Force a manual partition offset
bga-JasperISO.exe --info game.iso --offset 0x0FD90000
```

---

## 🛠️ Build from Source

### Windows (Native)

Requires [Rust 1.83+](https://rustup.rs/).

```powershell
git clone https://github.com/bgahero/bga-JasperISO.git
cd bga-JasperISO
cargo build --release
```

The portable executable is built at:

```text
target\release\bga-JasperISO.exe
```

### Linux Cross-Compile (Windows x64)

```bash
sudo apt-get install gcc-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

### Run Tests

```bash
cargo test
```

Integration tests generate synthetic XDVDFS disc images on the fly to verify Raw, XGD2, and XGD3 detection, nested directories, BST left/right subtrees, multi-sector `default.xex` extraction, selective filters, and malformed/path-traversal protection.

---

## 🧭 Architecture

```mermaid
flowchart LR
    Input["ISO File (Raw / XGD1 / XGD2 / XGD3)"] --> Probe["Partition Auto-Detector"]
    Probe --> Parser["Iterative XDVDFS BST Parser"]
    Parser --> XEX["XEX2 Header Inspector"]
    Parser --> Extractor["1 MB Streaming Extractor"]
    Extractor --> Guard["Windows Path Safety Guard"]
    Guard --> Disk["Output Directory"]
```

<details>
<summary><strong>📂 Project Layout</strong></summary>

```text
bga-JasperISO/
├── .github/workflows/build.yml   # Windows CI test, release build & tag publishing
├── src/
│   ├── iso.rs                    # Partition detector & iterative XDVDFS BST parser
│   ├── extract.rs                # 1 MB streaming extractor with progress & cancel
│   ├── path_safety.rs            # Traversal & Windows filename sanitizer
│   ├── xex.rs                    # Lightweight XEX2 header inspector
│   ├── progress.rs               # Worker progress & cancellation state
│   ├── gui.rs                    # Dark egui desktop interface
│   ├── cli.rs                    # CLI argument parser & handlers
│   ├── console.rs / error.rs     # Windows console attachment & typed errors
│   └── main.rs / lib.rs          # Entrypoint & library exports
├── tests/
│   ├── common/mod.rs             # Synthetic XDVDFS image builder
│   └── iso_extract.rs            # End-to-end extraction & safety tests
└── Cargo.toml
```

</details>

---

## 📄 License

Distributed under the **MIT License**. See [`LICENSE`](LICENSE) for details.
