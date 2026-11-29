//! GTAForge's own gameconfig LML mod (M2 2.7, owner decision 2026-11-29).
//!
//! - Generated from the **pinned community file** (`data/limits.json`,
//!   sha256): only `chandlingobject` is raised (A24), every comment and the
//!   credits stay as they are.
//! - Installed as `lml/gtaforge_gameconfig/` with the same `install.xml`
//!   structure the community package uses (verified with LML in T4).
//! - Any other LML mod that replaces `common/data/gameconfig.xml` is
//!   disabled in the **same journal transaction** by backing up and
//!   removing its files (LML cannot load a folder that is not there; a
//!   stale `mods.xml` entry is harmless, T3). Undoing the transaction brings
//!   that mod back and removes ours.
//! - What LML does with `<Enabled>false</Enabled>` is not documented, so
//!   `mods.xml` is not edited (rule 5).

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, params};

use crate::db::{Db, DbError};
use crate::hash::{sha256_bytes, sha256_file};
use crate::journal::{Op, Plan};
use crate::limits::BuildLimits;

/// Folder of GTAForge's gameconfig mod.
pub const FOLDER: &str = "lml/gtaforge_gameconfig";
const GAME_PATH: &str = "update:/common/data/gameconfig.xml";

#[derive(Debug, thiserror::Error)]
pub enum GameconfigError {
    #[error("no measured limits for this game build")]
    UnknownBuild,
    #[error("the pinned community gameconfig was not found (install it from Dependencies first)")]
    NoSource,
    #[error("the gameconfig has no chandlingobject pool")]
    NoPool,
    #[error("GTAForge's gameconfig is not installed")]
    NotInstalled,
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("database: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
}

impl GameconfigError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownBuild => "E_GAMECONFIG_BUILD",
            Self::NoSource => "E_GAMECONFIG_SOURCE",
            Self::NoPool => "E_GAMECONFIG_POOL",
            Self::NotInstalled => "E_GAMECONFIG_NOT_INSTALLED",
            Self::Db(_) | Self::Sql(_) => "E_DB",
            Self::Io(_) => "E_IO",
        }
    }
}

/// Another LML mod that replaces the gameconfig.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherMod {
    /// Game-relative folder, e.g. `lml/gameconfig`.
    pub folder: String,
    /// `<Name>` from its install.xml, if any.
    pub name: Option<String>,
    /// Game-relative gameconfig file it uses.
    pub file: String,
    /// That file is the pinned community file.
    pub pinned: bool,
    pub files: u64,
    pub bytes: u64,
}

fn text_between<'a>(
    xml: &'a str,
    lower: &str,
    open: &str,
    close: &str,
    from: usize,
) -> Option<(&'a str, usize)> {
    let s = lower[from..].find(open)? + from + open.len();
    let e = lower[s..].find(close)? + s;
    Some((xml[s..e].trim(), e))
}

/// The game-relative gameconfig file an LML mod folder replaces the game's
/// gameconfig with, and the mod's name.
fn replacement_of(game_root: &Path, folder: &str) -> Option<(String, Option<String>)> {
    let xml = fs::read_to_string(game_root.join(folder).join("install.xml")).ok()?;
    let lower = xml.to_ascii_lowercase();
    let gp = lower.find(&format!("{GAME_PATH}</gamepath>"))?;
    let (inner, _) = text_between(&xml, &lower, "<filepath>", "</filepath>", gp)?;
    let inner = inner.replace('\\', "/");
    if inner.contains("..") || inner.starts_with('/') {
        return None;
    }
    let name = text_between(&xml, &lower, "<name>", "</name>", 0).map(|(n, _)| n.to_string());
    Some((format!("{folder}/{inner}"), name))
}

/// LML mods other than GTAForge's that replace the game's gameconfig.
pub fn other_mods(game_root: &Path, pinned_sha: Option<&str>) -> Vec<OtherMod> {
    let Ok(entries) = fs::read_dir(game_root.join("lml")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in entries.flatten() {
        if !e.path().is_dir() {
            continue;
        }
        let folder = format!("lml/{}", e.file_name().to_string_lossy());
        if folder.eq_ignore_ascii_case(FOLDER) {
            continue;
        }
        let Some((file, name)) = replacement_of(game_root, &folder) else {
            continue;
        };
        let Ok((files, _)) = crate::mod_install::walk_folder(game_root, &folder) else {
            continue;
        };
        let pinned = pinned_sha.is_some_and(|p| {
            sha256_file(&game_root.join(&file)).is_ok_and(|s| s.eq_ignore_ascii_case(p))
        });
        out.push(OtherMod {
            folder,
            name,
            file,
            pinned,
            files: files.len() as u64,
            bytes: files.iter().map(|(_, n)| n).sum(),
        });
    }
    out.sort_by(|a, b| a.folder.cmp(&b.folder));
    out
}

/// The pinned community file: from GTAForge's cache, or copied into the
/// cache from an installed mod whose file matches the pinned hash.
pub fn pinned_source(game_root: &Path, cache: &Path, limits: &BuildLimits) -> Option<Vec<u8>> {
    let sha = limits.gameconfig_sha256.to_ascii_lowercase();
    let cached = cache.join(format!("{sha}.xml"));
    if let Ok(b) = fs::read(&cached)
        && sha256_bytes(&b) == sha
    {
        return Some(b);
    }
    for m in other_mods(game_root, Some(&sha)) {
        if !m.pinned {
            continue;
        }
        let b = fs::read(game_root.join(&m.file)).ok()?;
        if sha256_bytes(&b) == sha {
            let _ = fs::create_dir_all(cache);
            let _ = fs::write(&cached, &b);
            return Some(b);
        }
    }
    None
}

/// `xml` with the `chandlingobject` pool size set to `value`; nothing else
/// changes (comments and credits stay byte for byte).
pub fn with_chandling(xml: &str, value: u32) -> Result<String, GameconfigError> {
    let lower = xml.to_ascii_lowercase();
    let pool = lower
        .find("<poolname>chandlingobject</poolname>")
        .ok_or(GameconfigError::NoPool)?;
    let size = lower[pool..]
        .find("<poolsize")
        .ok_or(GameconfigError::NoPool)?
        + pool;
    let v = lower[size..]
        .find("value=\"")
        .ok_or(GameconfigError::NoPool)?
        + size
        + "value=\"".len();
    let end = lower[v..].find('"').ok_or(GameconfigError::NoPool)? + v;
    Ok(format!("{}{value}{}", &xml[..v], &xml[end..]))
}

fn install_xml(build: u32, value: u32) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<EasyInstall>
  <Name>Gameconfig {build} (GTAForge, chandlingobject {value})</Name>
  <Author>Dilapidated, PNWParksFan, Jax765, RDE Team and contributors; adjusted by GTAForge</Author>
  <Version>{build}</Version>
  <Link>https://github.com/pnwparksfan/gameconfig</Link>
  <ResourceGroups>
    <ResourceGroup name="GTAForge Gameconfig" scriptName="gtaforge_{build}">
      <Description>Community gameconfig.xml for GTA V {build}; GTAForge raised only chandlingobject.</Description>
      <Resources>
        <Resource>gameconfig_{build}</Resource>
      </Resources>
    </ResourceGroup>
  </ResourceGroups>
  <Resources>
    <Resource name="Gameconfig for GTA v{build}" scriptName="gameconfig_{build}">
      <FileReplacement>
        <GamePath>{GAME_PATH}</GamePath>
        <FilePath>versions/{build}/gameconfig.xml</FilePath>
      </FileReplacement>
    </Resource>
  </Resources>
</EasyInstall>
"#
    )
}

/// GTAForge's gameconfig as recorded.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub tx: String,
    pub chandlingobject: u32,
    /// Folders of the mods this install disabled.
    pub disabled: Vec<String>,
}

pub fn installed(db: &Db) -> Result<Option<Installed>, GameconfigError> {
    let row: Option<(String, i64, String)> = db
        .conn
        .query_row(
            "SELECT tx_id, chandlingobject, disabled_json FROM gf_gameconfig WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    Ok(row.map(|(tx, v, d)| Installed {
        tx,
        chandlingobject: u32::try_from(v).unwrap_or(0),
        disabled: serde_json::from_str(&d).unwrap_or_default(),
    }))
}

pub fn record(db: &Db, i: Option<&Installed>) -> Result<(), GameconfigError> {
    db.conn.execute("DELETE FROM gf_gameconfig", [])?;
    if let Some(i) = i {
        db.conn.execute(
            "INSERT INTO gf_gameconfig (id, tx_id, chandlingobject, disabled_json) VALUES (1, ?1, ?2, ?3)",
            params![
                i.tx,
                i64::from(i.chandlingobject),
                serde_json::to_string(&i.disabled).unwrap_or_else(|_| "[]".into())
            ],
        )?;
    }
    Ok(())
}

/// A ready plan: write GTAForge's gameconfig with `value` and disable the
/// other gameconfig mods in `disable`.
#[derive(Debug)]
pub struct Prepared {
    pub plan: Plan,
    pub value: u32,
    pub disable: Vec<String>,
    pub work: PathBuf,
}

/// Plans the install. `value` is never below the community file's own
/// value. Nothing is written to the game yet.
pub fn prepare(
    game_root: &Path,
    cache: &Path,
    work_root: &Path,
    limits: &BuildLimits,
    needed: u32,
) -> Result<Prepared, GameconfigError> {
    let source = pinned_source(game_root, cache, limits).ok_or(GameconfigError::NoSource)?;
    let text = String::from_utf8_lossy(&source).into_owned();
    let (community, _) = crate::limits::read_values(&text);
    let value = needed.max(community.unwrap_or(0));
    let generated = with_chandling(&text, value)?;

    let work = work_root.join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&work)?;
    let gc = work.join("gameconfig.xml");
    fs::write(&gc, generated)?;
    let ix = work.join("install.xml");
    fs::write(&ix, install_xml(limits.build, value))?;

    let mut ops = Vec::new();
    let mut disable = Vec::new();
    for m in other_mods(game_root, Some(&limits.gameconfig_sha256)) {
        let (files, dirs) = crate::mod_install::walk_folder(game_root, &m.folder)?;
        for (rel, _) in files {
            ops.push(Op::Remove { rel });
        }
        for rel in dirs {
            ops.push(Op::RemoveDir { rel });
        }
        ops.push(Op::RemoveDir {
            rel: m.folder.clone(),
        });
        disable.push(m.folder);
    }
    let exists = |rel: &str| game_root.join(rel).exists();
    let gc_rel = format!("{FOLDER}/versions/{}/gameconfig.xml", limits.build);
    let ix_rel = format!("{FOLDER}/install.xml");
    ops.push(Op::Put {
        expected_replace: exists(&gc_rel),
        rel: gc_rel,
        source: gc,
    });
    ops.push(Op::Put {
        expected_replace: exists(&ix_rel),
        rel: ix_rel,
        source: ix,
    });
    Ok(Prepared {
        plan: Plan {
            kind: "gameconfig".into(),
            label: format!("GTAForge gameconfig, chandlingobject {value}"),
            ops,
        },
        value,
        disable,
        work,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_pool_value_changes() {
        let xml = "<!-- credits: keep me -->\n<Item>\n  <!-- R* cap = 1250 -->\n  <PoolName>chandlingobject</PoolName>\n  <PoolSize value=\"2500\" />\n</Item>\n<Item><PoolName>other</PoolName><PoolSize value=\"7\" /></Item>";
        let out = with_chandling(xml, 4000).expect("raise");
        assert_eq!(out, xml.replace("value=\"2500\"", "value=\"4000\""));
        assert!(with_chandling("<x/>", 1).is_err());
    }
}
