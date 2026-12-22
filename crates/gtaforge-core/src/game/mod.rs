//! Game install detection: edition, build number, install discovery.
//!
//! Everything that touches the outside world goes through a trait, so tests
//! can run against fake folders and a fake registry:
//! - [`GameFs`] for file access,
//! - [`Registry`] for registry reads,
//! - [`VersionReader`] for reading the exe's VERSIONINFO.

mod discovery;
mod edition;
mod fs;
mod registry;
mod search;
mod vdf;
mod version;

pub use discovery::{GameInstall, InstallSource, inspect};
pub use edition::{EditionLayout, GameEdition, detect_edition};
pub use fs::{GameFs, MemGameFs, RealGameFs};
pub use registry::{FakeRegistry, Hive, Registry, SystemRegistry};
pub use search::{
    OfflineGame, SearchEnv, SearchResult, disk_present, inspect_within, search, store_of,
};
pub use version::{FakeVersionReader, FileVersion, PeVersionReader, VersionReader, pe_product};

/// Errors from game detection.
#[derive(Debug, thiserror::Error)]
pub enum GameError {
    #[error("no GTA V executable found in {0}")]
    NotFound(String),
    #[error("this is GTA V Enhanced; only GTA V Legacy is supported")]
    NotLegacy,
    #[error("could not read the game version: {0}")]
    Version(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl GameError {
    /// Stable code for the UI (i18n key `errors.<code>`).
    pub fn code(&self) -> &'static str {
        match self {
            GameError::NotFound(_) => "E_GAME_NOT_FOUND",
            GameError::NotLegacy => "E_GAME_NOT_LEGACY",
            GameError::Version(_) => "E_GAME_VERSION",
            GameError::Io(_) => "E_IO",
        }
    }
}
