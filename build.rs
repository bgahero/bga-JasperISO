use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/icon.png");

    let target = env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") {
        return;
    }

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let obj = out_dir.join("jasperiso_icon.o");
    let assets = manifest.join("assets");

    let windres = env::var("WINDRES").unwrap_or_else(|_| {
        if target.contains("gnu") {
            "x86_64-w64-mingw32-windres".to_string()
        } else {
            "windres".to_string()
        }
    });

    let status = Command::new(&windres)
        .current_dir(&assets)
        .arg("app.rc")
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&obj)
        .status()
        .unwrap_or_else(|err| panic!("failed to run {windres}: {err}"));
    if !status.success() {
        panic!("{windres} failed to compile assets/app.rc");
    }

    // Link the icon resource into the Windows executable only.
    println!("cargo:rustc-link-arg-bins={}", obj.display());
}
