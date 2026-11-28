//! Error type for reading and writing RPF7 archives.

/// Everything that can go wrong. Corrupt or hostile input always ends up
/// here; the parser never panics.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("not an RPF7 archive (magic {magic:#010x})")]
    NotRpf7 { magic: u32 },

    #[error("archive is encrypted (tag {tag:#010x}); only OPEN archives are supported")]
    Encrypted { tag: u32 },

    #[error("unknown encryption tag {tag:#010x}")]
    UnknownEncryption { tag: u32 },

    #[error("archive is truncated: {0}")]
    Truncated(&'static str),

    #[error("archive is corrupt: {0}")]
    Corrupt(String),

    #[error("limit exceeded: {0}")]
    LimitExceeded(String),

    #[error("entry not found: {0}")]
    NotFound(String),

    #[error("entry is not a file: {0}")]
    NotAFile(String),

    #[error("entry data is encrypted: {0}")]
    EntryEncrypted(String),

    #[error("invalid path or name: {0}")]
    InvalidName(String),

    #[error("cannot build archive: {0}")]
    Build(String),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn corrupt(msg: impl Into<String>) -> Error {
    Error::Corrupt(msg.into())
}
