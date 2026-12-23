use crate::error::{Error, Result};
use crate::iso::{file_abs_offset, IsoEntry, IsoImage};
use crate::path_safety::safe_join;
use crate::progress::Progress;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const CHUNK_SIZE: usize = 1024 * 1024;

#[derive(Debug, Clone, Default)]
pub struct ExtractOptions {
    pub output_dir: PathBuf,
    pub overwrite: bool,
    /// Exact relative paths, or bare filenames such as `default.xex`.
    pub only: Vec<String>,
    /// Case-insensitive substring matched against the relative path.
    pub filter: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ExtractStats {
    pub files_written: u64,
    pub directories_created: u64,
    pub bytes_written: u64,
}

pub fn file_matches(entry: &IsoEntry, options: &ExtractOptions) -> bool {
    if entry.is_dir {
        return false;
    }
    if !options.only.is_empty()
        && !options
            .only
            .iter()
            .any(|want| path_matches_only(&entry.path, want))
    {
        return false;
    }
    if let Some(filter) = &options.filter {
        if !filter.is_empty()
            && !entry
                .path
                .to_ascii_lowercase()
                .contains(&filter.to_ascii_lowercase())
        {
            return false;
        }
    }
    true
}

pub fn select_files<'a>(entries: &'a [IsoEntry], options: &ExtractOptions) -> Vec<&'a IsoEntry> {
    entries
        .iter()
        .filter(|entry| file_matches(entry, options))
        .collect()
}

fn path_matches_only(path: &str, want: &str) -> bool {
    let path_norm = path.replace('\\', "/");
    let want_norm = want.replace('\\', "/");
    if path_norm.eq_ignore_ascii_case(&want_norm) {
        return true;
    }
    if !want_norm.contains('/') {
        if let Some(name) = path_norm.rsplit('/').next() {
            return name.eq_ignore_ascii_case(&want_norm);
        }
    }
    false
}

fn parent_directories(selected_files: &[&IsoEntry], all: &[IsoEntry]) -> Vec<IsoEntry> {
    let mut needed = BTreeSet::new();
    for file in selected_files {
        let mut current = file.path.as_str();
        while let Some((parent, _)) = current.rsplit_once('/') {
            needed.insert(parent.to_ascii_lowercase());
            current = parent;
        }
    }
    all.iter()
        .filter(|entry| entry.is_dir && needed.contains(&entry.path.to_ascii_lowercase()))
        .cloned()
        .collect()
}

pub fn extract<F>(
    image: &IsoImage,
    entries: &[IsoEntry],
    options: &ExtractOptions,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<ExtractStats>
where
    F: FnMut(&Progress),
{
    check_cancel(cancel)?;
    fs::create_dir_all(&options.output_dir)?;

    let selected_files = select_files(entries, options);
    let extract_all = options.only.is_empty()
        && options
            .filter
            .as_ref()
            .map(|value| value.is_empty())
            .unwrap_or(true);

    let mut dirs: Vec<IsoEntry> = if extract_all {
        entries.iter().filter(|entry| entry.is_dir).cloned().collect()
    } else {
        parent_directories(&selected_files, entries)
    };
    dirs.sort_by(|a, b| a.path.len().cmp(&b.path.len()).then(a.path.cmp(&b.path)));

    let bytes_total: u64 = selected_files.iter().map(|entry| entry.size).sum();
    let files_total = selected_files.len() as u64;
    let mut progress = Progress {
        bytes_written: 0,
        bytes_total,
        files_completed: 0,
        files_total,
        current_file: String::new(),
    };
    on_progress(&progress);

    let mut stats = ExtractStats::default();
    for dir in &dirs {
        check_cancel(cancel)?;
        let dest = safe_join(&options.output_dir, &dir.path)?;
        fs::create_dir_all(&dest)?;
        stats.directories_created += 1;
    }

    let mut iso = File::open(image.path())?;
    let mut chunk = vec![0u8; CHUNK_SIZE];

    for entry in selected_files {
        check_cancel(cancel)?;
        progress.current_file = entry.path.clone();
        on_progress(&progress);

        let dest = safe_join(&options.output_dir, &entry.path)?;
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        if dest.exists() && !options.overwrite {
            return Err(Error::OutputExists(dest));
        }

        write_file_streaming(
            &mut iso,
            image,
            entry,
            &dest,
            cancel,
            &mut chunk,
            &mut progress,
            &mut on_progress,
        )?;

        stats.files_written += 1;
        stats.bytes_written = progress.bytes_written;
        progress.files_completed += 1;
        on_progress(&progress);
    }

    progress.current_file.clear();
    on_progress(&progress);
    Ok(stats)
}

/// Extract an explicit set of relative file paths (used by the GUI selection).
pub fn extract_paths<F>(
    image: &IsoImage,
    entries: &[IsoEntry],
    output_dir: &Path,
    paths: &[String],
    overwrite: bool,
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<ExtractStats>
where
    F: FnMut(&Progress),
{
    let options = ExtractOptions {
        output_dir: output_dir.to_path_buf(),
        overwrite,
        only: paths.to_vec(),
        filter: None,
    };
    extract(image, entries, &options, cancel, on_progress)
}

fn write_file_streaming<F>(
    iso: &mut File,
    image: &IsoImage,
    entry: &IsoEntry,
    dest: &Path,
    cancel: &AtomicBool,
    chunk: &mut [u8],
    progress: &mut Progress,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(&Progress),
{
    let abs = file_abs_offset(image.volume(), entry)?;
    let end = abs
        .checked_add(entry.size)
        .ok_or_else(|| Error::CorruptDirectory("file range overflow".into()))?;
    if end > image.file_size() {
        return Err(Error::CorruptDirectory(format!(
            "file '{}' extends past the end of the image",
            entry.path
        )));
    }

    iso.seek(SeekFrom::Start(abs))?;
    let mut out = File::create(dest)?;
    let mut remaining = entry.size;
    let result = (|| -> Result<()> {
        while remaining > 0 {
            check_cancel(cancel)?;
            let want = remaining.min(chunk.len() as u64) as usize;
            iso.read_exact(&mut chunk[..want])?;
            out.write_all(&chunk[..want])?;
            remaining -= want as u64;
            progress.bytes_written += want as u64;
            on_progress(progress);
        }
        out.flush()?;
        Ok(())
    })();

    if result.is_err() {
        drop(out);
        let _ = fs::remove_file(dest);
    }
    result
}

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

pub fn default_output_dir(iso_path: &Path) -> PathBuf {
    let stem = iso_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("extracted");
    iso_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("{stem}_extracted"))
}
