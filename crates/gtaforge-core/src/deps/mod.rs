//! Required third-party dependencies (LML, ASI loader, adjusters, Script Hook V…).
//!
//! The data lives in `data/dependencies.json` (see `docs/dependencies.md`).
//! GTAForge bundles no third-party file. Files are downloaded only where the
//! source allows it and a sha256 is pinned; everything else goes through the
//! official page. Nothing whose hash does not match is ever installed or run.

pub mod archive;
pub mod download;
pub mod dropped;
pub mod install;
pub mod manifest;
pub mod status;

pub use manifest::{Dependency, InstallKind, Manifest, Release, Requirement, version_parts};
pub use status::{DepState, DepStatus, InstalledMap, Reason, missing_required, statuses};
