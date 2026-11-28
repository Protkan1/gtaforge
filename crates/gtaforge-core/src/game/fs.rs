//! Read-only view of a game folder.
//!
//! All paths are relative to the game root and use `/` as the separator.
//! Lookups are case-insensitive, because Windows paths are. Writing to the game
//! folder never goes through this trait: it goes through the journal
//! (`crate::journal`).

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

pub trait GameFs: Send + Sync {
    /// Absolute game root (used for display and for the journal).
    fn root(&self) -> &Path;
    fn is_file(&self, rel: &str) -> bool;
    fn is_dir(&self, rel: &str) -> bool;
    fn read(&self, rel: &str) -> io::Result<Vec<u8>>;
    fn len(&self, rel: &str) -> io::Result<u64>;
    /// Absolute path of `rel` (used for version reading and hashing large files).
    fn abs(&self, rel: &str) -> PathBuf {
        self.root()
            .join(rel.replace('/', std::path::MAIN_SEPARATOR_STR))
    }
}

/// The real game folder on disk.
#[derive(Debug, Clone)]
pub struct RealGameFs {
    root: PathBuf,
}

impl RealGameFs {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
}

impl GameFs for RealGameFs {
    fn root(&self) -> &Path {
        &self.root
    }
    fn is_file(&self, rel: &str) -> bool {
        self.abs(rel).is_file()
    }
    fn is_dir(&self, rel: &str) -> bool {
        self.abs(rel).is_dir()
    }
    fn read(&self, rel: &str) -> io::Result<Vec<u8>> {
        std::fs::read(self.abs(rel))
    }
    fn len(&self, rel: &str) -> io::Result<u64> {
        Ok(std::fs::metadata(self.abs(rel))?.len())
    }
}

/// In-memory game folder for unit tests.
#[derive(Debug, Clone)]
pub struct MemGameFs {
    root: PathBuf,
    files: BTreeMap<String, Vec<u8>>,
}

fn key(rel: &str) -> String {
    rel.replace('\\', "/")
        .trim_matches('/')
        .to_ascii_lowercase()
}

impl Default for MemGameFs {
    fn default() -> Self {
        Self::new()
    }
}

impl MemGameFs {
    pub fn new() -> Self {
        Self {
            root: PathBuf::from(r"C:\FakeGame"),
            files: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn with_file(mut self, rel: &str, data: &[u8]) -> Self {
        self.files.insert(key(rel), data.to_vec());
        self
    }
}

impl GameFs for MemGameFs {
    fn root(&self) -> &Path {
        &self.root
    }
    fn is_file(&self, rel: &str) -> bool {
        self.files.contains_key(&key(rel))
    }
    fn is_dir(&self, rel: &str) -> bool {
        let prefix = format!("{}/", key(rel));
        self.files.keys().any(|k| k.starts_with(&prefix))
    }
    fn read(&self, rel: &str) -> io::Result<Vec<u8>> {
        self.files
            .get(&key(rel))
            .cloned()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
    fn len(&self, rel: &str) -> io::Result<u64> {
        self.files
            .get(&key(rel))
            .map(|d| d.len() as u64)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mem_fs_dirs_are_implied_by_files() {
        let fs = MemGameFs::new().with_file("mods/update/update.rpf", b"x");
        assert!(fs.is_dir("mods"));
        assert!(fs.is_dir("MODS/update"));
        assert!(fs.is_file("Mods\\Update\\Update.rpf"));
        assert!(!fs.is_dir("mod"));
        assert_eq!(fs.len("mods/update/update.rpf").ok(), Some(1));
    }

    #[test]
    fn real_fs_reads_temp_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("mods")).expect("mkdir");
        std::fs::write(dir.path().join("GTA5.exe"), b"MZ").expect("write");
        let fs = RealGameFs::new(dir.path());
        assert!(fs.is_file("GTA5.exe"));
        assert!(fs.is_dir("mods"));
        assert_eq!(fs.read("GTA5.exe").expect("read"), b"MZ");
    }
}
