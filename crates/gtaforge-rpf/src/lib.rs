//! `gtaforge-rpf` — clean-room RPF7 archive library.
//!
//! Written only from public format documentation; the sources are listed in
//! `docs/rpf-format.md`. No code from other RPF tools is read or adapted.
//!
//! Roadmap (see `docs/rpf-format.md`):
//! 1. RPF7 OPEN (unencrypted) read and write: nested RPFs, binary and resource
//!    entries, round-trip tests. Enough to build add-on `dlc.rpf` files.
//! 2. Research how to extend `dlclist.xml` without editing `update.rpf`
//!    (`docs/rpf-options.md`).
//! 3. Only if (2) finds no way, and only after owner approval: NG-encrypted
//!    read/write. Keys are extracted at runtime from the user's own `GTA5.exe`
//!    and are never stored in the repo or the installer.

mod builder;
mod error;
pub mod format;
mod names;
mod reader;

pub use builder::{Builder, Compression, FileSource};
pub use error::{Error, Result};
pub use names::MAX_NAME_LEN;
pub use reader::{Archive, Entry, EntryId, EntryKind, Limits, NestedSource, ReadSeek};

use serde::Serialize;

/// Library version, shown in the UI.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What this build of the library can do. The UI shows it on the Doctor
/// screen. Each flag is switched on only once the feature is implemented and
/// covered by round-trip tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub read_open: bool,
    pub write_open: bool,
    pub read_encrypted: bool,
    pub write_encrypted: bool,
}

/// Capabilities of this build.
pub const fn capabilities() -> Capabilities {
    Capabilities {
        // OPEN read/write: covered by tests/roundtrip.rs and tests/corrupt.rs.
        read_open: true,
        write_open: true,
        read_encrypted: false,
        write_encrypted: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_set() {
        assert!(!VERSION.is_empty());
    }

    #[test]
    fn open_support_is_on() {
        let c = capabilities();
        assert!(c.read_open && c.write_open);
    }

    #[test]
    fn encrypted_support_is_off() {
        // NG support needs explicit owner approval (roadmap step 3).
        let c = capabilities();
        assert!(!c.read_encrypted && !c.write_encrypted);
    }
}
