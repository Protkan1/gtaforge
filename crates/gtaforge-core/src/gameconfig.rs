//! GTAForge's own gameconfig LML mod (M2 2.7, owner decision 2026-11-29).
//!
//! - Generated from the **pinned community file** (`data/limits.json`,
//!   sha256): only `chandlingobject` is raised (A24), every comment and the
//!   credits stay as they are.
//! - Installed as `lml/gtaforge_gameconfig/` with the same `install.xml`
//!   structure the community package uses (verified with LML in T4).
//! - **Managed automatically** (owner decision after T9, A32): the steps are
//!   part of the car install (or uninstall) transaction, the value follows
//!   A24 and is never lowered. No button, no question.
//! - Any other LML mod that replaces `common/data/gameconfig.xml` is
//!   disabled in that same transaction by backing up and removing its files
//!   (LML cannot load a folder that is not there; a stale `mods.xml` entry
//!   is harmless, T3, T9). Removing GTAForge's gameconfig puts those files
//!   back from the backups.
//! - What LML does with `<Enabled>false</Enabled>` is not documented, so
//!   `mods.xml` is not edited (rule 5).

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, params};

use crate::db::{Db, DbError};
use crate::hash::{sha256_bytes, sha256_file};
use crate::journal::{Journal, Op, Plan};
use crate::limits::BuildLimits;

/// Folder of GTAForge's gameconfig mod.
pub const FOLDER: &str = "lml/gtaforge_gameconfig";
pub(crate) const GAME_PATH: &str = "update:/common/data/gameconfig.xml";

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
    #[error("journal: {0}")]
    Journal(String),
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
            Self::Journal(_) => "E_JOURNAL",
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

/// An LML `install.xml` that replaces the game's gameconfig.
pub fn replaces_gameconfig(install_xml: &str) -> bool {
    install_xml
        .to_ascii_lowercase()
        .contains(&format!("{GAME_PATH}</gamepath>"))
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
    install_xml_of(
        build,
        &format!("Gameconfig {build} (GTAForge, chandlingobject {value})"),
        "; adjusted by GTAForge",
        "GTAForge raised only chandlingobject.",
    )
}

/// `install.xml` for the unchanged community file downloaded by GTAForge
/// (release blocker 43). Same structure as the official LML package's
/// entry for one build, and as GTAForge's own gameconfig (A32).
pub fn community_install_xml(build: u32) -> String {
    install_xml_of(
        build,
        &format!("Gameconfig {build}"),
        "",
        "Unchanged file; install.xml written by GTAForge.",
    )
}

fn install_xml_of(build: u32, name: &str, credit: &str, note: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<EasyInstall>
  <Name>{name}</Name>
  <Author>Dilapidated, PNWParksFan, Jax765, RDE Team and contributors{credit}</Author>
  <Version>{build}</Version>
  <Link>https://github.com/pnwparksfan/gameconfig</Link>
  <ResourceGroups>
    <ResourceGroup name="GTAForge Gameconfig" scriptName="gtaforge_{build}">
      <Description>Community gameconfig.xml for GTA V {build}. {note}</Description>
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

/// Meta key: "0" when the user turned off automatic limit management
/// (Settings → Advanced). Anything else, or no value, means on.
pub const MANAGE_KEY: &str = "manage_limits";

/// GTAForge manages the gameconfig (default: yes, A32).
pub fn managed(db: &Db) -> bool {
    !matches!(db.get_meta(MANAGE_KEY), Ok(Some(v)) if v == "0")
}

pub fn set_managed(db: &Db, on: bool) -> Result<(), GameconfigError> {
    Ok(db.set_meta(MANAGE_KEY, if on { "1" } else { "0" })?)
}

/// A gameconfig mod GTAForge disabled, and the transaction that holds its
/// backed-up files.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Disabled {
    pub folder: String,
    pub name: Option<String>,
    pub tx: String,
}

/// GTAForge's gameconfig as recorded.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    /// Transaction that first wrote GTAForge's gameconfig.
    pub tx: String,
    pub chandlingobject: u32,
    /// Mods GTAForge disabled; they come back when its gameconfig goes.
    pub disabled: Vec<Disabled>,
}

/// Old records (M2 button flow) kept only folder names; their files are in
/// the gameconfig's own transaction.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum StoredDisabled {
    Full(Disabled),
    Folder(String),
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
    Ok(row.map(|(tx, v, d)| {
        let stored: Vec<StoredDisabled> = serde_json::from_str(&d).unwrap_or_default();
        Installed {
            chandlingobject: u32::try_from(v).unwrap_or(0),
            disabled: stored
                .into_iter()
                .map(|s| match s {
                    StoredDisabled::Full(d) => d,
                    StoredDisabled::Folder(folder) => Disabled {
                        folder,
                        name: None,
                        tx: tx.clone(),
                    },
                })
                .collect(),
            tx,
        }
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

/// Steps that keep GTAForge's gameconfig in place with at least the needed
/// value. They are added to an install or uninstall plan, so they share its
/// transaction (A32).
#[derive(Debug)]
pub struct Upkeep {
    pub ops: Vec<Op>,
    pub value: u32,
    disable: Vec<OtherMod>,
    work: PathBuf,
}

impl Upkeep {
    /// Folders of the mods these steps disable.
    pub fn disables(&self) -> Vec<String> {
        self.disable.iter().map(|m| m.folder.clone()).collect()
    }

    /// Deletes the generated files (after the journal copied them, or when
    /// the plan is dropped).
    pub fn discard(&self) {
        let _ = fs::remove_dir_all(&self.work);
    }
}

/// Plans GTAForge's gameconfig for `needed` handling slots. Returns `None`
/// when nothing has to change: it is installed with a value that is high
/// enough and no other gameconfig mod showed up. The value is never lowered
/// and never below the community file's own value. With `install` = false
/// (uninstall) an installed gameconfig is only kept up; nothing new is
/// installed.
pub fn upkeep(
    db: &Db,
    game_root: &Path,
    cache: &Path,
    work_root: &Path,
    limits: &BuildLimits,
    needed: u32,
    install: bool,
) -> Result<Option<Upkeep>, GameconfigError> {
    let current = installed(db)?;
    if current.is_none() && !install {
        return Ok(None);
    }
    let others = other_mods(game_root, Some(&limits.gameconfig_sha256));
    let have = current.as_ref().map(|c| c.chandlingobject);
    let ours_present = game_root.join(FOLDER).join("install.xml").is_file();
    if have.is_some_and(|v| v >= needed) && others.is_empty() && ours_present {
        return Ok(None);
    }
    let source = pinned_source(game_root, cache, limits).ok_or(GameconfigError::NoSource)?;
    let text = String::from_utf8_lossy(&source).into_owned();
    let (community, _) = crate::limits::read_values(&text);
    let value = needed.max(community.unwrap_or(0)).max(have.unwrap_or(0));

    let work = work_root.join(uuid::Uuid::new_v4().to_string());
    let mut ops = Vec::new();
    for m in &others {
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
    }
    if have != Some(value) || !ours_present {
        fs::create_dir_all(&work)?;
        let gc = work.join("gameconfig.xml");
        fs::write(&gc, with_chandling(&text, value)?)?;
        let ix = work.join("install.xml");
        fs::write(&ix, install_xml(limits.build, value))?;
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
    }
    Ok(Some(Upkeep {
        ops,
        value,
        disable: others,
        work,
    }))
}

/// Automatic management (A32): the gameconfig steps for an install
/// (`install` = true, `new` = what the batch adds) or a removal. `None` when
/// management is off, the build has no measured `limits`, or nothing
/// changes.
/// Nothing new is installed while no car is installed or added (cars
/// already installed count: turning management back on installs it).
pub fn auto(
    db: &Db,
    game_root: &Path,
    cache: &Path,
    work_root: &Path,
    limits: Option<&BuildLimits>,
    new: crate::limits::Usage,
    install: bool,
) -> Result<Option<Upkeep>, GameconfigError> {
    if !managed(db) {
        return Ok(None);
    }
    let Some(limits) = limits else {
        return Ok(None);
    };
    let installed = crate::mod_install::installed_usage(db)
        .map_err(|e| GameconfigError::Journal(e.to_string()))?;
    let needed = crate::limits::needed_chandling(limits, installed.handling + new.handling);
    upkeep(
        db,
        game_root,
        cache,
        work_root,
        limits,
        needed,
        install && installed.cars + new.cars > 0,
    )
}

/// Records what a committed [`Upkeep`] did (`tx` = its transaction).
pub fn commit_upkeep(db: &Db, tx: &str, u: &Upkeep) -> Result<Installed, GameconfigError> {
    let mut i = installed(db)?.unwrap_or_else(|| Installed {
        tx: tx.to_owned(),
        chandlingobject: 0,
        disabled: Vec::new(),
    });
    i.chandlingobject = u.value;
    for m in &u.disable {
        i.disabled.push(Disabled {
            folder: m.folder.clone(),
            name: m.name.clone(),
            tx: tx.to_owned(),
        });
    }
    record(db, Some(&i))?;
    u.discard();
    Ok(i)
}

/// Plans the removal of GTAForge's gameconfig: its files go, the mods it
/// disabled come back from the backups (a folder that exists again is left
/// alone). `None` when it is not installed.
pub fn removal_plan(
    db: &Db,
    journal: &Journal<'_>,
    game_root: &Path,
    work_root: &Path,
) -> Result<Option<Plan>, GameconfigError> {
    let Some(i) = installed(db)? else {
        return Ok(None);
    };
    let mut ops = Vec::new();
    if game_root.join(FOLDER).is_dir() {
        let (files, dirs) = crate::mod_install::walk_folder(game_root, FOLDER)?;
        for (rel, _) in files {
            ops.push(Op::Remove { rel });
        }
        for rel in dirs {
            ops.push(Op::RemoveDir { rel });
        }
        ops.push(Op::RemoveDir { rel: FOLDER.into() });
    }
    for d in &i.disabled {
        if game_root.join(&d.folder).exists() {
            continue;
        }
        ops.extend(
            journal
                .restore_removed(&d.tx, &d.folder)
                .map_err(|e| GameconfigError::Journal(e.to_string()))?,
        );
    }
    // Like the car packs: LML keeps the entry of a deleted folder (T3).
    let mods_xml = game_root.join("lml").join("mods.xml");
    if mods_xml.is_file() {
        let xml = fs::read_to_string(&mods_xml)?;
        let ours = FOLDER.trim_start_matches("lml/");
        let pruned = crate::lml::prune_mods_xml(&xml, |f| !f.eq_ignore_ascii_case(ours));
        if !pruned.removed.is_empty() {
            fs::create_dir_all(work_root)?;
            let p = work_root.join(format!("mods-{}.xml", uuid::Uuid::new_v4()));
            fs::write(&p, pruned.xml)?;
            ops.push(Op::Put {
                rel: "lml/mods.xml".into(),
                source: p,
                expected_replace: true,
            });
        }
    }
    Ok(Some(Plan {
        kind: "gameconfig-remove".into(),
        label: "Remove GTAForge gameconfig, restore disabled mods".into(),
        ops,
        ..Default::default()
    }))
}

/// Removes GTAForge's gameconfig through the journal, brings back the mods
/// it disabled and forgets it. Returns whether there was one.
pub fn remove(
    db: &Db,
    journal: &Journal<'_>,
    game_root: &Path,
    work_root: &Path,
) -> Result<bool, GameconfigError> {
    let Some(plan) = removal_plan(db, journal, game_root, work_root)? else {
        return Ok(false);
    };
    if !plan.ops.is_empty() {
        journal
            .apply(game_root, &plan)
            .map_err(|e| GameconfigError::Journal(e.to_string()))?;
    }
    record(db, None)?;
    Ok(true)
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
