//! Install and uninstall dependencies from a **hash-verified** file.
//!
//! The flow has three steps:
//! 1. `prepare`: verify the file's sha256 against the manifest, extract it
//!    safely into a staging folder, and map its files to destinations. The
//!    result is a [`Prepared`] with a preview for the user to confirm.
//! 2. `install`: apply the plan through the journal and record it in
//!    `installed_dep`.
//! 3. `uninstall`: revert that transaction and remove the record.
//!
//! A dependency with its own installer is only started after its hash
//! matches, and never in silent mode.

use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::Serialize;

use super::archive::{self, ArchiveError, Limits};
use super::manifest::{Dependency, InstallKind, Release};
use super::status::InstalledMap;
use crate::db::{Db, DbError, now_unix};
use crate::hash::sha256_file;
use crate::journal::{Journal, JournalError, Op, Plan};

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("no checksum is known for {0}; GTAForge will not install it")]
    NoHash(String),
    #[error(
        "the selected file does not match the official release (sha256 {actual}); it was not installed"
    )]
    HashMismatch { actual: String },
    #[error("{0} cannot be installed by GTAForge; use the official page")]
    NotInstallable(String),
    #[error("{0} was not found in the download")]
    MissingFile(String),
    #[error("{0}")]
    Ambiguous(String),
    #[error("another gameconfig mod is already in the game")]
    OtherGameconfig,
    #[error("no gameconfig is known for this game version ({0})")]
    NoGameconfigForBuild(String),
    #[error("{0} is not installed by GTAForge")]
    NotInstalled(String),
    #[error(transparent)]
    Archive(#[from] ArchiveError),
    #[error(transparent)]
    Journal(#[from] JournalError),
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl From<rusqlite::Error> for InstallError {
    fn from(e: rusqlite::Error) -> Self {
        InstallError::Db(DbError::Sqlite(e))
    }
}

impl InstallError {
    pub fn code(&self) -> &str {
        match self {
            InstallError::NoHash(_) => "E_NO_HASH",
            InstallError::HashMismatch { .. } => "E_HASH_MISMATCH",
            InstallError::NotInstallable(_) => "E_NOT_INSTALLABLE",
            InstallError::MissingFile(_) => "E_FILE_NOT_IN_ARCHIVE",
            InstallError::Ambiguous(_) => "E_ARCHIVE_AMBIGUOUS",
            InstallError::OtherGameconfig => "E_OTHER_GAMECONFIG",
            InstallError::NoGameconfigForBuild(_) => "E_GAMECONFIG_NO_RELEASE",
            InstallError::NotInstalled(_) => "E_NOT_INSTALLED",
            InstallError::Archive(e) => e.code(),
            InstallError::Journal(e) => e.code(),
            InstallError::Db(_) => "E_DB",
            InstallError::Io(_) => "E_IO",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewItem {
    pub path: String,
    /// `true` if an existing file is replaced. It is backed up and restored
    /// on uninstall.
    pub replaces: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub dep_id: String,
    pub version: String,
    pub sha256: String,
    pub items: Vec<PreviewItem>,
    pub runs_installer: bool,
}

#[derive(Debug, Clone)]
pub enum Prepared {
    Copy { plan: Plan, preview: Preview },
    Installer { exe: PathBuf, preview: Preview },
}

impl Prepared {
    pub fn preview(&self) -> &Preview {
        match self {
            Prepared::Copy { preview, .. } | Prepared::Installer { preview, .. } => preview,
        }
    }
}

/// Verify `file` and build an install plan. Nothing in the game folder is
/// touched. Extracted files go to `staging/<sha256>/`.
pub fn prepare(
    dep: &Dependency,
    release: &Release,
    file: &Path,
    game_root: &Path,
    staging: &Path,
) -> Result<Prepared, InstallError> {
    let expected = release
        .sha256
        .as_deref()
        .ok_or_else(|| InstallError::NoHash(dep.name.clone()))?;
    let actual = sha256_file(file)?;
    if actual != expected {
        return Err(InstallError::HashMismatch { actual });
    }
    let mut preview = Preview {
        dep_id: dep.id.clone(),
        version: super::manifest::display_version(&release.version),
        sha256: actual.clone(),
        items: Vec::new(),
        runs_installer: false,
    };

    match dep.install {
        InstallKind::PageOnly => Err(InstallError::NotInstallable(dep.name.clone())),
        InstallKind::OwnInstaller => {
            preview.runs_installer = true;
            Ok(Prepared::Installer {
                exe: file.to_path_buf(),
                preview,
            })
        }
        InstallKind::CopyFiles => {
            if release.files.is_empty() {
                return Err(InstallError::NotInstallable(dep.name.clone()));
            }
            let dir = staging.join(&actual);
            if dir.exists() {
                std::fs::remove_dir_all(&dir)?;
            }
            let files = if archive::looks_like_zip(file)? {
                archive::extract_zip(file, &dir, Limits::default())?
            } else {
                // A single file (for example a bare .asi the user picked).
                std::fs::create_dir_all(&dir)?;
                let name = file
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let rel = crate::policy::rel_path(&name).map_err(JournalError::from)?;
                std::fs::copy(file, dir.join(rel.as_str()))?;
                vec![rel.as_str().to_owned()]
            };

            let mut ops = Vec::new();
            for map in &release.files {
                match archive::find_unique(&files, &map.match_name)
                    .map_err(InstallError::Ambiguous)?
                {
                    Some(found) => {
                        let rel = crate::policy::rel_path(&map.to).map_err(JournalError::from)?;
                        preview.items.push(PreviewItem {
                            path: rel.as_str().to_owned(),
                            replaces: game_root.join(rel.as_str()).is_file(),
                        });
                        ops.push(Op::Put {
                            rel: rel.as_str().to_owned(),
                            source: dir.join(found),
                            expected_replace: true,
                        });
                    }
                    None if map.optional => {}
                    None => return Err(InstallError::MissingFile(map.match_name.clone())),
                }
            }
            let plan = Plan {
                kind: "install-dependency".into(),
                label: format!("{} {}", dep.name, release.version),
                ops,
                ..Default::default()
            };
            Ok(Prepared::Copy { plan, preview })
        }
    }
}

/// The gameconfig release meant for exactly this game build. Never the
/// newest one instead: a gameconfig of another build can crash the game.
pub fn gameconfig_release(dep: &Dependency, build: Option<u32>) -> Result<&Release, InstallError> {
    build
        .and_then(|b| dep.releases.iter().find(|r| r.builds.fits(b)))
        .ok_or_else(|| {
            InstallError::NoGameconfigForBuild(build.map_or("?".into(), |b| b.to_string()))
        })
}

/// Refuses when a gameconfig already works in the game: GTAForge's own
/// (`managed`) or any LML mod that replaces the game's file.
pub fn no_gameconfig_yet(game_root: &Path, managed: bool) -> Result<(), InstallError> {
    if managed || !crate::gameconfig::other_mods(game_root, None).is_empty() {
        return Err(InstallError::OtherGameconfig);
    }
    Ok(())
}

/// [`prepare`] for the bare community `gameconfig.xml` (GitHub release):
/// LML cannot load it alone, so an `install.xml` is written next to it.
pub fn prepare_gameconfig(
    dep: &Dependency,
    build: Option<u32>,
    file: &Path,
    game_root: &Path,
    managed: bool,
    staging: &Path,
) -> Result<Prepared, InstallError> {
    let release = gameconfig_release(dep, build)?;
    let build = build.unwrap_or_default();
    let expected = release
        .sha256
        .as_deref()
        .ok_or_else(|| InstallError::NoHash(dep.name.clone()))?;
    let actual = sha256_file(file)?;
    if actual != expected {
        return Err(InstallError::HashMismatch { actual });
    }
    no_gameconfig_yet(game_root, managed)?;
    let dir = staging.join(&actual);
    std::fs::create_dir_all(&dir)?;
    let xml = dir.join("gameconfig.xml");
    let manifest = dir.join("install.xml");
    std::fs::copy(file, &xml)?;
    std::fs::write(&manifest, crate::gameconfig::community_install_xml(build))?;
    let folder = super::dropped::GAMECONFIG_FOLDER;
    let files = [
        (format!("{folder}/versions/{build}/gameconfig.xml"), xml),
        (format!("{folder}/install.xml"), manifest),
    ];
    let items = files
        .iter()
        .map(|(rel, _)| PreviewItem {
            path: rel.clone(),
            replaces: game_root.join(rel).is_file(),
        })
        .collect::<Vec<_>>();
    let ops = files
        .into_iter()
        .zip(&items)
        .map(|((rel, source), i)| Op::Put {
            rel,
            source,
            expected_replace: i.replaces,
        })
        .collect();
    Ok(Prepared::Copy {
        plan: Plan {
            kind: "install-dependency".into(),
            label: format!("{} {}", dep.name, release.version),
            ops,
            ..Default::default()
        },
        preview: Preview {
            dep_id: dep.id.clone(),
            version: super::manifest::display_version(&release.version),
            sha256: actual,
            items,
            runs_installer: false,
        },
    })
}

/// Apply a prepared copy-install and record it.
pub fn install(
    journal: &Journal<'_>,
    db: &Db,
    game_root: &Path,
    plan: &Plan,
    preview: &Preview,
) -> Result<String, InstallError> {
    let installed = installed_deps(db)?;
    if installed.contains_key(&preview.dep_id) {
        // Reinstall or update: first remove the previous version cleanly.
        uninstall(journal, db, &preview.dep_id, false)?;
    }
    let tx = journal.apply(game_root, plan)?;
    db.conn.execute(
        "INSERT INTO installed_dep (dep_id, version, tx_id, installed_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(dep_id) DO UPDATE SET version = excluded.version, tx_id = excluded.tx_id, installed_at = excluded.installed_at",
        params![preview.dep_id, preview.version, tx, now_unix()],
    )?;
    Ok(tx)
}

/// Uninstall a dependency GTAForge installed: restore every replaced file and
/// remove the added ones.
pub fn uninstall(
    journal: &Journal<'_>,
    db: &Db,
    dep_id: &str,
    force: bool,
) -> Result<String, InstallError> {
    let (_, tx) = installed_deps(db)?
        .remove(dep_id)
        .ok_or_else(|| InstallError::NotInstalled(dep_id.to_owned()))?;
    let revert_tx = journal.revert(&tx, force)?;
    db.conn
        .execute("DELETE FROM installed_dep WHERE dep_id = ?1", [dep_id])?;
    Ok(revert_tx)
}

/// Files (lower case) this dependency's transaction wrote, when all of them
/// are still as GTAForge wrote them or gone. When the user changed one, the
/// record is dropped: the files are theirs now, and nothing is removed.
pub fn own_files(
    journal: &Journal<'_>,
    db: &Db,
    game_root: &Path,
    dep_id: &str,
) -> Result<std::collections::HashSet<String>, InstallError> {
    let Some((_, tx)) = installed_deps(db)?.remove(dep_id) else {
        return Ok(Default::default());
    };
    let mut out = std::collections::HashSet::new();
    for (rel, sha) in journal.written_files(&tx)? {
        let target = game_root.join(&rel);
        if target.is_file() && sha256_file(&target).ok() != sha {
            tracing::info!(dep = dep_id, file = %rel, "changed since GTAForge installed it; record dropped");
            db.conn
                .execute("DELETE FROM installed_dep WHERE dep_id = ?1", [dep_id])?;
            return Ok(Default::default());
        }
        out.insert(rel.to_ascii_lowercase());
    }
    Ok(out)
}

/// Dependencies GTAForge installed, newest first: undone in this order, a
/// file one of them replaced comes back right.
pub fn newest_first(db: &Db) -> Result<Vec<(String, i64)>, InstallError> {
    let mut stmt = db.conn.prepare(
        "SELECT dep_id, installed_at FROM installed_dep ORDER BY installed_at DESC, rowid DESC",
    )?;
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

pub fn installed_deps(db: &Db) -> Result<InstalledMap, InstallError> {
    let mut stmt = db
        .conn
        .prepare("SELECT dep_id, version, tx_id FROM installed_dep")?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (r.get::<_, String>(1)?, r.get::<_, String>(2)?),
            ))
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// Start a verified installer in normal (interactive) mode. The user goes
/// through the installer themselves. Only reachable via [`Prepared::Installer`],
/// which exists only for a hash-verified file.
pub fn launch_installer(exe: &Path) -> std::io::Result<()> {
    std::process::Command::new(exe).spawn().map(|_| ())
}
