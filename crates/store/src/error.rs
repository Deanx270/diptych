use std::fmt;
use std::io;

#[derive(Debug)]
pub enum StoreError {
    Sql(rusqlite::Error),
    Io(io::Error),
    InvalidData(String),
    ClipNotFound(i64),
    FormatNotFound(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sql(err) => write!(f, "sqlite error: {err}"),
            Self::Io(err) => write!(f, "storage io error: {err}"),
            Self::InvalidData(msg) => write!(f, "invalid stored data: {msg}"),
            Self::ClipNotFound(id) => write!(f, "clip {id} not found"),
            Self::FormatNotFound(fmt_name) => write!(f, "format {fmt_name} not found"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sql(err) => Some(err),
            Self::Io(err) => Some(err),
            Self::InvalidData(_) | Self::ClipNotFound(_) | Self::FormatNotFound(_) => None,
        }
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Sql(err)
    }
}

impl From<io::Error> for StoreError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}
