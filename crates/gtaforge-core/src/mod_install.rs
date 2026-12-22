//! Batch install and per-mod uninstall of add-on vehicles (M2, first
//! end-to-end version).
//!
//! Install: every vehicle part of the batch is loaded as [`CarFiles`], the
//! user's resolutions (renames, id changes, skips) are applied, cars are put
//! into merged packs (`lml/gtaforge_gfvehNNN/`), and everything becomes
//! **one** journal transaction. Cars with a resource of 16 MiB or more are
//! never merged (A19 rule): a ready pack is copied unchanged, loose files
//! stay loose, each in its own `lml/gtaforge_<name>/` folder.
//!
//! Uninstall: one journal transaction per mod. Its merged packs are rebuilt
//! from the other cars' stored files (or removed when empty), its separate
//! folders are removed, and `lml/mods.xml` loses the stale entries.
//!
//! The unpacked mod stays in the mod store (`AppPaths::mod_store`) while it
//! is installed, because pack rebuilds need it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, params};

use crate::conflicts::{self, ConflictKind, Resolution};
use crate::db::{Db, DbError, now_unix};
use crate::engine::{Analysis, CONFIDENT, PartDetail};
use crate::handlers::vehicle::{VehicleDetail, VehicleSource};
use crate::journal::{Journal, JournalError, Op, Plan};
use crate::modtree::ModTree;
use crate::rpf::Archive;
use crate::vehicle_pack::{self, CarFiles, PackError};
use crate::vehicle_rename;

pub const PACK_PREFIX: &str = "gfveh";
pub const FOLDER_PREFIX: &str = "gtaforge_";
pub const DEFAULT_CARS_PER_PACK: usize = 10;

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error(transparent)]
    Pack(#[from] PackError),
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("database: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error(transparent)]
    Journal(#[from] JournalError),
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("RPF: {0}")]
    Rpf(#[from] crate::rpf::Error),
    #[error("rename failed: {0}")]
    Rename(String),
    #[error("{0} is already installed")]
    AlreadyInstalled(String),
    #[error("{0} is not installed")]
    NotInstalled(String),
    #[error("nothing to install")]
    Nothing,
    #[error("stored data is damaged: {0}")]
    Corrupt(String),
    #[error(transparent)]
    Map(#[from] MapError),
    #[error("two files would be installed as {0}")]
    MapClash(String),
    #[error("gameconfig: {0}")]
    Gameconfig(String),
    /// A137: another installed mod updated one of this mod's files; that
    /// one goes first.
    #[error("{0} updated this mod's files; remove it first")]
    UpdatedBy(String),
}

impl InstallError {
    pub fn code(&self) -> &str {
        match self {
            InstallError::Journal(e) => e.code(),
            InstallError::AlreadyInstalled(_) => "E_MOD_ALREADY_INSTALLED",
            InstallError::Map(e) => e.code(),
            InstallError::MapClash(_) => "E_MAP_CLASH",
            InstallError::NotInstalled(_) => "E_MOD_NOT_INSTALLED",
            InstallError::Nothing => "E_NOTHING_TO_INSTALL",
            InstallError::UpdatedBy(_) => "E_MOD_UPDATED_BY",
            _ => "E_INSTALL",
        }
    }
}

/// One analysed mod of a batch.
#[derive(Debug, Clone)]
pub struct BatchMod {
    pub tree: ModTree,
    pub analysis: Analysis,
    /// Manual mappings of unrecognised files (M2 2.10): file rel → target
    /// (`MapTarget`). Only files in `analysis.unclaimed` are used.
    pub mapped: BTreeMap<String, String>,
}

/// Title of the part that holds a mod's manually mapped files.
pub const MANUAL_PART: &str = "manual";

/// Where a manually mapped file goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapTarget {
    /// Not installed (the default for every unrecognised file).
    Skip,
    /// The game folder itself; only `.asi`, `.dll` and `.ini` files.
    Root,
    /// `scripts/` (keeps the path below a `scripts/` folder of the mod).
    Scripts,
}

impl MapTarget {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "skip" => Some(Self::Skip),
            "root" => Some(Self::Root),
            "scripts" => Some(Self::Scripts),
            _ => None,
        }
    }
}

/// Why a file cannot be mapped to a target.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MapError {
    #[error("only .asi, .dll and .ini files may go to the game folder: {0}")]
    RootExtension(String),
    #[error("a file with this name already exists in the game: {0}")]
    Exists(String),
    #[error("not allowed: {0}")]
    Policy(String),
}

impl MapError {
    pub fn code(&self) -> &'static str {
        match self {
            MapError::RootExtension(_) => "E_MAP_ROOT_EXT",
            MapError::Exists(_) => "E_MAP_EXISTS",
            MapError::Policy(_) => "E_MAP_POLICY",
        }
    }
}

/// Game-relative destination of the mod file `rel` for `target` (`None`
/// for `Skip`), checked against the write policy. An existing file is
/// never replaced.
pub fn mapped_path(
    rel: &str,
    target: MapTarget,
    game_root: &Path,
) -> Result<Option<String>, MapError> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let dest = match target {
        MapTarget::Skip => return Ok(None),
        MapTarget::Root => {
            let ext = name
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !name.contains('.') || !["asi", "dll", "ini"].contains(&ext.as_str()) {
                return Err(MapError::RootExtension(name.to_string()));
            }
            name.to_string()
        }
        MapTarget::Scripts => {
            let lower = rel.to_ascii_lowercase();
            let below = lower
                .rfind("scripts/")
                .filter(|&i| i == 0 || lower.as_bytes()[i - 1] == b'/')
                .map_or(name, |i| &rel[i + "scripts/".len()..]);
            format!("scripts/{below}")
        }
    };
    let checked = crate::policy::rel_path(&dest).map_err(|e| MapError::Policy(e.to_string()))?;
    let exists = game_root.join(checked.as_str()).exists();
    crate::policy::check_write(&checked, exists, false)
        .map_err(|e| MapError::Policy(e.to_string()))?;
    if exists {
        return Err(MapError::Exists(dest));
    }
    Ok(Some(checked.as_str().to_string()))
}

/// Facts of the "part" that holds manually mapped files (no vehicle).
fn manual_detail() -> VehicleDetail {
    VehicleDetail {
        source: VehicleSource::Loose { dir: String::new() },
        dlc_name: None,
        models: Vec::new(),
        handling_items: 0,
        modkit_ids: Vec::new(),
        siren_ids: Vec::new(),
        light_ids: Vec::new(),
        archives: 0,
        large_resources: Vec::new(),
        has_name_text: false,
        pack_refs: Vec::new(),
        own_pack: false,
        keep_apart: Vec::new(),
        peds: Vec::new(),
        ped_label: None,
        weapons: Vec::new(),
    }
}

/// A rename applied to a part, stored so rebuilds repeat it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AppliedChange {
    pub kind: String,
    pub from: String,
    pub to: String,
}

/// Key of a part in conflicts and resolutions: `<mod id>#<claim index>`.
pub fn part_key(mod_id: &str, index: usize) -> String {
    format!("{mod_id}#{index}")
}

#[derive(Debug, Clone)]
struct PartRow {
    index: usize,
    title: String,
    detail: VehicleDetail,
    changes: Vec<AppliedChange>,
    car_key: Option<String>,
    pack: Option<String>,
    folder: Option<String>,
    files: Vec<String>,
    /// `vehicle`, `manual`, `scriptAsi`, `scriptDotNet`, `scriptLibrary`.
    kind: String,
    /// Files this part replaced that GTAForge did not write: (rel, sha256
    /// of the original, kept in the journal backups).
    replaced: Vec<(String, String)>,
    /// Replace part (M5a): category, model, game files, priority.
    replace: Option<ReplaceRow>,
}

#[derive(Debug, Clone)]
struct ReplaceRow {
    category: String,
    model: String,
    targets: Vec<String>,
    priority: i64,
}

impl PartRow {
    fn new(index: usize, title: &str, kind: &str) -> Self {
        Self {
            index,
            title: title.to_string(),
            detail: manual_detail(),
            changes: Vec::new(),
            car_key: None,
            pack: None,
            folder: None,
            files: Vec::new(),
            kind: kind.to_string(),
            replaced: Vec::new(),
            replace: None,
        }
    }
}

#[derive(Debug, Clone)]
struct ModRow {
    id: String,
    name: String,
    display_name: Option<String>,
    size_bytes: u64,
    store_dir: PathBuf,
    parts: Vec<PartRow>,
    /// Shared library files this mod uses (`shared_file`).
    shared: Vec<String>,
}

/// A batch ready to be written. Nothing has touched the game yet.
#[derive(Debug)]
pub struct PreparedInstall {
    pub plan: Plan,
    /// Parts left out (blocked, unanswered question, skipped by the user).
    pub skipped: Vec<String>,
    /// Parts left out because the user keeps files already in the game.
    pub kept: Vec<String>,
    /// Merged packs this batch creates.
    pub packs: Vec<String>,
    /// Settings files that get the user's kept values back (`kept_settings`).
    pub restored: Vec<String>,
    mods: Vec<ModRow>,
    work: PathBuf,
    gameconfig: Option<crate::gameconfig::Upkeep>,
}

impl PreparedInstall {
    /// Adds GTAForge's gameconfig steps (A32) to this install's transaction.
    pub fn with_gameconfig(mut self, u: Option<crate::gameconfig::Upkeep>) -> Self {
        if let Some(u) = &u {
            self.plan.ops.extend(u.ops.iter().cloned());
        }
        self.gameconfig = u;
        self
    }

    /// The new value of GTAForge's gameconfig, if this install changes it.
    pub fn gameconfig_value(&self) -> Option<u32> {
        self.gameconfig.as_ref().map(|u| u.value)
    }
}

/// Loads one vehicle part as `CarFiles`, with `changes` applied.
fn load_car(
    tree: &ModTree,
    detail: &VehicleDetail,
    changes: &[AppliedChange],
) -> Result<CarFiles, InstallError> {
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let is_pack = match &detail.source {
        VehicleSource::Pack { rel } => {
            let mut a = Archive::open(fs::File::open(tree.path(rel))?)?;
            vehicle_pack::read_tree(&mut a, "", &mut files)?;
            true
        }
        VehicleSource::Loose { dir } => {
            for f in &tree.files {
                let inner = if dir.is_empty() {
                    Some(f.rel.as_str())
                } else {
                    f.rel.strip_prefix(&format!("{dir}/"))
                };
                if let Some(inner) = inner {
                    files.insert(inner.to_string(), fs::read(tree.path(&f.rel))?);
                }
            }
            false
        }
    };
    let mut key = detail
        .models
        .first()
        .map(|m| m.model_name.to_ascii_lowercase())
        .unwrap_or_else(|| "car".into());
    for c in changes {
        match c.kind.as_str() {
            // Applied after every rename, below (A115).
            crate::vehicle_sound::AUDIO_CHANGE => {}
            "rename" => {
                let is_model = detail
                    .models
                    .iter()
                    .any(|m| m.model_name.eq_ignore_ascii_case(&c.from));
                files = if is_model && vehicle_rename::validate_model_name(&c.from).is_ok() {
                    vehicle_rename::rename_pack(&files, &c.from, &c.to)
                        .map_err(|e| InstallError::Rename(e.to_string()))?
                        .0
                } else {
                    conflicts::rename_token(&files, &c.from, &c.to)
                };
                if key.eq_ignore_ascii_case(&c.from) {
                    key = c.to.to_ascii_lowercase();
                }
            }
            kind => {
                let k = match kind {
                    "modkitId" => ConflictKind::ModkitId,
                    "sirenId" => ConflictKind::SirenId,
                    "lightId" => ConflictKind::LightId,
                    _ => return Err(InstallError::Corrupt(format!("unknown change {kind}"))),
                };
                let (from, to) = (c.from.parse().unwrap_or(0), c.to.parse().unwrap_or(0));
                conflicts::reassign_carcols_id(&mut files, k, from, to);
            }
        }
    }
    // A115: a sound the user put on a car, in GTAForge's copy only.
    for c in changes
        .iter()
        .filter(|c| c.kind == crate::vehicle_sound::AUDIO_CHANGE)
    {
        crate::vehicle_sound::set_in_files(&mut files, &c.from, &c.to)
            .map_err(|e| InstallError::Corrupt(e.to_string()))?;
    }
    Ok(if is_pack {
        vehicle_pack::car_from_pack(&key, &files)
    } else {
        vehicle_pack::car_from_loose_map(&key, &files).0
    })
}

fn changes_for(key: &str, resolutions: &[Resolution]) -> (bool, Vec<AppliedChange>) {
    let mut skip = false;
    let mut out = Vec::new();
    for r in resolutions {
        match r {
            Resolution::Skip { part } if part == key => skip = true,
            Resolution::Rename { part, from, to } if part == key => {
                out.push(AppliedChange {
                    kind: "rename".into(),
                    from: from.clone(),
                    to: to.clone(),
                });
            }
            Resolution::ReassignId {
                part,
                kind,
                from,
                to,
            } if part == key => {
                let k = match kind {
                    ConflictKind::ModkitId => "modkitId",
                    ConflictKind::SirenId => "sirenId",
                    _ => "lightId",
                };
                out.push(AppliedChange {
                    kind: k.into(),
                    from: from.to_string(),
                    to: to.to_string(),
                });
            }
            _ => {}
        }
    }
    (skip, out)
}

fn used_names(db: &Db) -> Result<(BTreeSet<String>, BTreeSet<String>), InstallError> {
    let mut packs = BTreeSet::new();
    let mut stmt = db.conn.prepare("SELECT name FROM gf_pack")?;
    for n in stmt.query_map([], |r| r.get::<_, String>(0))? {
        packs.insert(n?);
    }
    let mut folders = BTreeSet::new();
    let mut stmt = db.conn.prepare("SELECT folder FROM gf_pack UNION SELECT folder FROM installed_part WHERE folder IS NOT NULL")?;
    for n in stmt.query_map([], |r| r.get::<_, String>(0))? {
        folders.insert(n?.to_ascii_lowercase());
    }
    Ok((packs, folders))
}

fn next_pack(used: &mut BTreeSet<String>) -> String {
    let mut n = 1;
    loop {
        let name = format!("{PACK_PREFIX}{n:03}");
        if used.insert(name.clone()) {
            return name;
        }
        n += 1;
    }
}

fn pack_folder(pack: &str) -> String {
    format!("lml/{FOLDER_PREFIX}{pack}")
}

fn safe_folder_name(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "mod".into()
    } else {
        cleaned.to_ascii_lowercase()
    }
}

/// Builds everything for a batch in `work_root` and returns the journal plan.
pub fn prepare_install(
    db: &Db,
    game_root: &Path,
    work_root: &Path,
    batch: &[BatchMod],
    resolutions: &[Resolution],
    cars_per_pack: usize,
) -> Result<PreparedInstall, InstallError> {
    prepare_install_with(
        db,
        game_root,
        work_root,
        batch,
        resolutions,
        cars_per_pack,
        &|_, _| {},
    )
}

/// [`prepare_install`] that reports `(packs built, packs to build)` after
/// every merged pack (the slow part), for a progress display.
/// Source of a settings file to install at `dest`: the mod's file, or (when
/// the user kept their own version) the merge of both (`kept_settings`).
fn settings_source(
    db: &Db,
    work: &Path,
    source: PathBuf,
    dest: &str,
    restored: &mut Vec<String>,
) -> Result<PathBuf, InstallError> {
    if !crate::kept_settings::is_settings_file(dest) {
        return Ok(source);
    }
    let Some(user) = crate::kept_settings::kept(db, dest) else {
        return Ok(source);
    };
    let new = fs::read(&source)?;
    let out = work.join("kept").join(restored.len().to_string());
    fs::create_dir_all(out.parent().unwrap_or(work))?;
    fs::write(&out, crate::kept_settings::restored(dest, &new, &user))?;
    restored.push(dest.to_string());
    Ok(out)
}

/// Menyoo's data folder (A38).
const MENYOO_DATA: &str = "menyooStuff";

/// Pack names (lower case) that mods of `batch` or installed mods read
/// from (`content.xml` paths on another pack's device, A35).
fn referenced_packs(db: &Db, batch: &[BatchMod]) -> Result<BTreeSet<String>, InstallError> {
    let mut out = BTreeSet::new();
    for m in batch {
        for c in &m.analysis.claims {
            let refs = match &c.detail {
                PartDetail::Vehicle(v) => &v.pack_refs,
                PartDetail::Map(d) => &d.pack_refs,
                _ => continue,
            };
            out.extend(refs.iter().map(|r| r.to_ascii_lowercase()));
        }
    }
    let mut stmt = db.conn.prepare("SELECT detail_json FROM installed_part")?;
    let rows: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for json in rows {
        if let Ok(d) = serde_json::from_str::<VehicleDetail>(&json) {
            out.extend(d.pack_refs.iter().map(|r| r.to_ascii_lowercase()));
        }
    }
    Ok(out)
}

/// Pack names (lower case) of installed packs that keep their own name
/// (map packs, A19 cars, A35 exception): other mods can read from them.
pub fn own_pack_names(db: &Db) -> Result<BTreeSet<String>, InstallError> {
    let mut stmt = db.conn.prepare("SELECT detail_json FROM installed_part")?;
    let rows: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(rows
        .iter()
        .filter_map(|j| serde_json::from_str::<VehicleDetail>(j).ok())
        .filter(|d| d.own_pack || !d.large_resources.is_empty() || !d.keep_apart.is_empty())
        .filter_map(|d| d.dlc_name.map(|n| n.to_ascii_lowercase()))
        .collect())
}

/// Installs the ready pack `source` unchanged as `lml/gtaforge_<base>/`
/// (`dlc.rpf` + `install.xml`): map packs (M4), A19 cars, A35 exception.
fn own_pack(
    game_root: &Path,
    work: &Path,
    folders_used: &mut BTreeSet<String>,
    base: &str,
    source: &Path,
    ops: &mut Vec<Op>,
    part: &mut PartRow,
) -> Result<(), InstallError> {
    let mut folder_name = format!("{FOLDER_PREFIX}{}", safe_folder_name(base));
    while folders_used.contains(&format!("lml/{folder_name}").to_ascii_lowercase())
        || game_root.join("lml").join(&folder_name).exists()
    {
        folder_name.push('_');
    }
    let folder = format!("lml/{folder_name}");
    folders_used.insert(folder.to_ascii_lowercase());
    let install = work.join(&folder_name).join("install.xml");
    fs::create_dir_all(install.parent().unwrap_or(work))?;
    fs::write(&install, vehicle_pack::lml_install_xml(&folder_name))?;
    ops.push(Op::Put {
        rel: format!("{folder}/dlc.rpf"),
        source: source.to_path_buf(),
        expected_replace: false,
    });
    ops.push(Op::Put {
        rel: format!("{folder}/install.xml"),
        source: install,
        expected_replace: false,
    });
    part.files.push(format!("{folder}/dlc.rpf"));
    part.files.push(format!("{folder}/install.xml"));
    part.folder = Some(folder);
    Ok(())
}

pub fn prepare_install_with(
    db: &Db,
    game_root: &Path,
    work_root: &Path,
    batch: &[BatchMod],
    resolutions: &[Resolution],
    cars_per_pack: usize,
    on_pack: &dyn Fn(usize, usize),
) -> Result<PreparedInstall, InstallError> {
    let mut ids = BTreeSet::new();
    for m in batch {
        if !ids.insert(m.analysis.mod_id.clone()) {
            return Err(InstallError::AlreadyInstalled(format!(
                "{} (twice in this batch)",
                m.analysis.mod_name
            )));
        }
        let n: i64 = db.conn.query_row(
            "SELECT COUNT(*) FROM installed_mod WHERE id = ?1",
            params![m.analysis.mod_id],
            |r| r.get(0),
        )?;
        if n > 0 {
            return Err(InstallError::AlreadyInstalled(m.analysis.mod_name.clone()));
        }
    }
    let work = work_root.join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&work)?;
    let (mut packs_used, mut folders_used) = used_names(db)?;

    let mut ops: Vec<Op> = Vec::new();
    let mut skipped = Vec::new();
    let mut kept = Vec::new();
    let mut mods: Vec<ModRow> = Vec::new();
    // (mod index, part row index, car)
    let mut merged: Vec<(usize, usize, CarFiles)> = Vec::new();
    let mut mapped_targets: BTreeSet<String> = BTreeSet::new();
    // Add-on folders that go last in LML's load order (M6a).
    let mut addon_order: Vec<String> = Vec::new();
    // Shared library files already planned in this batch (lower case).
    let mut batch_shared: BTreeSet<String> = BTreeSet::new();
    // OIV packages' shared `Scripts/` libraries (A112).
    let mut oiv_shared: BTreeMap<String, String> = BTreeMap::new();
    let written_now = written_files(db)?;
    let libs = library_files(db, game_root, batch)?;
    // The newest copy of each shared library in the batch (M4 owner test:
    // two mods brought NativeUI 1.0 and 1.9.1; the first one used to win).
    let newest = newest_libraries(batch);
    let mut data_folders: Vec<String> = Vec::new();
    // A35 exception (M4 4.9): a car pack another mod reads from keeps its
    // own name in its own folder instead of being merged.
    let referenced = referenced_packs(db, batch)?;
    let mut restored: Vec<String> = Vec::new();
    // Replace parts (M5a): (mod index, part row index, detail), for
    // priorities and the load order once the batch is known.
    let mut replaces: Vec<(usize, usize, &crate::handlers::replace::ReplaceDetail)> = Vec::new();
    // ReShade presets (M5c): the start preset in `ReShade.ini` becomes the
    // last preset of the batch; (value before the batch, new text).
    let mut reshade_ini: Option<(String, String)> = None;

    for m in batch {
        let mut row = ModRow {
            id: m.analysis.mod_id.clone(),
            name: m.analysis.mod_name.clone(),
            display_name: crate::presentation::display_name(&m.tree, &m.analysis),
            size_bytes: crate::disk_usage::install_bytes(&m.tree, &m.analysis),
            store_dir: m.tree.root.clone(),
            parts: Vec::new(),
            shared: Vec::new(),
        };
        for (i, claim) in m.analysis.claims.iter().enumerate() {
            let key = part_key(&m.analysis.mod_id, i);
            if let PartDetail::Script(sd) = &claim.detail {
                if claim
                    .blocker
                    .as_ref()
                    .is_some_and(|b| b.code == "foreign_kept")
                {
                    kept.push(claim.title.clone());
                    continue;
                }
                if claim.blocker.is_some() || claim.question.is_some() || claim.score < CONFIDENT {
                    skipped.push(format!("{}: {}", m.analysis.mod_name, claim.title));
                    continue;
                }
                let part = plan_script_part(
                    db,
                    game_root,
                    &m.tree,
                    i,
                    claim,
                    sd,
                    &mut ops,
                    &mut mapped_targets,
                    &mut batch_shared,
                    &newest,
                    &mut row.shared,
                    &libs,
                    &mut data_folders,
                    &work,
                    &mut restored,
                )?;
                if let Some(part) = part {
                    row.parts.push(part);
                }
                continue;
            }
            if let PartDetail::ReShade(rd) = &claim.detail {
                if claim.blocker.is_some() || claim.question.is_some() || claim.score < CONFIDENT {
                    skipped.push(format!("{}: {}", m.analysis.mod_name, claim.title));
                    continue;
                }
                // A preset goes to the root under its own name (M5c); an
                // existing file is never replaced (`reshade_preset::annotate`).
                let dest = crate::policy::rel_path(&rd.target)
                    .map_err(|e| InstallError::Corrupt(e.to_string()))?;
                if !dest.is_root_file() || game_root.join(dest.as_str()).exists() {
                    return Err(InstallError::Corrupt(format!(
                        "{dest}: not a new root file"
                    )));
                }
                if !mapped_targets.insert(dest.as_str().to_ascii_lowercase()) {
                    return Err(InstallError::MapClash(dest.to_string()));
                }
                let mut part = PartRow::new(i, &claim.title, "reshadePreset");
                ops.push(Op::Put {
                    rel: dest.to_string(),
                    source: m.tree.path(&rd.rel),
                    expected_replace: false,
                });
                part.files.push(dest.to_string());
                part.folder = Some(".".into());
                // A91: the shaders and textures the archive brings for its
                // preset; the user's own files of the same name stay.
                for (src, target) in &rd.shaders {
                    let rel = crate::policy::rel_path(target)
                        .map_err(|e| InstallError::Corrupt(format!("{target}: {e}")))?;
                    if game_root.join(rel.as_str()).exists()
                        || !mapped_targets.insert(rel.as_str().to_ascii_lowercase())
                    {
                        continue;
                    }
                    ops.push(Op::Put {
                        rel: rel.to_string(),
                        source: m.tree.path(src),
                        expected_replace: false,
                    });
                    part.files.push(rel.to_string());
                }
                // A75: the archive's own ReShade goes in as `ReShade.asi`
                // when the game has none yet and has the ASI loader.
                let rs_state = crate::reshade::state(&crate::game::RealGameFs::new(game_root));
                let with_binary = crate::handlers::reshade_preset::installs_binary(rd, &rs_state);
                if let Some(bin) = rd.binary.as_deref().filter(|_| with_binary) {
                    let asi = crate::reshade::ASI_NAME.to_string();
                    if !mapped_targets.insert(asi.to_ascii_lowercase()) {
                        return Err(InstallError::MapClash(asi));
                    }
                    ops.push(Op::Put {
                        rel: asi.clone(),
                        source: m.tree.path(bin),
                        expected_replace: false,
                    });
                    part.files.push(asi);
                }
                let ini_path = game_root.join(crate::reshade::INI_NAME);
                if ini_path.is_file() || with_binary || reshade_ini.is_some() {
                    let (old, mut text) = match reshade_ini.take() {
                        Some(x) => x,
                        None => {
                            let t = if ini_path.is_file() {
                                String::from_utf8_lossy(&fs::read(&ini_path)?).into_owned()
                            } else {
                                String::new()
                            };
                            (crate::reshade::preset_path(&t).unwrap_or_default(), t)
                        }
                    };
                    if with_binary && let Some(t) = crate::reshade::overlay_key_to_end(&text) {
                        text = t;
                    }
                    let value = format!(".\\{dest}");
                    part.changes.push(AppliedChange {
                        kind: crate::reshade::PRESET_CHANGE.into(),
                        from: old.clone(),
                        to: value.clone(),
                    });
                    reshade_ini = Some((old, crate::reshade::set_preset_path(&text, &value)));
                }
                row.parts.push(part);
                continue;
            }
            if let PartDetail::Map(md) = &claim.detail {
                let (skip, _) = changes_for(&key, resolutions);
                if skip
                    || claim.blocker.is_some()
                    || claim.question.is_some()
                    || claim.score < CONFIDENT
                    || claim.is_off()
                {
                    skipped.push(format!("{}: {}", m.analysis.mod_name, claim.title));
                    continue;
                }
                // Map packs are installed as shipped, never merged (M4).
                let kind = if !md.peds.is_empty() {
                    "ped"
                } else if claim.kind == crate::engine::PartKind::SoundAddon {
                    "sound"
                } else if !md.weapons.is_empty()
                    || claim.kind == crate::engine::PartKind::WeaponAddon
                {
                    "weapon"
                } else {
                    "map"
                };
                let mut part = PartRow::new(i, &claim.title, kind);
                // Pack facts (name, archives, packs it reads) for conflicts,
                // the limit advisor and A35 later.
                part.detail = md.as_pack_detail();
                // A115: the sounds this pack brings, for "put this sound on
                // that car".
                for s in &md.sounds {
                    part.changes.push(AppliedChange {
                        kind: crate::vehicle_sound::SOUND_CHANGE.into(),
                        from: md.dlc_name.clone().unwrap_or_default(),
                        to: s.clone(),
                    });
                }
                let base = md.dlc_name.clone().unwrap_or_else(|| claim.title.clone());
                // A ready pack as shipped, or the pack of an OIV map package
                // built from its loose files (A39).
                let source = if md.build.is_empty() {
                    m.tree.path(&md.rel)
                } else {
                    let out = work.join(format!("oiv-{}-{i}.rpf", mods.len()));
                    if md.generated {
                        // Loose map files (M5d, A79).
                        crate::handlers::map::build_loose_pack(&m.tree, md, &out)?;
                    } else {
                        crate::handlers::map::build_oiv_pack(&m.tree, &md.build, &out)?;
                    }
                    // Never install a built pack that does not match the
                    // package's recipe (owner, M4 H6).
                    crate::handlers::map::verify_built_pack(&m.tree, &md.build, &out)
                        .map_err(|e| InstallError::Corrupt(format!("{}: {e}", claim.title)))?;
                    out
                };
                let source = if kind == "sound" {
                    early_sound_pack(&source, &work, &format!("sound-{}-{i}", mods.len()))?
                } else {
                    source
                };
                own_pack(
                    game_root,
                    &work,
                    &mut folders_used,
                    &base,
                    &source,
                    &mut ops,
                    &mut part,
                )?;
                row.parts.push(part);
                continue;
            }
            if let PartDetail::Placement(pd) = &claim.detail {
                let (skip, _) = changes_for(&key, resolutions);
                if skip
                    || claim.blocker.is_some()
                    || claim.question.is_some()
                    || claim.score < CONFIDENT
                {
                    skipped.push(format!("{}: {}", m.analysis.mod_name, claim.title));
                    continue;
                }
                // A38: Menyoo's placement folder (a data folder of
                // Menyoo.asi) or Map Editor's autoload folder.
                let editor = pd.tool == "mapEditor";
                let kind = if editor {
                    "mapEditorPlacement"
                } else {
                    "menyooPlacement"
                };
                let mut part = PartRow::new(i, &claim.title, kind);
                // Menyoo outfits (A114): several files in one part.
                let files = std::iter::once((pd.rel.clone(), pd.target.clone()))
                    .chain(pd.more.iter().map(|f| (f.rel.clone(), f.target.clone())));
                for (rel, target) in files {
                    let source =
                        settings_source(db, &work, m.tree.path(&rel), &target, &mut restored)?;
                    ops.push(Op::Put {
                        rel: target.clone(),
                        source,
                        expected_replace: false,
                    });
                    if target != pd.target {
                        part.files.push(target);
                    }
                }
                if !editor
                    && !data_folders
                        .iter()
                        .any(|d| d.eq_ignore_ascii_case(MENYOO_DATA))
                {
                    data_folders.push(MENYOO_DATA.into());
                }
                part.files.push(pd.target.clone());
                part.folder = Some(
                    if editor {
                        crate::handlers::map::AUTOLOAD_DIR
                    } else if pd.tool == "menyooOutfit" {
                        crate::handlers::ped::MENYOO_OUTFIT_DIR
                    } else {
                        crate::handlers::map::SPOONER_DIR
                    }
                    .into(),
                );
                row.parts.push(part);
                continue;
            }
            if let PartDetail::Oiv(pkg) = &claim.detail {
                let (skip, _) = changes_for(&key, resolutions);
                if skip
                    || claim.blocker.is_some()
                    || claim.question.is_some()
                    || claim.score < CONFIDENT
                {
                    skipped.push(format!("{}: {}", m.analysis.mod_name, claim.title));
                    continue;
                }
                let mut part = plan_oiv_part(
                    game_root,
                    &work,
                    &m.tree,
                    i,
                    &claim.title,
                    pkg,
                    &mut folders_used,
                    &mut mapped_targets,
                    &mut data_folders,
                    &mut ops,
                    Some(OivShared {
                        batch: &mut oiv_shared,
                        mod_shared: &mut row.shared,
                        written: &written_now,
                    }),
                )?;
                // A135: the package's chosen ReShade preset is the one
                // ReShade starts with; the old `PresetPath` comes back
                // when the mod goes (the preset file itself is untouched).
                if let Some(rp) = pkg.reshade_preset.as_ref().filter(|r| !r.chosen.is_empty()) {
                    let ini_path = game_root.join(crate::reshade::INI_NAME);
                    if ini_path.is_file() || reshade_ini.is_some() {
                        let (old, text) = match reshade_ini.take() {
                            Some(x) => x,
                            None => {
                                let t = String::from_utf8_lossy(&fs::read(&ini_path)?).into_owned();
                                (crate::reshade::preset_path(&t).unwrap_or_default(), t)
                            }
                        };
                        let value = format!(".\\{}", rp.chosen);
                        part.changes.push(AppliedChange {
                            kind: crate::reshade::PRESET_CHANGE.into(),
                            from: old.clone(),
                            to: value.clone(),
                        });
                        reshade_ini = Some((old, crate::reshade::set_preset_path(&text, &value)));
                    }
                }
                // M6a: the mod's optional add-ons, each its own part.
                if !pkg.addons.is_empty() {
                    part.changes.push(catalog_change(&pkg.addons)?);
                }
                row.parts.push(part);
                for (k, a) in pkg.addons.iter().filter(|a| a.selected).enumerate() {
                    let Some(apkg) = crate::oiv::read_addon(&m.tree, &a.dir) else {
                        skipped.push(format!("{}: {}", m.analysis.mod_name, a.title));
                        continue;
                    };
                    let mut ap = plan_oiv_part(
                        game_root,
                        &work,
                        &m.tree,
                        ADDON_INDEX + k,
                        &a.title,
                        &apkg,
                        &mut folders_used,
                        &mut mapped_targets,
                        &mut data_folders,
                        &mut ops,
                        None,
                    )?;
                    ap.changes.push(AppliedChange {
                        kind: OIV_ADDON.into(),
                        from: a.dir.clone(),
                        to: a.slug.clone(),
                    });
                    addon_order.extend(lml_folders(&ap.files));
                    row.parts.push(ap);
                }
                continue;
            }
            if let PartDetail::Replace(rd) = &claim.detail {
                let (skip, _) = changes_for(&key, resolutions);
                if skip
                    || claim.blocker.is_some()
                    || claim.question.is_some()
                    || claim.score < CONFIDENT
                    || rd.files.is_empty()
                {
                    skipped.push(format!("{}: {}", m.analysis.mod_name, claim.title));
                    continue;
                }
                let name = crate::replace_install::folder_name(&rd.model, &folders_used, game_root);
                let folder = format!("lml/{name}");
                folders_used.insert(folder.to_ascii_lowercase());
                let mut part = PartRow::new(i, &claim.title, "replace");
                let mut targets = Vec::new();
                let mut entries = Vec::new();
                for f in &rd.files {
                    entries.push((f.target.clone(), f.game_path.clone()));
                    let rel = format!("{folder}/replace/{}", f.target);
                    // A file inside an unencrypted archive of the mod (sound
                    // `.awc`, A66): taken out into the work folder first.
                    let source = match &f.inner {
                        Some(inner) => {
                            let mut a = Archive::open(fs::File::open(m.tree.path(&f.rel))?)?;
                            let out = work.join(&name).join("replace").join(&f.target);
                            fs::create_dir_all(out.parent().unwrap_or(&work))?;
                            fs::write(&out, a.read_path(inner)?)?;
                            out
                        }
                        None => m.tree.path(&f.rel),
                    };
                    ops.push(Op::Put {
                        rel: rel.clone(),
                        source,
                        expected_replace: false,
                    });
                    part.files.push(rel);
                    targets.push(f.target.clone());
                }
                // A113: a package with a known problem installs switched
                // off; the Garage switches it on.
                let issue = claim
                    .warnings
                    .iter()
                    .find(|n| n.code == crate::oiv_files::PACKAGE_KNOWN_ISSUE)
                    .and_then(|n| n.args.first().cloned());
                let listed = if let Some(text) = issue {
                    let off: Vec<crate::oiv_files::Entry> = entries
                        .iter()
                        .map(|(t, gp)| crate::oiv_files::Entry {
                            file: format!("replace/{t}"),
                            game_path: gp.clone(),
                        })
                        .collect();
                    part.changes.push(AppliedChange {
                        kind: crate::oiv_files::FILES_OFF.into(),
                        from: name.clone(),
                        to: serde_json::to_string(&off)
                            .map_err(|e| InstallError::Corrupt(e.to_string()))?,
                    });
                    part.changes.push(AppliedChange {
                        kind: crate::oiv_files::PACKAGE_ISSUE.into(),
                        from: String::new(),
                        to: text,
                    });
                    Vec::new()
                } else {
                    entries
                };
                let install = work.join(&name).join("install.xml");
                fs::create_dir_all(install.parent().unwrap_or(&work))?;
                fs::write(
                    &install,
                    crate::replace_install::install_xml(&rd.model, &listed),
                )?;
                ops.push(Op::Put {
                    rel: format!("{folder}/install.xml"),
                    source: install,
                    expected_replace: false,
                });
                part.files.push(format!("{folder}/install.xml"));
                part.folder = Some(folder);
                part.replace = Some(ReplaceRow {
                    category: rd.category.as_str().into(),
                    model: rd.model.clone(),
                    targets,
                    priority: 0,
                });
                row.parts.push(part);
                replaces.push((mods.len(), row.parts.len() - 1, rd));
                continue;
            }
            let PartDetail::Vehicle(detail) = &claim.detail else {
                continue;
            };
            let (skip, changes) = changes_for(&key, resolutions);
            if skip
                || claim.blocker.is_some()
                || claim.question.is_some()
                || claim.score < CONFIDENT
            {
                skipped.push(format!("{}: {}", m.analysis.mod_name, claim.title));
                continue;
            }
            let read_by_others = matches!(detail.source, VehicleSource::Pack { .. })
                && detail
                    .dlc_name
                    .as_ref()
                    .is_some_and(|n| referenced.contains(&n.to_ascii_lowercase()));
            let apart = read_by_others || !detail.keep_apart.is_empty();
            let mut part = PartRow {
                detail: VehicleDetail {
                    own_pack: apart,
                    ..(**detail).clone()
                },
                changes: changes.clone(),
                ..PartRow::new(i, &claim.title, "vehicle")
            };
            if detail.large_resources.is_empty() && !apart {
                let car = load_car(&m.tree, detail, &changes)?;
                part.car_key = Some(car.key.clone());
                row.parts.push(part);
                merged.push((mods.len(), row.parts.len() - 1, car));
            } else {
                // A19 rule, A35 exception, A36 safety rule: install as
                // shipped, in a folder of its own.
                let base = detail
                    .dlc_name
                    .clone()
                    .unwrap_or_else(|| claim.title.clone());
                let mut folder_name = format!("{FOLDER_PREFIX}{}", safe_folder_name(&base));
                while folders_used.contains(&format!("lml/{folder_name}").to_ascii_lowercase())
                    || game_root.join("lml").join(&folder_name).exists()
                {
                    folder_name.push('_');
                }
                let folder = format!("lml/{folder_name}");
                folders_used.insert(folder.to_ascii_lowercase());
                let install = work.join(&folder_name).join("install.xml");
                fs::create_dir_all(install.parent().unwrap_or(&work))?;
                match &detail.source {
                    VehicleSource::Pack { rel } => {
                        ops.push(Op::Put {
                            rel: format!("{folder}/dlc.rpf"),
                            source: m.tree.path(rel),
                            expected_replace: false,
                        });
                        part.files.push(format!("{folder}/dlc.rpf"));
                        fs::write(&install, vehicle_pack::lml_install_xml(&folder_name))?;
                    }
                    VehicleSource::Loose { dir } => {
                        let car = load_car(&m.tree, detail, &changes)?;
                        for (name, data) in &car.resources {
                            let p = work.join(&folder_name).join("stream").join(name);
                            fs::create_dir_all(p.parent().unwrap_or(&work))?;
                            fs::write(&p, data)?;
                            ops.push(Op::Put {
                                rel: format!("{folder}/stream/{name}"),
                                source: p,
                                expected_replace: false,
                            });
                            part.files.push(format!("{folder}/stream/{name}"));
                        }
                        for meta in &car.metas {
                            let base = meta.path.rsplit('/').next().unwrap_or(&meta.path);
                            let p = work.join(&folder_name).join("data").join(base);
                            fs::create_dir_all(p.parent().unwrap_or(&work))?;
                            fs::write(&p, &meta.data)?;
                            ops.push(Op::Put {
                                rel: format!("{folder}/data/{base}"),
                                source: p,
                                expected_replace: false,
                            });
                            part.files.push(format!("{folder}/data/{base}"));
                        }
                        let _ = dir;
                        fs::write(&install, loose_install_xml(&folder_name))?;
                    }
                }
                ops.push(Op::Put {
                    rel: format!("{folder}/install.xml"),
                    source: install,
                    expected_replace: false,
                });
                part.files.push(format!("{folder}/install.xml"));
                part.folder = Some(folder);
                row.parts.push(part);
            }
        }
        // Manually mapped files (unrecognised files the user assigned).
        let mut manual = PartRow::new(m.analysis.claims.len(), MANUAL_PART, "manual");
        for (rel, target) in &m.mapped {
            if !m.analysis.unclaimed.contains(rel) {
                continue;
            }
            let Some(target) = MapTarget::parse(target) else {
                continue;
            };
            if let Some(dest) = mapped_path(rel, target, game_root)? {
                if !mapped_targets.insert(dest.to_ascii_lowercase()) {
                    return Err(InstallError::MapClash(dest));
                }
                ops.push(Op::Put {
                    rel: dest.clone(),
                    source: m.tree.path(rel),
                    expected_replace: false,
                });
                manual.files.push(dest);
            }
        }
        if !manual.files.is_empty() {
            let in_scripts = manual.files.iter().all(|f| f.starts_with("scripts/"));
            manual.folder = Some(if in_scripts { "scripts" } else { "." }.into());
            row.parts.push(manual);
        }
        mods.push(row);
    }
    if let Some((_, mut text)) = reshade_ini {
        // A package's ReShade build turned add-ons off in `ReShade.ini`
        // earlier in this plan (A93): keep that, then write the file once.
        let is_ini = |o: &Op| matches!(o, Op::Put { rel, .. } if rel.eq_ignore_ascii_case(crate::reshade::INI_NAME));
        if let Some(Op::Put { source, .. }) = ops.iter().rfind(|o| is_ini(o)) {
            let earlier = String::from_utf8_lossy(&fs::read(source)?).into_owned();
            if let Some(v) = crate::reshade::ini_get(&earlier, "ADDON", "DisabledAddons") {
                text = crate::reshade::ini_set(&text, "ADDON", "DisabledAddons", &v);
            }
        }
        ops.retain(|o| !is_ini(o));
        let src = work.join(crate::reshade::INI_NAME);
        fs::write(&src, text)?;
        ops.push(Op::Put {
            rel: crate::reshade::INI_NAME.into(),
            source: src,
            expected_replace: game_root.join(crate::reshade::INI_NAME).is_file(),
        });
    }

    // Merged packs.
    let cars: Vec<CarFiles> = merged.iter().map(|(_, _, c)| c.clone()).collect();
    let mut keys = BTreeSet::new();
    for c in &cars {
        if !keys.insert(c.key.clone()) {
            return Err(InstallError::Pack(PackError::Clash(format!(
                "two cars named {}",
                c.key
            ))));
        }
    }
    let mut new_packs = Vec::new();
    let groups = vehicle_pack::assign(&cars, cars_per_pack);
    let pack_total = groups.len();
    on_pack(0, pack_total);
    for (built, group) in groups.into_iter().enumerate() {
        let pack = next_pack(&mut packs_used);
        let members: Vec<&CarFiles> = group.iter().map(|&i| &cars[i]).collect();
        let dir = work.join(format!("{FOLDER_PREFIX}{pack}"));
        fs::create_dir_all(&dir)?;
        let mut f = fs::File::create(dir.join("dlc.rpf"))?;
        vehicle_pack::build_pack(&pack, &members)?.write(&mut f)?;
        drop(f);
        fs::write(
            dir.join("install.xml"),
            vehicle_pack::lml_install_xml(&pack),
        )?;
        on_pack(built + 1, pack_total);
        let folder = pack_folder(&pack);
        for name in ["dlc.rpf", "install.xml"] {
            ops.push(Op::Put {
                rel: format!("{folder}/{name}"),
                source: dir.join(name),
                expected_replace: false,
            });
        }
        for &i in &group {
            let (mi, pi, _) = &merged[i];
            mods[*mi].parts[*pi].pack = Some(pack.clone());
        }
        new_packs.push(pack);
    }
    if !replaces.is_empty() {
        replace_order(db, game_root, &work, &mut mods, &replaces, &mut ops)?;
    }
    order_addons(game_root, &work, &addon_order, &mut ops)?;
    mods.retain(|m| !m.parts.is_empty() || !m.shared.is_empty());
    if ops.is_empty() {
        let _ = fs::remove_dir_all(&work);
        return Err(InstallError::Nothing);
    }
    let names: Vec<&str> = mods.iter().map(|m| m.name.as_str()).collect();
    Ok(PreparedInstall {
        plan: Plan {
            kind: "install-mods".into(),
            label: names.join(", "),
            ops,
            data_folders,
        },
        skipped,
        kept,
        packs: new_packs,
        restored,
        mods,
        gameconfig: None,
        work,
    })
}

/// Gives the batch's replace parts their priorities and adds the step that
/// puts every GTAForge replace folder at the end of LML's load order, the
/// winner last (A58).
fn replace_order(
    db: &Db,
    game_root: &Path,
    work: &Path,
    mods: &mut [ModRow],
    replaces: &[(usize, usize, &crate::handlers::replace::ReplaceDetail)],
    ops: &mut Vec<Op>,
) -> Result<(), InstallError> {
    use crate::replace_install as ri;
    let installed = ri::installed_replaces(db)?;
    let new: Vec<ri::NewReplace<'_>> = replaces
        .iter()
        .map(|(mi, pi, d)| ri::NewReplace {
            mod_id: &mods[*mi].id,
            mod_name: &mods[*mi].name,
            part_index: mods[*mi].parts[*pi].index,
            detail: d,
        })
        .collect();
    let prios = ri::priorities(&installed, &new);
    let mut entries: Vec<ri::OrderEntry> = installed
        .iter()
        .map(|r| ri::OrderEntry {
            folder: r.lml_name().to_string(),
            name: ri::order_name(&r.model, &r.mod_name),
            priority: r.priority,
        })
        .collect();
    for ((mi, pi, d), prio) in replaces.iter().zip(prios) {
        let m = &mut mods[*mi];
        let label = m.display_name.clone().unwrap_or_else(|| m.name.clone());
        let part = &mut m.parts[*pi];
        if let Some(r) = part.replace.as_mut() {
            r.priority = prio;
        }
        entries.push(ri::OrderEntry {
            folder: part
                .folder
                .as_deref()
                .unwrap_or_default()
                .trim_start_matches("lml/")
                .to_string(),
            name: ri::order_name(&d.model, &label),
            priority: prio,
        });
    }
    if let Some(op) = ri::mods_xml_op(game_root, &work.join("replace-order"), &entries)? {
        ops.push(op);
    }
    Ok(())
}

/// Part index of a mod's first optional add-on (M6a); the parts of its
/// claims come before it.
const ADDON_INDEX: usize = 1000;
/// Change kind on an add-on part: `from` its folder in the mod, `to` its
/// slug.
pub const OIV_ADDON: &str = "oivAddon";
/// Change kind on a package part: `from` the mod's add-ons (JSON), for the
/// Garage.
pub const OIV_ADDON_CATALOG: &str = "oivAddonCatalog";

fn catalog_change(addons: &[crate::oiv::Addon]) -> Result<AppliedChange, InstallError> {
    let list: Vec<crate::oiv::Addon> = addons
        .iter()
        .map(|a| crate::oiv::Addon {
            selected: false,
            ..a.clone()
        })
        .collect();
    Ok(AppliedChange {
        kind: OIV_ADDON_CATALOG.into(),
        from: serde_json::to_string(&list).map_err(|e| InstallError::Corrupt(e.to_string()))?,
        to: String::new(),
    })
}

/// The `lml/` folders of a part's files, in order (`lml/x/...` → `x`).
fn lml_folders(files: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in files {
        let mut it = f.splitn(3, '/');
        if let (Some("lml"), Some(name), Some(_)) = (it.next(), it.next(), it.next())
            && !out.iter().any(|o| o.eq_ignore_ascii_case(name))
        {
            out.push(name.to_string());
        }
    }
    out
}

/// Puts add-on folders at the end of LML's `<LoadOrder>` so they win the
/// files they share with their mod's package (A58: the later one wins).
/// Builds on a `mods.xml` step already in `ops`, if any.
fn order_addons(
    game_root: &Path,
    work: &Path,
    folders: &[String],
    ops: &mut Vec<Op>,
) -> Result<(), InstallError> {
    if folders.is_empty() {
        return Ok(());
    }
    let is_mods_xml =
        |o: &Op| matches!(o, Op::Put { rel, .. } if rel.eq_ignore_ascii_case("lml/mods.xml"));
    let earlier = ops.iter().rposition(is_mods_xml);
    let disk = game_root.join("lml").join("mods.xml");
    let xml = match earlier.map(|i| &ops[i]) {
        Some(Op::Put { source, .. }) => fs::read_to_string(source)?,
        _ if disk.is_file() => fs::read_to_string(&disk)?,
        _ => crate::lml::EMPTY_MODS_XML.to_string(),
    };
    let order: Vec<(String, String)> = folders.iter().map(|f| (f.clone(), f.clone())).collect();
    let out = crate::lml::order_mods_xml(&xml, &order);
    fs::create_dir_all(work)?;
    let src = work.join("mods-addons.xml");
    fs::write(&src, out)?;
    match earlier {
        Some(i) => {
            if let Op::Put { source, .. } = &mut ops[i] {
                *source = src;
            }
        }
        None => ops.push(Op::Put {
            rel: "lml/mods.xml".into(),
            source: src,
            expected_replace: disk.is_file(),
        }),
    }
    Ok(())
}

/// The add-ons of an installed mod for the Garage: its catalog, with
/// `selected` set for the ones installed (M6a).
pub fn installed_addons(db: &Db, mod_id: &str) -> Result<Vec<crate::oiv::Addon>, InstallError> {
    let parts = load_parts(db, mod_id)?;
    let Some(c) = parts
        .iter()
        .flat_map(|p| p.changes.iter())
        .find(|c| c.kind == OIV_ADDON_CATALOG)
    else {
        return Ok(Vec::new());
    };
    let mut list: Vec<crate::oiv::Addon> =
        serde_json::from_str(&c.from).map_err(|e| InstallError::Corrupt(e.to_string()))?;
    let on: Vec<&str> = parts
        .iter()
        .flat_map(|p| p.changes.iter())
        .filter(|c| c.kind == OIV_ADDON)
        .map(|c| c.from.as_str())
        .collect();
    for a in &mut list {
        a.selected = on.contains(&a.dir.as_str());
    }
    Ok(list)
}

/// Adding or removing one add-on of an installed mod, ready to apply.
#[derive(Debug)]
pub struct PreparedAddon {
    pub plan: Plan,
    mod_id: String,
    add: Option<PartRow>,
    /// Part indexes that go (the add-on, or the ones it cannot go with).
    pub remove: Vec<usize>,
}

/// Plans adding (`on`) or removing an optional add-on of an installed mod
/// without a re-install (M6a). Adding one removes the installed add-ons it
/// cannot go with. `None` when it already is that way.
pub fn prepare_oiv_addon(
    db: &Db,
    game_root: &Path,
    work: &Path,
    backups: &Path,
    mod_id: &str,
    dir: &str,
    on: bool,
) -> Result<Option<PreparedAddon>, InstallError> {
    let parts = load_parts(db, mod_id)?;
    let list = installed_addons(db, mod_id)?;
    let a = list
        .iter()
        .find(|a| a.dir == dir)
        .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: no add-on {dir}")))?;
    if a.selected == on {
        return Ok(None);
    }
    if on && let Some(code) = &a.blocked {
        return Err(InstallError::Corrupt(format!("{dir}: {code}")));
    }
    let gone: Vec<&str> = if on {
        a.conflicts
            .iter()
            .filter(|c| list.iter().any(|x| &x.dir == *c && x.selected))
            .map(String::as_str)
            .collect()
    } else {
        vec![dir]
    };
    fs::create_dir_all(work)?;
    let mut ops = Vec::new();
    let mut remove = Vec::new();
    let mut removed_folders: Vec<String> = Vec::new();
    for d in &gone {
        let p = parts
            .iter()
            .find(|p| {
                p.changes
                    .iter()
                    .any(|c| c.kind == OIV_ADDON && c.from == *d)
            })
            .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: add-on {d} not found")))?;
        for f in &p.files {
            match p.replaced.iter().find(|(r, _)| r == f) {
                Some((_, sha)) => ops.push(Op::Put {
                    rel: f.clone(),
                    source: backups.join(sha),
                    expected_replace: true,
                }),
                None if already_off(game_root, p, f) => {}
                None => ops.push(Op::Remove { rel: f.clone() }),
            }
        }
        removed_folders.extend(lml_folders(&p.files));
        remove.push(p.index);
    }
    let mods_xml = game_root.join("lml").join("mods.xml");
    if !removed_folders.is_empty() && mods_xml.is_file() {
        let xml = fs::read_to_string(&mods_xml)?;
        let pruned = crate::lml::prune_mods_xml(&xml, |f| {
            !removed_folders.iter().any(|r| r.eq_ignore_ascii_case(f))
        });
        if !pruned.removed.is_empty() {
            let src = work.join("mods-pruned.xml");
            fs::write(&src, pruned.xml)?;
            ops.push(Op::Put {
                rel: "lml/mods.xml".into(),
                source: src,
                expected_replace: true,
            });
        }
    }
    let mut data_folders = Vec::new();
    let mut add = None;
    if on {
        let (name, store) = store_of(db, mod_id)?
            .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: no store")))?;
        let tree = ModTree::from_dir(mod_id, &name, &store)?;
        let pkg = crate::oiv::read_addon(&tree, dir)
            .ok_or_else(|| InstallError::Corrupt(format!("{dir}: not in the store")))?;
        let staying = || parts.iter().filter(|p| !remove.contains(&p.index));
        let mut folders_used: BTreeSet<String> = staying()
            .flat_map(|p| lml_folders(&p.files))
            .map(|f| format!("lml/{f}").to_ascii_lowercase())
            .collect();
        let mut mapped: BTreeSet<String> = staying()
            .flat_map(|p| p.files.iter().map(|f| f.to_ascii_lowercase()))
            .collect();
        let index = parts
            .iter()
            .map(|p| p.index + 1)
            .max()
            .unwrap_or(0)
            .max(ADDON_INDEX);
        let mut p = plan_oiv_part(
            game_root,
            work,
            &tree,
            index,
            &a.title,
            &pkg,
            &mut folders_used,
            &mut mapped,
            &mut data_folders,
            &mut ops,
            None,
        )?;
        p.changes.push(AppliedChange {
            kind: OIV_ADDON.into(),
            from: a.dir.clone(),
            to: a.slug.clone(),
        });
        order_addons(game_root, work, &lml_folders(&p.files), &mut ops)?;
        add = Some(p);
    }
    Ok(Some(PreparedAddon {
        plan: Plan {
            kind: "oivAddon".into(),
            label: format!("{} {}", if on { "+" } else { "-" }, a.title),
            ops,
            data_folders,
        },
        mod_id: mod_id.to_string(),
        add,
        remove,
    }))
}

/// Applies a prepared add-on change and records it.
pub fn commit_oiv_addon(
    db: &Db,
    apply: impl FnOnce(&Plan) -> Result<String, JournalError>,
    p: PreparedAddon,
) -> Result<String, InstallError> {
    let tx = apply(&p.plan)?;
    let bad = |e: serde_json::Error| InstallError::Corrupt(e.to_string());
    let t = db.conn.unchecked_transaction()?;
    for i in &p.remove {
        t.execute(
            "DELETE FROM installed_part WHERE mod_id = ?1 AND part_index = ?2",
            params![p.mod_id, *i as i64],
        )?;
    }
    if let Some(part) = &p.add {
        t.execute(
            "INSERT INTO installed_part (mod_id, part_index, title, detail_json, renames_json, car_key, pack, folder, files_json, kind, replaced_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                p.mod_id,
                part.index as i64,
                part.title,
                serde_json::to_string(&part.detail).map_err(bad)?,
                serde_json::to_string(&part.changes).map_err(bad)?,
                part.car_key,
                part.pack,
                part.folder,
                serde_json::to_string(&part.files).map_err(bad)?,
                part.kind,
                serde_json::to_string(&part.replaced).map_err(bad)?,
            ],
        )?;
    }
    t.commit()?;
    Ok(tx)
}

/// The package an installed OIV part came from, read again from the
/// store with the current rules (`None` when the store lacks it).
fn package_of_part(tree: &ModTree, p: &PartRow) -> Option<crate::oiv::Package> {
    if let Some(c) = p.changes.iter().find(|c| c.kind == OIV_ADDON) {
        return crate::oiv::read_addon(tree, &c.from);
    }
    tree.oiv_dirs()
        .iter()
        .filter_map(|d| crate::oiv::read(tree, d))
        // "(Legacy)" is added when the mod also has an Enhanced package.
        .find(|pkg| pkg.title == p.title || format!("{} (Legacy)", pkg.title) == p.title)
}

/// The switched-off entries of each LML folder of a part.
fn files_off(p: &PartRow) -> BTreeMap<String, Vec<crate::oiv_files::Entry>> {
    p.changes
        .iter()
        .filter(|c| c.kind == crate::oiv_files::FILES_OFF)
        .filter_map(|c| Some((c.from.clone(), serde_json::from_str(&c.to).ok()?)))
        .collect()
}

/// The script files of a part that are switched off (not in the game
/// folder now).
fn scripts_off(p: &PartRow) -> Vec<String> {
    p.changes
        .iter()
        .filter(|c| c.kind == crate::oiv_files::SCRIPTS_OFF)
        .filter_map(|c| serde_json::from_str::<Vec<String>>(&c.to).ok())
        .flatten()
        .collect()
}

/// The known problem a replace package was installed off for (A113).
fn package_issue(p: &PartRow) -> Option<String> {
    p.changes
        .iter()
        .find(|c| c.kind == crate::oiv_files::PACKAGE_ISSUE)
        .map(|c| c.to.clone())
}

/// Whether removing the part's file `rel` must be skipped: a script the
/// user switched off in the Garage is already out of the game folder.
fn already_off(game_root: &Path, p: &PartRow, rel: &str) -> bool {
    !game_root.join(rel).exists() && scripts_off(p).iter().any(|f| f.eq_ignore_ascii_case(rel))
}

/// The replacement groups of an installed mod's OIV parts, for the Garage
/// (M4.5b). Only folders with more than one group are listed.
pub fn oiv_file_groups(
    db: &Db,
    game_root: &Path,
    mod_id: &str,
) -> Result<Vec<crate::oiv_files::FileGroup>, InstallError> {
    use crate::oiv_files::{FileGroup, entries, group_of};
    let parts = load_parts(db, mod_id)?;
    let tree = match store_of(db, mod_id)? {
        Some((name, store)) => ModTree::from_dir(mod_id, &name, &store).ok(),
        None => None,
    };
    let mut out = Vec::new();
    // With several packages (the Superman archive: script, suits, props
    // replace), each package can be switched off on its own, even one with
    // a single group; a replace package's LML folder is listed too (A112).
    let several = parts.len() > 1;
    for p in parts
        .iter()
        .filter(|p| p.kind == "oivPackage" || (several && p.kind == "replace"))
    {
        let pkg = tree.as_ref().and_then(|t| package_of_part(t, p));
        let by_name: BTreeMap<String, String> = pkg
            .iter()
            .flat_map(|k| k.replacements.iter())
            .filter_map(|r| match &r.target {
                crate::oiv::Target::ByName(n) => Some((n.to_ascii_lowercase(), r.shown.clone())),
                crate::oiv::Target::GamePath(_) => None,
            })
            .collect();
        let shown = |name: &str| by_name.get(&name.to_ascii_lowercase()).cloned();
        let off = files_off(p);
        for folder in lml_folders(&p.files) {
            let rel = format!("lml/{folder}/install.xml");
            if !p.files.iter().any(|f| f.eq_ignore_ascii_case(&rel)) {
                continue;
            }
            let Ok(xml) = fs::read_to_string(game_root.join(&rel)) else {
                continue;
            };
            let mut groups: BTreeMap<String, (Vec<String>, bool)> = BTreeMap::new();
            for e in entries(&xml) {
                let g = groups
                    .entry(group_of(&e, &shown))
                    .or_insert((Vec::new(), true));
                g.0.push(e.file);
            }
            for e in off.get(&folder).into_iter().flatten() {
                let g = groups
                    .entry(group_of(e, &shown))
                    .or_insert((Vec::new(), false));
                g.0.push(e.file.clone());
                g.1 = false;
            }
            // Many folders (GTA 5 Redux): one group per meaning instead.
            if groups.len() > crate::oiv_files::MANY_GROUPS {
                let all: Vec<(String, (Vec<String>, bool))> =
                    std::mem::take(&mut groups).into_iter().collect();
                let off_files: std::collections::BTreeSet<String> = off
                    .get(&folder)
                    .into_iter()
                    .flatten()
                    .map(|e| e.file.clone())
                    .collect();
                let by_file: BTreeMap<String, crate::oiv_files::Entry> = entries(&xml)
                    .into_iter()
                    .chain(off.get(&folder).into_iter().flatten().cloned())
                    .map(|e| (e.file.clone(), e))
                    .collect();
                for (key, (files, _)) in all {
                    for f in files {
                        let k = if key == crate::oiv_files::OUTDATED {
                            key.clone()
                        } else {
                            by_file
                                .get(&f)
                                .map_or(crate::oiv_files::VISUALS, crate::oiv_files::meaning_of)
                                .to_string()
                        };
                        let g = groups.entry(k).or_insert((Vec::new(), true));
                        if off_files.contains(&f) {
                            g.1 = false;
                        }
                        g.0.push(f);
                    }
                }
            }
            // A replace package next to other packages: one switch for all
            // of it, named by the package (A112).
            if p.kind == "replace" && !groups.is_empty() {
                let mut files = Vec::new();
                let mut on = true;
                for (f, o) in std::mem::take(&mut groups).into_values() {
                    files.extend(f);
                    on &= o;
                }
                groups.insert(crate::oiv_files::PACKAGE.to_string(), (files, on));
            }
            if groups.is_empty() || (groups.len() < 2 && !several) {
                continue;
            }
            out.extend(groups.into_iter().map(|(key, (files, on))| FileGroup {
                part: p.index,
                title: p.title.clone(),
                folder: folder.clone(),
                key,
                files,
                on,
                note: package_issue(p),
            }));
        }
        // The package's scripts, one group (M4.5b test 4).
        let scripts: Vec<String> = p
            .files
            .iter()
            .filter(|f| crate::oiv_files::is_script(f))
            .cloned()
            .collect();
        // Its ReShade looks (presets and shaders), one group (M6, Redux).
        let looks: Vec<String> = p
            .files
            .iter()
            .filter(|f| crate::oiv_files::is_reshade(f, &p.files))
            .cloned()
            .collect();
        let was_off = scripts_off(p);
        for (key, files) in [
            (crate::oiv_files::SCRIPTS, scripts),
            (crate::oiv_files::RESHADE, looks),
        ] {
            if files.is_empty() {
                continue;
            }
            let on = !files
                .iter()
                .any(|f| was_off.iter().any(|o| o.eq_ignore_ascii_case(f)));
            out.push(FileGroup {
                part: p.index,
                title: p.title.clone(),
                folder: String::new(),
                key: key.into(),
                files,
                on,
                note: None,
            });
        }
    }
    Ok(out)
}

/// Switching one replacement group of an installed OIV part, ready to
/// apply.
#[derive(Debug)]
pub struct PreparedFiles {
    pub plan: Plan,
    mod_id: String,
    part: usize,
    changes: Vec<AppliedChange>,
}

/// Plans switching the group `key` of the LML folder `folder` of an
/// installed OIV part off or on (M4.5b): `install.xml` is written again
/// without (or with) the group's entries. `None` when it already is that
/// way.
#[allow(clippy::too_many_arguments)]
pub fn prepare_oiv_files(
    db: &Db,
    game_root: &Path,
    work: &Path,
    mod_id: &str,
    part: usize,
    folder: &str,
    key: &str,
    on: bool,
) -> Result<Option<PreparedFiles>, InstallError> {
    use crate::oiv_files::{Entry, FILES_OFF, entries, with, without};
    let groups = oiv_file_groups(db, game_root, mod_id)?;
    let g = groups
        .iter()
        .find(|g| g.part == part && g.folder == folder && g.key == key)
        .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: no file group {key}")))?;
    let parts = load_parts(db, mod_id)?;
    let p = parts
        .iter()
        .find(|p| p.index == part)
        .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: no part {part}")))?;
    if g.folder.is_empty() {
        return prepare_oiv_scripts(db, game_root, mod_id, p, &g.files, on);
    }
    let rel = format!("lml/{folder}/install.xml");
    let xml = fs::read_to_string(game_root.join(&rel))?;
    let mut off = files_off(p).remove(folder).unwrap_or_default();
    let new_xml = if on {
        let back: Vec<Entry> = off
            .iter()
            .filter(|e| g.files.contains(&e.file))
            .cloned()
            .collect();
        if back.is_empty() {
            return Ok(None);
        }
        off.retain(|e| !g.files.contains(&e.file));
        with(&xml, &back)
    } else {
        let gone: Vec<Entry> = entries(&xml)
            .into_iter()
            .filter(|e| g.files.contains(&e.file))
            .collect();
        if gone.is_empty() {
            return Ok(None);
        }
        off.extend(gone);
        without(&xml, &g.files)
    };
    fs::create_dir_all(work)?;
    let src = work.join("install.xml");
    fs::write(&src, new_xml)?;
    let mut changes: Vec<AppliedChange> = p
        .changes
        .iter()
        .filter(|c| !(c.kind == FILES_OFF && c.from == folder))
        .cloned()
        .collect();
    if !off.is_empty() {
        changes.push(AppliedChange {
            kind: FILES_OFF.into(),
            from: folder.to_string(),
            to: serde_json::to_string(&off).map_err(|e| InstallError::Corrupt(e.to_string()))?,
        });
    }
    Ok(Some(PreparedFiles {
        plan: Plan {
            kind: "oivFiles".into(),
            label: format!("{} {} {key}", if on { "+" } else { "-" }, p.title),
            ops: vec![Op::Put {
                rel,
                source: src,
                expected_replace: true,
            }],
            data_folders: Vec::new(),
        },
        mod_id: mod_id.to_string(),
        part,
        changes,
    }))
}

/// Plans switching a part's scripts off (removed from the game folder
/// through the journal, which keeps a backup) or on (put back from the
/// mod's store, read with the current rules).
fn prepare_oiv_scripts(
    db: &Db,
    game_root: &Path,
    mod_id: &str,
    p: &PartRow,
    files: &[String],
    on: bool,
) -> Result<Option<PreparedFiles>, InstallError> {
    use crate::oiv_files::SCRIPTS_OFF;
    let mut ops = Vec::new();
    let was = scripts_off(p);
    let mine = |f: &String| files.iter().any(|g| g.eq_ignore_ascii_case(f));
    let off: Vec<String> = if on {
        let back: Vec<String> = was.iter().filter(|f| mine(f)).cloned().collect();
        if back.is_empty() {
            return Ok(None);
        }
        let (name, store) = store_of(db, mod_id)?
            .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: no store")))?;
        let tree = ModTree::from_dir(mod_id, &name, &store)?;
        let pkg = package_of_part(&tree, p)
            .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: {} not in store", p.title)))?;
        for f in &back {
            if game_root.join(f).exists() {
                continue;
            }
            let src = pkg
                .root_files
                .iter()
                .find(|r| r.dest.replace('\\', "/").eq_ignore_ascii_case(f))
                .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: {f} not in store")))?;
            ops.push(Op::Put {
                rel: f.clone(),
                source: tree.path(&src.source),
                expected_replace: false,
            });
        }
        was.iter().filter(|f| !mine(f)).cloned().collect()
    } else {
        if was.iter().any(mine) {
            return Ok(None);
        }
        for f in files {
            if game_root.join(f).is_file() {
                ops.push(Op::Remove { rel: f.clone() });
            }
        }
        was.iter().chain(files.iter()).cloned().collect()
    };
    let mut changes: Vec<AppliedChange> = p
        .changes
        .iter()
        .filter(|c| c.kind != SCRIPTS_OFF)
        .cloned()
        .collect();
    if !off.is_empty() {
        changes.push(AppliedChange {
            kind: SCRIPTS_OFF.into(),
            from: String::new(),
            to: serde_json::to_string(&off).map_err(|e| InstallError::Corrupt(e.to_string()))?,
        });
    }
    Ok(Some(PreparedFiles {
        plan: Plan {
            kind: "oivFiles".into(),
            label: format!("{} {} root files", if on { "+" } else { "-" }, p.title),
            ops,
            data_folders: Vec::new(),
        },
        mod_id: mod_id.to_string(),
        part: p.index,
        changes,
    }))
}

/// Applies a prepared group switch and records it.
pub fn commit_oiv_files(
    db: &Db,
    apply: impl FnOnce(&Plan) -> Result<String, JournalError>,
    p: PreparedFiles,
) -> Result<String, InstallError> {
    let tx = apply(&p.plan)?;
    db.conn.execute(
        "UPDATE installed_part SET renames_json = ?3 WHERE mod_id = ?1 AND part_index = ?2",
        params![
            p.mod_id,
            p.part as i64,
            serde_json::to_string(&p.changes).map_err(|e| InstallError::Corrupt(e.to_string()))?
        ],
    )?;
    Ok(tx)
}

/// The journal steps of an OIV package (M6a): one LML folder per new pack
/// (`<DlcRpf>`, A39, A81), one LML folder with every replacement, the
/// game-root files, and the files the package deletes, set aside (backed
/// up and removed; Geri Al and uninstall put them back).
#[allow(clippy::too_many_arguments)]
/// Shared `Scripts/` libraries of OIV packages in one install (A112).
struct OivShared<'a> {
    /// Destination (lower case) → sha256 of the copy this batch writes.
    batch: &'a mut BTreeMap<String, String>,
    /// The mod's shared files (`shared_file`).
    mod_shared: &'a mut Vec<String>,
    /// Files GTAForge wrote for installed mods.
    written: &'a BTreeMap<String, (String, bool)>,
}

#[allow(clippy::too_many_arguments)]
fn plan_oiv_part(
    game_root: &Path,
    work: &Path,
    tree: &ModTree,
    index: usize,
    title: &str,
    pkg: &crate::oiv::Package,
    folders_used: &mut BTreeSet<String>,
    mapped_targets: &mut BTreeSet<String>,
    data_folders: &mut Vec<String>,
    ops: &mut Vec<Op>,
    mut shared: Option<OivShared<'_>>,
) -> Result<PartRow, InstallError> {
    let mut part = PartRow::new(index, title, "oivPackage");
    // New packs, in the package's order (Part One before Part Two).
    let mut first_folder = None;
    for pack in &pkg.packs {
        let mut p = PartRow::new(index, &pack.name, "map");
        let sound = crate::handlers::map::sound_facts_at(&tree.path(&pack.source));
        let source = if sound.as_ref().is_some_and(|d| !d.sounds.is_empty()) {
            early_sound_pack(
                &tree.path(&pack.source),
                work,
                &format!("oiv-sound-{index}-{}", safe_folder_name(&pack.name)),
            )?
        } else {
            tree.path(&pack.source)
        };
        own_pack(
            game_root,
            work,
            folders_used,
            &pack.name,
            &source,
            ops,
            &mut p,
        )?;
        first_folder = first_folder.or(p.folder.clone());
        part.files.extend(p.files);
        // A115: a sound pack inside the package (Aquaphobic's engine sounds).
        if let Some(d) = sound {
            for s in d.sounds {
                part.changes.push(AppliedChange {
                    kind: crate::vehicle_sound::SOUND_CHANGE.into(),
                    from: pack.name.clone(),
                    to: s,
                });
            }
        }
    }
    // Replacements: one folder; game-path files mirror their path so two
    // files of one name never meet.
    if !pkg.replacements.is_empty() {
        let name = format!("{FOLDER_PREFIX}{}_files", safe_folder_name(title));
        let mut folder_name = name.clone();
        while folders_used.contains(&format!("lml/{folder_name}").to_ascii_lowercase())
            || game_root.join("lml").join(&folder_name).exists()
        {
            folder_name.push('_');
        }
        let folder = format!("lml/{folder_name}");
        folders_used.insert(folder.to_ascii_lowercase());
        let mut entries = Vec::new();
        let mut archives: BTreeMap<String, Archive<fs::File>> = BTreeMap::new();
        for r in &pkg.replacements {
            let (file, game_path) = match &r.target {
                crate::oiv::Target::GamePath(gp) => {
                    let mirror = gp.replacen(":/", "/", 1);
                    (mirror, Some(gp.clone()))
                }
                crate::oiv::Target::ByName(n) => (n.clone(), None),
            };
            let rel = format!("{folder}/replace/{file}");
            let source = match &r.inner {
                Some(inner) => {
                    let a = match archives.entry(r.source.clone()) {
                        std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                        std::collections::btree_map::Entry::Vacant(e) => {
                            e.insert(Archive::open(fs::File::open(tree.path(&r.source))?)?)
                        }
                    };
                    let out = work.join(&folder_name).join("replace").join(&file);
                    fs::create_dir_all(out.parent().unwrap_or(work))?;
                    fs::write(&out, a.read_path(inner)?)?;
                    out
                }
                None => tree.path(&r.source),
            };
            ops.push(Op::Put {
                rel: rel.clone(),
                source,
                expected_replace: false,
            });
            part.files.push(rel);
            entries.push((file, game_path));
        }
        // Shaders not ticked in: written, but switched off (the Garage
        // switches them on), like a package with a known problem (A113).
        if pkg.shaders.as_ref().is_some_and(|s| !s.on) {
            let (off, on): (Vec<_>, Vec<_>) = entries
                .into_iter()
                .partition(|(f, _)| crate::oiv::is_shader(f));
            entries = on;
            let off: Vec<crate::oiv_files::Entry> = off
                .into_iter()
                .map(|(f, gp)| crate::oiv_files::Entry {
                    file: format!("replace/{f}"),
                    game_path: gp,
                })
                .collect();
            part.changes.push(AppliedChange {
                kind: crate::oiv_files::FILES_OFF.into(),
                from: folder_name.clone(),
                to: serde_json::to_string(&off)
                    .map_err(|e| InstallError::Corrupt(e.to_string()))?,
            });
        }
        let install = work.join(&folder_name).join("install.xml");
        fs::create_dir_all(install.parent().unwrap_or(work))?;
        fs::write(
            &install,
            crate::replace_install::install_xml(title, &entries),
        )?;
        ops.push(Op::Put {
            rel: format!("{folder}/install.xml"),
            source: install,
            expected_replace: false,
        });
        part.files.push(format!("{folder}/install.xml"));
        first_folder = first_folder.or(Some(folder));
    }
    // Game-root files. A file the user already has is kept (an ASI loader,
    // Heap Adjuster); folders below the root are SHVDN's `scripts` or follow
    // A34: only next to an `.asi` of the package whose name the folder
    // starts with (`crate::oiv::root_folder_ok`).
    let kept: Vec<String> = crate::tool_family::kept_files(
        game_root,
        &pkg.root_files
            .iter()
            .map(|f| (f.dest.clone(), tree.path(&f.source)))
            .collect::<Vec<_>>(),
    )
    .into_iter()
    .map(|(d, _)| d)
    .collect();
    for f in &pkg.root_files {
        let dest = crate::policy::rel_path(&f.dest)
            .map_err(|e| InstallError::Corrupt(format!("{}: {e}", f.dest)))?;
        if kept.contains(&f.dest) {
            // The user's file stays: the same name, the same tool under
            // another name (A90), or the settings of a program that stays
            // out (A99).
            continue;
        }
        if !crate::oiv::root_file_ok(pkg, dest.as_str()) {
            continue;
        }
        if let Some((first, _)) = dest.as_str().split_once('/')
            && !first.eq_ignore_ascii_case("scripts")
            && !first.eq_ignore_ascii_case("reshade-shaders")
            && !data_folders.iter().any(|d| d.eq_ignore_ascii_case(first))
        {
            data_folders.push(first.to_string());
        }
        // A112: the same `Scripts/*.dll` in two packages (`NAudio.dll` in
        // JulioNIB's menu and in each of his mods) is shared, as script
        // libraries are (A104): the first copy installs as usual and
        // becomes shared at commit (`adopt_shared`); a byte-identical copy
        // only adds a user. Different copies still clash.
        let lower = dest.as_str().to_ascii_lowercase();
        if let Some(sh) = shared.as_mut()
            && lower.starts_with("scripts/")
            && lower.ends_with(".dll")
        {
            let sha = crate::hash::sha256_file(&tree.path(&f.source))?;
            let same = match sh.batch.get(&lower) {
                Some(prev) => *prev == sha,
                None => {
                    let path = game_root.join(dest.as_str());
                    sh.written.contains_key(&lower)
                        && path.is_file()
                        && crate::hash::sha256_file(&path)? == sha
                }
            };
            if same {
                sh.mod_shared.push(dest.to_string());
                continue;
            }
            sh.batch.entry(lower).or_insert(sha);
        }
        if !mapped_targets.insert(dest.as_str().to_ascii_lowercase()) {
            return Err(InstallError::MapClash(dest.to_string()));
        }
        ops.push(Op::Put {
            rel: dest.to_string(),
            source: tree.path(&f.source),
            expected_replace: false,
        });
        part.files.push(dest.to_string());
    }
    // Deletes: set aside, never lost. Only files GTAForge may change.
    for d in &pkg.deletes {
        let Ok(rel) = crate::policy::rel_path(d) else {
            continue;
        };
        let path = game_root.join(rel.as_str());
        if !path.is_file() || crate::policy::check_write(&rel, true, true).is_err() {
            continue;
        }
        let sha = crate::hash::sha256_file(&path)?;
        ops.push(Op::Remove {
            rel: rel.to_string(),
        });
        part.files.push(rel.to_string());
        part.replaced.push((rel.to_string(), sha));
    }
    // A92: the package's own ReShade build, when the user chose it;
    // otherwise only recorded as offered, so the Garage can switch later.
    if let Some(b) = &pkg.reshade_build {
        if b.used {
            use_reshade_build(game_root, work, &tree.path(&b.source), &mut part, ops)?;
            if let Some(c) = part.changes.iter().find(|c| c.kind == RESHADE_BUILD_CHANGE)
                && !mapped_targets.insert(c.to.to_ascii_lowercase())
            {
                return Err(InstallError::MapClash(c.to.clone()));
            }
        } else {
            part.changes.push(AppliedChange {
                kind: RESHADE_BUILD_OFFERED.into(),
                from: String::new(),
                to: b.source.clone(),
            });
        }
    }
    // A95: a copy of `settings.xml` is taken after the install
    // (`game_settings::sync`); the fields the package's files name come
    // back from it when the mod goes.
    if let Some(fields) = &pkg.settings_fields {
        part.changes.push(AppliedChange {
            kind: crate::game_settings::SNAPSHOT_CHANGE.into(),
            from: fields.join(","),
            to: String::new(),
        });
    }
    // A94: MSAA off is written to `settings.xml` after the install
    // (`game_settings::sync`); the part keeps the choice.
    if let Some(m) = &pkg.msaa_off {
        part.changes.push(AppliedChange {
            kind: crate::game_settings::MSAA_CHANGE.into(),
            from: m.document.clone(),
            to: if m.turn_off {
                crate::game_settings::OFF
            } else {
                crate::game_settings::KEEP
            }
            .into(),
        });
    }
    part.folder = first_folder.or_else(|| Some(".".into()));
    Ok(part)
}

/// Change kind of an OIV part that uses its package's own ReShade build
/// (A92): `to` is the build's file in the game folder, `from` the user's
/// ReShade files set aside for it (comma separated).
pub const RESHADE_BUILD_CHANGE: &str = "reshadeBuild";
/// Change kind of an OIV part whose package offers a ReShade build that
/// is not used; `to` is the build's file in the mod.
pub const RESHADE_BUILD_OFFERED: &str = "reshadeBuildOffered";
/// Change kind of the user's `ReShade.ini` `[ADDON] DisabledAddons` set as
/// the package's build wants it: `from` the user's value, `to` the new one.
pub const RESHADE_INI_ADDONS: &str = "reshadeIniAddons";

/// Puts the package's ReShade build in under **its own file name** and
/// sets the user's ReShade aside (backed up; removal puts it back). The
/// name matters: NVE's add-on (`NVE.asi`) looks for ReShade as `dxgi.asi`,
/// which the ASI loader loads before `NVE.asi` (A92, owner test).
fn use_reshade_build(
    game_root: &Path,
    work: &Path,
    source: &Path,
    part: &mut PartRow,
    ops: &mut Vec<Op>,
) -> Result<(), InstallError> {
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| InstallError::Corrupt("ReShade build without a name".into()))?;
    let rel = crate::policy::rel_path(&name).map_err(|e| InstallError::Corrupt(e.to_string()))?;
    if !rel.is_root_file() {
        return Err(InstallError::Corrupt(format!("{rel}: not a root file")));
    }
    let rel = rel.to_string();
    let ours = part.files.iter().any(|f| f.eq_ignore_ascii_case(&rel));
    if game_root.join(&rel).exists() && !ours {
        return Err(InstallError::Corrupt(format!(
            "{rel} exists and is not the package's"
        )));
    }
    let st = crate::reshade::state(&crate::game::RealGameFs::new(game_root));
    let mut users: Vec<String> = st.proxies.clone();
    if st.asi {
        users.insert(0, crate::reshade::ASI_NAME.to_string());
    }
    let mut set_aside = Vec::new();
    for user in users {
        if user.eq_ignore_ascii_case(&rel)
            || ops
                .iter()
                .any(|o| matches!(o, Op::Remove { rel: r } if r.eq_ignore_ascii_case(&user)))
        {
            continue;
        }
        // Kept already by this part (an earlier install put the build in
        // place of it): its backup is recorded; only the file goes.
        if !part
            .replaced
            .iter()
            .any(|(r, _)| r.eq_ignore_ascii_case(&user))
        {
            let sha = crate::hash::sha256_file(&game_root.join(&user))?;
            part.replaced.push((user.clone(), sha));
            part.files.push(user.clone());
        }
        ops.push(Op::Remove { rel: user.clone() });
        set_aside.push(user);
    }
    ops.push(Op::Put {
        rel: rel.clone(),
        source: source.to_path_buf(),
        expected_replace: game_root.join(&rel).exists(),
    });
    if !ours {
        part.files.push(rel.clone());
    }
    part.changes.retain(|c| c.kind != RESHADE_BUILD_OFFERED);
    part.changes.push(AppliedChange {
        kind: RESHADE_BUILD_CHANGE.into(),
        from: set_aside.join(","),
        to: rel,
    });
    // The add-ons the package's own `ReShade.ini` turns off (NVE: "Generic
    // Depth") are turned off in the user's `ReShade.ini` too, so the build
    // runs as its authors set it up; the user's value comes back with the
    // user's ReShade (A92, A93).
    let theirs = source
        .parent()
        .map(|d| d.join(crate::reshade::INI_NAME))
        .filter(|p| p.is_file())
        .map(|p| fs::read(p).map(|b| String::from_utf8_lossy(&b).into_owned()))
        .transpose()?
        .and_then(|t| crate::reshade::ini_get(&t, "ADDON", "DisabledAddons"))
        .unwrap_or_default();
    let ini_path = game_root.join(crate::reshade::INI_NAME);
    if !theirs.trim().is_empty() && ini_path.is_file() {
        // Build on a `ReShade.ini` step already in this plan, if any.
        let planned = ops.iter().rev().find_map(|o| match o {
            Op::Put { rel, source, .. } if rel.eq_ignore_ascii_case(crate::reshade::INI_NAME) => {
                Some(source.clone())
            }
            _ => None,
        });
        let text = String::from_utf8_lossy(&fs::read(planned.as_deref().unwrap_or(&ini_path))?)
            .into_owned();
        let old = crate::reshade::ini_get(&text, "ADDON", "DisabledAddons").unwrap_or_default();
        let new = crate::reshade::merge_list(&old, &theirs);
        if !new.eq_ignore_ascii_case(&old) {
            fs::create_dir_all(work)?;
            let src = work.join("ReShade.addons.ini");
            fs::write(
                &src,
                crate::reshade::ini_set(&text, "ADDON", "DisabledAddons", &new),
            )?;
            ops.push(Op::Put {
                rel: crate::reshade::INI_NAME.into(),
                source: src,
                expected_replace: true,
            });
            part.changes.retain(|c| c.kind != RESHADE_INI_ADDONS);
            part.changes.push(AppliedChange {
                kind: RESHADE_INI_ADDONS.into(),
                from: old,
                to: new,
            });
        }
    }
    Ok(())
}

/// `ReShade.ini` with the user's `DisabledAddons` back, when this part
/// changed it: the file to write, or `None`.
fn reshade_addons_back(
    game_root: &Path,
    work: &Path,
    part: &PartRow,
) -> Result<Option<Op>, InstallError> {
    let Some(c) = part.changes.iter().find(|c| c.kind == RESHADE_INI_ADDONS) else {
        return Ok(None);
    };
    let ini_path = game_root.join(crate::reshade::INI_NAME);
    if !ini_path.is_file() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&fs::read(&ini_path)?).into_owned();
    fs::create_dir_all(work)?;
    let src = work.join("ReShade.addons-back.ini");
    fs::write(
        &src,
        crate::reshade::ini_set(&text, "ADDON", "DisabledAddons", &c.from),
    )?;
    Ok(Some(Op::Put {
        rel: crate::reshade::INI_NAME.into(),
        source: src,
        expected_replace: true,
    }))
}

/// Whether an installed mod can switch its package's ReShade build in the
/// Garage (A92): `Some(true)` in use, `Some(false)` offered, `None` not
/// there. A part installed before the build kept its own name (the build
/// in place of `ReShade.asi`) counts as offered: switching it on puts it
/// right.
pub fn reshade_build_choice(db: &Db, mod_id: &str) -> Result<Option<bool>, InstallError> {
    for p in load_parts(db, mod_id)? {
        if p.kind != "oivPackage" {
            continue;
        }
        if p.changes.iter().any(|c| c.kind == RESHADE_BUILD_CHANGE) {
            return Ok(Some(true));
        }
        let asi = crate::reshade::ASI_NAME;
        let legacy = p.replaced.iter().any(|(r, _)| r.eq_ignore_ascii_case(asi))
            && p.files.iter().any(|f| f.eq_ignore_ascii_case(asi));
        if legacy || p.changes.iter().any(|c| c.kind == RESHADE_BUILD_OFFERED) {
            return Ok(Some(false));
        }
    }
    Ok(None)
}

/// The changes of kind `kind` on every installed part: (mod id, change).
pub fn installed_changes(
    db: &Db,
    kind: &str,
) -> Result<Vec<(String, AppliedChange)>, InstallError> {
    let mut stmt = db
        .conn
        .prepare("SELECT mod_id, renames_json FROM installed_part WHERE renames_json LIKE ?1")?;
    let rows = stmt
        .query_map(params![format!("%\"{kind}\"%")], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::new();
    for (id, json) in rows {
        let changes: Vec<AppliedChange> = serde_json::from_str(&json).unwrap_or_default();
        out.extend(
            changes
                .into_iter()
                .filter(|c| c.kind == kind)
                .map(|c| (id.clone(), c)),
        );
    }
    Ok(out)
}

/// A94: `Some(true)` when the mod turns MSAA off, `Some(false)` when it
/// asks for it but the user keeps MSAA, `None` when it does not ask.
pub fn msaa_choice(db: &Db, mod_id: &str) -> Result<Option<bool>, InstallError> {
    adopt_msaa(db, mod_id)?;
    Ok(installed_changes(db, crate::game_settings::MSAA_CHANGE)?
        .into_iter()
        .find(|(id, _)| id == mod_id)
        .map(|(_, c)| c.to == crate::game_settings::OFF))
}

/// Change kind on a package part whose documents do not ask for MSAA off
/// (checked once, for packages installed before A94).
const MSAA_NOT_ASKED: &str = "msaaNotAsked";

/// A94 for a package installed before it: reads its stored copy once and
/// records whether it asks for MSAA off (as "keep": GTAForge did not change
/// MSAA for it).
fn adopt_msaa(db: &Db, mod_id: &str) -> Result<(), InstallError> {
    let Some(mut part) = load_parts(db, mod_id)?
        .into_iter()
        .find(|p| p.kind == "oivPackage")
    else {
        return Ok(());
    };
    if part
        .changes
        .iter()
        .any(|c| c.kind == crate::game_settings::MSAA_CHANGE || c.kind == MSAA_NOT_ASKED)
    {
        return Ok(());
    }
    let Some((name, store)) = store_of(db, mod_id)? else {
        return Ok(());
    };
    if !store.is_dir() {
        return Ok(());
    }
    let tree = ModTree::from_dir(mod_id, &name, &store)?;
    part.changes
        .push(match crate::game_settings::asks_msaa_off(&tree) {
            Some(document) => AppliedChange {
                kind: crate::game_settings::MSAA_CHANGE.into(),
                from: document,
                to: crate::game_settings::KEEP.into(),
            },
            None => AppliedChange {
                kind: MSAA_NOT_ASKED.into(),
                from: String::new(),
                to: String::new(),
            },
        });
    save_changes(db, mod_id, &part)
}

fn save_changes(db: &Db, mod_id: &str, p: &PartRow) -> Result<(), InstallError> {
    db.conn.execute(
        "UPDATE installed_part SET renames_json = ?3 WHERE mod_id = ?1 AND part_index = ?2",
        params![
            mod_id,
            p.index as i64,
            serde_json::to_string(&p.changes).map_err(|e| InstallError::Corrupt(e.to_string()))?,
        ],
    )?;
    Ok(())
}

/// A94: records the user's MSAA choice for an installed mod (then call
/// `game_settings::sync`). `false` when the mod does not ask for it.
pub fn set_msaa_choice(db: &Db, mod_id: &str, off: bool) -> Result<bool, InstallError> {
    adopt_msaa(db, mod_id)?;
    let mut found = false;
    for mut p in load_parts(db, mod_id)? {
        let mut hit = false;
        for c in &mut p.changes {
            if c.kind == crate::game_settings::MSAA_CHANGE {
                c.to = if off {
                    crate::game_settings::OFF
                } else {
                    crate::game_settings::KEEP
                }
                .into();
                hit = true;
            }
        }
        if hit {
            found = true;
            save_changes(db, mod_id, &p)?;
        }
    }
    Ok(found)
}

/// A switch of the ReShade build, ready to apply.
#[derive(Debug)]
pub struct PreparedReShadeSwitch {
    pub plan: Plan,
    mod_id: String,
    part: PartRow,
}

/// Plans switching an installed OIV package to its own ReShade build or
/// back to the user's (A92). `None` when it already is that way.
pub fn prepare_reshade_build(
    db: &Db,
    game_root: &Path,
    work: &Path,
    backups: &Path,
    mod_id: &str,
    use_build: bool,
) -> Result<Option<PreparedReShadeSwitch>, InstallError> {
    let current = reshade_build_choice(db, mod_id)?
        .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: no ReShade build")))?;
    if current == use_build {
        return Ok(None);
    }
    let mut part = load_parts(db, mod_id)?
        .into_iter()
        .find(|p| p.kind == "oivPackage")
        .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: no package part")))?;
    let mut ops = Vec::new();
    if use_build {
        let (name, store) = store_of(db, mod_id)?
            .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: no store")))?;
        let tree = ModTree::from_dir(mod_id, &name, &store)?;
        let source = crate::handlers::oiv::reshade_build(&tree)
            .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: build not in the store")))?;
        use_reshade_build(game_root, work, &tree.path(&source), &mut part, &mut ops)?;
    } else {
        if let Some(op) = reshade_addons_back(game_root, work, &part)? {
            ops.push(op);
        }
        part.changes.retain(|c| c.kind != RESHADE_INI_ADDONS);
        let change = part
            .changes
            .iter()
            .find(|c| c.kind == RESHADE_BUILD_CHANGE)
            .cloned()
            .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: build not in use")))?;
        ops.push(Op::Remove {
            rel: change.to.clone(),
        });
        part.files.retain(|f| !f.eq_ignore_ascii_case(&change.to));
        for user in change.from.split(',').filter(|u| !u.is_empty()) {
            let Some((_, sha)) = part
                .replaced
                .iter()
                .find(|(r, _)| r.eq_ignore_ascii_case(user))
                .cloned()
            else {
                continue;
            };
            ops.push(Op::Put {
                rel: user.to_string(),
                source: backups.join(&sha),
                expected_replace: false,
            });
            part.replaced.retain(|(r, _)| !r.eq_ignore_ascii_case(user));
            part.files.retain(|f| !f.eq_ignore_ascii_case(user));
        }
        part.changes.retain(|c| c.kind != RESHADE_BUILD_CHANGE);
        part.changes.push(AppliedChange {
            kind: RESHADE_BUILD_OFFERED.into(),
            from: String::new(),
            to: String::new(),
        });
    }
    Ok(Some(PreparedReShadeSwitch {
        plan: Plan {
            kind: "reshadeBuild".into(),
            label: format!(
                "{mod_id}: {}",
                if use_build {
                    "package ReShade build"
                } else {
                    "user's ReShade"
                }
            ),
            ops,
            data_folders: Vec::new(),
        },
        mod_id: mod_id.to_string(),
        part,
    }))
}

/// Applies a [`PreparedReShadeSwitch`] and records the part's new files.
pub fn commit_reshade_build(
    db: &Db,
    apply: impl FnOnce(&Plan) -> Result<String, JournalError>,
    p: PreparedReShadeSwitch,
) -> Result<String, InstallError> {
    let tx = apply(&p.plan)?;
    let bad = |e: serde_json::Error| InstallError::Corrupt(e.to_string());
    db.conn.execute(
        "UPDATE installed_part SET files_json = ?3, replaced_json = ?4, renames_json = ?5
         WHERE mod_id = ?1 AND part_index = ?2",
        params![
            p.mod_id,
            p.part.index as i64,
            serde_json::to_string(&p.part.files).map_err(bad)?,
            serde_json::to_string(&p.part.replaced).map_err(bad)?,
            serde_json::to_string(&p.part.changes).map_err(bad)?,
        ],
    )?;
    Ok(tx)
}

/// The ReShade presets an installed OIV package put in the game folder
/// and the one ReShade uses now (A135). `None` for a mod without presets.
pub fn reshade_presets(
    db: &Db,
    game_root: &Path,
    mod_id: &str,
) -> Result<Option<(Vec<String>, String)>, InstallError> {
    let Some(part) = load_parts(db, mod_id)?
        .into_iter()
        .find(|p| p.kind == "oivPackage")
    else {
        return Ok(None);
    };
    let options: Vec<String> = part
        .files
        .iter()
        .filter(|f| !f.contains('/') && f.to_ascii_lowercase().ends_with(".ini"))
        .filter(|f| {
            fs::read(game_root.join(f.as_str()))
                .is_ok_and(|b| crate::reshade::is_preset(&String::from_utf8_lossy(&b)))
        })
        .cloned()
        .collect();
    if options.is_empty() {
        return Ok(None);
    }
    let ini = fs::read(game_root.join(crate::reshade::INI_NAME)).unwrap_or_default();
    let now = crate::reshade::preset_path(&String::from_utf8_lossy(&ini)).unwrap_or_default();
    let name = crate::reshade::preset_file_name(&now);
    let current = options
        .iter()
        .find(|o| o.eq_ignore_ascii_case(name))
        .cloned()
        .unwrap_or_default();
    Ok(Some((options, current)))
}

/// Plans making `preset` (one of the package's presets, or "" for the
/// preset ReShade had before the mod) ReShade's preset (A135), through the
/// journal; the first value is kept so removal puts it back.
pub fn prepare_reshade_preset(
    db: &Db,
    game_root: &Path,
    work: &Path,
    mod_id: &str,
    preset: &str,
) -> Result<Option<PreparedReShadeSwitch>, InstallError> {
    use crate::reshade::{INI_NAME, PRESET_CHANGE};
    let (options, current) = reshade_presets(db, game_root, mod_id)?
        .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: no presets")))?;
    if !preset.is_empty() && !options.iter().any(|o| o == preset) {
        return Err(InstallError::Corrupt(format!(
            "{mod_id}: {preset} not its preset"
        )));
    }
    let ini_path = game_root.join(INI_NAME);
    if !ini_path.is_file() || current == preset {
        return Ok(None);
    }
    let mut part = load_parts(db, mod_id)?
        .into_iter()
        .find(|p| p.kind == "oivPackage")
        .ok_or_else(|| InstallError::Corrupt(format!("{mod_id}: no package part")))?;
    let text = String::from_utf8_lossy(&fs::read(&ini_path)?).into_owned();
    let before = part
        .changes
        .iter()
        .find(|c| c.kind == PRESET_CHANGE)
        .map(|c| c.from.clone())
        .unwrap_or_else(|| crate::reshade::preset_path(&text).unwrap_or_default());
    part.changes.retain(|c| c.kind != PRESET_CHANGE);
    let value = if preset.is_empty() {
        if before.is_empty() {
            crate::reshade::DEFAULT_PRESET.to_string()
        } else {
            before.clone()
        }
    } else {
        part.changes.push(AppliedChange {
            kind: PRESET_CHANGE.into(),
            from: before.clone(),
            to: format!(".\\{preset}"),
        });
        format!(".\\{preset}")
    };
    fs::create_dir_all(work)?;
    let src = work.join(INI_NAME);
    fs::write(&src, crate::reshade::set_preset_path(&text, &value))?;
    Ok(Some(PreparedReShadeSwitch {
        plan: Plan {
            kind: "reshadePreset".into(),
            label: format!("{mod_id}: ReShade preset {value}"),
            ops: vec![Op::Put {
                rel: INI_NAME.into(),
                source: src,
                expected_replace: true,
            }],
            data_folders: Vec::new(),
        },
        mod_id: mod_id.to_string(),
        part,
    }))
}

fn loose_install_xml(name: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<EasyInstall>\n  <Name>{name} (GTAForge)</Name>\n  <Author>GTAForge</Author>\n  <Version>1</Version>\n  <Addons>\n    <Addon name=\"{name}\">\n      <StreamingFiles>stream</StreamingFiles>\n      <DataFiles>data</DataFiles>\n    </Addon>\n  </Addons>\n</EasyInstall>\n"
    )
}

/// Applies a prepared batch through the journal and records it.
pub fn commit_install(
    db: &Db,
    journal: &Journal<'_>,
    game_root: &Path,
    p: PreparedInstall,
) -> Result<String, InstallError> {
    commit_install_with(db, |plan| journal.apply(game_root, plan), p)
}

/// [`commit_install`] with the journal call supplied (fault-injection
/// tests). Nothing is recorded when the journal fails; it has rolled back.
pub fn commit_install_with(
    db: &Db,
    apply: impl FnOnce(&Plan) -> Result<String, JournalError>,
    p: PreparedInstall,
) -> Result<String, InstallError> {
    let tx = apply(&p.plan).inspect_err(|_| {
        if let Some(u) = &p.gameconfig {
            u.discard();
        }
    })?;
    let now = now_unix();
    let t = db.conn.unchecked_transaction()?;
    for rel in &p.restored {
        crate::kept_settings::forget(&t, rel)?;
    }
    for pack in &p.packs {
        t.execute(
            "INSERT INTO gf_pack (name, folder) VALUES (?1, ?2)",
            params![pack, pack_folder(pack)],
        )?;
    }
    for m in &p.mods {
        t.execute(
            "INSERT INTO installed_mod (id, name, store_dir, tx_id, installed_at, display_name, size_bytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![m.id, m.name, m.store_dir.to_string_lossy(), tx, now, m.display_name, m.size_bytes as i64],
        )?;
        for part in &m.parts {
            t.execute(
                "INSERT INTO installed_part (mod_id, part_index, title, detail_json, renames_json, car_key, pack, folder, files_json, kind, replaced_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    m.id,
                    part.index as i64,
                    part.title,
                    serde_json::to_string(&part.detail).map_err(|e| InstallError::Corrupt(e.to_string()))?,
                    serde_json::to_string(&part.changes).map_err(|e| InstallError::Corrupt(e.to_string()))?,
                    part.car_key,
                    part.pack,
                    part.folder,
                    serde_json::to_string(&part.files).map_err(|e| InstallError::Corrupt(e.to_string()))?,
                    part.kind,
                    serde_json::to_string(&part.replaced).map_err(|e| InstallError::Corrupt(e.to_string()))?,
                ],
            )?;
            if let Some(r) = &part.replace {
                t.execute(
                    "INSERT INTO replace_part (mod_id, part_index, category, model, folder, targets_json, priority)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        m.id,
                        part.index as i64,
                        r.category,
                        r.model,
                        part.folder.as_deref().unwrap_or_default(),
                        serde_json::to_string(&r.targets).map_err(|e| InstallError::Corrupt(e.to_string()))?,
                        r.priority,
                    ],
                )?;
            }
        }
        for rel in &m.shared {
            t.execute(
                "INSERT OR IGNORE INTO shared_file (rel, mod_id) VALUES (?1, ?2)",
                params![rel, m.id],
            )?;
        }
        adopt_shared(&t, &m.shared)?;
    }
    t.commit()?;
    let _ = fs::remove_dir_all(&p.work);
    if let Some(u) = &p.gameconfig {
        crate::gameconfig::commit_upkeep(db, &tx, u)
            .map_err(|e| InstallError::Gameconfig(e.to_string()))?;
    }
    Ok(tx)
}

/// Files in `rels` that an installed part lists as its own (irrKlang mapped
/// by hand, A104) become shared files of that mod instead: the part no
/// longer lists them, so they go only with their last user.
fn adopt_shared(conn: &rusqlite::Connection, rels: &[String]) -> Result<(), InstallError> {
    if rels.is_empty() {
        return Ok(());
    }
    let rows: Vec<(String, i64, String)> = conn
        .prepare("SELECT mod_id, part_index, files_json FROM installed_part")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (mod_id, index, json) in rows {
        let files: Vec<String> =
            serde_json::from_str(&json).map_err(|e| InstallError::Corrupt(e.to_string()))?;
        let (gone, keep): (Vec<String>, Vec<String>) = files
            .into_iter()
            .partition(|f| rels.iter().any(|r| r.eq_ignore_ascii_case(f)));
        if gone.is_empty() {
            continue;
        }
        conn.execute(
            "UPDATE installed_part SET files_json = ?3 WHERE mod_id = ?1 AND part_index = ?2",
            params![
                mod_id,
                index,
                serde_json::to_string(&keep).map_err(|e| InstallError::Corrupt(e.to_string()))?
            ],
        )?;
        for rel in gone {
            conn.execute(
                "INSERT OR IGNORE INTO shared_file (rel, mod_id) VALUES (?1, ?2)",
                params![rel, mod_id],
            )?;
        }
    }
    Ok(())
}

/// Links irrKlang copies already in the game folder to the shared record
/// (A104, run at start): files installed as a mod's own become shared,
/// and every installed mod whose store has irrKlang uses all of them.
/// Changes only the database. Returns how many records it added.
pub fn link_irrklang(db: &Db) -> Result<usize, InstallError> {
    use crate::handlers::script::irrklang_target;
    let all: Vec<String> = written_files(db)?
        .into_keys()
        .filter(|r| {
            irrklang_target(r)
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case(r))
        })
        .collect();
    if all.is_empty() {
        return Ok(0);
    }
    let before: i64 = db
        .conn
        .query_row("SELECT count(*) FROM shared_file", [], |r| r.get(0))?;
    let t = db.conn.unchecked_transaction()?;
    adopt_shared(&t, &all)?;
    // The stored spelling of each file.
    let rels: Vec<String> = t
        .prepare("SELECT DISTINCT rel FROM shared_file")?
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|r| all.contains(&r.to_ascii_lowercase()))
        .collect();
    for m in installed(db)? {
        let Some((_, store)) = store_of(db, &m.id)? else {
            continue;
        };
        if !has_file_named(
            &store,
            &format!("{}.dll", crate::handlers::script::IRRKLANG),
        ) {
            continue;
        }
        for rel in &rels {
            t.execute(
                "INSERT OR IGNORE INTO shared_file (rel, mod_id) VALUES (?1, ?2)",
                params![rel, m.id],
            )?;
        }
    }
    t.commit()?;
    let after: i64 = db
        .conn
        .query_row("SELECT count(*) FROM shared_file", [], |r| r.get(0))?;
    Ok(usize::try_from(after - before).unwrap_or(0))
}

/// Whether a folder has a file of this name (any case) anywhere below it.
fn has_file_named(dir: &Path, name: &str) -> bool {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(e.path()),
                Ok(t)
                    if t.is_file()
                        && e.file_name().to_string_lossy().eq_ignore_ascii_case(name) =>
                {
                    return true;
                }
                _ => {}
            }
        }
    }
    false
}

/// An installed mod, for the Installed screen.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledMod {
    pub id: String,
    /// Archive / folder name as dropped.
    pub name: String,
    /// "Make Model" from the mod's text, if readable (A28).
    pub display_name: Option<String>,
    pub size_bytes: u64,
    pub installed_at: i64,
    pub parts: Vec<InstalledPart>,
    /// Installed mods that stop working without this one (a Map Editor /
    /// Menyoo placement needs that tool): ids, for a warning before
    /// removing or disabling it (M4 close).
    #[serde(default)]
    pub needed_by: Vec<String>,
    /// Installed mods that use this library; the file stays for them.
    #[serde(default)]
    pub used_by: Vec<String>,
    /// Shared libraries this mod uses, with the other mods using them.
    #[serde(default)]
    pub libraries: Vec<SharedLibrary>,
    /// Add-on ped outfits the user left unticked, by the name the report
    /// showed, for the Garage's details (owner, M6).
    #[serde(default)]
    pub peds_left_out: Vec<String>,
    /// Parts the install left out on purpose, with the reason the report
    /// gave: shown in the Garage's details only (owner, 2026-12-18).
    #[serde(default)]
    pub parts_left_out: Vec<PartLeftOut>,
}

/// One part left out at install ([`PART_LEFT_PREFIX`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartLeftOut {
    pub title: String,
    pub reason: crate::engine::Note,
}

/// Stored per mod at install: a part left out on purpose
/// (`part-left:<title>` → JSON [`PartLeftOut`]).
pub const PART_LEFT_PREFIX: &str = "part-left:";

/// Stored per mod at install: an add-on ped outfit left unticked, with the
/// name the report showed (`ped-left:<model>` → label; not a handler
/// answer, so it has no `variant:` prefix).
pub const PED_LEFT_PREFIX: &str = "ped-left:";

/// A shared library an installed mod uses (irrKlang, LemonUI, …).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedLibrary {
    /// `irrKlang`, or the DLL's file name without `.dll`.
    pub name: String,
    /// Ids of the other installed mods that use it.
    pub with: Vec<String>,
}

/// The library a shared file belongs to: irrKlang's plugins are irrKlang.
fn library_of(rel: &str) -> String {
    if crate::handlers::script::irrklang_target(rel).is_some() {
        return "irrKlang".into();
    }
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.rsplit_once('.').map_or(name, |(s, _)| s).to_string()
}

/// The shared libraries of `id`, from its `shared` files.
fn libraries_of(db: &Db, id: &str, shared: &[String]) -> Result<Vec<SharedLibrary>, InstallError> {
    let mut out: Vec<SharedLibrary> = Vec::new();
    let mut stmt = db.conn.prepare(
        "SELECT DISTINCT mod_id FROM shared_file WHERE rel = ?1 AND mod_id <> ?2 ORDER BY mod_id",
    )?;
    for rel in shared {
        let name = library_of(rel);
        let i = match out.iter().position(|l| l.name == name) {
            Some(i) => i,
            None => {
                out.push(SharedLibrary {
                    name,
                    with: Vec::new(),
                });
                out.len() - 1
            }
        };
        for u in stmt.query_map(params![rel, id], |r| r.get::<_, String>(0))? {
            let u = u?;
            if !out[i].with.contains(&u) {
                out[i].with.push(u);
            }
        }
    }
    Ok(out)
}

/// The tool a placement part needs: `(part kind, the tool's file)`.
const PLACEMENT_TOOLS: &[(&str, &str)] = &[
    ("mapEditorPlacement", "scripts/mapeditor.dll"),
    ("menyooPlacement", "menyoo.asi"),
];

/// Fills `needed_by` and `used_by` of every mod of `list` (installed mods).
fn link_dependents(db: &Db, list: &mut [InstalledMod]) -> Result<(), InstallError> {
    for (kind, tool) in PLACEMENT_TOOLS {
        let Some(provider) = list.iter().position(|m| {
            m.parts.iter().any(|p| {
                p.kind != "scriptLibrary" && p.files.iter().any(|f| f.eq_ignore_ascii_case(tool))
            })
        }) else {
            continue;
        };
        let users: Vec<String> = list
            .iter()
            .filter(|m| m.parts.iter().any(|p| p.kind == *kind))
            .map(|m| m.id.clone())
            .collect();
        for u in users {
            if u != list[provider].id && !list[provider].needed_by.contains(&u) {
                list[provider].needed_by.push(u);
            }
        }
    }
    for m in list.iter_mut() {
        let Some(lib) = m.parts.iter().find(|p| p.kind == "scriptLibrary") else {
            continue;
        };
        let mut stmt = db
            .conn
            .prepare("SELECT DISTINCT mod_id FROM shared_file WHERE rel = ?1 AND mod_id <> ?2 ORDER BY mod_id")?;
        for rel in &lib.files {
            for u in stmt.query_map(params![rel, m.id], |r| r.get::<_, String>(0))? {
                let u = u?;
                if !m.used_by.contains(&u) {
                    m.used_by.push(u);
                }
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPart {
    pub title: String,
    /// Model names as installed (after any rename).
    pub models: Vec<String>,
    /// The mod's own name of each model when GTAForge renamed it (same order).
    pub renamed_from: Vec<Option<String>>,
    /// `vehicleClass` of each model (same order), e.g. `VC_SPORT`.
    pub classes: Vec<String>,
    /// Merged pack name, or `None` for a separate folder (A19).
    pub pack: Option<String>,
    /// Game-relative folder the part lives in.
    pub folder: String,
    /// `vehicle`, `manual`, `scriptAsi`, `scriptDotNet`, `scriptLibrary`.
    pub kind: String,
    /// Game files of the part (separate folders, scripts, libraries).
    pub files: Vec<String>,
    /// For a library part: how many other installed mods use its files.
    pub shared_users: u32,
    /// Files installed with the compatibility patch (A42).
    #[serde(default)]
    pub compat_patched: Vec<String>,
    /// sha256 of their originals (GTAForge's stored copies).
    #[serde(default)]
    pub patched_originals: Vec<String>,
    /// Spawn names of an add-on ped part (A105).
    #[serde(default)]
    pub peds: Vec<String>,
    /// What that ped is (its outfit folder's name), if known.
    #[serde(default)]
    pub ped_label: Option<String>,
    /// Spawn names of an add-on weapon part (M6).
    #[serde(default)]
    pub weapons: Vec<String>,
}

fn load_parts(db: &Db, mod_id: &str) -> Result<Vec<PartRow>, InstallError> {
    let mut stmt = db.conn.prepare(
        "SELECT part_index, title, detail_json, renames_json, car_key, pack, folder, files_json, kind, replaced_json
         FROM installed_part WHERE mod_id = ?1 ORDER BY part_index",
    )?;
    let rows = stmt.query_map(params![mod_id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, Option<String>>(4)?,
            r.get::<_, Option<String>>(5)?,
            r.get::<_, Option<String>>(6)?,
            r.get::<_, String>(7)?,
            r.get::<_, String>(8)?,
            r.get::<_, String>(9)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (index, title, detail, changes, car_key, pack, folder, files, kind, replaced) = row?;
        let bad = |e: serde_json::Error| InstallError::Corrupt(e.to_string());
        out.push(PartRow {
            index: index as usize,
            title,
            detail: serde_json::from_str(&detail).map_err(bad)?,
            changes: serde_json::from_str(&changes).map_err(bad)?,
            car_key,
            pack,
            folder,
            files: serde_json::from_str(&files).map_err(bad)?,
            kind,
            replaced: serde_json::from_str(&replaced).map_err(bad)?,
            replace: None,
        });
    }
    Ok(out)
}

/// Installed mods other than `mod_id` that use one of `rels`.
fn other_users(db: &Db, mod_id: &str, rels: &[String]) -> Result<u32, InstallError> {
    let mut users = BTreeSet::new();
    let mut stmt = db
        .conn
        .prepare("SELECT mod_id FROM shared_file WHERE rel = ?1 AND mod_id <> ?2")?;
    for rel in rels {
        for u in stmt.query_map(params![rel, mod_id], |r| r.get::<_, String>(0))? {
            users.insert(u?);
        }
    }
    Ok(users.len() as u32)
}

/// Shared library files `mod_id` uses.
fn shared_of(db: &Db, mod_id: &str) -> Result<Vec<String>, InstallError> {
    let mut stmt = db
        .conn
        .prepare("SELECT rel FROM shared_file WHERE mod_id = ?1 ORDER BY rel")?;
    let rows = stmt
        .query_map(params![mod_id], |r| r.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(rows)
}

/// Every game file GTAForge wrote for an installed mod (lower case) and
/// the name of that mod; shared library files are marked as such.
pub fn written_files(db: &Db) -> Result<BTreeMap<String, (String, bool)>, InstallError> {
    let mut out = BTreeMap::new();
    let mut stmt = db.conn.prepare(
        "SELECT m.name, p.files_json, p.pack FROM installed_part p JOIN installed_mod m ON m.id = p.mod_id",
    )?;
    let rows: Vec<(String, String, Option<String>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (name, files, pack) in rows {
        let files: Vec<String> =
            serde_json::from_str(&files).map_err(|e| InstallError::Corrupt(e.to_string()))?;
        for f in files {
            out.insert(f.to_ascii_lowercase(), (name.clone(), false));
        }
        if let Some(pack) = pack {
            let folder = pack_folder(&pack);
            for f in ["dlc.rpf", "install.xml"] {
                out.insert(
                    format!("{folder}/{f}").to_ascii_lowercase(),
                    (name.clone(), false),
                );
            }
        }
    }
    let mut stmt = db.conn.prepare(
        "SELECT s.rel, m.name FROM shared_file s JOIN installed_mod m ON m.id = s.mod_id",
    )?;
    let rows: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (rel, name) in rows {
        out.entry(rel.to_ascii_lowercase()).or_insert((name, true));
    }
    Ok(out)
}

/// Library files GTAForge provides, by assembly name (lower case): the ones
/// it wrote for installed mods and the ones this batch will write.
/// .NET assembly version of a file, if it is one.
pub fn assembly_version(p: &Path) -> Option<[u16; 4]> {
    crate::pe_facts::read(p)
        .ok()
        .and_then(|x| x.dotnet?.assembly.map(|a| a.version))
}

/// For every shared library target (lower case) the batch brings, the copy
/// with the highest assembly version.
pub fn newest_libraries(batch: &[BatchMod]) -> BTreeMap<String, PathBuf> {
    let mut best: BTreeMap<String, (Option<[u16; 4]>, PathBuf)> = BTreeMap::new();
    for m in batch {
        for c in &m.analysis.claims {
            let PartDetail::Script(sd) = &c.detail else {
                continue;
            };
            if c.kind != crate::engine::PartKind::ScriptLibrary || c.blocker.is_some() {
                continue;
            }
            for f in sd
                .files
                .iter()
                .filter(|f| f.rel.to_ascii_lowercase().ends_with(".dll"))
            {
                let path = m.tree.path(&f.rel);
                let v = assembly_version(&path);
                let key = f.target.to_ascii_lowercase();
                if best.get(&key).is_none_or(|(bv, _)| v > *bv) {
                    best.insert(key, (v, path));
                }
            }
        }
    }
    best.into_iter().map(|(k, (_, p))| (k, p)).collect()
}

fn library_files(
    db: &Db,
    game_root: &Path,
    batch: &[BatchMod],
) -> Result<BTreeMap<String, String>, InstallError> {
    let stem = |rel: &str| {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        name.rsplit_once('.')
            .map_or(name, |(s, _)| s)
            .to_ascii_lowercase()
    };
    let mut out = BTreeMap::new();
    for (rel, (_, shared)) in written_files(db)? {
        if shared {
            // `written_files` keys are lower case; find the stored spelling.
            let real: Option<String> = db
                .conn
                .query_row(
                    "SELECT rel FROM shared_file WHERE lower(rel) = ?1 LIMIT 1",
                    params![rel],
                    |r| r.get(0),
                )
                .ok();
            out.insert(stem(&rel), real.unwrap_or(rel));
        }
    }
    for m in batch {
        for c in &m.analysis.claims {
            let PartDetail::Script(sd) = &c.detail else {
                continue;
            };
            if c.kind != crate::engine::PartKind::ScriptLibrary
                || c.blocker.is_some()
                || c.question.is_some()
            {
                continue;
            }
            for f in &sd.files {
                let foreign = game_root.join(&f.target).is_file()
                    && !out
                        .values()
                        .any(|r: &String| r.eq_ignore_ascii_case(&f.target));
                if f.target.to_ascii_lowercase().ends_with(".dll") && !foreign {
                    out.insert(stem(&f.target), f.target.clone());
                }
            }
        }
    }
    Ok(out)
}

/// Plans one script part (M3 3.5): its files go to their targets; a file
/// that exists and that GTAForge did not write is replaced only when the
/// user said so (`foreign_replace`), and its original is remembered for the
/// removal. Library files are shared: written once, every user recorded,
/// our older copy replaced by a newer one, a foreign copy left alone.
#[allow(clippy::too_many_arguments)]
fn plan_script_part(
    db: &Db,
    game_root: &Path,
    tree: &ModTree,
    index: usize,
    claim: &crate::engine::Claim,
    sd: &crate::handlers::script::ScriptDetail,
    ops: &mut Vec<Op>,
    targets: &mut BTreeSet<String>,
    batch_shared: &mut BTreeSet<String>,
    newest: &BTreeMap<String, PathBuf>,
    mod_shared: &mut Vec<String>,
    libs: &BTreeMap<String, String>,
    data_folders: &mut Vec<String>,
    work: &Path,
    restored: &mut Vec<String>,
) -> Result<Option<PartRow>, InstallError> {
    for f in &sd.data_folders {
        if !data_folders.iter().any(|d| d.eq_ignore_ascii_case(f)) {
            data_folders.push(f.clone());
        }
    }
    make_empty_dirs(game_root, tree, &sd.files, ops);
    use crate::engine::PartKind;
    let kind = match claim.kind {
        PartKind::ScriptAsi => "scriptAsi",
        PartKind::ScriptDotNet => "scriptDotNet",
        PartKind::ScriptLibrary => "scriptLibrary",
        PartKind::VehicleAddon => "vehicle",
        PartKind::MapAddon => "map",
        PartKind::PedAddon => "ped",
        PartKind::WeaponAddon => "weapon",
        PartKind::SoundAddon => "sound",
        PartKind::MenyooPlacement => "menyooPlacement",
        PartKind::MapEditorPlacement => "mapEditorPlacement",
        PartKind::Replace => "replace",
        PartKind::ReShadePreset => "reshadePreset",
        PartKind::OivPackage => "oivPackage",
        PartKind::RagePlugin => "ragePlugin",
    };
    let library = claim.kind == PartKind::ScriptLibrary;
    // A137: an update of another installed mod's file replaces it the same
    // way (backed up, put back when this mod goes).
    let replace = claim
        .evidence
        .iter()
        .any(|n| n.code == "foreign_replace" || n.code == "update_of");
    let written = written_files(db)?;
    let mut part = PartRow::new(index, &claim.title, kind);
    let shared_before = mod_shared.len();
    // A script that needs a library GTAForge provides is one of its users.
    for l in &sd.libraries {
        if let Some(rel) = libs.get(&l.name.to_ascii_lowercase())
            && !mod_shared.contains(rel)
        {
            mod_shared.push(rel.clone());
        }
        // irrKlang's plugins are used with it (A104).
        if l.name
            .eq_ignore_ascii_case(crate::handlers::script::IRRKLANG)
        {
            for (stem, rel) in libs {
                if stem.starts_with("ikp") && !mod_shared.contains(rel) {
                    mod_shared.push(rel.clone());
                }
            }
        }
    }
    let shared_needed = mod_shared.len();
    for f in &sd.files {
        let dest = crate::policy::rel_path(&f.target)
            .map_err(|e| InstallError::Corrupt(e.to_string()))?
            .as_str()
            .to_string();
        if let Some((first, _)) = dest.split_once('/')
            && !first.eq_ignore_ascii_case("scripts")
            && !(sd.runtime == crate::handlers::script::ScriptRuntime::RagePluginHook
                && crate::policy::RAGE_DIRS.contains(&first.to_ascii_lowercase().as_str()))
            && !sd
                .data_folders
                .iter()
                .any(|d| d.eq_ignore_ascii_case(first))
        {
            return Err(InstallError::Corrupt(format!(
                "{dest}: outside the script's places"
            )));
        }
        let lower = dest.to_ascii_lowercase();
        let path = game_root.join(&dest);
        let exists = path.is_file();
        if library && f.rel.to_ascii_lowercase().ends_with(".dll") {
            // A copy another mod of GTAForge installed as its own file
            // (irrKlang mapped by hand) becomes shared at commit (A104).
            let ours = written.get(&lower).is_some_and(|(_, shared)| *shared)
                || (crate::handlers::script::irrklang_target(&dest).is_some()
                    && written.contains_key(&lower));
            if exists && !ours {
                // Someone else's copy: never touched, never removed.
                continue;
            }
            mod_shared.push(dest.clone());
            let source = newest
                .get(&lower)
                .cloned()
                .unwrap_or_else(|| tree.path(&f.rel));
            if !batch_shared.insert(lower) {
                continue;
            }
            if !exists || assembly_version(&source) > assembly_version(&path) {
                ops.push(Op::Put {
                    rel: dest,
                    source,
                    expected_replace: exists,
                });
            }
            continue;
        }
        if !targets.insert(lower) {
            return Err(InstallError::MapClash(dest));
        }
        if exists {
            if !replace {
                return Err(InstallError::Corrupt(format!(
                    "{dest} exists and was not to be replaced"
                )));
            }
            let sha = crate::hash::sha256_file(&path)?;
            part.replaced.push((dest.clone(), sha));
        }
        let patched = sd
            .compat_patch
            .iter()
            .find(|p| p.rel == f.rel && p.state == crate::compat_patch::PatchState::On);
        let source = match patched {
            // A42: the patched copy goes in; the store keeps the original.
            Some(p) => {
                let name = dest.rsplit('/').next().unwrap_or(&dest);
                let out = work.join("compat").join(&tree.id).join(name);
                crate::compat_patch::write_patched(
                    tree,
                    &f.rel,
                    &out,
                    &crate::compat_patch::moves_for(game_root),
                )
                .map_err(InstallError::Corrupt)?;
                part.changes.push(AppliedChange {
                    kind: crate::compat_patch::CHANGE.into(),
                    from: dest.clone(),
                    to: p.sha256.clone(),
                });
                out
            }
            None => settings_source(db, work, tree.path(&f.rel), &dest, restored)?,
        };
        ops.push(Op::Put {
            rel: dest.clone(),
            source,
            expected_replace: exists,
        });
        part.files.push(dest);
    }
    if part.files.is_empty() && mod_shared.len() == shared_needed {
        mod_shared.truncate(shared_before);
        return Ok(None);
    }
    let all_scripts = part
        .files
        .iter()
        .chain(mod_shared.iter())
        .all(|f| f.starts_with("scripts/"));
    part.folder = Some(if all_scripts { "scripts" } else { "." }.into());
    Ok(Some(part))
}

/// All installed mods, newest first.
pub fn installed(db: &Db) -> Result<Vec<InstalledMod>, InstallError> {
    let mut stmt = db.conn.prepare(
        "SELECT id, name, installed_at, display_name, size_bytes FROM installed_mod ORDER BY installed_at DESC, name",
    )?;
    let mods: Vec<(String, String, i64, Option<String>, i64)> = stmt
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    for (id, name, installed_at, display_name, size_bytes) in mods {
        let shared = shared_of(db, &id)?;
        let id_for_libs = id.clone();
        let parts = load_parts(db, &id)?
            .into_iter()
            .map(|p| InstalledPart {
                title: p.title,
                models: p
                    .detail
                    .models
                    .iter()
                    .map(|m| {
                        p.changes
                            .iter()
                            .find(|c| {
                                c.kind == "rename" && c.from.eq_ignore_ascii_case(&m.model_name)
                            })
                            .map_or_else(|| m.model_name.clone(), |c| c.to.clone())
                    })
                    .collect(),
                renamed_from: p
                    .detail
                    .models
                    .iter()
                    .map(|m| {
                        p.changes
                            .iter()
                            .any(|c| {
                                c.kind == "rename" && c.from.eq_ignore_ascii_case(&m.model_name)
                            })
                            .then(|| m.model_name.clone())
                    })
                    .collect(),
                classes: p
                    .detail
                    .models
                    .iter()
                    .map(|m| m.vehicle_class.clone())
                    .collect(),
                folder: p
                    .folder
                    .clone()
                    .or_else(|| p.pack.as_deref().map(pack_folder))
                    .unwrap_or_default(),
                pack: p.pack,
                shared_users: if p.kind == "scriptLibrary" {
                    other_users(db, &id, &shared).unwrap_or(0)
                } else {
                    0
                },
                files: if p.kind == "scriptLibrary" {
                    shared.clone()
                } else {
                    p.files
                },
                compat_patched: p
                    .changes
                    .iter()
                    .filter(|c| c.kind == crate::compat_patch::CHANGE)
                    .map(|c| c.from.clone())
                    .collect(),
                patched_originals: p
                    .changes
                    .iter()
                    .filter(|c| c.kind == crate::compat_patch::CHANGE)
                    .map(|c| c.to.clone())
                    .collect(),
                peds: p.detail.peds.clone(),
                ped_label: p.detail.ped_label.clone(),
                weapons: p.detail.weapons.clone(),
                kind: p.kind,
            })
            .collect();
        out.push(InstalledMod {
            id,
            name,
            display_name,
            size_bytes: size_bytes.max(0) as u64,
            installed_at,
            parts,
            needed_by: Vec::new(),
            used_by: Vec::new(),
            libraries: libraries_of(db, &id_for_libs, &shared)?,
            peds_left_out: crate::answers::load(db, &id_for_libs)?
                .into_iter()
                .filter(|(k, _)| k.starts_with(PED_LEFT_PREFIX))
                .map(|(_, label)| label)
                .collect(),
            parts_left_out: crate::answers::load(db, &id_for_libs)?
                .into_iter()
                .filter(|(k, _)| k.starts_with(PART_LEFT_PREFIX))
                .filter_map(|(_, v)| serde_json::from_str(&v).ok())
                .collect(),
        });
    }
    link_dependents(db, &mut out)?;
    Ok(out)
}

/// Fills in the display name and size of a mod installed before they were
/// recorded (v3); `None` keeps the stored value.
pub fn set_presentation(
    db: &Db,
    mod_id: &str,
    display_name: Option<&str>,
    size_bytes: u64,
) -> Result<(), InstallError> {
    db.conn.execute(
        "UPDATE installed_mod SET display_name = COALESCE(?2, display_name), size_bytes = ?3 WHERE id = ?1",
        params![mod_id, display_name, size_bytes as i64],
    )?;
    Ok(())
}

/// Sets the name shown for an installed or disabled mod (a disabled mod
/// keeps it in its snapshot). Used once to correct names given before the
/// several-packages rule (A112).
pub fn set_display_name(db: &Db, mod_id: &str, display_name: &str) -> Result<(), InstallError> {
    db.conn.execute(
        "UPDATE installed_mod SET display_name = ?2 WHERE id = ?1",
        params![mod_id, display_name],
    )?;
    let snap: Option<String> = db
        .conn
        .query_row(
            "SELECT snapshot_json FROM disabled_mod WHERE id = ?1",
            params![mod_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(snap) = snap {
        let mut v: serde_json::Value =
            serde_json::from_str(&snap).map_err(|e| InstallError::Corrupt(e.to_string()))?;
        if let Some(o) = v.as_object_mut() {
            o.insert("displayName".into(), display_name.into());
        }
        db.conn.execute(
            "UPDATE disabled_mod SET snapshot_json = ?2 WHERE id = ?1",
            params![mod_id, v.to_string()],
        )?;
    }
    Ok(())
}

/// Every installed and disabled mod with its stored copy:
/// `(id, name, store dir)`.
pub fn stored_mods(db: &Db) -> Result<Vec<(String, String, PathBuf)>, InstallError> {
    let mut stmt = db.conn.prepare(
        "SELECT id, name, store_dir FROM installed_mod
         UNION ALL SELECT id, name, store_dir FROM disabled_mod",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                PathBuf::from(r.get::<_, String>(2)?),
            ))
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// The stored copy of an installed mod: `(name, store dir)`.
pub fn store_of(db: &Db, mod_id: &str) -> Result<Option<(String, PathBuf)>, InstallError> {
    Ok(db
        .conn
        .query_row(
            "SELECT name, store_dir FROM installed_mod WHERE id = ?1",
            params![mod_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    PathBuf::from(r.get::<_, String>(1)?),
                ))
            },
        )
        .ok())
}

/// The installed part of a mod's package (`.oiv`).
#[derive(Debug, Clone)]
pub struct OivInstalled {
    title: String,
    files: Vec<String>,
}

pub fn oiv_installed(db: &Db, mod_id: &str) -> Result<Option<OivInstalled>, InstallError> {
    let part = load_parts(db, mod_id)?
        .into_iter()
        .find(|p| p.kind == "oivPackage");
    Ok(part.map(|p| OivInstalled {
        title: p.title,
        files: p.files,
    }))
}

impl OivInstalled {
    /// What the package left out at install, with the reasons: read from the
    /// mod's stored copy (slow, so without the database).
    pub fn left_out(&self, tree: &ModTree) -> Vec<crate::oiv::Skipped> {
        let pkgs: Vec<crate::oiv::Package> = tree
            .oiv_dirs()
            .iter()
            .filter_map(|d| crate::oiv::read(tree, d))
            .collect();
        let Some(pkg) = pkgs
            .iter()
            .find(|p| p.title == self.title)
            .or_else(|| pkgs.first())
        else {
            return Vec::new();
        };
        let mut out = pkg.skipped.clone();
        // A movie the user ticked in is among the part's files.
        let name_of = |p: &str| p.rsplit('/').next().unwrap_or(p).to_ascii_lowercase();
        let taken: BTreeSet<String> = self.files.iter().map(|f| name_of(f)).collect();
        for m in &pkg.movies {
            if !taken.contains(&name_of(&m.shown)) {
                out.push(crate::oiv::Skipped {
                    code: "oiv_movie_left_out".into(),
                    what: m.shown.clone(),
                });
            }
        }
        out
    }
}

/// Names and ids of everything installed, for conflict checks.
pub fn installed_index(db: &Db) -> Result<crate::conflicts::InstalledIndex, InstallError> {
    installed_index_except(db, &[])
}

/// [`installed_index`] without the mods in `skip`: a mod installed again
/// replaces its own old copy (that copy leaves once the new one is in), so
/// its own names are no conflict and no rename is offered (owner test
/// 2026-12-20: SFPD Pack dropped again showed "10 conflicts" with itself).
pub fn installed_index_except(
    db: &Db,
    skip: &[String],
) -> Result<crate::conflicts::InstalledIndex, InstallError> {
    let mut ix = crate::conflicts::InstalledIndex::default();
    let mut stmt = db.conn.prepare("SELECT id, name FROM installed_mod")?;
    let mods: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (id, name) in mods {
        if skip.contains(&id) {
            continue;
        }
        for p in load_parts(db, &id)? {
            // Renamed parts are indexed under their new names.
            let mut d = p.detail.clone();
            for c in p.changes.iter().filter(|c| c.kind == "rename") {
                for m in &mut d.models {
                    if m.model_name.eq_ignore_ascii_case(&c.from) {
                        m.model_name = c.to.clone();
                    }
                }
            }
            ix.add(&name, &d);
        }
    }
    Ok(ix)
}

/// A `lml/gtaforge_*` folder in the game that no installed mod owns.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrphanFolder {
    /// Game-relative, e.g. `lml/gtaforge_gfveh001`.
    pub folder: String,
    /// No files inside (left over, harmless).
    pub empty: bool,
    /// Files inside (all levels) and their total size.
    pub files: u64,
    pub bytes: u64,
}

/// Game-relative files with their sizes, and sub-folders (deepest first).
type FolderContents = (Vec<(String, u64)>, Vec<String>);

/// Files and sub-folders below `rel`.
pub fn walk_folder(game_root: &Path, rel: &str) -> std::io::Result<FolderContents> {
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    let mut stack = vec![rel.to_string()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(game_root.join(&d))? {
            let e = e?;
            let t = e.file_type()?;
            let child = format!("{d}/{}", e.file_name().to_string_lossy());
            if t.is_symlink() {
                // Never followed; a link inside makes the folder not ours to clean.
                return Err(std::io::Error::other(format!("link inside {child}")));
            } else if t.is_dir() {
                dirs.push(child.clone());
                stack.push(child);
            } else {
                files.push((child, e.metadata()?.len()));
            }
        }
    }
    dirs.sort_by_key(|d| std::cmp::Reverse(d.matches('/').count()));
    Ok((files, dirs))
}

/// Empty folders a script brings in its own folder (`scripts/<name>/…`):
/// the archive has them and the script reads them (After Hours SP stops
/// the game behind a black screen when `scripts/AfterHoursSP/Audio` is
/// missing). They are created with [`Op::MakeDir`].
fn make_empty_dirs(
    game_root: &Path,
    tree: &ModTree,
    files: &[crate::handlers::script::ScriptFile],
    ops: &mut Vec<Op>,
) {
    let mut seen = BTreeSet::new();
    for f in files {
        let (Some((src, _)), Some((dest, _))) = (f.rel.rsplit_once('/'), f.target.rsplit_once('/'))
        else {
            continue;
        };
        // Only inside a script's own folder, never `scripts/` itself; also
        // RAGE Plugin Hook's and LSPDFR's folders (LSPDFR ships empty
        // `lspdfr/data/custom` and `routes`, owner test 2026-12-19).
        let low = dest.to_ascii_lowercase();
        if !["scripts/", "plugins", "lspdfr"]
            .iter()
            .any(|p| low.starts_with(p))
            || !seen.insert(dest.to_string())
        {
            continue;
        }
        let mut stack = vec![(tree.root.join(src), dest.to_string())];
        while let Some((dir, rel)) = stack.pop() {
            let Ok(rd) = fs::read_dir(&dir) else {
                continue;
            };
            let mut empty = true;
            for e in rd.flatten() {
                empty = false;
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    let name = e.file_name().to_string_lossy().into_owned();
                    stack.push((e.path(), format!("{rel}/{name}")));
                }
            }
            if empty
                && rel != dest
                && !game_root.join(&rel).exists()
                && crate::policy::rel_path(&rel).is_ok()
                && !ops
                    .iter()
                    .any(|o| matches!(o, Op::MakeDir { rel: r } if r == &rel))
            {
                ops.push(Op::MakeDir { rel });
            }
        }
    }
}

/// `RemoveDir` steps for the empty folders left inside the script folders
/// (`scripts/<name>`) of removed files, deepest first; a folder with a file
/// that stays is kept.
fn remove_empty_script_dirs(game_root: &Path, ops: &mut Vec<Op>) {
    let removed: BTreeSet<String> = ops
        .iter()
        .filter_map(|o| match o {
            Op::Remove { rel } => Some(rel.to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    let mut tops = BTreeSet::new();
    for r in &removed {
        let mut it = r.splitn(3, '/');
        // Also RAGE Plugin Hook's and LSPDFR's folders (A120).
        if let (Some(top @ ("scripts" | "plugins" | "lspdfr")), Some(name), Some(_)) =
            (it.next(), it.next(), it.next())
        {
            tops.insert(format!("{top}/{name}"));
        }
    }
    for top in tops {
        let Ok((files, dirs)) = walk_folder(game_root, &top) else {
            continue;
        };
        for d in dirs {
            let prefix = format!("{}/", d.to_ascii_lowercase());
            let stays = files.iter().any(|(f, _)| {
                let f = f.to_ascii_lowercase();
                f.starts_with(&prefix) && !removed.contains(&f)
            });
            if !stays {
                ops.push(Op::RemoveDir { rel: d });
            }
        }
    }
    // A130: `ELSV2/vehicles` (and `ELS/pack_default`) an ELS car made where
    // neither ELS is installed: its folders go once nothing else is in
    // them. The top folder itself stays (the journal never removes a folder
    // in the game root); a folder that keeps a file of its own stays.
    for top in ["ELS", "ELSV2"] {
        let lower = format!("{}/", top.to_ascii_lowercase());
        if !removed.iter().any(|r| r.starts_with(&lower)) {
            continue;
        }
        let Ok((files, dirs)) = walk_folder(game_root, top) else {
            continue;
        };
        if files
            .iter()
            .all(|(f, _)| removed.contains(&f.to_ascii_lowercase()))
        {
            for d in dirs {
                if !ops
                    .iter()
                    .any(|o| matches!(o, Op::RemoveDir { rel } if rel.eq_ignore_ascii_case(&d)))
                {
                    ops.push(Op::RemoveDir { rel: d });
                }
            }
        }
    }
}

/// A journal plan that removes the given orphan folders (as found by
/// [`orphan_folders`] right now): every file is backed up and removed,
/// then the folders. Anything that is not a current orphan is refused,
/// so `lml/` itself and folders GTAForge does not own are never touched.
pub fn orphan_clean_plan(
    db: &Db,
    game_root: &Path,
    folders: &[String],
) -> Result<Plan, InstallError> {
    let orphans = orphan_folders(db, game_root)?;
    let mut ops = Vec::new();
    for f in folders {
        if !orphans.iter().any(|o| &o.folder == f) {
            return Err(InstallError::Corrupt(format!(
                "not a GTAForge orphan folder: {f}"
            )));
        }
        let (files, dirs) = walk_folder(game_root, f)?;
        for (rel, _) in files {
            ops.push(Op::Remove { rel });
        }
        for rel in dirs {
            ops.push(Op::RemoveDir { rel });
        }
        ops.push(Op::RemoveDir { rel: f.clone() });
    }
    Ok(Plan {
        kind: "clean-orphans".into(),
        label: format!("Clean GTAForge folders: {}", folders.join(", ")),
        ops,
        ..Default::default()
    })
}

/// GTAForge folders under `lml/` that the database does not know about:
/// left-overs of a removal, or files from another GTAForge database.
/// Read-only.
pub fn orphan_folders(db: &Db, game_root: &Path) -> Result<Vec<OrphanFolder>, InstallError> {
    let mut known: BTreeSet<String> = BTreeSet::new();
    {
        let mut stmt = db.conn.prepare("SELECT name FROM gf_pack")?;
        for name in stmt.query_map([], |r| r.get::<_, String>(0))? {
            known.insert(pack_folder(&name?).to_ascii_lowercase());
        }
        if crate::gameconfig::installed(db).ok().flatten().is_some() {
            known.insert(crate::gameconfig::FOLDER.to_string());
        }
        let mut stmt = db
            .conn
            .prepare("SELECT folder FROM installed_part WHERE folder IS NOT NULL")?;
        for f in stmt.query_map([], |r| r.get::<_, String>(0))? {
            known.insert(f?.to_ascii_lowercase());
        }
    }
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(game_root.join("lml")) else {
        return Ok(out);
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.to_ascii_lowercase().starts_with(FOLDER_PREFIX) || !e.path().is_dir() {
            continue;
        }
        let folder = format!("lml/{name}");
        if known.contains(&folder.to_ascii_lowercase()) {
            continue;
        }
        let Ok((files, _)) = walk_folder(game_root, &folder) else {
            continue;
        };
        let bytes = files.iter().map(|(_, n)| n).sum();
        out.push(OrphanFolder {
            folder,
            empty: files.is_empty(),
            files: files.len() as u64,
            bytes,
        });
    }
    out.sort_by(|a, b| a.folder.cmp(&b.folder));
    Ok(out)
}

/// Handling items and archives of every installed vehicle part (limit
/// advisor, `crate::limits`).
pub fn installed_usage(db: &Db) -> Result<crate::limits::Usage, InstallError> {
    let mut stmt = db.conn.prepare("SELECT detail_json FROM installed_part")?;
    let rows: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut u = crate::limits::Usage::default();
    for json in rows {
        let d: VehicleDetail =
            serde_json::from_str(&json).map_err(|e| InstallError::Corrupt(e.to_string()))?;
        u.handling += d.handling_items;
        u.archives += d.archives;
        // Script, map and manual parts carry no models: not cars.
        if !d.models.is_empty() {
            u.cars += 1;
        }
    }
    Ok(u)
}

/// Usage of the parts of an analysed batch that would be installed.
pub fn batch_usage(batch: &[BatchMod]) -> crate::limits::Usage {
    let mut u = crate::limits::Usage::default();
    for m in batch {
        for c in &m.analysis.claims {
            if c.blocker.is_some() || c.question.is_some() || c.score < CONFIDENT || c.is_off() {
                continue;
            }
            match &c.detail {
                PartDetail::Vehicle(d) => {
                    u.handling += d.handling_items;
                    u.archives += d.archives;
                    u.cars += 1;
                }
                // Map packs only add archives (M4 4.6).
                PartDetail::Map(d) => u.archives += d.archives,
                _ => {}
            }
        }
    }
    u
}

/// The most recent install: its transaction, time and the ids of the mods
/// it installed that are still installed.
pub fn last_install(db: &Db) -> Result<Option<(String, i64, Vec<String>)>, InstallError> {
    let last: Option<(String, i64)> = db
        .conn
        .query_row(
            "SELECT tx_id, installed_at FROM installed_mod ORDER BY installed_at DESC, rowid DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((tx, at)) = last else {
        return Ok(None);
    };
    let mut stmt = db
        .conn
        .prepare("SELECT id FROM installed_mod WHERE tx_id = ?1 ORDER BY name")?;
    let ids = stmt
        .query_map(params![tx], |r| r.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(Some((tx, at, ids)))
}

/// Store folders (`<store>/<id>`) of installed mods.
pub fn installed_store_dirs(db: &Db) -> Result<Vec<PathBuf>, InstallError> {
    // Disabled mods keep their stored copy too (M3.5).
    let mut stmt = db
        .conn
        .prepare("SELECT store_dir FROM installed_mod UNION SELECT store_dir FROM disabled_mod")?;
    let dirs: Vec<String> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(dirs.into_iter().map(PathBuf::from).collect())
}

/// Everything needed to remove one or more mods in one transaction.
#[derive(Debug)]
pub struct PreparedUninstall {
    pub plan: Plan,
    pub mod_ids: Vec<String>,
    /// Packs rebuilt (some cars stay) and packs deleted (all cars go).
    pub rebuilt_packs: Vec<String>,
    removed_packs: Vec<String>,
    store_dirs: Vec<PathBuf>,
    work: PathBuf,
    gameconfig: Option<crate::gameconfig::Upkeep>,
    keep_store: bool,
    /// Settings files the user changed: (game path, content, mod name),
    /// kept once the removal is committed (`kept_settings`).
    pub kept_settings: Vec<(String, Vec<u8>, String)>,
}

impl PreparedUninstall {
    /// Keep the mods' stored copies (temporary disable, M3.5).
    pub fn keeping_store(mut self) -> Self {
        self.keep_store = true;
        self
    }

    /// Adds GTAForge's gameconfig steps (A32) to this removal's transaction.
    pub fn with_gameconfig(mut self, u: Option<crate::gameconfig::Upkeep>) -> Self {
        if let Some(u) = &u {
            self.plan.ops.extend(u.ops.iter().cloned());
        }
        self.gameconfig = u;
        self
    }
}

/// Plans the removal of one mod: rebuild or remove its packs, remove its
/// separate folders, prune `lml/mods.xml`.
pub fn prepare_uninstall(
    db: &Db,
    game_root: &Path,
    work_root: &Path,
    mod_id: &str,
) -> Result<PreparedUninstall, InstallError> {
    prepare_uninstall_many(
        db,
        game_root,
        work_root,
        Path::new(""),
        &[mod_id.to_string()],
        &|_, _| {},
    )
}

/// The `ReShade.ini` step of an uninstall (see `prepare_uninstall_many`).
fn reshade_preset_back(
    game_root: &Path,
    work: &Path,
    parts: &[PartRow],
) -> Result<Option<Op>, InstallError> {
    use crate::reshade::{DEFAULT_PRESET, INI_NAME, PRESET_CHANGE, preset_file_name};
    let gone: Vec<(&str, &str)> = parts
        .iter()
        .filter_map(|p| {
            let c = p.changes.iter().find(|c| c.kind == PRESET_CHANGE)?;
            // The preset the change put in (an OIV package's root file,
            // A135, or a preset part's own file).
            Some((preset_file_name(&c.to), c.from.as_str()))
        })
        .collect();
    // A92: the user's `DisabledAddons` comes back with the package.
    let addons = parts
        .iter()
        .find_map(|p| p.changes.iter().find(|c| c.kind == RESHADE_INI_ADDONS))
        .map(|c| c.from.clone());
    let ini_path = game_root.join(INI_NAME);
    if (gone.is_empty() && addons.is_none()) || !ini_path.is_file() {
        return Ok(None);
    }
    let mut text = String::from_utf8_lossy(&fs::read(&ini_path)?).into_owned();
    let mut changed = false;
    if let Some(old) = addons {
        text = crate::reshade::ini_set(&text, "ADDON", "DisabledAddons", &old);
        changed = true;
    }
    let current = crate::reshade::preset_path(&text).unwrap_or_default();
    let is_gone = |v: &str| {
        let name = preset_file_name(v);
        gone.iter().any(|(f, _)| f.eq_ignore_ascii_case(name))
    };
    if !gone.is_empty() && is_gone(&current) {
        let exists = |v: &str| {
            let abs = Path::new(v);
            if abs.is_absolute() {
                abs.is_file()
            } else {
                game_root
                    .join(v.trim_start_matches(".\\").replace('\\', "/"))
                    .is_file()
            }
        };
        let back = gone
            .iter()
            .map(|(_, from)| *from)
            .find(|from| !from.is_empty() && !is_gone(from) && exists(from))
            .unwrap_or(DEFAULT_PRESET);
        text = crate::reshade::set_preset_path(&text, back);
        changed = true;
    }
    if !changed {
        return Ok(None);
    }
    let src = work.join(INI_NAME);
    fs::write(&src, text)?;
    Ok(Some(Op::Put {
        rel: INI_NAME.into(),
        source: src,
        expected_replace: true,
    }))
}

/// A car in a pack: mod id, part index, mod name, store folder.
type PackMember = (String, i64, String, String);

/// Plans the removal of several mods as **one** transaction: a pack whose
/// cars all go is deleted, a pack that keeps some cars is rebuilt once
/// (never once per removed car); separate folders are removed and
/// `lml/mods.xml` is pruned once. `on_pack(done, total)` reports the
/// rebuilds.
/// A137: an installed mod (`update`) that replaced, with a backup, a file
/// another installed mod (`base`) wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateLink {
    pub update: String,
    pub update_name: String,
    pub base: String,
    pub base_name: String,
}

/// id, name, files, replaced (target, sha256) of one installed part.
type LinkRow = (String, String, Vec<String>, Vec<(String, String)>);

/// Every update link between installed mods.
pub fn update_links(db: &Db) -> Result<Vec<UpdateLink>, InstallError> {
    let mut stmt = db.conn.prepare(
        "SELECT m.id, m.name, p.files_json, p.replaced_json FROM installed_part p JOIN installed_mod m ON m.id = p.mod_id",
    )?;
    let list = |j: Option<String>| -> Vec<String> {
        j.as_deref()
            .and_then(|j| serde_json::from_str(j).ok())
            .unwrap_or_default()
    };
    let rows: Vec<LinkRow> = stmt
        .query_map([], |r| {
            let replaced: Option<String> = r.get(3)?;
            Ok((
                r.get(0)?,
                r.get(1)?,
                list(r.get(2)?),
                replaced
                    .as_deref()
                    .and_then(|j| serde_json::from_str(j).ok())
                    .unwrap_or_default(),
            ))
        })?
        .collect::<Result<_, _>>()?;
    let mut out = Vec::new();
    for (id, name, _, replaced) in &rows {
        for (rel, _) in replaced {
            // The other mod that lists the replaced file as its own.
            let base = rows
                .iter()
                .find(|(o, _, f, _)| o != id && f.iter().any(|x| x.eq_ignore_ascii_case(rel)));
            if let Some((b, bn, _, _)) = base {
                let l = UpdateLink {
                    update: id.clone(),
                    update_name: name.clone(),
                    base: b.clone(),
                    base_name: bn.clone(),
                };
                if !out.contains(&l) {
                    out.push(l);
                }
            }
        }
    }
    Ok(out)
}

pub fn prepare_uninstall_many(
    db: &Db,
    game_root: &Path,
    work_root: &Path,
    backups: &Path,
    mod_ids: &[String],
    on_pack: &dyn Fn(usize, usize),
) -> Result<PreparedUninstall, InstallError> {
    let gone: BTreeSet<&str> = mod_ids.iter().map(String::as_str).collect();
    let mut names = Vec::new();
    let mut store_dirs = Vec::new();
    let mut parts = Vec::new();
    for id in &gone {
        let store: Option<(String, String)> = db
            .conn
            .query_row(
                "SELECT name, store_dir FROM installed_mod WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        let Some((name, store_dir)) = store else {
            return Err(InstallError::NotInstalled((*id).into()));
        };
        names.push(name);
        store_dirs.push(PathBuf::from(store_dir));
        parts.extend(load_parts(db, id)?);
    }
    // A137: a mod whose file another installed mod updated (and keeps a
    // backup of) stays until that update goes, or both go together.
    for l in update_links(db)? {
        if gone.contains(l.base.as_str()) && !gone.contains(l.update.as_str()) {
            return Err(InstallError::UpdatedBy(l.update_name));
        }
    }
    let work = work_root.join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&work)?;
    let mut ops = Vec::new();
    let mut removed_folders: Vec<String> = Vec::new();
    let mut removed_packs = Vec::new();
    let mut rebuild: Vec<(String, Vec<PackMember>)> = Vec::new();

    let packs: BTreeSet<String> = parts.iter().filter_map(|p| p.pack.clone()).collect();
    for pack in packs {
        let folder = pack_folder(&pack);
        // The cars that stay in this pack.
        let mut stmt = db.conn.prepare(
            "SELECT p.mod_id, p.part_index, m.name, m.store_dir FROM installed_part p JOIN installed_mod m ON m.id = p.mod_id
             WHERE p.pack = ?1",
        )?;
        let others: Vec<PackMember> = stmt
            .query_map(params![pack], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|o: &PackMember| !gone.contains(o.0.as_str()))
            .collect();
        if others.is_empty() {
            for f in ["dlc.rpf", "install.xml"] {
                ops.push(Op::Remove {
                    rel: format!("{folder}/{f}"),
                });
            }
            removed_folders.push(folder);
            removed_packs.push(pack);
        } else {
            rebuild.push((pack, others));
        }
    }
    let total = rebuild.len();
    if total > 0 {
        on_pack(0, total);
    }
    let mut rebuilt_packs = Vec::new();
    for (done, (pack, others)) in rebuild.into_iter().enumerate() {
        let folder = pack_folder(&pack);
        let mut cars = Vec::new();
        for (other_id, idx, other_name, other_store) in others {
            let tree = ModTree::from_dir(&other_id, &other_name, Path::new(&other_store))?;
            let part = load_parts(db, &other_id)?
                .into_iter()
                .find(|p| p.index as i64 == idx)
                .ok_or_else(|| InstallError::Corrupt(format!("{other_id}#{idx}")))?;
            cars.push(load_car(&tree, &part.detail, &part.changes)?);
        }
        let dir = work.join(format!("{FOLDER_PREFIX}{pack}"));
        fs::create_dir_all(&dir)?;
        let mut f = fs::File::create(dir.join("dlc.rpf"))?;
        vehicle_pack::build_pack(&pack, &cars.iter().collect::<Vec<_>>())?.write(&mut f)?;
        drop(f);
        ops.push(Op::Put {
            rel: format!("{folder}/dlc.rpf"),
            source: dir.join("dlc.rpf"),
            expected_replace: true,
        });
        rebuilt_packs.push(pack);
        on_pack(done + 1, total);
    }
    for p in &parts {
        if let Some(folder) = &p.folder {
            for f in &p.files {
                match p.replaced.iter().find(|(r, _)| r == f) {
                    // Put the user's own file back (M3 3.4).
                    Some((_, sha)) => ops.push(Op::Put {
                        rel: f.clone(),
                        source: backups.join(sha),
                        expected_replace: true,
                    }),
                    None if already_off(game_root, p, f) => {}
                    None => ops.push(Op::Remove { rel: f.clone() }),
                }
            }
            removed_folders.push(folder.clone());
            // An OIV package writes several LML folders (M6a).
            if p.kind == "oivPackage" {
                for f in &p.files {
                    let mut it = f.splitn(3, '/');
                    if let (Some("lml"), Some(name), Some(_)) = (it.next(), it.next(), it.next()) {
                        let folder = format!("lml/{name}");
                        if !removed_folders.contains(&folder) {
                            removed_folders.push(folder);
                        }
                    }
                }
            }
        }
    }
    remove_empty_script_dirs(game_root, &mut ops);
    // ReShade presets (M5c): when ReShade starts with a preset that goes,
    // it gets the preset it had before back, or its default when that one
    // is gone too. A preset the user picked since stays.
    if let Some(op) = reshade_preset_back(game_root, &work, &parts)? {
        ops.push(op);
    }
    // A34: a script's data folder goes too, when nothing else is in it.
    let mut data_folders: Vec<String> = Vec::new();
    let removed: BTreeSet<String> = ops
        .iter()
        .filter_map(|o| match o {
            Op::Remove { rel } => Some(rel.to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    for p in &parts {
        for f in &p.files {
            let Some((first, _)) = f.split_once('/') else {
                continue;
            };
            if crate::policy::rel_path(f)
                .is_ok_and(|r| crate::policy::check_write(&r, false, true).is_err())
                && crate::policy::data_folder_ok(first)
                && !data_folders.iter().any(|d| d.eq_ignore_ascii_case(first))
            {
                data_folders.push(first.to_string());
            }
        }
    }
    let mut folder_ops = Vec::new();
    for folder in &data_folders {
        if !game_root.join(folder).is_dir() {
            continue;
        }
        let (files, dirs) = walk_folder(game_root, folder)?;
        if files
            .iter()
            .all(|(rel, _)| removed.contains(&rel.to_ascii_lowercase()))
        {
            for rel in dirs {
                folder_ops.push(Op::RemoveDir { rel });
            }
            folder_ops.push(Op::RemoveDir {
                rel: folder.clone(),
            });
        }
    }
    // Shared library files go with their last user.
    let mut shared: BTreeSet<String> = BTreeSet::new();
    for id in &gone {
        shared.extend(shared_of(db, id)?);
    }
    for rel in shared {
        let others: i64 = {
            let mut n = 0;
            let mut stmt = db
                .conn
                .prepare("SELECT mod_id FROM shared_file WHERE rel = ?1")?;
            let users = stmt
                .query_map(params![rel], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            for u in users {
                if !gone.contains(u.as_str()) {
                    n += 1;
                }
            }
            n
        };
        if others == 0 && game_root.join(&rel).is_file() {
            ops.push(Op::Remove { rel });
        }
    }
    // LML keeps entries of deleted folders (T3); remove them too.
    let mods_xml = game_root.join("lml").join("mods.xml");
    if mods_xml.is_file() && !removed_folders.is_empty() {
        let xml = fs::read_to_string(&mods_xml)?;
        let gone_folders: BTreeSet<String> = removed_folders
            .iter()
            .map(|f| f.trim_start_matches("lml/").to_ascii_lowercase())
            .collect();
        let pruned = crate::lml::prune_mods_xml(&xml, |folder| {
            !gone_folders.contains(&folder.to_ascii_lowercase())
        });
        if !pruned.removed.is_empty() {
            let p = work.join("mods.xml");
            fs::write(&p, pruned.xml)?;
            ops.push(Op::Put {
                rel: "lml/mods.xml".into(),
                source: p,
                expected_replace: true,
            });
        }
    }
    ops.extend(folder_ops);
    let label = match names.as_slice() {
        [one] => one.clone(),
        many => format!("{} mods", many.len()),
    };
    // The user's own changes to settings files are kept (kept_settings).
    let kept_settings: Vec<(String, Vec<u8>, String)> = ops
        .iter()
        .filter_map(|o| match o {
            Op::Remove { rel } => Some(rel),
            _ => None,
        })
        .filter_map(|rel| {
            crate::kept_settings::changed_by_user(db, game_root, rel)
                .map(|c| (rel.clone(), c, label.clone()))
        })
        .collect();
    Ok(PreparedUninstall {
        kept_settings,
        plan: Plan {
            kind: "uninstall-mod".into(),
            label,
            ops,
            data_folders,
        },
        mod_ids: gone.iter().map(|s| (*s).to_string()).collect(),
        rebuilt_packs,
        removed_packs,
        store_dirs,
        work,
        gameconfig: None,
        keep_store: false,
    })
}

/// Applies a prepared removal and forgets the mod.
pub fn commit_uninstall(
    db: &Db,
    journal: &Journal<'_>,
    game_root: &Path,
    p: PreparedUninstall,
) -> Result<String, InstallError> {
    commit_uninstall_with(db, |plan| journal.apply(game_root, plan), p)
}

/// [`commit_uninstall`] with the journal call supplied (fault-injection tests).
pub fn commit_uninstall_with(
    db: &Db,
    apply: impl FnOnce(&Plan) -> Result<String, JournalError>,
    p: PreparedUninstall,
) -> Result<String, InstallError> {
    let tx = apply(&p.plan).inspect_err(|_| {
        if let Some(u) = &p.gameconfig {
            u.discard();
        }
    })?;
    let t = db.conn.unchecked_transaction()?;
    for (rel, content, name) in &p.kept_settings {
        crate::kept_settings::save(&t, rel, content, name)?;
    }
    for id in &p.mod_ids {
        t.execute("DELETE FROM replace_part WHERE mod_id = ?1", params![id])?;
        t.execute("DELETE FROM installed_part WHERE mod_id = ?1", params![id])?;
        t.execute("DELETE FROM shared_file WHERE mod_id = ?1", params![id])?;
        t.execute("DELETE FROM installed_mod WHERE id = ?1", params![id])?;
    }
    for pack in &p.removed_packs {
        t.execute("DELETE FROM gf_pack WHERE name = ?1", params![pack])?;
    }
    t.commit()?;
    let _ = fs::remove_dir_all(&p.work);
    // The stored copy is `<store>/<id>/files`; remove the whole `<id>` folder.
    for dir in p.store_dirs.iter().filter(|_| !p.keep_store) {
        if let Some(parent) = dir.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }
    if let Some(u) = &p.gameconfig {
        crate::gameconfig::commit_upkeep(db, &tx, u)
            .map_err(|e| InstallError::Gameconfig(e.to_string()))?;
    }
    Ok(tx)
}

/// A mod disabled for a while (M3.5): out of the game, stored copy kept.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisabledMod {
    /// What the Garage showed when it was disabled.
    pub snapshot: InstalledMod,
    pub store_dir: String,
    pub disabled_at: i64,
    /// Size of the stored copy on disk.
    pub stored_bytes: u64,
}

fn dir_bytes(dir: &Path) -> u64 {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .map(|e| {
            let p = e.path();
            if p.is_dir() {
                dir_bytes(&p)
            } else {
                e.metadata().map_or(0, |m| m.len())
            }
        })
        .sum()
}

/// Records `snapshot` as disabled; its stored copy is in `store_dir`.
pub fn record_disabled(
    db: &Db,
    snapshot: &InstalledMod,
    store_dir: &Path,
) -> Result<(), InstallError> {
    db.conn.execute(
        "INSERT OR REPLACE INTO disabled_mod (id, name, store_dir, snapshot_json, disabled_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            snapshot.id,
            snapshot.name,
            store_dir.to_string_lossy(),
            serde_json::to_string(snapshot).map_err(|e| InstallError::Corrupt(e.to_string()))?,
            now_unix()
        ],
    )?;
    Ok(())
}

/// Sets a mod's install time back to `at` (after "Etkinleştir" the Garage
/// keeps the first install date).
pub fn restore_installed_at(db: &Db, id: &str, at: i64) -> Result<(), InstallError> {
    db.conn.execute(
        "UPDATE installed_mod SET installed_at = ?2 WHERE id = ?1",
        params![id, at],
    )?;
    Ok(())
}

/// Every disabled mod, newest first.
pub fn disabled(db: &Db) -> Result<Vec<DisabledMod>, InstallError> {
    let mut stmt = db.conn.prepare(
        "SELECT snapshot_json, store_dir, disabled_at FROM disabled_mod ORDER BY disabled_at DESC, name",
    )?;
    let rows: Vec<(String, String, i64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    rows.into_iter()
        .map(|(snap, store, at)| {
            let stored_bytes = Path::new(&store).parent().map_or(0, dir_bytes);
            Ok(DisabledMod {
                snapshot: serde_json::from_str(&snap)
                    .map_err(|e| InstallError::Corrupt(e.to_string()))?,
                store_dir: store,
                disabled_at: at,
                stored_bytes,
            })
        })
        .collect()
}

/// Forgets a disabled mod; with `delete_store` its stored copy goes too.
pub fn forget_disabled(db: &Db, id: &str, delete_store: bool) -> Result<bool, InstallError> {
    let store: Option<String> = db
        .conn
        .query_row(
            "SELECT store_dir FROM disabled_mod WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )
        .ok();
    let Some(store) = store else {
        return Ok(false);
    };
    db.conn
        .execute("DELETE FROM disabled_mod WHERE id = ?1", params![id])?;
    if delete_store && let Some(parent) = Path::new(&store).parent() {
        let _ = fs::remove_dir_all(parent);
    }
    Ok(true)
}

// ---------------------------------------------------------------------------
// Car sounds (M6, A115): "put this sound on that car".

/// One add-on car and its sound, for the sound screen.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarSound {
    pub mod_id: String,
    pub mod_name: String,
    pub part_index: usize,
    /// Model (spawn) name as installed.
    pub model: String,
    /// The sound the car uses now (`audioNameHash`).
    pub sound: String,
    /// The car's own sound, as the mod ships it.
    pub original: String,
    /// GTAForge can change it: the car is in one of GTAForge's merged packs.
    /// A car installed as shipped in its own folder is left as it is.
    pub changeable: bool,
    /// The car uses a sound GTAForge put on it whose mod is no longer
    /// installed: the car may have no engine sound.
    pub sound_missing: bool,
}

/// A sound an installed mod brings (A115).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledSound {
    pub name: String,
    pub mod_id: String,
    pub mod_name: String,
}

/// One car's sound to set: `sound` `None` = back to the car's own sound.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundAssignment {
    pub mod_id: String,
    pub part_index: usize,
    pub model: String,
    pub sound: Option<String>,
}

fn installed_mod_names(db: &Db) -> Result<Vec<(String, String)>, InstallError> {
    let mut stmt = db
        .conn
        .prepare("SELECT id, COALESCE(display_name, name) FROM installed_mod ORDER BY name")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<(String, String)>, _>>()?;
    Ok(rows)
}

/// Model name as installed (after a rename).
fn model_as_installed(p: &PartRow, model: &str) -> String {
    p.changes
        .iter()
        .find(|c| c.kind == "rename" && c.from.eq_ignore_ascii_case(model))
        .map_or_else(|| model.to_string(), |c| c.to.clone())
}

/// Every installed add-on car with its sound.
pub fn car_sounds(db: &Db) -> Result<Vec<CarSound>, InstallError> {
    let known: Vec<String> = installed_sounds(db)?.into_iter().map(|s| s.name).collect();
    let mut out = Vec::new();
    for (id, name) in installed_mod_names(db)? {
        for p in load_parts(db, &id)? {
            if p.kind != "vehicle" {
                continue;
            }
            for m in &p.detail.models {
                let model = model_as_installed(&p, &m.model_name);
                // A rename also renames a sound named like the model (A21).
                let original = if m.audio_name.eq_ignore_ascii_case(&m.model_name) {
                    model.clone()
                } else {
                    m.audio_name.clone()
                };
                let sound = p
                    .changes
                    .iter()
                    .find(|c| {
                        c.kind == crate::vehicle_sound::AUDIO_CHANGE
                            && c.from.eq_ignore_ascii_case(&model)
                    })
                    .map_or_else(|| original.clone(), |c| c.to.clone());
                out.push(CarSound {
                    mod_id: id.clone(),
                    mod_name: name.clone(),
                    part_index: p.index,
                    model,
                    original: original.clone(),
                    changeable: p.pack.is_some() && p.car_key.is_some(),
                    sound_missing: !sound.eq_ignore_ascii_case(&original)
                        && !known.iter().any(|k| k.eq_ignore_ascii_case(&sound))
                        && !crate::vanilla::is_vanilla_vehicle(&sound),
                    sound,
                });
            }
        }
    }
    out.sort_by(|a, b| {
        a.model
            .to_ascii_lowercase()
            .cmp(&b.model.to_ascii_lowercase())
    });
    Ok(out)
}

/// Every sound installed mods bring.
pub fn installed_sounds(db: &Db) -> Result<Vec<InstalledSound>, InstallError> {
    let mut out: Vec<InstalledSound> = Vec::new();
    for (id, name) in installed_mod_names(db)? {
        for p in load_parts(db, &id)? {
            for c in p
                .changes
                .iter()
                .filter(|c| c.kind == crate::vehicle_sound::SOUND_CHANGE)
            {
                if !out.iter().any(|s| s.name.eq_ignore_ascii_case(&c.to)) {
                    out.push(InstalledSound {
                        name: c.to.clone(),
                        mod_id: id.clone(),
                        mod_name: name.clone(),
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// A sound change ready to be written. Nothing has touched the game yet.
#[derive(Debug)]
pub struct PreparedSounds {
    pub plan: Plan,
    /// Cars whose sound changes.
    pub cars: usize,
    /// Packs rebuilt.
    pub packs: Vec<String>,
    /// (mod id, part index, new changes).
    updates: Vec<(String, usize, Vec<AppliedChange>)>,
    /// What to set to undo this batch.
    before: Vec<SoundAssignment>,
    /// Every car only goes back to its own sound: an undo-like step, never
    /// itself offered for undo (owner, 2026-12-18).
    back_only: bool,
    work: PathBuf,
}

/// Plans setting the sounds of `list` as **one** transaction: each car's
/// part gets (or loses) its [`crate::vehicle_sound::AUDIO_CHANGE`], and
/// every merged pack holding one of them is rebuilt from the stored mods.
pub fn prepare_set_sounds(
    db: &Db,
    work_root: &Path,
    list: &[SoundAssignment],
) -> Result<PreparedSounds, InstallError> {
    let known: Vec<String> = installed_sounds(db)?.into_iter().map(|s| s.name).collect();
    let cars = car_sounds(db)?;
    // (mod id, part index) -> changes after this batch.
    let mut changed: BTreeMap<(String, usize), Vec<AppliedChange>> = BTreeMap::new();
    let mut before = Vec::new();
    let mut count = 0;
    for a in list {
        let car = cars
            .iter()
            .find(|c| {
                c.mod_id == a.mod_id
                    && c.part_index == a.part_index
                    && c.model.eq_ignore_ascii_case(&a.model)
            })
            .ok_or_else(|| InstallError::Corrupt(format!("no car {}", a.model)))?;
        if !car.changeable {
            return Err(InstallError::Corrupt(format!(
                "{}: installed as shipped, its sound is not changed",
                car.model
            )));
        }
        let target = a.sound.clone().unwrap_or_else(|| car.original.clone());
        if target.eq_ignore_ascii_case(&car.sound) {
            continue;
        }
        if !crate::vehicle_sound::valid_sound_name(&target) {
            return Err(InstallError::Corrupt(format!("invalid sound {target}")));
        }
        // A sound GTAForge does not know (neither installed nor a base-game
        // car's own) is refused: the car would have no engine sound.
        if !target.eq_ignore_ascii_case(&car.original)
            && !known.iter().any(|k| k.eq_ignore_ascii_case(&target))
            && !crate::vanilla::is_vanilla_vehicle(&target)
        {
            return Err(InstallError::Corrupt(format!("unknown sound {target}")));
        }
        let key = (a.mod_id.clone(), a.part_index);
        if !changed.contains_key(&key) {
            let p = load_parts(db, &a.mod_id)?
                .into_iter()
                .find(|p| p.index == a.part_index)
                .ok_or_else(|| InstallError::Corrupt(format!("{}#{}", a.mod_id, a.part_index)))?;
            changed.insert(key.clone(), p.changes);
        }
        let changes = changed.get_mut(&key).expect("inserted above");
        changes.retain(|c| {
            !(c.kind == crate::vehicle_sound::AUDIO_CHANGE
                && c.from.eq_ignore_ascii_case(&car.model))
        });
        if !target.eq_ignore_ascii_case(&car.original) {
            changes.push(AppliedChange {
                kind: crate::vehicle_sound::AUDIO_CHANGE.into(),
                from: car.model.clone(),
                to: target,
            });
        }
        before.push(SoundAssignment {
            mod_id: car.mod_id.clone(),
            part_index: car.part_index,
            model: car.model.clone(),
            sound: (!car.sound.eq_ignore_ascii_case(&car.original)).then(|| car.sound.clone()),
        });
        count += 1;
    }
    if changed.is_empty() {
        return Err(InstallError::Nothing);
    }
    // The packs to rebuild.
    let mut packs: BTreeSet<String> = BTreeSet::new();
    for (id, idx) in changed.keys() {
        if let Some(p) = load_parts(db, id)?.into_iter().find(|p| p.index == *idx)
            && let Some(pack) = p.pack
        {
            packs.insert(pack);
        }
    }
    let work = work_root.join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&work)?;
    let mut ops = Vec::new();
    for pack in &packs {
        let mut stmt = db.conn.prepare(
            "SELECT p.mod_id, p.part_index, m.name, m.store_dir FROM installed_part p JOIN installed_mod m ON m.id = p.mod_id
             WHERE p.pack = ?1 ORDER BY m.installed_at, p.mod_id, p.part_index",
        )?;
        let members: Vec<PackMember> = stmt
            .query_map(params![pack], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut cars = Vec::new();
        for (id, idx, name, store) in members {
            let tree = ModTree::from_dir(&id, &name, Path::new(&store))?;
            let part = load_parts(db, &id)?
                .into_iter()
                .find(|p| p.index as i64 == idx)
                .ok_or_else(|| InstallError::Corrupt(format!("{id}#{idx}")))?;
            let changes = changed
                .get(&(id.clone(), part.index))
                .cloned()
                .unwrap_or(part.changes.clone());
            cars.push(load_car(&tree, &part.detail, &changes)?);
        }
        let dir = work.join(format!("{FOLDER_PREFIX}{pack}"));
        fs::create_dir_all(&dir)?;
        let mut f = fs::File::create(dir.join("dlc.rpf"))?;
        vehicle_pack::build_pack(pack, &cars.iter().collect::<Vec<_>>())?.write(&mut f)?;
        drop(f);
        ops.push(Op::Put {
            rel: format!("{}/dlc.rpf", pack_folder(pack)),
            source: dir.join("dlc.rpf"),
            expected_replace: true,
        });
    }
    Ok(PreparedSounds {
        plan: Plan {
            kind: "car-sounds".into(),
            label: format!("{count} car sounds"),
            ops,
            data_folders: Vec::new(),
        },
        cars: count,
        packs: packs.into_iter().collect(),
        updates: changed
            .into_iter()
            .map(|((id, idx), c)| (id, idx, c))
            .collect(),
        before,
        back_only: list.iter().all(|a| a.sound.is_none()),
        work,
    })
}

/// Writes a prepared sound change and records how to undo it.
pub fn commit_set_sounds(
    db: &Db,
    journal: &Journal<'_>,
    game_root: &Path,
    p: PreparedSounds,
) -> Result<String, InstallError> {
    commit_set_sounds_with(db, |plan| journal.apply(game_root, plan), p, true)
}

/// [`commit_set_sounds`] with the journal call supplied (fault-injection
/// tests); `record` keeps the batch for undo (an undo itself is not kept).
pub fn commit_set_sounds_with(
    db: &Db,
    apply: impl FnOnce(&Plan) -> Result<String, JournalError>,
    p: PreparedSounds,
    record: bool,
) -> Result<String, InstallError> {
    let record = record && !p.back_only;
    let result = apply(&p.plan);
    let _ = fs::remove_dir_all(&p.work);
    let tx = result?;
    let bad = |e: serde_json::Error| InstallError::Corrupt(e.to_string());
    for (id, idx, changes) in &p.updates {
        db.conn.execute(
            "UPDATE installed_part SET renames_json = ?1 WHERE mod_id = ?2 AND part_index = ?3",
            params![
                serde_json::to_string(changes).map_err(bad)?,
                id,
                *idx as i64
            ],
        )?;
    }
    if p.back_only {
        // Going back clears what could be undone: an older batch would now
        // put the sound back on (owner, 2026-12-18).
        db.conn.execute("DELETE FROM sound_batch", [])?;
    }
    if record {
        // Only the last change can be undone: older ones are forgotten, so
        // "undo" never walks back into the history (owner, 2026-12-18).
        db.conn.execute("DELETE FROM sound_batch", [])?;
        db.conn.execute(
            "INSERT INTO sound_batch (tx_id, at, before_json) VALUES (?1, ?2, ?3)",
            params![
                tx,
                now_unix(),
                serde_json::to_string(&p.before).map_err(bad)?
            ],
        )?;
    }
    Ok(tx)
}

/// One car an undo would change: its sound now and the one it gets back.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundUndoCar {
    pub model: String,
    pub now: String,
    pub back: String,
}

/// The last sound batch, if undoing it would still change a car:
/// (transaction, when, the cars it changes). A batch whose cars are gone
/// or already have those sounds is not offered.
#[allow(clippy::type_complexity)]
pub fn last_sound_batch(db: &Db) -> Result<Option<(String, i64, Vec<SoundUndoCar>)>, InstallError> {
    let row: Option<(String, i64, String)> = db
        .conn
        .query_row(
            "SELECT tx_id, at, before_json FROM sound_batch ORDER BY at DESC, rowid DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok();
    let Some((tx, at, json)) = row else {
        return Ok(None);
    };
    let before = serde_json::from_str::<Vec<SoundAssignment>>(&json).unwrap_or_default();
    let cars = car_sounds(db)?;
    let list: Vec<SoundUndoCar> = before
        .iter()
        .filter_map(|b| {
            let c = cars.iter().find(|c| {
                c.mod_id == b.mod_id
                    && c.part_index == b.part_index
                    && c.model.eq_ignore_ascii_case(&b.model)
            })?;
            let back = b.sound.clone().unwrap_or_else(|| c.original.clone());
            (!back.eq_ignore_ascii_case(&c.sound)).then(|| SoundUndoCar {
                model: c.model.clone(),
                now: c.sound.clone(),
                back,
            })
        })
        .collect();
    Ok((!list.is_empty()).then_some((tx, at, list)))
}

/// Plans undoing sound batch `tx`: every car of it gets its sound from
/// before back (one transaction). Cars removed since are skipped.
pub fn prepare_undo_sounds(
    db: &Db,
    work_root: &Path,
    tx: &str,
) -> Result<PreparedSounds, InstallError> {
    let json: String = db
        .conn
        .query_row(
            "SELECT before_json FROM sound_batch WHERE tx_id = ?1",
            params![tx],
            |r| r.get(0),
        )
        .map_err(|_| InstallError::NotInstalled(tx.into()))?;
    let before: Vec<SoundAssignment> =
        serde_json::from_str(&json).map_err(|e| InstallError::Corrupt(e.to_string()))?;
    let cars = car_sounds(db)?;
    let list: Vec<SoundAssignment> = before
        .into_iter()
        .filter(|b| {
            cars.iter().any(|c| {
                c.mod_id == b.mod_id
                    && c.part_index == b.part_index
                    && c.model.eq_ignore_ascii_case(&b.model)
            })
        })
        .collect();
    prepare_set_sounds(db, work_root, &list)
}

/// Forgets sound batch `tx` (nothing of it is left to undo).
pub fn forget_sound_batch(db: &Db, tx: &str) -> Result<(), InstallError> {
    db.conn
        .execute("DELETE FROM sound_batch WHERE tx_id = ?1", params![tx])?;
    Ok(())
}

/// Writes a prepared undo and forgets batch `tx`.
pub fn commit_undo_sounds(
    db: &Db,
    journal: &Journal<'_>,
    game_root: &Path,
    tx: &str,
    p: PreparedSounds,
) -> Result<String, InstallError> {
    let out = commit_set_sounds_with(db, |plan| journal.apply(game_root, plan), p, false)?;
    // After an undo nothing is left to undo (no walking back in history).
    let _ = tx;
    db.conn.execute("DELETE FROM sound_batch", [])?;
    Ok(out)
}

/// GTAForge's copy of an add-on sound pack loads before every car pack
/// (A116): the pack with its `setup2.xml` `order` lowered, written to
/// `work/<name>.rpf`, or `source` itself when it is already that early.
/// The mod's own file is never changed.
fn early_sound_pack(source: &Path, work: &Path, name: &str) -> Result<PathBuf, InstallError> {
    let out = work.join(format!("{name}.rpf"));
    match crate::vehicle_sound::early_copy(source, &out) {
        Ok(true) => Ok(out),
        Ok(false) => Ok(source.to_path_buf()),
        Err(e) => Err(InstallError::Corrupt(format!("{}: {e}", source.display()))),
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn a_shown_name_is_corrected_for_installed_and_disabled_mods() {
        let db = Db::open_in_memory().expect("db");
        db.conn
            .execute_batch(
                "INSERT INTO tx (id, kind, label, game_root, state, created_at)
                 VALUES ('t', 'k', 'l', 'g', 'committed', 0);
                 INSERT INTO installed_mod (id, name, store_dir, tx_id, installed_at, display_name)
                 VALUES ('a', 'thor.zip', 's/a', 't', 0, 'Thor props by JulioNIB (Replace)');
                 INSERT INTO disabled_mod (id, name, store_dir, snapshot_json, disabled_at)
                 VALUES ('b', 'sup.zip', 's/b',
                   '{\"id\":\"b\",\"displayName\":\"Superman v2 props by JulioNIB (Replace)\",\"x\":1}', 0);",
            )
            .expect("rows");
        assert_eq!(stored_mods(&db).expect("list").len(), 2);
        set_display_name(&db, "a", "Thor (JulioNIB)").expect("a");
        set_display_name(&db, "b", "Superman V2 (JulioNIB)").expect("b");
        let a: String = db
            .conn
            .query_row(
                "SELECT display_name FROM installed_mod WHERE id = 'a'",
                [],
                |r| r.get(0),
            )
            .expect("a");
        assert_eq!(a, "Thor (JulioNIB)");
        let b: String = db
            .conn
            .query_row(
                "SELECT snapshot_json FROM disabled_mod WHERE id = 'b'",
                [],
                |r| r.get(0),
            )
            .expect("b");
        let v: serde_json::Value = serde_json::from_str(&b).expect("json");
        assert_eq!(v["displayName"], "Superman V2 (JulioNIB)");
        assert_eq!(v["x"], 1, "the rest of the snapshot is kept");
    }
}
