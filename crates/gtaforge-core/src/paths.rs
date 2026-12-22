//! Layout of GTAForge's own data directory (under `%APPDATA%`). The root is
//! provided by the host (Tauri's `app_data_dir`, or a temp dir in tests).

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Rolling log files.
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }

    /// Cached crypto material extracted from the user's own `GTA5.exe` (M1).
    pub fn keys_cache(&self) -> PathBuf {
        self.root.join("cache").join("keys")
    }

    /// Backups of files GTAForge modifies, content-addressed by SHA-256 (M1+).
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }

    /// Unpacked copies of installed mods, kept so merged packs can be
    /// rebuilt when a car is removed (M2).
    pub fn mod_store(&self) -> PathBuf {
        self.root.join("mods")
    }

    /// Mod thumbnails shown in the UI (never in the game folder).
    pub fn thumbs(&self) -> PathBuf {
        self.root.join("thumbs")
    }

    /// Scratch space for building packs before the journal copies them.
    pub fn build_dir(&self) -> PathBuf {
        self.root.join("cache").join("build")
    }

    /// The pinned community gameconfig, kept once seen (M2 2.7).
    pub fn gameconfig_cache(&self) -> PathBuf {
        self.root.join("cache").join("gameconfig")
    }

    /// A downloaded new version of GTAForge, until it is installed.
    pub fn app_updates(&self) -> PathBuf {
        self.root.join("cache").join("app-update")
    }

    /// Install registry database (M1+).
    pub fn database(&self) -> PathBuf {
        self.root.join("gtaforge.sqlite")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subdirectories_live_under_root() {
        let p = AppPaths::new(r"C:\data\GTAForge");
        for sub in [p.logs(), p.keys_cache(), p.backups(), p.database()] {
            assert!(sub.starts_with(p.root()), "{sub:?}");
        }
    }
}
