use std::fmt;
use std::io;
use std::path::PathBuf;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    NotXboxIso,
    InvalidHeader(String),
    CorruptDirectory(String),
    UnsafePath(String),
    PathEscape(PathBuf),
    Cancelled,
    OutputExists(PathBuf),
    InvalidOffset(String),
    Xex(String),
    Message(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(err) => write!(f, "{err}"),
            Error::NotXboxIso => write!(
                f,
                "no XDVDFS volume descriptor found (MICROSOFT*XBOX*MEDIA at sector 32)"
            ),
            Error::InvalidHeader(msg) => write!(f, "invalid volume descriptor: {msg}"),
            Error::CorruptDirectory(msg) => write!(f, "corrupt directory table: {msg}"),
            Error::UnsafePath(msg) => write!(f, "unsafe path rejected: {msg}"),
            Error::PathEscape(path) => {
                write!(f, "refusing to write outside the output directory: {}", path.display())
            }
            Error::Cancelled => write!(f, "operation cancelled"),
            Error::OutputExists(path) => write!(
                f,
                "output already exists (pass --overwrite to replace): {}",
                path.display()
            ),
            Error::InvalidOffset(msg) => write!(f, "invalid partition offset: {msg}"),
            Error::Xex(msg) => write!(f, "XEX header: {msg}"),
            Error::Message(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(value: io::Error) -> Self {
        Error::Io(value)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
