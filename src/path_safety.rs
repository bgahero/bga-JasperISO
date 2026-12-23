use crate::error::{Error, Result};
use std::path::{Component, Path, PathBuf};

const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Decode an XDVDFS filename (ISO-8859-1) and reject anything that could escape
/// the extraction root or is illegal on Windows.
pub fn decode_and_validate_name(bytes: &[u8]) -> Result<String> {
    if bytes.is_empty() {
        return Err(Error::UnsafePath("empty filename".into()));
    }
    if bytes.len() > 255 {
        return Err(Error::UnsafePath("filename longer than 255 bytes".into()));
    }

    let mut name = String::with_capacity(bytes.len());
    for &b in bytes {
        name.push(b as char);
    }
    validate_component(&name)?;
    Ok(name)
}

pub fn validate_component(name: &str) -> Result<()> {
    if name.is_empty() {
        return Err(Error::UnsafePath("empty path component".into()));
    }
    if name == "." || name == ".." {
        return Err(Error::UnsafePath(format!("path traversal component '{name}'")));
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return Err(Error::UnsafePath(format!("absolute path component '{name}'")));
    }
    if name.ends_with(' ') || name.ends_with('.') {
        return Err(Error::UnsafePath(format!(
            "Windows-illegal trailing space or dot in '{name}'"
        )));
    }

    for ch in name.chars() {
        let code = ch as u32;
        if code < 32 {
            return Err(Error::UnsafePath(format!(
                "control character in filename '{name}'"
            )));
        }
        if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            return Err(Error::UnsafePath(format!(
                "illegal character '{ch}' in filename '{name}'"
            )));
        }
    }

    let stem = name.split('.').next().unwrap_or(name);
    let upper = stem.to_ascii_uppercase();
    if WINDOWS_RESERVED.iter().any(|reserved| *reserved == upper) {
        return Err(Error::UnsafePath(format!(
            "Windows reserved device name '{name}'"
        )));
    }
    Ok(())
}

pub fn validate_relative_path(path: &str) -> Result<()> {
    if path.is_empty() {
        return Err(Error::UnsafePath("empty path".into()));
    }
    if path.starts_with('/') || path.starts_with('\\') || path.contains(':') {
        return Err(Error::UnsafePath(format!("absolute path '{path}'")));
    }
    for component in path.split(['/', '\\']) {
        validate_component(component)?;
    }
    Ok(())
}

/// Join a validated relative path onto `base` and confirm the result stays inside `base`.
pub fn safe_join(base: &Path, relative: &str) -> Result<PathBuf> {
    validate_relative_path(relative)?;
    let mut out = base.to_path_buf();
    for component in relative.split('/') {
        out.push(component);
    }

    // Component-wise containment check that does not require the path to exist.
    let mut normalized = PathBuf::new();
    for component in out.components() {
        match component {
            Component::ParentDir => {
                return Err(Error::PathEscape(out));
            }
            Component::CurDir => {}
            other => normalized.push(other.as_os_str()),
        }
    }

    let base_norm = {
        let mut p = PathBuf::new();
        for component in base.components() {
            match component {
                Component::ParentDir => {
                    return Err(Error::PathEscape(out));
                }
                Component::CurDir => {}
                other => p.push(other.as_os_str()),
            }
        }
        p
    };

    if !normalized.starts_with(&base_norm) {
        return Err(Error::PathEscape(out));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal_and_reserved_names() {
        assert!(decode_and_validate_name(b"..").is_err());
        assert!(decode_and_validate_name(b".").is_err());
        assert!(decode_and_validate_name(b"foo/bar").is_err());
        assert!(decode_and_validate_name(b"foo\\bar").is_err());
        assert!(decode_and_validate_name(b"CON").is_err());
        assert!(decode_and_validate_name(b"nul.txt").is_err());
        assert!(decode_and_validate_name(b"file:name").is_err());
        assert!(decode_and_validate_name(b"trailing.").is_err());
        assert!(decode_and_validate_name(b"ok name.xex").is_ok());
        assert!(decode_and_validate_name(b"default.xex").is_ok());
    }

    #[test]
    fn safe_join_stays_under_base() {
        let base = Path::new("/tmp/out");
        let joined = safe_join(base, "media/default.xex").unwrap();
        assert_eq!(joined, PathBuf::from("/tmp/out/media/default.xex"));
        assert!(safe_join(base, "../escape").is_err());
        assert!(safe_join(base, "/abs").is_err());
    }
}
