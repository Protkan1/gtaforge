//! Preparing the OpenIV `mods/` folder (OpenIV backend).

use std::path::Path;

use crate::game::{GameEdition, GameFs, RealGameFs};
use crate::hash::sha256_file;
use crate::journal::{Journal, JournalError, Op, Plan};

#[derive(Debug, thiserror::Error)]
pub enum ModsFolderError {
    #[error("the original {0} is missing; the game install looks incomplete")]
    OriginalMissing(String),
    #[error("{0} already exists")]
    AlreadyPrepared(String),
    #[error("the original {0} changed while it was being copied")]
    OriginalChanged(String),
    #[error(transparent)]
    Journal(#[from] JournalError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl ModsFolderError {
    pub fn code(&self) -> &str {
        match self {
            ModsFolderError::OriginalMissing(_) => "E_ORIGINAL_MISSING",
            ModsFolderError::AlreadyPrepared(_) => "E_ALREADY_PREPARED",
            ModsFolderError::OriginalChanged(_) => "E_ORIGINAL_CHANGED",
            ModsFolderError::Journal(e) => e.code(),
            ModsFolderError::Io(_) => "E_IO",
        }
    }
}

/// Copy the original `update/update.rpf` to `mods/update/update.rpf` through
/// the journal. Only reads the original; its hash is checked before and after.
/// Returns the transaction id.
pub fn prepare_mods_update_rpf(
    journal: &Journal<'_>,
    game_root: &Path,
) -> Result<String, ModsFolderError> {
    let layout = GameEdition::Legacy.layout();
    let fs = RealGameFs::new(game_root);
    if !fs.is_file(layout.update_rpf) {
        return Err(ModsFolderError::OriginalMissing(layout.update_rpf.into()));
    }
    if fs.is_file(layout.mods_update_rpf) {
        return Err(ModsFolderError::AlreadyPrepared(
            layout.mods_update_rpf.into(),
        ));
    }
    let original = fs.abs(layout.update_rpf);
    let before = sha256_file(&original)?;
    let tx = journal.apply(
        game_root,
        &Plan {
            kind: "prepare-mods".into(),
            label: "Prepare mods/update/update.rpf".into(),
            ops: vec![Op::Put {
                rel: layout.mods_update_rpf.into(),
                source: original.clone(),
                expected_replace: false,
            }],
            ..Default::default()
        },
    )?;
    if sha256_file(&original)? != before {
        return Err(ModsFolderError::OriginalChanged(layout.update_rpf.into()));
    }
    Ok(tx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn game() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().expect("tmp");
        std::fs::create_dir_all(tmp.path().join("update")).expect("mkdir");
        std::fs::write(tmp.path().join("GTA5.exe"), b"MZ").expect("exe");
        std::fs::write(tmp.path().join("update/update.rpf"), vec![0xAB; 200_000]).expect("rpf");
        tmp
    }

    #[test]
    fn copies_original_and_leaves_it_byte_identical() {
        let g = game();
        let backups = tempfile::tempdir().expect("tmp");
        let db = Db::open_in_memory().expect("db");
        let j = Journal::new(&db, backups.path());
        let orig = std::fs::read(g.path().join("update/update.rpf")).expect("read");
        prepare_mods_update_rpf(&j, g.path()).expect("prepare");
        assert_eq!(
            std::fs::read(g.path().join("update/update.rpf")).expect("read"),
            orig
        );
        assert_eq!(
            std::fs::read(g.path().join("mods/update/update.rpf")).expect("read"),
            orig
        );
    }

    #[test]
    fn refuses_to_overwrite_existing_copy_and_missing_original() {
        let g = game();
        let backups = tempfile::tempdir().expect("tmp");
        let db = Db::open_in_memory().expect("db");
        let j = Journal::new(&db, backups.path());
        prepare_mods_update_rpf(&j, g.path()).expect("first");
        let e = prepare_mods_update_rpf(&j, g.path()).expect_err("second");
        assert_eq!(e.code(), "E_ALREADY_PREPARED");

        let empty = tempfile::tempdir().expect("tmp");
        let e = prepare_mods_update_rpf(&j, empty.path()).expect_err("missing");
        assert_eq!(e.code(), "E_ORIGINAL_MISSING");
    }

    #[test]
    fn revert_removes_the_copy_and_the_created_folders() {
        let g = game();
        let backups = tempfile::tempdir().expect("tmp");
        let db = Db::open_in_memory().expect("db");
        let j = Journal::new(&db, backups.path());
        let tx = prepare_mods_update_rpf(&j, g.path()).expect("prepare");
        j.revert(&tx, false).expect("revert");
        assert!(!g.path().join("mods").exists());
        assert!(g.path().join("update/update.rpf").is_file());
    }
}
