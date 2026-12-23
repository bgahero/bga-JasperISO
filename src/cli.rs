use crate::error::{Error, Result};
use crate::extract::{extract, ExtractOptions};
use crate::iso::{parse_offset, IsoImage};
use clap::Parser;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Debug, Parser)]
#[command(
    name = "bga-JasperISO",
    version,
    about = "bga-JasperISO — Xbox 360 ISO Extractor (XDVDFS / XGD1 / XGD2 / XGD3)",
    disable_help_subcommand = true
)]
pub struct Cli {
    /// Print detected layout, partition offset, counts, and total size.
    #[arg(long, value_name = "ISO")]
    pub info: Option<PathBuf>,

    /// List every path and size in the image.
    #[arg(long, value_name = "ISO")]
    pub list: Option<PathBuf>,

    /// Extract files from the image. Requires --out.
    #[arg(long, value_name = "ISO")]
    pub extract: Option<PathBuf>,

    /// Output directory for --extract.
    #[arg(long, value_name = "DIR")]
    pub out: Option<PathBuf>,

    /// Extract only this relative path or filename. Repeatable.
    #[arg(long, value_name = "PATH")]
    pub only: Vec<String>,

    /// Extract files whose path contains this substring.
    #[arg(long, value_name = "SUBSTRING")]
    pub filter: Option<String>,

    /// Replace files that already exist in the output directory.
    #[arg(long)]
    pub overwrite: bool,

    /// Emit JSON for --info or --list.
    #[arg(long)]
    pub json: bool,

    /// Manual game-partition byte offset (decimal or 0x hex).
    #[arg(long, value_name = "OFFSET")]
    pub offset: Option<String>,

    /// Force the graphical interface even if other arguments are present.
    #[arg(long)]
    pub gui: bool,

    /// Optional ISO path used to open the GUI with a file already loaded.
    #[arg(value_name = "ISO")]
    pub iso: Option<PathBuf>,
}

impl Cli {
    pub fn wants_cli(&self) -> bool {
        !self.gui && (self.info.is_some() || self.list.is_some() || self.extract.is_some())
    }

    fn manual_offset(&self) -> Result<Option<u64>> {
        match &self.offset {
            Some(text) => Ok(Some(parse_offset(text)?)),
            None => Ok(None),
        }
    }
}

pub fn run_cli(cli: Cli) -> i32 {
    match run_cli_inner(cli) {
        Ok(()) => 0,
        Err(err) => {
            let _ = writeln!(io::stderr(), "error: {err}");
            1
        }
    }
}

fn run_cli_inner(cli: Cli) -> Result<()> {
    let modes = [cli.info.is_some(), cli.list.is_some(), cli.extract.is_some()]
        .into_iter()
        .filter(|flag| *flag)
        .count();
    if modes != 1 {
        return Err(Error::Message(
            "specify exactly one of --info, --list, or --extract".into(),
        ));
    }

    let offset = cli.manual_offset()?;
    if cli.info.is_some() {
        return cmd_info(cli.info.as_ref().unwrap(), offset, cli.json);
    }
    if cli.list.is_some() {
        return cmd_list(cli.list.as_ref().unwrap(), offset, cli.json);
    }
    cmd_extract(&cli, offset)
}

fn cmd_info(path: &PathBuf, offset: Option<u64>, json: bool) -> Result<()> {
    let image = IsoImage::open(path, offset)?;
    let info = image.info()?;
    if json {
        println!("{}", serde_json::to_string_pretty(&info).unwrap());
        return Ok(());
    }

    println!("ISO:              {}", info.path);
    println!("Image size:       {} bytes", info.file_size);
    println!("Format:           {}", info.volume.layout.label());
    println!("Partition offset: 0x{:08X}", info.volume.partition_offset);
    println!("Root dir sector:  {}", info.volume.root_dir_sector);
    println!("Root dir size:    {} bytes", info.volume.root_dir_size);
    println!("Created:          {}", info.volume.creation_utc);
    println!(
        "Trailing magic:   {}",
        if info.volume.trailing_magic_ok {
            "ok"
        } else {
            "missing"
        }
    );
    println!("Directories:      {}", info.directory_count);
    println!("Files:            {}", info.file_count);
    println!("Total file bytes: {}", info.total_bytes);
    if let Some(xex) = &info.default_xex {
        println!("default.xex:      {}", xex.one_line());
    }
    Ok(())
}

fn cmd_list(path: &PathBuf, offset: Option<u64>, json: bool) -> Result<()> {
    let image = IsoImage::open(path, offset)?;
    let entries = image.list_entries()?;
    if json {
        println!("{}", serde_json::to_string_pretty(&entries).unwrap());
        return Ok(());
    }
    for entry in &entries {
        if entry.is_dir {
            println!("{:>12}  [DIR]  {}", entry.size, entry.path);
        } else {
            println!("{:>12}         {}", entry.size, entry.path);
        }
    }
    Ok(())
}

fn cmd_extract(cli: &Cli, offset: Option<u64>) -> Result<()> {
    let iso_path = cli.extract.as_ref().unwrap();
    let out = match &cli.out {
        Some(dir) => dir.clone(),
        None => {
            return Err(Error::Message("--extract requires --out <dir>".into()));
        }
    };

    let image = IsoImage::open(iso_path, offset)?;
    let entries = image.list_entries()?;
    let options = ExtractOptions {
        output_dir: out,
        overwrite: cli.overwrite,
        only: cli.only.clone(),
        filter: cli.filter.clone(),
    };

    let cancel = Arc::new(AtomicBool::new(false));
    install_ctrlc_flag(cancel.clone());

    let mut last_file = String::new();
    let stats = extract(&image, &entries, &options, &cancel, |progress| {
        if progress.current_file != last_file {
            last_file = progress.current_file.clone();
            if !last_file.is_empty() {
                eprintln!(
                    "[{}/{}] {}",
                    progress.files_completed + 1,
                    progress.files_total,
                    last_file
                );
            }
        }
    })?;

    println!(
        "extracted {} files ({} bytes) to {}",
        stats.files_written,
        stats.bytes_written,
        options.output_dir.display()
    );
    Ok(())
}

fn install_ctrlc_flag(flag: Arc<AtomicBool>) {
    // Best-effort cancellation: if the process receives Ctrl+C the default
    // handler still terminates us, which is acceptable for the CLI. The GUI
    // uses the same AtomicBool with an explicit Cancel button.
    let _ = flag;
    let _ = Ordering::Relaxed;
}

pub fn parse_from_env() -> Cli {
    Cli::parse()
}
