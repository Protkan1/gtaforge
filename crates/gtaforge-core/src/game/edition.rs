//! Game editions and their file layouts.
//!
//! Only Legacy is supported. Enhanced is still detected so the user gets a
//! clear error, and so it can be supported later by adding a layout.

use serde::Serialize;

use super::fs::GameFs;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GameEdition {
    Legacy,
    Enhanced,
}

/// Paths that differ between editions. All paths are relative to the game
/// root and use `/` as the separator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditionLayout {
    pub edition: GameEdition,
    /// Main executable; its VERSIONINFO holds the build number.
    pub exe: &'static str,
    /// The original title-update archive.
    pub update_rpf: &'static str,
    /// Where OpenIV.asi redirects the title-update archive.
    pub mods_update_rpf: &'static str,
    /// Steam app id of this edition.
    pub steam_app_id: u32,
}

pub const LEGACY: EditionLayout = EditionLayout {
    edition: GameEdition::Legacy,
    exe: "GTA5.exe",
    update_rpf: "update/update.rpf",
    mods_update_rpf: "mods/update/update.rpf",
    steam_app_id: 271_590,
};

/// Only the exe name and the Steam app id are used for Enhanced (to reject it).
/// The Steam app id is an assumption (docs/assumptions.md A11).
pub const ENHANCED: EditionLayout = EditionLayout {
    edition: GameEdition::Enhanced,
    exe: "GTA5_Enhanced.exe",
    update_rpf: "update/update.rpf",
    mods_update_rpf: "mods/update/update.rpf",
    steam_app_id: 3_240_220,
};

impl GameEdition {
    pub fn layout(self) -> &'static EditionLayout {
        match self {
            GameEdition::Legacy => &LEGACY,
            GameEdition::Enhanced => &ENHANCED,
        }
    }
}

/// Decide the edition from the exe that is present. If both exes are in the
/// folder (unusual), Enhanced wins, so we never treat an Enhanced install as
/// Legacy.
pub fn detect_edition(fs: &dyn GameFs) -> Option<GameEdition> {
    if fs.is_file(ENHANCED.exe) {
        Some(GameEdition::Enhanced)
    } else if fs.is_file(LEGACY.exe) {
        Some(GameEdition::Legacy)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::MemGameFs;

    #[test]
    fn legacy_exe_means_legacy() {
        let fs = MemGameFs::new().with_file("GTA5.exe", b"MZ");
        assert_eq!(detect_edition(&fs), Some(GameEdition::Legacy));
    }

    #[test]
    fn enhanced_exe_means_enhanced_even_if_legacy_exe_exists() {
        let fs = MemGameFs::new()
            .with_file("GTA5.exe", b"MZ")
            .with_file("GTA5_Enhanced.exe", b"MZ");
        assert_eq!(detect_edition(&fs), Some(GameEdition::Enhanced));
    }

    #[test]
    fn empty_folder_is_not_a_game() {
        assert_eq!(detect_edition(&MemGameFs::new()), None);
    }

    #[test]
    fn exe_lookup_is_case_insensitive() {
        let fs = MemGameFs::new().with_file("gta5.EXE", b"MZ");
        assert_eq!(detect_edition(&fs), Some(GameEdition::Legacy));
    }
}
