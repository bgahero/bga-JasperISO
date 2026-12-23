#![cfg_attr(windows, windows_subsystem = "windows")]

mod console;

use std::env;
use std::path::PathBuf;
use bga_jasper_iso::cli::{parse_from_env, run_cli};
use bga_jasper_iso::gui;

fn main() {
    let args: Vec<String> = env::args().collect();
    let cli_flags = args.iter().skip(1).any(|arg| arg.starts_with('-'));
    if cli_flags {
        console::attach_for_cli();
    }

    let cli = parse_from_env();
    if cli.wants_cli() {
        std::process::exit(run_cli(cli));
    }

    let initial = cli
        .iso
        .or(cli.info)
        .or(cli.list)
        .or(cli.extract)
        .or_else(|| {
            args.get(1)
                .filter(|arg| !arg.starts_with('-'))
                .map(PathBuf::from)
        });

    if let Err(err) = gui::run(initial) {
        console::attach_for_cli();
        eprintln!("failed to start GUI: {err}");
        std::process::exit(1);
    }
}
