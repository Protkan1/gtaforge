//! Tauri commands for installing and removing mods (M2, first end-to-end
//! version). Thin wrappers around `gtaforge_core::{intake, engine,
//! conflicts, mod_install}`.

use std::path::{Path, PathBuf};

use gtaforge_core::conflicts::{self, Conflict, PartRef, Resolution};
use gtaforge_core::engine::{self, Analysis, Handler, PartDetail};
use gtaforge_core::handlers;
use gtaforge_core::intake::{self, IntakeLimits};
use gtaforge_core::journal::Journal;
use gtaforge_core::mod_install::{self, BatchMod, DEFAULT_CARS_PER_PACK, InstalledMod};
use gtaforge_core::modtree::ModTree;
use gtaforge_core::presentation;
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_dialog::DialogExt;

use crate::AppState;
use crate::commands::{CmdResult, CommandError, blocking, current_game, ensure_game_closed, lock};

impl From<mod_install::InstallError> for CommandError {
    fn from(e: mod_install::InstallError) -> Self {
        Self::new(e.code(), &e)
    }
}

/// A readme shown in the report (first 16 KiB).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Readme {
    pub rel: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModReport {
    pub analysis: Analysis,
    pub readmes: Vec<Readme>,
    /// Archive name without the download prefix and extension.
    pub clean_name: String,
    /// "Make Model" from the mod's own text (A28).
    pub display_name: Option<String>,
    /// `data:` URL of the thumbnail, if any.
    pub thumbnail: Option<String>,
    /// Outfit pictures of its add-on peds, model → `data:` URL (A105).
    pub ped_pictures: std::collections::BTreeMap<String, String>,
    /// The user's mappings of unrecognised files (rel → target).
    pub mapped: std::collections::BTreeMap<String, String>,
    /// Compatibility with the game build (M3.5); set in the full report.
    pub compat: Option<gtaforge_core::compat::Compat>,
    /// Vehicle / script parts of this mod that would be installed.
    pub installable: usize,
    pub installable_scripts: usize,
    /// Map packs that can be installed (M4).
    pub installable_maps: usize,
    /// Every part of this mod that would be installed, whatever its kind
    /// (the install button counts this; a new part kind is counted without
    /// a change here, M5a).
    pub installable_parts: usize,
    /// Replacements of base-game models in this mod (M5a).
    pub installable_replaces: usize,
    /// Where the mod is in the game, when GTAForge knows (M4 close).
    pub location: Option<gtaforge_core::mod_facts::Location>,
    /// Settings the user should know about (`data/mod-facts.json`).
    pub settings: Vec<SettingView>,
    /// What the mod takes on disk once installed: the files of its
    /// installable parts (not the archive size). The Garage shows the same.
    pub install_bytes: u64,
    /// The same archive is already installed: its name in the Garage. It
    /// is left out of the install unless the user asks to install it again.
    pub installed_as: Option<String>,
    /// Suits of a superhero script (A112): the character model each one
    /// wants and whether it is installed (or in this batch).
    pub suit_models: Vec<SuitModel>,
}

/// A suit `.ini` of a script mod and the model it names (A112).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuitModel {
    pub suit: String,
    pub model: String,
    /// `None` for `player` (the current player, no model needed).
    pub installed: Option<bool>,
}

/// Suit files a script package puts in `Scripts/…/Suits/` with their
/// `model=` value (A112).
fn suits_of(m: &BatchMod) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for c in &m.analysis.claims {
        let PartDetail::Oiv(p) = &c.detail else {
            continue;
        };
        for f in &p.root_files {
            let dest = f.dest.to_ascii_lowercase();
            if !(dest.starts_with("scripts/") && dest.contains("/suits/") && dest.ends_with(".ini"))
            {
                continue;
            }
            let text = m.tree.read_text(&f.source, 64 * 1024).unwrap_or_default();
            let name = |key: &str| {
                text.lines()
                    .map(str::trim)
                    .find_map(|l| l.strip_prefix(key).map(|v| v.trim().to_string()))
                    .filter(|v| !v.is_empty())
            };
            if let Some(model) = name("model=") {
                let suit = name("name=")
                    .unwrap_or_else(|| f.dest.rsplit('/').next().unwrap_or(&f.dest).to_string());
                out.push((suit, model));
            }
        }
    }
    out
}

/// A mod setting the user should know about, with its value.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingView {
    #[serde(flatten)]
    pub fact: gtaforge_core::mod_facts::SettingFact,
    /// The value in the game (installed mods) or in the mod (report).
    pub current: Option<String>,
    /// The value the mod ships with.
    pub shipped: Option<String>,
}

/// The owner's facts entry for a mod tree (hashing only files of the sizes
/// the entries name).
/// A stored mod's facts entry and location, worked out once per app run:
/// the stored copy does not change, and reading its map files took about
/// a quarter of a second each time the Garage opened (2026-12-21).
fn facts_and_location(
    tree: &ModTree,
) -> (
    Option<gtaforge_core::mod_facts::FactEntry>,
    Option<gtaforge_core::mod_facts::Location>,
) {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    type Found = (
        Option<gtaforge_core::mod_facts::FactEntry>,
        Option<gtaforge_core::mod_facts::Location>,
    );
    static CACHE: OnceLock<Mutex<HashMap<(String, PathBuf), Found>>> = OnceLock::new();
    let key = (tree.id.clone(), tree.root.clone());
    let cache = CACHE.get_or_init(Mutex::default);
    if let Some(f) = lock(cache).get(&key) {
        return f.clone();
    }
    let entry = facts_of(tree);
    let location = gtaforge_core::mod_facts::location(tree, entry.as_ref());
    let found = (entry, location);
    lock(cache).insert(key, found.clone());
    found
}

fn facts_of(tree: &ModTree) -> Option<gtaforge_core::mod_facts::FactEntry> {
    let entries = gtaforge_core::mod_facts::facts();
    if entries.is_empty() {
        return None;
    }
    let hashes =
        gtaforge_core::compat::tree_hashes_sized(tree, &gtaforge_core::mod_facts::sizes(&entries));
    gtaforge_core::mod_facts::entry_for(&entries, &hashes).cloned()
}

/// The mod's own copy of a game-relative settings file: the tree file
/// whose path ends with the target's path below its first folder.
fn shipped_value(tree: &ModTree, s: &gtaforge_core::mod_facts::SettingFact) -> Option<String> {
    let tail = s
        .file
        .split_once('/')
        .map_or(s.file.as_str(), |(_, t)| t)
        .to_ascii_lowercase();
    let f = tree.files.iter().find(|f| {
        let r = f.rel.to_ascii_lowercase();
        r == tail || r.ends_with(&format!("/{tail}"))
    })?;
    let text = tree.read_text(&f.rel, 1 << 20).ok()?;
    gtaforge_core::mod_facts::ini_get(&text, &s.section, &s.key)
}

/// Location and settings of a mod (report: values from the mod; installed:
/// values from the game when `game_root` is given).
fn mod_extras(
    tree: &ModTree,
    game_root: Option<&Path>,
) -> (Option<gtaforge_core::mod_facts::Location>, Vec<SettingView>) {
    let (entry, location) = facts_and_location(tree);
    let settings = entry
        .map(|e| {
            e.settings
                .into_iter()
                .map(|fact| {
                    let shipped = shipped_value(tree, &fact);
                    let current = match game_root {
                        Some(root) => std::fs::read_to_string(root.join(&fact.file))
                            .ok()
                            .and_then(|t| {
                                gtaforge_core::mod_facts::ini_get(&t, &fact.section, &fact.key)
                            }),
                        None => shipped.clone(),
                    };
                    SettingView {
                        fact,
                        current,
                        shipped,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    (location, settings)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportFailure {
    pub path: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchReport {
    pub mods: Vec<ModReport>,
    /// Dependency downloads of the drop (LML, Script Hook V, gameconfig).
    pub deps: Vec<gtaforge_core::deps::dropped::DropReport>,
    /// A lone `gameconfig.xml` was dropped; LML needs the package.
    pub bare_gameconfig: bool,
    /// A mod of the batch loads through LML and LML is not in the game.
    pub lml_missing: bool,
    pub conflicts: Vec<Conflict>,
    pub failures: Vec<ImportFailure>,
    /// Number of vehicle parts that would be installed.
    pub installable: usize,
    /// Number of script parts that would be installed (M3).
    pub installable_scripts: usize,
    /// Map packs that can be installed (M4).
    pub installable_maps: usize,
    /// Number of unrecognised files the user mapped to a target.
    pub mapped: usize,
    /// Limit advisor for installed + this batch (`None` without a game).
    pub limits: Option<gtaforge_core::limits::Advice>,
    /// GTAForge keeps the gameconfig up by itself (A32), so the report does
    /// not show the handling-limit notes.
    pub limits_managed: bool,
    /// What the script mods of the batch need, against the game (M3 3.3).
    pub script_needs: Vec<gtaforge_core::script_needs::ScriptNeed>,
    /// Replacements of base-game models that can be installed (M5a).
    pub installable_replaces: usize,
    /// Game files the batch replaces that another mod replaces too (M5a).
    pub replace_conflicts: Vec<gtaforge_core::replace_install::ReplaceConflict>,
    /// Sum of the mods' install sizes.
    pub install_bytes: u64,
    /// Free space on the game's disk (`None` without a game).
    pub free_bytes: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModsInstallOutcome {
    pub tx_id: String,
    pub packs: Vec<String>,
    pub skipped: Vec<String>,
    /// Parts not installed because the user keeps the files already there.
    pub kept: Vec<String>,
    /// Settings files that got the user's own values back.
    pub restored: Vec<String>,
    /// A94: in-game MSAA was turned off; the values it had ("4,4").
    pub msaa_was: Option<String>,
}

/// Brings the game's `settings.xml` in line with the installed mods (A94):
/// MSAA off while one asks for it, the user's values back when none does.
/// A failure is logged and does not undo the mod change it follows.
pub(crate) fn sync_game_settings(
    state: &AppState,
    db: &gtaforge_core::db::Db,
) -> Option<gtaforge_core::game_settings::Synced> {
    let dir = state.settings_dir.as_ref()?;
    let journal = Journal::new(db, crate::commands::backups(db, state));
    match gtaforge_core::game_settings::sync(
        db,
        dir,
        &state.paths.build_dir().join("game-settings"),
        |root, plan| journal.apply(root, plan),
    ) {
        Ok(s) => {
            if s != gtaforge_core::game_settings::Synced::Same {
                tracing::info!(?s, "game settings synced");
            }
            Some(s)
        }
        Err(e) => {
            tracing::warn!(error = %e, "game settings not synced");
            None
        }
    }
}

fn installable(a: &Analysis) -> usize {
    ready(a, |d| matches!(d, PartDetail::Vehicle(_)))
}

fn installable_maps(a: &Analysis) -> usize {
    ready(a, |d| {
        matches!(d, PartDetail::Map(_) | PartDetail::Placement(_))
    })
}

/// Parts of any kind that would be installed: the one count the install
/// button uses, so a new kind cannot be left out (M5a test 1).
fn installable_parts(a: &Analysis) -> usize {
    ready(a, |d| !matches!(d, PartDetail::None))
}

fn installable_replaces(a: &Analysis) -> usize {
    ready(a, |d| matches!(d, PartDetail::Replace(_)))
}

/// Replace conflicts of the batch (M5a): with installed replacements and
/// within the batch.
fn replace_conflicts_of(
    state: &AppState,
    batch: &[BatchMod],
) -> CmdResult<Vec<gtaforge_core::replace_install::ReplaceConflict>> {
    use gtaforge_core::replace_install as ri;
    let installed = ri::installed_replaces(&lock(&state.db))?;
    let new: Vec<ri::NewReplace<'_>> = batch
        .iter()
        .flat_map(|m| {
            m.analysis
                .claims
                .iter()
                .enumerate()
                .filter_map(move |(i, c)| match &c.detail {
                    PartDetail::Replace(d)
                        if c.blocker.is_none() && c.question.is_none() && !d.files.is_empty() =>
                    {
                        Some(ri::NewReplace {
                            mod_id: &m.analysis.mod_id,
                            mod_name: &m.analysis.mod_name,
                            part_index: i,
                            detail: d,
                        })
                    }
                    _ => None,
                })
        })
        .collect();
    Ok(ri::conflicts(&installed, &new))
}

fn installable_scripts(a: &Analysis) -> usize {
    ready(a, |d| matches!(d, PartDetail::Script(_)))
}

fn ready(a: &Analysis, kind: impl Fn(&PartDetail) -> bool) -> usize {
    a.claims
        .iter()
        .filter(|c| {
            kind(&c.detail)
                && c.blocker.is_none()
                && c.question.is_none()
                && c.score >= engine::CONFIDENT
                && !c.is_off()
        })
        .count()
}

/// Compares the script parts of the batch with the game (M3 3.4): files
/// that exist, the same target twice, files of installed mods.
fn check_scripts(state: &AppState, batch: &mut [BatchMod]) -> CmdResult<()> {
    let Some(root) = crate::commands::game_now(state)
        .as_ref()
        .map(|g| g.root.clone())
    else {
        return Ok(());
    };
    gtaforge_core::script_check::annotate(&lock(&state.db), &root, batch)?;
    gtaforge_core::handlers::reshade_preset::annotate(&root, batch);
    gtaforge_core::handlers::oiv::annotate(&root, batch);
    Ok(())
}

/// Conflicts of the batch with the user's stored choices applied (what
/// the report shows and what the install uses).
fn conflicts_of(state: &AppState, batch: &[BatchMod]) -> CmdResult<Vec<Conflict>> {
    let (parts, installed) = conflict_parts(state, batch)?;
    let refs: Vec<PartRef<'_>> = parts
        .iter()
        .map(|(k, d)| PartRef { key: k, detail: d })
        .collect();
    let mut found = conflicts::find(&refs, &installed);
    let mut answers: std::collections::BTreeMap<
        String,
        std::collections::BTreeMap<String, String>,
    > = std::collections::BTreeMap::new();
    for c in &mut found {
        let key = c.answer_key();
        let parts: Vec<String> = c.suggestions.iter().map(|s| s.part().to_string()).collect();
        for part in parts {
            let mod_id = part.split('#').next().unwrap_or_default().to_string();
            let mine = answers.entry(mod_id.clone()).or_insert_with(|| {
                gtaforge_core::answers::load(&lock(&state.db), &mod_id).unwrap_or_default()
            });
            if let Some(choice) = mine.get(&key).and_then(|v| conflicts::Choice::parse(v)) {
                conflicts::apply_choice(c, &part, &choice);
            }
        }
    }
    Ok(found)
}

/// Owner name of the game's own packs in conflicts (the UI translates it).
const GAME_OWNER: &str = "GTA V";

type ConflictParts = (
    Vec<(String, gtaforge_core::handlers::vehicle::VehicleDetail)>,
    conflicts::InstalledIndex,
);

fn conflict_parts(state: &AppState, batch: &[BatchMod]) -> CmdResult<ConflictParts> {
    let again: Vec<String> = batch.iter().map(|m| m.analysis.mod_id.clone()).collect();
    let mut installed = mod_install::installed_index_except(&lock(&state.db), &again)?;
    // The game's own packs (M4): a map pack may not take one of their names.
    let game_root = crate::commands::game_now(state)
        .as_ref()
        .map(|g| g.root.clone());
    if let Some(root) = game_root {
        for name in gtaforge_core::compat::game_packs(&root) {
            let d = gtaforge_core::handlers::map::MapDetail {
                dlc_name: Some(name),
                ..Default::default()
            };
            installed.add(GAME_OWNER, &d.as_pack_detail());
        }
    }
    let parts: Vec<(String, _)> = batch
        .iter()
        .flat_map(|m| {
            m.analysis
                .claims
                .iter()
                .enumerate()
                .filter_map(|(i, c)| match &c.detail {
                    PartDetail::Vehicle(v) => {
                        Some((mod_install::part_key(&m.analysis.mod_id, i), v.clone()))
                    }
                    PartDetail::Map(d) => Some((
                        mod_install::part_key(&m.analysis.mod_id, i),
                        Box::new(d.as_pack_detail()),
                    )),
                    PartDetail::None
                    | PartDetail::Script(_)
                    | PartDetail::Placement(_)
                    | PartDetail::Replace(_)
                    | PartDetail::ReShade(_)
                    | PartDetail::Oiv(_) => None,
                })
        })
        .map(|(k, v)| (k, *v))
        .collect();
    Ok((parts, installed))
}

/// The user settles one conflict for a part of `mod_id`: `suggested`,
/// `skip` or `rename:<name>` (name conflicts only; the name is checked).
/// Stored for the mod; returns the updated report.
#[tauri::command]
pub async fn mods_choose_conflict(
    app: AppHandle,
    mod_id: String,
    kind: String,
    value: String,
    choice: String,
) -> CmdResult<BatchReport> {
    blocking(app, move |_, state| {
        let thumbs = state.paths.thumbs();
        let batch = lock(&state.batch);
        let parsed = conflicts::Choice::parse(&choice)
            .ok_or_else(|| CommandError::new("E_BAD_ANSWER", &choice))?;
        let (parts, installed) = conflict_parts(state, &batch)?;
        let refs: Vec<PartRef<'_>> = parts
            .iter()
            .map(|(k, d)| PartRef { key: k, detail: d })
            .collect();
        let found = conflicts::find(&refs, &installed);
        let Some(c) = found
            .iter()
            .find(|c| c.kind.as_str() == kind && c.value == value)
        else {
            return Err(CommandError::new("E_BAD_ANSWER", format!("{kind}:{value}")));
        };
        let Some(part) = c
            .suggestions
            .iter()
            .map(conflicts::Resolution::part)
            .find(|p| p.split('#').next() == Some(mod_id.as_str()))
        else {
            return Err(CommandError::new("E_BAD_ANSWER", &mod_id));
        };
        let mut check = c.clone();
        if !conflicts::apply_choice(&mut check, part, &parsed) {
            return Err(CommandError::new("E_BAD_ANSWER", &choice));
        }
        if let conflicts::Choice::Rename(name) = &parsed {
            conflicts::check_new_name(name, &refs, &installed)
                .map_err(|p| CommandError::new(p.code(), name))?;
        }
        let stored = (parsed != conflicts::Choice::Suggested).then(|| parsed.as_answer());
        gtaforge_core::answers::save(
            &lock(&state.db),
            &mod_id,
            &c.answer_key(),
            stored.as_deref(),
        )?;
        tracing::info!(mod_id = %mod_id, %kind, %value, %choice, "conflict choice");
        batch_report(state, &thumbs, &batch, Vec::new())
    })
    .await
}

/// Deletes store folders that belong neither to an installed mod nor to
/// the current batch (left over from earlier, uninstalled analyses).
fn clean_store(state: &AppState, keep: &[PathBuf]) {
    let store = crate::commands::store(&lock(&state.db), state);
    let installed = mod_install::installed_store_dirs(&lock(&state.db)).unwrap_or_default();
    let mut live: Vec<String> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&store) {
        for e in entries.flatten() {
            let dir = e.path();
            if installed
                .iter()
                .chain(keep.iter())
                .any(|p| p.starts_with(&dir))
            {
                live.push(e.file_name().to_string_lossy().into_owned());
            } else {
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(state.paths.thumbs()) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let id = name.split('.').next().unwrap_or_default();
            if !live.iter().any(|l| l == id) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Progress of a running [`mods_install`], sent as `mods://install-progress`:
/// `building` (merged packs, `done`/`total` packs) then `writing` (journal
/// steps into the game folder).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallProgress {
    pub stage: &'static str,
    pub done: usize,
    pub total: usize,
    /// `done` / `total` are bytes (writing, A49), not packs.
    pub bytes: bool,
}

/// Progress of one dropped item, sent as `mods://progress` while
/// [`mods_analyze`] runs. `report` is set when the item is done.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemProgress {
    pub index: usize,
    pub total: usize,
    pub path: String,
    pub name: String,
    /// `queued`, `reading`, `unpacking`, `analysing`, `done`, `failed`,
    /// `cancelled`.
    pub stage: &'static str,
    pub code: Option<String>,
    pub message: Option<String>,
    pub report: Option<std::sync::Arc<ModReport>>,
    /// While reading: bytes read of the archive's size; while unpacking:
    /// bytes written of the estimate (A49).
    pub done_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    /// Both phases together, 0..1: reading and unpacking weighted by their
    /// byte counts, so one bar moves steadily.
    pub ratio: Option<f64>,
}

/// Makes the mod's thumbnail from its best picture. The picture's path is
/// kept next to it (`<id>.src`), so a thumbnail made by an older rule (a
/// mod's game texture as its cover) is made again, or dropped when the mod
/// has no picture of its own.
fn ensure_thumbnail(thumbs: &Path, m: &BatchMod) {
    let (auto, _) = presentation::thumb_paths(thumbs, &m.analysis.mod_id);
    let src = auto.with_extension("src");
    let pick = presentation::pick_image(&m.tree);
    let made_from = std::fs::read_to_string(&src).ok();
    if auto.exists() && made_from.as_deref() == pick.as_deref() {
        return;
    }
    let _ = std::fs::remove_file(&auto);
    let _ = std::fs::remove_file(&src);
    if let Some(rel) = pick {
        match presentation::make_thumbnail(&m.tree.path(&rel), &auto) {
            Ok(()) => {
                let _ = std::fs::write(&src, &rel);
            }
            Err(e) => tracing::warn!(image = %rel, error = %e, "thumbnail not made"),
        }
    }
}

/// Thumbnails of the outfit pictures of a mod's add-on peds (A105).
fn ensure_ped_thumbs(thumbs: &Path, m: &BatchMod) {
    for c in &m.analysis.claims {
        let PartDetail::Map(d) = &c.detail else {
            continue;
        };
        let (Some(model), Some(rel)) = (d.peds.first(), d.ped_picture.as_ref()) else {
            continue;
        };
        let dest = presentation::ped_thumb_path(thumbs, &m.analysis.mod_id, model);
        if dest.exists() {
            continue;
        }
        if let Err(e) = presentation::make_thumbnail(&m.tree.path(rel), &dest) {
            tracing::warn!(image = %rel, error = %e, "ped thumbnail not made");
        }
    }
}

/// `data:` URLs of a mod's ped thumbnails, model → picture.
fn ped_pictures<'a>(
    thumbs: &Path,
    mod_id: &str,
    models: impl Iterator<Item = &'a String>,
) -> std::collections::BTreeMap<String, String> {
    models
        .filter_map(|m| {
            presentation::data_url(&presentation::ped_thumb_path(thumbs, mod_id, m))
                .map(|u| (m.clone(), u))
        })
        .collect()
}

/// Installed mods by id, with the name the Garage shows.
fn installed_names(db: &gtaforge_core::db::Db) -> std::collections::BTreeMap<String, String> {
    mod_install::installed(db)
        .unwrap_or_default()
        .into_iter()
        .map(|m| {
            let name = m
                .display_name
                .clone()
                .unwrap_or_else(|| presentation::clean_name(&m.name));
            (m.id, name)
        })
        .collect()
}

fn report_of(thumbs: &Path, m: &BatchMod) -> ModReport {
    let (location, settings) = mod_extras(&m.tree, None);
    ModReport {
        location,
        settings,
        clean_name: presentation::clean_name(&m.analysis.mod_name),
        display_name: presentation::display_name(&m.tree, &m.analysis),
        thumbnail: presentation::thumbnail_url(thumbs, &m.analysis.mod_id),
        ped_pictures: ped_pictures(
            thumbs,
            &m.analysis.mod_id,
            m.analysis.claims.iter().filter_map(|c| match &c.detail {
                PartDetail::Map(d) => d.peds.first(),
                _ => None,
            }),
        ),
        mapped: m.mapped.clone(),
        compat: None,
        installable: installable(&m.analysis),
        installable_scripts: installable_scripts(&m.analysis),
        installable_maps: installable_maps(&m.analysis),
        installable_parts: installable_parts(&m.analysis),
        installable_replaces: installable_replaces(&m.analysis),
        install_bytes: gtaforge_core::disk_usage::install_bytes(&m.tree, &m.analysis),
        installed_as: None,
        suit_models: Vec::new(),
        readmes: m
            .analysis
            .readmes
            .iter()
            .map(|rel| Readme {
                rel: rel.clone(),
                text: m.tree.read_text(rel, 16 * 1024).unwrap_or_default(),
            })
            .collect(),
        analysis: m.analysis.clone(),
    }
}

/// Compares names the way people count: `car2` before `car10`; digits
/// by value, other text without case.
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.chars() {
            let d = c.is_ascii_digit();
            match out.last_mut() {
                Some((kind, text)) if *kind == d => text.push(c),
                _ => out.push((d, c.to_string())),
            }
        }
        out
    }
    let (x, y) = (chunks(a), chunks(b));
    for (p, q) in x.iter().zip(&y) {
        let o = match (p, q) {
            ((true, m), (true, n)) => {
                let (m, n) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
                m.len().cmp(&n.len()).then_with(|| m.cmp(n))
            }
            _ => p.1.to_lowercase().cmp(&q.1.to_lowercase()),
        };
        if o != std::cmp::Ordering::Equal {
            return o;
        }
    }
    x.len().cmp(&y.len()).then_with(|| a.cmp(b))
}

/// Dropped items in natural order of their file names (the order the OS
/// hands over starts at the file the user grabbed).
fn sort_natural(mut paths: Vec<String>) -> Vec<String> {
    let name = |p: &String| {
        Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    paths.sort_by(|a, b| natural_cmp(&name(a), &name(b)));
    paths
}

/// Drops repeated paths (same file dropped twice, or given twice with a
/// different spelling), keeping the first.
fn dedupe_paths(paths: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    paths
        .into_iter()
        // Any part of a multi-part set stands for its first part (A45).
        .map(|p| {
            gtaforge_core::multipart::first_part(Path::new(&p))
                .to_string_lossy()
                .into_owned()
        })
        .filter(|p| {
            let key = std::fs::canonicalize(p)
                .map_or_else(|_| p.to_lowercase(), |c| c.to_string_lossy().to_lowercase());
            seen.insert(key)
        })
        .collect()
}

/// Imports and analyses dropped folders / archives, several at a time.
/// Every item reports its own progress (`mods://progress`); a failing item
/// does not stop the others. Replaces any earlier batch. Nothing is written
/// to the game. [`mods_cancel`] stops it.
/// `confirmed`: dropped items above 2 GiB the user agreed to unpack after
/// [`mods_precheck`] (A44); others that large fail with
/// `E_INTAKE_NEEDS_CONFIRM`.
#[tauri::command]
pub async fn mods_analyze(
    app: AppHandle,
    paths: Vec<String>,
    confirmed: Option<Vec<String>>,
) -> CmdResult<BatchReport> {
    blocking(app, move |app, state| {
        analyze_paths(state, paths, &confirmed.unwrap_or_default(), &|ev| {
            let _ = app.emit("mods://progress", ev);
        })
    })
    .await
}

/// One dropped item before analysis (A44, A45).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrecheckItem {
    /// The path that will be read (the first part of a set).
    pub path: String,
    pub name: String,
    pub parts: usize,
    pub packed: u64,
    pub unpacked: u64,
    /// Content of the archives inside, unpacked too (owner, 2026-12-12).
    pub nested: u64,
    pub nested_count: usize,
    /// Every nested size read from a listing (else partly estimated).
    pub nested_exact: bool,
    pub needs_confirm: bool,
    pub code: Option<String>,
    pub message: Option<String>,
}

/// What [`mods_precheck`] found: sizes, the store's free space and, for a
/// large mod, whether the store is on another disk than the game (A46).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Precheck {
    pub items: Vec<PrecheckItem>,
    pub store_dir: String,
    pub store_free: Option<u64>,
    /// Space the confirmed items need in the store (with the margin).
    pub needed: u64,
    pub enough_space: bool,
    /// A `GTAForge Mods` folder on the game's disk, offered when a large
    /// mod is dropped and the store is elsewhere (hard links need one disk).
    pub same_disk_suggestion: Option<String>,
}

/// Reads the dropped items' own listings (nothing is unpacked) so large
/// mods can be confirmed first (A44).
#[tauri::command]
pub async fn mods_precheck(app: AppHandle, paths: Vec<String>) -> CmdResult<Precheck> {
    blocking(app, move |_, state| Ok(precheck(state, paths))).await
}

pub(crate) fn precheck(state: &AppState, paths: Vec<String>) -> Precheck {
    use gtaforge_core::doctor::{DiskProbe, SystemProbes};
    let items: Vec<PrecheckItem> = dedupe_paths(paths)
        .into_iter()
        .map(|p| match intake::estimate(Path::new(&p)) {
            Ok(e) => PrecheckItem {
                path: e.path.to_string_lossy().into_owned(),
                needs_confirm: e.needs_confirmation(),
                name: e.name,
                parts: e.parts,
                packed: e.packed,
                unpacked: e.unpacked,
                nested: e.nested,
                nested_count: e.nested_count,
                nested_exact: e.nested_exact,
                code: None,
                message: None,
            },
            Err(err) => PrecheckItem {
                name: Path::new(&p)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path: p,
                parts: 1,
                packed: 0,
                unpacked: 0,
                nested: 0,
                nested_count: 0,
                nested_exact: true,
                needs_confirm: false,
                code: Some(err.code().to_string()),
                message: Some(err.detail()),
            },
        })
        .collect();
    let store = crate::commands::store(&lock(&state.db), state);
    let probe = store
        .ancestors()
        .find(|p| p.exists())
        .unwrap_or(&store)
        .to_path_buf();
    let store_free = SystemProbes.free_bytes(&probe);
    // The content and the archives inside it: unpacking needs both at its
    // peak (owner, 2026-12-12).
    let needed = items
        .iter()
        .map(|i| i.unpacked.saturating_add(i.nested))
        .sum::<u64>()
        + intake::SPACE_MARGIN;
    let large = items.iter().any(|i| i.needs_confirm);
    let game = crate::commands::game_now(state);
    let same_disk_suggestion = game.filter(|_| large).and_then(|g| {
        gtaforge_core::backup_location::other_volume_folder(
            &probe,
            &g.root,
            gtaforge_core::backup_location::Which::Store,
            &SystemProbes,
        )
        .map(|p| p.display().to_string())
    });
    Precheck {
        items,
        store_dir: store.display().to_string(),
        enough_space: store_free.is_none_or(|f| f >= needed),
        store_free,
        needed,
        same_disk_suggestion,
    }
}

/// The work of [`mods_analyze`]; `send` gets every progress event.
pub(crate) fn analyze_paths(
    state: &AppState,
    paths: Vec<String>,
    confirmed: &[String],
    send: &(dyn Fn(ItemProgress) + Sync),
) -> CmdResult<BatchReport> {
    if gtaforge_core::backup_location::moving_of(
        gtaforge_core::backup_location::Which::Store,
        &lock(&state.db),
    )? {
        return Err(CommandError::new(
            "E_STORE_MOVING",
            "the mod store is being moved",
        ));
    }
    let confirmed: Vec<String> = dedupe_paths(confirmed.to_vec())
        .into_iter()
        .map(|p| p.to_lowercase())
        .collect();
    {
        use std::sync::atomic::{AtomicUsize, Ordering};
        // One analysis at a time.
        if state.analysing.swap(true, Ordering::AcqRel) {
            tracing::info!("analysis already running; request ignored");
            return Err(CommandError::new(
                "E_ANALYSIS_BUSY",
                "an analysis is already running",
            ));
        }
        struct Running<'a>(&'a std::sync::atomic::AtomicBool);
        impl Drop for Running<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }
        let _running = Running(&state.analysing);
        let paths = sort_natural(dedupe_paths(paths));
        let _ = lock(&state.db).set_meta(
            gtaforge_core::db::keys::PENDING_ANALYSIS,
            &serde_json::to_string(&paths).unwrap_or_default(),
        );
        // Dependency downloads go their own way; the store never sees them.
        let paths = crate::dropped::take(state, paths)?;
        if paths.is_empty() && lock(&state.dropped).deps.is_empty() {
            lock(&state.db).delete_meta(gtaforge_core::db::keys::PENDING_ANALYSIS)?;
        }
        let store = crate::commands::store(&lock(&state.db), state);
        let thumbs = state.paths.thumbs();
        std::fs::create_dir_all(&store).map_err(|e| CommandError::new("E_IO", e))?;
        state.cancel.store(false, Ordering::Relaxed);
        let total = paths.len();
        let name_of = |p: &str| {
            Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        let emit = |index: usize,
                    stage: &'static str,
                    code: Option<String>,
                    message: Option<String>,
                    report: Option<std::sync::Arc<ModReport>>| {
            let ev = ItemProgress {
                index,
                total,
                path: paths[index].clone(),
                name: name_of(&paths[index]),
                stage,
                code,
                message,
                report,
                done_bytes: None,
                total_bytes: None,
                ratio: None,
            };
            send(ev);
        };
        let emit_bytes = |index: usize, b: Bytes| {
            send(ItemProgress {
                index,
                total: paths.len(),
                path: paths[index].clone(),
                name: name_of(&paths[index]),
                stage: b.stage,
                code: None,
                message: None,
                report: None,
                done_bytes: Some(b.done),
                total_bytes: Some(b.total),
                ratio: Some(b.ratio),
            });
        };
        for i in 0..total {
            emit(i, "queued", None, None, None);
        }
        let results: std::sync::Mutex<Vec<Option<Result<BatchMod, ImportFailure>>>> =
            std::sync::Mutex::new((0..total).map(|_| None).collect());
        let next = AtomicUsize::new(0);
        let workers = std::thread::available_parallelism()
            .map_or(2, |n| n.get())
            .clamp(1, 4)
            .min(total.max(1));
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= total {
                            break;
                        }
                        let p = &paths[i];
                        let name = name_of(p);
                        if state.cancel.load(Ordering::Relaxed) {
                            emit(i, "cancelled", Some("E_CANCELLED".into()), None, None);
                            continue;
                        }
                        let t0 = std::time::Instant::now();
                        emit(i, "unpacking", None, None, None);
                        let out = unpack_checked(state, p, &store, &confirmed, &|b| emit_bytes(i, b))
                            .and_then(|imp| {
                                emit(i, "analysing", None, None, None);
                                ModTree::from_import(&imp).map_err(|e| ("E_IO".to_string(), e.to_string()))
                            })
                            .map(|tree| {
                                // A new drop starts with every outfit ticked:
                                // earlier tick boxes are forgotten, and the
                                // known-problem ones go off again (owner, M6).
                                let _ = gtaforge_core::answers::forget_prefix(
                                    &lock(&state.db),
                                    &tree.id,
                                    &format!(
                                        "{}{}",
                                        gtaforge_core::answers::VARIANT,
                                        handlers::ped::OFF_PREFIX
                                    ),
                                );
                                // M7a: a download link Windows noted on the
                                // file fills the mod's link for packs.
                                let _ = gtaforge_core::gfpack::remember_zone_link(
                                    &lock(&state.db),
                                    &tree.id,
                                    Path::new(p),
                                );
                                let mut analysis = analyse(state, &tree);
                                let mapped = mappings_for(state, &tree, &mut analysis);
                                BatchMod { tree, analysis, mapped }
                            });
                        let secs = t0.elapsed().as_secs_f64();
                        let stored = match out {
                            Ok(m) => {
                                tracing::info!(item = %name, secs, claims = m.analysis.claims.len(), "mod analysed");
                                ensure_thumbnail(&thumbs, &m);
                                ensure_ped_thumbs(&thumbs, &m);
                                emit(i, "done", None, None, Some(std::sync::Arc::new(report_of(&thumbs, &m))));
                                Ok(m)
                            }
                            Err((code, message)) => {
                                let stage = if code == "E_CANCELLED" { "cancelled" } else { "failed" };
                                tracing::warn!(item = %name, secs, %code, %message, "mod not analysed");
                                emit(i, stage, Some(code.clone()), Some(message.clone()), None);
                                Err(ImportFailure { path: p.clone(), code, message })
                            }
                        };
                        lock(&results)[i] = Some(stored);
                    }
                });
            }
        });
        let mut batch = Vec::new();
        let mut failures = Vec::new();
        for (i, r) in results
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .into_iter()
            .enumerate()
        {
            match r {
                Some(Ok(m)) => batch.push(m),
                Some(Err(f)) => failures.push(f),
                None => failures.push(ImportFailure {
                    path: paths[i].clone(),
                    code: "E_CANCELLED".into(),
                    message: "cancelled".into(),
                }),
            }
        }
        let keep: Vec<PathBuf> = batch.iter().map(|m| m.tree.root.clone()).collect();
        clean_store(state, &keep);
        let t0 = std::time::Instant::now();
        check_scripts(state, &mut batch)?;
        let report = batch_report(state, &thumbs, &batch, failures)?;
        tracing::info!(
            mods = batch.len(),
            secs = t0.elapsed().as_secs_f64(),
            "report ready"
        );
        *lock(&state.batch) = batch;
        Ok(report)
    }
}

/// Estimates, checks size and space, then unpacks one dropped item into the
/// store (A44); `on_bytes(done, estimate)` at most a few times a second.
fn unpack_checked(
    state: &AppState,
    p: &str,
    store: &Path,
    confirmed: &[String],
    on_bytes: &(dyn Fn(Bytes) + Sync),
) -> Result<intake::Imported, (String, String)> {
    use gtaforge_core::doctor::{DiskProbe, SystemProbes};
    let coded = |e: intake::IntakeError| (e.code().to_string(), e.detail());
    let est = intake::estimate(Path::new(p)).map_err(coded)?;
    if est.needs_confirmation() && !confirmed.contains(&p.to_lowercase()) {
        return Err((
            "E_INTAKE_NEEDS_CONFIRM".into(),
            format!("{}: {} bytes, not confirmed", est.name, est.budget()),
        ));
    }
    // Checked before anything is unpacked: the content, the archives
    // inside it, and the margin.
    let need = est.budget() + intake::SPACE_MARGIN;
    if let Some(free) = SystemProbes.free_bytes(store)
        && free < need
    {
        return Err((
            "E_NO_SPACE".into(),
            format!("{need} bytes needed, {free} free"),
        ));
    }
    let last = std::sync::Mutex::new(None::<(std::time::Instant, intake::Phase)>);
    intake::import_with_progress(
        Path::new(p),
        store,
        // The safety budget covers the archives inside as well; the ratio
        // and depth checks are unchanged.
        IntakeLimits::for_estimate(est.budget()),
        &state.cancel,
        &|phase, done| {
            let mut l = lock(&last);
            // At most 5 events a second, but a new phase is shown at once.
            if l.is_none_or(|(t, ph)| {
                ph != phase || t.elapsed() >= std::time::Duration::from_millis(200)
            }) {
                *l = Some((std::time::Instant::now(), phase));
                on_bytes(Bytes::of(phase, done, est.packed, est.unpacked));
            }
        },
    )
    .map_err(coded)
}

/// One byte-progress event of an import (A49).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bytes {
    pub stage: &'static str,
    pub done: u64,
    pub total: u64,
    pub ratio: f64,
}

impl Bytes {
    /// `done` bytes of `phase`; the ratio counts reading the archive
    /// (`packed`) and writing its content (`unpacked`) as one job. `done`
    /// is not capped: archives inside the archive are unpacked after the
    /// estimate is used up, and the UI shows those bytes still growing
    /// (owner test 2026-12-12: the strip stood at 100 % for half a minute).
    pub(crate) fn of(phase: intake::Phase, done: u64, packed: u64, unpacked: u64) -> Self {
        let all = (packed + unpacked).max(1) as f64;
        let (stage, total, before) = match phase {
            intake::Phase::Reading => ("reading", packed, 0),
            intake::Phase::Unpacking => ("unpacking", unpacked, packed),
        };
        Self {
            stage,
            done,
            total,
            ratio: ((before + done.min(total)) as f64 / all).min(1.0),
        }
    }
}

/// The Dismemberment mod's ASI, as a script names it (A112).
const DISMEMBERMENT: &[u8] = b"DismembermentASI.asi";

/// Analyses `tree` with the handlers configured by the mod's stored answers.
fn analyse(state: &AppState, tree: &ModTree) -> engine::Analysis {
    let mut answers = gtaforge_core::answers::load(&lock(&state.db), &tree.id).unwrap_or_default();
    let run = |answers: &std::collections::BTreeMap<String, String>| {
        let hs = handlers::with_answers(answers);
        let refs: Vec<&dyn Handler> = hs.iter().map(AsRef::as_ref).collect();
        engine::analyze(&refs, tree)
    };
    let mut a = run(&answers);
    // A110: an add-on ped outfit the owner found broken starts unticked
    // (once: the user may tick it again) and carries a warning.
    #[cfg(not(test))]
    let issues = gtaforge_core::compat::outfit_known_issues();
    #[cfg(test)]
    let issues = lock(&TEST_OUTFIT_ISSUES).clone();
    let off_key = |model: &str| {
        format!(
            "{}{}{}",
            gtaforge_core::answers::VARIANT,
            handlers::ped::OFF_PREFIX,
            model.to_ascii_lowercase()
        )
    };
    let mut changed = false;
    for (_, model, _) in gtaforge_core::compat::outfit_hits(tree, &a, &issues) {
        let key = off_key(&model);
        if let std::collections::btree_map::Entry::Vacant(v) = answers.entry(key) {
            let _ = gtaforge_core::answers::save(&lock(&state.db), &tree.id, v.key(), Some("skip"));
            v.insert("skip".into());
            changed = true;
        }
    }
    if changed {
        a = run(&answers);
    }
    // A112: a script that calls the Dismemberment ASI by name works
    // better with that mod; a hint, never a blocker.
    for c in &mut a.claims {
        let PartDetail::Oiv(p) = &c.detail else {
            continue;
        };
        let uses = p.root_files.iter().any(|f| {
            let d = f.dest.to_ascii_lowercase();
            d.starts_with("scripts/")
                && (d.ends_with(".ndll") || d.ends_with(".dll"))
                && std::fs::metadata(tree.path(&f.source)).is_ok_and(|m| m.len() < 32 << 20)
                && std::fs::read(tree.path(&f.source))
                    .is_ok_and(|b| b.windows(DISMEMBERMENT.len()).any(|w| w == DISMEMBERMENT))
        });
        if uses {
            c.infos
                .push(engine::Note::new("optional_dismemberment", &[]));
        }
    }
    let hits: Vec<(usize, [String; 2])> = gtaforge_core::compat::outfit_hits(tree, &a, &issues)
        .into_iter()
        .map(|(i, _, e)| (i, [e.issue.clone(), e.english().to_owned()]))
        .collect();
    for (i, issue) in hits {
        if let Some(c) = a.claims.get_mut(i) {
            c.warnings.push(engine::Note::new(
                "ped_known_issue",
                &issue.each_ref().map(String::as_str),
            ));
        }
    }
    // A113: a replace package the owner found broken installs switched
    // off (the Garage switches it on) and carries a warning.
    let packages = gtaforge_core::compat::package_known_issues();
    let hits: Vec<(usize, [String; 2])> = gtaforge_core::compat::package_hits(tree, &a, &packages)
        .into_iter()
        .map(|(i, e)| (i, [e.issue.clone(), e.english().to_owned()]))
        .collect();
    for (i, issue) in hits {
        if let Some(c) = a.claims.get_mut(i) {
            c.warnings.push(engine::Note::new(
                gtaforge_core::oiv_files::PACKAGE_KNOWN_ISSUE,
                &issue.each_ref().map(String::as_str),
            ));
        }
    }
    a
}

fn batch_report(
    state: &AppState,
    thumbs: &Path,
    batch: &[BatchMod],
    failures: Vec<ImportFailure>,
) -> CmdResult<BatchReport> {
    // Every lock below is taken and released in its own statement: a guard
    // kept by a temporary until the end of a long expression and taken again
    // inside it deadlocks (M2-final A1).
    let game = crate::commands::game_now(state);
    let conflicts = conflicts_of(state, batch)?;
    let replace_conflicts = replace_conflicts_of(state, batch)?;
    let limits_managed = game
        .as_ref()
        .is_some_and(|g| crate::commands::limits_can_manage(state, g));
    let installed = mod_install::installed_usage(&lock(&state.db)).unwrap_or_default();
    let limits = game.as_ref().map(|g| {
        gtaforge_core::limits::advise(g.build, &g.root, installed, mod_install::batch_usage(batch))
    });
    let mut lml_missing = false;
    let dropped = match &game {
        Some(g) => crate::dropped::reports(state, g)?,
        None => Vec::new(),
    };
    let bare_gameconfig = lock(&state.dropped).bare_gameconfig;
    let mut script_needs = match &game {
        Some(g) => {
            let deps = crate::commands::dep_statuses(state, g)?;
            lml_missing = deps.iter().any(|d| {
                d.id == gtaforge_core::deps::dropped::LML
                    && d.state == gtaforge_core::deps::DepState::Missing
            }) && batch.iter().any(|m| {
                m.analysis.claims.iter().any(|c| {
                    c.blocker.is_none()
                        && !c.is_off()
                        && c.needs
                            .iter()
                            .any(|n| n == gtaforge_core::deps::dropped::LML)
                })
            });
            let mods: Vec<(&str, &engine::Analysis)> = batch
                .iter()
                .map(|m| (m.analysis.mod_name.as_str(), &m.analysis))
                .collect();
            gtaforge_core::script_needs::script_needs(
                &mods,
                &deps,
                &state.manifest,
                g.build,
                &g.root,
            )
        }
        None => Vec::new(),
    };
    // Script Hook V of the same drop is installed first (it brings an ASI
    // loader too), when it is for this game build.
    let brings_shv = dropped.iter().any(|d| {
        d.dep_id == gtaforge_core::deps::dropped::SHV
            && d.can_install
            && !d.notes.iter().any(|n| n.code == "buildMismatch")
    });
    if brings_shv {
        use gtaforge_core::script_needs::NeedState;
        for n in &mut script_needs {
            if (n.id == gtaforge_core::deps::dropped::SHV || n.id == "asi-loader")
                && matches!(n.state, NeedState::Missing | NeedState::Incompatible)
            {
                n.state = NeedState::InBatch;
            }
        }
    }
    let issues = gtaforge_core::compat::known_issues();
    // Only files of the sizes the entries name are hashed (M4 close).
    let issue_sizes = gtaforge_core::compat::sizes_of(issues.iter().map(|i| i.size));
    // Packs a mod may read from (A35): the game's, packs installed under
    // their own name, and the batch's packs (a car pack another mod reads
    // from is not merged, M4 4.9).
    let mut packs = game
        .as_ref()
        .map(|g| gtaforge_core::compat::game_packs(&g.root))
        .unwrap_or_default();
    packs.extend(mod_install::own_pack_names(&lock(&state.db)).unwrap_or_default());
    for m in batch {
        for c in &m.analysis.claims {
            let name = match &c.detail {
                PartDetail::Vehicle(v)
                    if matches!(
                        v.source,
                        gtaforge_core::handlers::vehicle::VehicleSource::Pack { .. }
                    ) =>
                {
                    v.dlc_name.as_ref()
                }
                PartDetail::Map(d) => d.dlc_name.as_ref(),
                _ => None,
            };
            packs.extend(name.map(|n| n.to_ascii_lowercase()));
        }
    }
    let garage_names = installed_names(&lock(&state.db));
    // Add-on ped spawn names installed or in this batch (A112 suits).
    let mut ped_names: Vec<String> = mod_install::installed(&lock(&state.db))
        .unwrap_or_default()
        .iter()
        .flat_map(|m| m.parts.iter().flat_map(|p| p.peds.clone()))
        .collect();
    ped_names.extend(batch.iter().flat_map(|m| {
        m.analysis
            .claims
            .iter()
            .filter(|c| c.blocker.is_none() && !c.is_off())
            .filter_map(|c| match &c.detail {
                PartDetail::Map(d) => d.peds.first().cloned(),
                _ => None,
            })
    }));
    Ok(BatchReport {
        mods: batch
            .iter()
            .map(|m| {
                let mut r = report_of(thumbs, m);
                r.installed_as = garage_names.get(&m.analysis.mod_id).cloned();
                r.suit_models = suits_of(m)
                    .into_iter()
                    .map(|(suit, model)| SuitModel {
                        installed: (!model.eq_ignore_ascii_case("player"))
                            .then(|| ped_names.iter().any(|p| p.eq_ignore_ascii_case(&model))),
                        suit,
                        model,
                    })
                    .collect();
                let texts: Vec<String> = r.readmes.iter().map(|x| x.text.clone()).collect();
                let c = gtaforge_core::compat::evaluate(
                    &m.analysis,
                    &script_needs,
                    game.as_ref().and_then(|g| g.build),
                    &issues,
                    &|| gtaforge_core::compat::tree_hashes_sized(&m.tree, &issue_sizes),
                    &texts,
                );
                // A42: a known issue the chosen compatibility patch fixes.
                let c = gtaforge_core::compat::with_compat_patch(
                    c,
                    &issues,
                    game.as_ref().and_then(|g| g.build),
                    &chosen_patches(&m.analysis),
                );
                // A35: a pack the game lacks is a warning only.
                r.compat = Some(gtaforge_core::compat::with_pack_refs(
                    c,
                    &m.analysis,
                    &|name| game.is_none() || packs.contains(name),
                ));
                r
            })
            .collect(),
        deps: dropped,
        bare_gameconfig,
        lml_missing,
        conflicts,
        failures,
        installable: batch.iter().map(|m| installable(&m.analysis)).sum(),
        installable_scripts: batch.iter().map(|m| installable_scripts(&m.analysis)).sum(),
        installable_maps: batch.iter().map(|m| installable_maps(&m.analysis)).sum(),
        mapped: batch.iter().map(mapped_count).sum(),
        limits_managed,
        limits,
        script_needs,
        installable_replaces: batch
            .iter()
            .map(|m| installable_replaces(&m.analysis))
            .sum(),
        replace_conflicts,
        install_bytes: batch
            .iter()
            .map(|m| gtaforge_core::disk_usage::install_bytes(&m.tree, &m.analysis))
            .sum(),
        free_bytes: game.as_ref().and_then(|g| {
            use gtaforge_core::doctor::DiskProbe;
            gtaforge_core::doctor::SystemProbes.free_bytes(&g.root)
        }),
    })
}

/// Disk use of GTAForge as last scanned (instant, from the database).
#[tauri::command]
pub async fn disk_usage_cached(
    app: AppHandle,
) -> CmdResult<Option<gtaforge_core::disk_usage::Usage>> {
    crate::commands::blocking(app, |_, state| {
        Ok(gtaforge_core::disk_usage::cached(&lock(&state.db))?)
    })
    .await
}

/// Scans the disk again ("Yenile") and keeps the result. The database
/// lock is held only to read the rows and to save the result, never while
/// the disk is walked, so no other command waits for the scan. Progress
/// (folders and files read) goes out as `disk-usage://progress`.
#[tauri::command]
pub async fn disk_usage_scan(app: AppHandle) -> CmdResult<gtaforge_core::disk_usage::Usage> {
    crate::commands::blocking(app, |app, state| {
        let game = crate::commands::current_game(state)?;
        let (input, store, backups) = {
            let db = lock(&state.db);
            (
                gtaforge_core::disk_usage::read_input(&db)?,
                crate::commands::store(&db, state),
                crate::commands::backups(&db, state),
            )
        };
        let mut last = std::time::Instant::now();
        let usage =
            gtaforge_core::disk_usage::measure(&input, &game.root, &store, &backups, &mut |done| {
                if last.elapsed() >= std::time::Duration::from_millis(100) {
                    last = std::time::Instant::now();
                    let _ = app.emit("disk-usage://progress", done);
                }
            });
        gtaforge_core::disk_usage::save(&lock(&state.db), &usage)?;
        tracing::info!(total_real = usage.total_real, "disk usage scanned");
        Ok(usage)
    })
    .await
}

/// sha256 of the originals of the files whose compatibility patch is
/// chosen (A42).
fn chosen_patches(a: &engine::Analysis) -> Vec<String> {
    a.claims
        .iter()
        .filter_map(|c| match &c.detail {
            PartDetail::Script(sd) => Some(sd.compat_patch.iter()),
            _ => None,
        })
        .flatten()
        .filter(|p| p.state == gtaforge_core::compat_patch::PatchState::On)
        .map(|p| p.sha256.clone())
        .collect()
}

/// Mapped (not skipped) unrecognised files of one mod.
fn mapped_count(m: &BatchMod) -> usize {
    m.mapped
        .iter()
        .filter(|(rel, t)| t.as_str() != "skip" && m.analysis.unclaimed.contains(rel))
        .count()
}

/// The user's mappings, over the places the owner's data gives for
/// unrecognised files (`data/mod-facts.json` `files`); adds a report note
/// for the latter.
fn mappings_for(
    state: &AppState,
    tree: &ModTree,
    analysis: &mut Analysis,
) -> std::collections::BTreeMap<String, String> {
    let mut out = facts_of(tree)
        .map(|e| gtaforge_core::mod_facts::auto_mappings(&e, &analysis.unclaimed))
        .unwrap_or_default();
    if !out.is_empty() {
        let list: Vec<String> = out
            .iter()
            .map(|(rel, to)| format!("{} → {to}", rel.rsplit('/').next().unwrap_or(rel)))
            .collect();
        analysis
            .infos
            .push(engine::Note::new("facts_files", &[&list.join(", ")]));
    }
    out.extend(stored_mappings(state, &tree.id));
    out
}

fn stored_mappings(state: &AppState, mod_id: &str) -> std::collections::BTreeMap<String, String> {
    let all = gtaforge_core::answers::load(&lock(&state.db), mod_id).unwrap_or_default();
    gtaforge_core::answers::with_prefix(&all, gtaforge_core::answers::MAP)
}

/// Maps one unrecognised file of an analysed mod to a target (`skip`,
/// `root`, `scripts`). The target is checked against the write policy and
/// the current game folder (an existing file is never replaced). Stored for
/// the mod, so the same mod is not asked again; returns the updated report.
#[tauri::command]
pub async fn mods_map_file(
    app: AppHandle,
    mod_id: String,
    rel: String,
    target: String,
) -> CmdResult<BatchReport> {
    blocking(app, move |_, state| map_file(state, mod_id, rel, target)).await
}

/// The work of [`mods_map_file`] (also used by tests and the M2-final run).
pub(crate) fn map_file(
    state: &AppState,
    mod_id: String,
    rel: String,
    target: String,
) -> CmdResult<BatchReport> {
    let thumbs = state.paths.thumbs();
    let game = current_game(state)?;
    let mut batch = lock(&state.batch);
    let Some(m) = batch.iter_mut().find(|m| m.analysis.mod_id == mod_id) else {
        return Err(CommandError::new("E_BAD_ID", &mod_id));
    };
    if !m.analysis.unclaimed.contains(&rel) {
        return Err(CommandError::new("E_BAD_ANSWER", &rel));
    }
    let t = mod_install::MapTarget::parse(&target)
        .ok_or_else(|| CommandError::new("E_BAD_ANSWER", &target))?;
    mod_install::mapped_path(&rel, t, &game.root).map_err(|e| CommandError::new(e.code(), e))?;
    let key = format!("{}{rel}", gtaforge_core::answers::MAP);
    let stored = (t != mod_install::MapTarget::Skip).then_some(target.as_str());
    gtaforge_core::answers::save(&lock(&state.db), &mod_id, &key, stored)?;
    match stored {
        Some(v) => {
            m.mapped.insert(rel.clone(), v.to_string());
        }
        None => {
            m.mapped.remove(&rel);
        }
    }
    tracing::info!(mod_id = %mod_id, file = %rel, %target, "file mapped");
    batch_report(state, &thumbs, &batch, Vec::new())
}

/// Answers a question of an analysed mod (e.g. which variant to install).
/// The answer is stored for the mod and the mod is analysed again; returns
/// the whole updated report. Earlier failures of the batch are not repeated.
#[tauri::command]
pub async fn mods_answer(
    app: AppHandle,
    mod_id: String,
    key: String,
    value: String,
) -> CmdResult<BatchReport> {
    blocking(app, move |_, state| answer(state, mod_id, key, value)).await
}

/// The work of [`mods_answer`] (also used by tests and the M2-final run).
pub(crate) fn answer(
    state: &AppState,
    mod_id: String,
    key: String,
    value: String,
) -> CmdResult<BatchReport> {
    let thumbs = state.paths.thumbs();
    let mut batch = lock(&state.batch);
    let Some(m) = batch.iter_mut().find(|m| m.analysis.mod_id == mod_id) else {
        return Err(CommandError::new("E_BAD_ID", &mod_id));
    };
    let valid = m.analysis.claims.iter().any(|c| {
        c.question
            .as_ref()
            .is_some_and(|q| q.key == key && q.options.iter().any(|o| o.id == value))
            // A42: the compatibility patch choice of an offered file.
            || match &c.detail {
                PartDetail::Script(sd) => {
                    [gtaforge_core::compat_patch::YES, gtaforge_core::compat_patch::NO]
                        .contains(&value.as_str())
                        && sd.compat_patch.iter().any(|p| {
                            p.key() == key
                                && matches!(
                                    p.state,
                                    gtaforge_core::compat_patch::PatchState::Off
                                        | gtaforge_core::compat_patch::PatchState::On
                                )
                        })
                }
                // M5a: keep the installed version of a replaced model, or not.
                PartDetail::Replace(d) => {
                    ["keep", "new"].contains(&value.as_str())
                        && key
                            == format!(
                                "{}{}",
                                gtaforge_core::answers::VARIANT,
                                gtaforge_core::handlers::replace::winner_key(&d.model)
                            )
                }
                // A89: install a package's non-Bink-2 movies, or not.
                PartDetail::Oiv(p) => {
                    let variant = |k: String| format!("{}{k}", gtaforge_core::answers::VARIANT);
                    (["install", "skip"].contains(&value.as_str())
                        && !p.movies.is_empty()
                        && key == variant(gtaforge_core::oiv::movies_key(&p.dir)))
                        // The package's shader files, ticked in or not.
                        || (["install", "skip"].contains(&value.as_str())
                            && p.shaders.is_some()
                            && key == variant(gtaforge_core::oiv::shaders_key(&p.dir)))
                        // A92: the package's own ReShade build, or the user's.
                        || (["use", "keep"].contains(&value.as_str())
                            && p.reshade_build.is_some()
                            && key == variant(gtaforge_core::oiv::reshade_build_key(&p.dir)))
                        // A94: MSAA off for a package that asks for it.
                        || ([gtaforge_core::game_settings::OFF, gtaforge_core::game_settings::KEEP]
                            .contains(&value.as_str())
                            && p.msaa_off.is_some()
                            && key == variant(gtaforge_core::oiv::msaa_key(&p.dir)))
                        // A135: the ReShade preset the package's look starts with.
                        || (p.reshade_preset.as_ref().is_some_and(|r| {
                            value == gtaforge_core::oiv::PRESET_KEEP
                                || r.options.contains(&value)
                        }) && key == variant(gtaforge_core::oiv::preset_key(&p.dir)))
                        // M4.5b: another layout of the mod, once one is chosen.
                        || (p.variant_key.as_ref().is_some_and(|k| key == variant(k.clone()))
                            && p.variants.iter().any(|v| v.dir == value))
                        // M6a: an optional add-on, ticked or not.
                        || (["on", "off"].contains(&value.as_str())
                            && p.addons.iter().any(|a| {
                                a.blocked.is_none()
                                    && key == variant(gtaforge_core::oiv::addon_key(&a.dir))
                            }))
                }
                // A105/A106: an add-on ped's tick box, its female / male
                // choice (its own or the mod's) and its alternative texture.
                PartDetail::Map(d) if !d.peds.is_empty() => {
                    use gtaforge_core::handlers::ped;
                    let variant = |k: String| format!("{}{k}", gtaforge_core::answers::VARIANT);
                    let gender = ["female", "male"].contains(&value.as_str());
                    d.peds.iter().any(|model| {
                        let m = model.to_ascii_lowercase();
                        (["install", "skip"].contains(&value.as_str())
                            && key == variant(format!("{}{m}", ped::OFF_PREFIX)))
                            || (gender && key == variant(format!("{}{m}", ped::ANSWER_PREFIX)))
                            || (["on", "off"].contains(&value.as_str())
                                && d.ped_alt.is_some()
                                && key == variant(format!("{}{m}", ped::ALT_PREFIX)))
                            // A114: a set of alternative component files.
                            || (["on", "off"].contains(&value.as_str())
                                && d.ped_parts.iter().any(|p| {
                                    key == variant(format!("{}{m}:{}", ped::PART_PREFIX, p.key))
                                }))
                    }) || (gender && key == variant(ped::GENDER_KEY.to_string()))
                }
                _ => false,
            }
    });
    if !valid {
        return Err(CommandError::new(
            "E_BAD_ANSWER",
            format!("{key} = {value}"),
        ));
    }
    gtaforge_core::answers::save(&lock(&state.db), &mod_id, &key, Some(&value))?;
    // M6: the card's female / male choice is for every outfit, in one step:
    // it also drops each outfit's own earlier exception.
    let gender_key = format!(
        "{}{}",
        gtaforge_core::answers::VARIANT,
        gtaforge_core::handlers::ped::GENDER_KEY
    );
    if key == gender_key {
        for c in &m.analysis.claims {
            if let PartDetail::Map(d) = &c.detail {
                for model in &d.peds {
                    let k = format!(
                        "{}{}{}",
                        gtaforge_core::answers::VARIANT,
                        gtaforge_core::handlers::ped::ANSWER_PREFIX,
                        model.to_ascii_lowercase()
                    );
                    gtaforge_core::answers::save(&lock(&state.db), &mod_id, &k, None)?;
                }
            }
        }
    }
    // M6a: ticking an add-on unticks the ones it cannot go with.
    if value == "on" {
        let variant = |k: String| format!("{}{k}", gtaforge_core::answers::VARIANT);
        let others: Vec<String> = m
            .analysis
            .claims
            .iter()
            .filter_map(|c| match &c.detail {
                PartDetail::Oiv(p) => Some(p.addons.iter()),
                _ => None,
            })
            .flatten()
            .filter(|a| key == variant(gtaforge_core::oiv::addon_key(&a.dir)))
            .flat_map(|a| a.conflicts.iter())
            .map(|d| variant(gtaforge_core::oiv::addon_key(d)))
            .collect();
        for k in others {
            gtaforge_core::answers::save(&lock(&state.db), &mod_id, &k, Some("off"))?;
        }
    }
    // M6a: an add-on tick changes nothing the handlers detect, so the
    // analysis is changed in place; analysing a large mod again (NVE) made
    // every click slow (owner, T3+T4).
    let addon_variant = |d: &str| {
        format!(
            "{}{}",
            gtaforge_core::answers::VARIANT,
            gtaforge_core::oiv::addon_key(d)
        )
    };
    let addon = m.analysis.claims.iter().find_map(|c| match &c.detail {
        PartDetail::Oiv(p) => p
            .addons
            .iter()
            .find(|a| key == addon_variant(&a.dir))
            .map(|a| (a.dir.clone(), a.conflicts.clone())),
        _ => None,
    });
    if let Some((dir, conflicts)) = addon {
        let on = value == "on";
        for c in &mut m.analysis.claims {
            if let PartDetail::Oiv(p) = &mut c.detail {
                for a in &mut p.addons {
                    if a.dir == dir {
                        a.selected = on;
                    } else if on && conflicts.contains(&a.dir) {
                        a.selected = false;
                    }
                }
            }
        }
        tracing::info!(mod_id = %mod_id, %key, %value, "add-on ticked");
        return batch_report(state, &thumbs, &batch, Vec::new());
    }
    let mut analysis = analyse(state, &m.tree);
    let mapped = mappings_for(state, &m.tree, &mut analysis);
    m.analysis = analysis;
    m.mapped = mapped;
    tracing::info!(mod_id = %mod_id, %key, %value, "question answered");
    check_scripts(state, &mut batch)?;
    batch_report(state, &thumbs, &batch, Vec::new())
}

/// The analysed batch waiting on the Install screen (the report survives a
/// page change); `None` when there is none.
#[tauri::command]
pub async fn mods_current(app: AppHandle) -> CmdResult<Option<BatchReport>> {
    blocking(app, move |_, state| {
        let thumbs = state.paths.thumbs();
        let mut batch = lock(&state.batch);
        if batch.is_empty() && lock(&state.dropped).deps.is_empty() {
            return Ok(None);
        }
        check_scripts(state, &mut batch)?;
        batch_report(state, &thumbs, &batch, Vec::new()).map(Some)
    })
    .await
}

/// Paths of an analysis left from an earlier run of the app (offered again
/// after a restart); only the ones that still exist.
#[tauri::command]
pub async fn mods_pending(app: AppHandle) -> CmdResult<Vec<String>> {
    blocking(app, move |_, state| {
        if !lock(&state.batch).is_empty() {
            return Ok(Vec::new());
        }
        let saved = lock(&state.db)
            .get_meta(gtaforge_core::db::keys::PENDING_ANALYSIS)?
            .unwrap_or_default();
        let paths: Vec<String> = serde_json::from_str(&saved).unwrap_or_default();
        Ok(paths
            .into_iter()
            .filter(|p| Path::new(p).exists())
            .collect())
    })
    .await
}

/// Drops the analysed batch ("Vazgeç"); nothing is installed.
#[tauri::command]
pub async fn mods_discard(app: AppHandle) -> CmdResult<()> {
    blocking(app, move |_, state| {
        lock(&state.batch).clear();
        crate::dropped::clear(state);
        lock(&state.db).delete_meta(gtaforge_core::db::keys::PENDING_ANALYSIS)?;
        clean_store(state, &[]);
        Ok(())
    })
    .await
}

/// Disables an installed mod for a while (M3.5): its files leave the game
/// through the journal (its pack is rebuilt without it), its stored copy and
/// answers stay; the Garage keeps a snapshot.
#[tauri::command]
pub async fn mods_disable(app: AppHandle, id: String) -> CmdResult<()> {
    blocking(app, move |app, state| {
        disable_mod(state, &id, &|p| {
            let _ = app.emit("mods://remove-progress", p);
        })
    })
    .await
}

/// The work of [`mods_disable`].
pub(crate) fn disable_mod(
    state: &AppState,
    id: &str,
    send: &(dyn Fn(RemoveProgress) + Sync),
) -> CmdResult<()> {
    let id = id.to_string();
    tracing::info!(mod_id = %id, "disable requested");
    {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let snapshot = mod_install::installed(&lock(&state.db))?
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| CommandError::new("E_MOD_NOT_INSTALLED", &id))?;
        let (_, store) = mod_install::store_of(&lock(&state.db), &id)?
            .ok_or_else(|| CommandError::new("E_MOD_NOT_INSTALLED", &id))?;
        remove_mods(state, &game.root, std::slice::from_ref(&id), send, true)?;
        mod_install::record_disabled(&lock(&state.db), &snapshot, &store)?;
        tracing::info!(mod_id = %id, "mod disabled");
        Ok(())
    }
}

/// Puts a disabled mod back: its stored copy goes through the normal
/// install (checks and conflicts again).
#[tauri::command]
pub async fn mods_enable(app: AppHandle, id: String) -> CmdResult<ModsInstallOutcome> {
    blocking(app, move |app, state| {
        enable_mod(state, &id, &|p| {
            let _ = app.emit("mods://install-progress", p);
        })
    })
    .await
}

/// The work of [`mods_enable`].
pub(crate) fn enable_mod(
    state: &AppState,
    id: &str,
    send: &(dyn Fn(InstallProgress) + Sync),
) -> CmdResult<ModsInstallOutcome> {
    let id = id.to_string();
    // Logged on arrival, so queued requests can be told apart later.
    tracing::info!(mod_id = %id, "enable requested");
    {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let d = mod_install::disabled(&lock(&state.db))?
            .into_iter()
            .find(|d| d.snapshot.id == id)
            .ok_or_else(|| CommandError::new("E_MOD_NOT_INSTALLED", &id))?;
        let tree = ModTree::from_dir(&id, &d.snapshot.name, Path::new(&d.store_dir))
            .map_err(|e| CommandError::new("E_IO", e))?;
        let mut analysis = analyse(state, &tree);
        let mapped = mappings_for(state, &tree, &mut analysis);
        let mut batch = vec![BatchMod {
            tree,
            analysis,
            mapped,
        }];
        check_scripts(state, &mut batch)?;
        let out = install_mods(state, &game, &batch, send)?;
        let db = lock(&state.db);
        // The Garage keeps the first install date (owner, M3.5 test K5).
        mod_install::restore_installed_at(&db, &id, d.snapshot.installed_at)?;
        mod_install::forget_disabled(&db, &id, false)?;
        drop(db);
        tracing::info!(mod_id = %id, "mod enabled");
        Ok(out)
    }
}

/// Removes a disabled mod for good: its stored copy and its record.
#[tauri::command]
pub async fn mods_forget_disabled(app: AppHandle, id: String) -> CmdResult<()> {
    blocking(app, move |_, state| {
        mod_install::forget_disabled(&lock(&state.db), &id, true)?;
        let (auto, custom) = presentation::thumb_paths(&state.paths.thumbs(), &id);
        let _ = std::fs::remove_file(auto);
        let _ = std::fs::remove_file(custom);
        Ok(())
    })
    .await
}

/// Installed mods that look risky on the current build (M3.5): a known
/// issue, a script that needs more than any known runtime, or a script
/// whose runtime is now missing or does not fit (after a game update).
/// A known issue of a disabled mod's stored files (A138: Faster Player
/// Movement stays marked in the Garage, so it is not enabled again by
/// mistake).
fn disabled_risk(
    state: &AppState,
    d: &mod_install::DisabledMod,
) -> Option<gtaforge_core::compat::Compat> {
    use gtaforge_core::compat::{self, CompatLabel};
    let build = crate::commands::game_now(state).as_ref()?.build?;
    let issues = compat::known_issues();
    let tree = stored_tree(&d.snapshot.id, &d.snapshot.name, Path::new(&d.store_dir)).ok()?;
    compat::known_issue_for(&issues, build, &|sz| compat::tree_hashes_sized(&tree, sz))
        .filter(|c| c.label == CompatLabel::KnownIssue)
}

pub(crate) fn installed_risks(
    state: &AppState,
) -> std::collections::BTreeMap<String, gtaforge_core::compat::Compat> {
    use gtaforge_core::compat::{self, CompatLabel};
    use gtaforge_core::script_needs::NeedState;
    let mut out = std::collections::BTreeMap::new();
    let Some(game) = crate::commands::game_now(state) else {
        return out;
    };
    let issues = compat::known_issues();
    let Ok(list) = mod_install::installed(&lock(&state.db)) else {
        return out;
    };
    let mut deps = None;
    for m in list {
        let scripts = m.parts.iter().any(|p| p.kind.starts_with("script"));
        // A42: installed with the compatibility patch.
        let patched: Vec<String> = m
            .parts
            .iter()
            .flat_map(|p| p.patched_originals.iter().cloned())
            .collect();
        if !scripts && issues.is_empty() {
            continue;
        }
        let Ok(Some((name, store))) = mod_install::store_of(&lock(&state.db), &m.id) else {
            continue;
        };
        let Ok(tree) = stored_tree(&m.id, &name, &store) else {
            continue;
        };
        // Without scripts only a known issue can make a mod risky: hashes
        // (cached) are enough, no analysis.
        if !scripts {
            if let Some(build) = game.build
                && let Some(c) = compat::known_issue_for(&issues, build, &|sz| {
                    compat::tree_hashes_sized(&tree, sz)
                })
            {
                let c = compat::with_compat_patch(c, &issues, game.build, &patched);
                if c.label == CompatLabel::KnownIssue {
                    out.insert(m.id, c);
                }
            }
            continue;
        }
        let analysis = analyse(state, &tree);
        if deps.is_none() {
            deps = Some(crate::commands::dep_statuses(state, &game).unwrap_or_default());
        }
        let needs = gtaforge_core::script_needs::script_needs(
            &[(analysis.mod_name.as_str(), &analysis)],
            deps.as_deref().unwrap_or_default(),
            &state.manifest,
            game.build,
            &game.root,
        );
        let c = compat::evaluate(
            &analysis,
            &needs,
            game.build,
            &issues,
            &|| compat::tree_hashes_sized(&tree, &compat::sizes_of(issues.iter().map(|i| i.size))),
            &[],
        );
        let mut c = compat::with_compat_patch(c, &issues, game.build, &patched);
        let broken: Vec<&gtaforge_core::script_needs::ScriptNeed> = needs
            .iter()
            .filter(|n| {
                matches!(
                    n.state,
                    NeedState::Incompatible | NeedState::Missing | NeedState::TooOld
                )
            })
            .collect();
        if scripts && !broken.is_empty() && c.label != CompatLabel::KnownIssue {
            c.reasons = broken
                .iter()
                .map(|n| engine::Note::new("runtime_open", &[&n.name]))
                .collect();
        } else if !matches!(c.label, CompatLabel::NeedsNewer | CompatLabel::KnownIssue) {
            continue;
        }
        out.insert(m.id, c);
    }
    out
}

/// Asks a running [`mods_analyze`] to stop.
#[tauri::command]
pub async fn mods_cancel(app: AppHandle) -> CmdResult<()> {
    blocking(app, move |_, state| {
        state
            .cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
        tracing::info!("analysis cancel requested");
        Ok(())
    })
    .await
}

/// Installs the analysed batch, applying the first suggestion of every
/// conflict, as one journal transaction.
#[tauri::command]
pub async fn mods_install(
    app: AppHandle,
    exclude: Vec<String>,
    reinstall: Option<Vec<String>>,
) -> CmdResult<ModsInstallOutcome> {
    blocking(app, move |app, state| {
        install_batch_again(state, &exclude, &reinstall.unwrap_or_default(), &|p| {
            let _ = app.emit("mods://install-progress", p);
        })
    })
    .await
}

/// The work of [`mods_install`] (also used by tests and the M2-final run).
#[cfg(test)]
pub(crate) fn install_batch(
    state: &AppState,
    exclude: &[String],
    send: &(dyn Fn(InstallProgress) + Sync),
) -> CmdResult<ModsInstallOutcome> {
    install_batch_again(state, exclude, &[], send)
}

/// [`install_batch`]; an archive that is already installed stays out (one
/// such archive never stops the rest, owner M6), unless it is in `again`:
/// then its installed copy is removed first (its stored files are kept)
/// and it is installed anew.
pub(crate) fn install_batch_again(
    state: &AppState,
    exclude: &[String],
    again: &[String],
    send: &(dyn Fn(InstallProgress) + Sync),
) -> CmdResult<ModsInstallOutcome> {
    ensure_game_closed()?;
    let game = current_game(state)?;
    let installed = installed_names(&lock(&state.db));
    // Only the mods the user ticked (M3.5); the rest stays for a retry.
    let (mut batch, left): (Vec<BatchMod>, Vec<BatchMod>) =
        std::mem::take(&mut *lock(&state.batch))
            .into_iter()
            .partition(|m| {
                let id = &m.analysis.mod_id;
                !exclude.contains(id) && (!installed.contains_key(id) || again.contains(id))
            });
    for m in &left {
        if let Some(name) = installed.get(&m.analysis.mod_id) {
            tracing::info!(mod_id = %m.analysis.mod_id, garage = %name, "already installed; left out");
        }
    }
    // The game may have changed since the report: check again.
    if let Err(e) = check_scripts(state, &mut batch) {
        batch.extend(left);
        *lock(&state.batch) = batch;
        return Err(e);
    }
    if batch.is_empty() {
        *lock(&state.batch) = left;
        return Err(CommandError::new(
            "E_NOTHING_TO_INSTALL",
            "no analysed mods",
        ));
    }
    // "Yine de yeniden kur": the installed copy is disabled (its stored
    // files and record kept) so the new one can take its place; it is put
    // back if the install fails and dropped only after it succeeds (owner).
    let old: Vec<String> = batch
        .iter()
        .map(|m| m.analysis.mod_id.clone())
        .filter(|id| installed.contains_key(id))
        .collect();
    let mut set_aside: Vec<(String, i64)> = Vec::new();
    for id in &old {
        let at = mod_install::installed(&lock(&state.db))
            .ok()
            .and_then(|l| l.into_iter().find(|m| &m.id == id))
            .map_or(0, |m| m.installed_at);
        if let Err(e) = disable_mod(state, id, &|_| {}) {
            put_back(state, &set_aside);
            batch.extend(left);
            *lock(&state.batch) = batch;
            return Err(e);
        }
        set_aside.push((id.clone(), at));
    }
    if !set_aside.is_empty() {
        tracing::info!(
            mods = set_aside.len(),
            "installed copies set aside for a reinstall"
        );
    }
    match install_mods(state, &game, &batch, send) {
        Ok(out) => {
            let db = lock(&state.db);
            for (id, at) in &set_aside {
                // The Garage keeps the first install date.
                let _ = mod_install::restore_installed_at(&db, id, *at);
                let _ = mod_install::forget_disabled(&db, id, false);
            }
            // The outfits left unticked, by the name the report showed,
            // for the Garage's details (owner, M6).
            for m in &batch {
                let id = &m.analysis.mod_id;
                let _ =
                    gtaforge_core::answers::forget_prefix(&db, id, mod_install::PED_LEFT_PREFIX);
                let _ =
                    gtaforge_core::answers::forget_prefix(&db, id, mod_install::PART_LEFT_PREFIX);
                // Parts left out on purpose, with the report's reason: the
                // Garage's details show them, the done screen does not.
                // A part whose question was not answered (Thor's two prop
                // versions) is left out too and says so (owner, 2026-12-19).
                for c in m.analysis.claims.iter().filter(|c| {
                    c.blocker
                        .as_ref()
                        .is_some_and(|b| b.code != "oiv_reshade_build")
                        || (c.blocker.is_none() && c.question.is_some())
                }) {
                    let Some(reason) = c.blocker.clone().or_else(|| {
                        c.question
                            .as_ref()
                            .map(|_| gtaforge_core::engine::Note::new("part_unanswered", &[]))
                    }) else {
                        continue;
                    };
                    let left = mod_install::PartLeftOut {
                        title: c.title.clone(),
                        reason,
                    };
                    if let Ok(v) = serde_json::to_string(&left) {
                        let key = format!("{}{}", mod_install::PART_LEFT_PREFIX, c.title);
                        let _ = gtaforge_core::answers::save(&db, id, &key, Some(&v));
                    }
                }
                for c in m.analysis.claims.iter().filter(|c| c.is_off()) {
                    if let PartDetail::Map(d) = &c.detail
                        && let Some(model) = d.peds.first()
                    {
                        let label = d.ped_label.clone().unwrap_or_else(|| model.clone());
                        let key = format!(
                            "{}{}",
                            mod_install::PED_LEFT_PREFIX,
                            model.to_ascii_lowercase()
                        );
                        let _ = gtaforge_core::answers::save(&db, id, &key, Some(&label));
                    }
                }
            }
            drop(db);
            let _ = lock(&state.db).delete_meta(gtaforge_core::db::keys::PENDING_ANALYSIS);
            Ok(out)
        }
        Err(e) => {
            put_back(state, &set_aside);
            batch.extend(left);
            *lock(&state.batch) = batch;
            Err(e)
        }
    }
}

/// Puts back copies set aside for a reinstall that did not happen.
fn put_back(state: &AppState, set_aside: &[(String, i64)]) {
    for (id, _) in set_aside {
        match enable_mod(state, id, &|_| {}) {
            Ok(_) => tracing::info!(mod_id = %id, "reinstall failed; installed copy put back"),
            Err(e) => {
                tracing::error!(mod_id = %id, error = ?e, "reinstall failed; copy stays disabled");
            }
        }
    }
}

/// Outfit known issues added by a test (analysis runs on worker threads;
/// entries name files only that test has, so other tests are untouched).
#[cfg(test)]
pub(crate) static TEST_OUTFIT_ISSUES: std::sync::Mutex<Vec<gtaforge_core::compat::KnownIssue>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(test)]
thread_local! {
    /// Fault injection: the next install on this test's thread fails.
    pub(crate) static FAIL_NEXT_INSTALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Installs `batch` as one journal transaction (with GTAForge's gameconfig,
/// A32). Used by the Install screen and by "Etkinleştir" (M3.5).
fn install_mods(
    state: &AppState,
    game: &gtaforge_core::game::GameInstall,
    batch: &[BatchMod],
    send: &(dyn Fn(InstallProgress) + Sync),
) -> CmdResult<ModsInstallOutcome> {
    // Fault injection (tests): the next install fails before writing.
    #[cfg(test)]
    if FAIL_NEXT_INSTALL.with(|f| f.replace(false)) {
        return Err(CommandError::new("E_TEST", "injected install failure"));
    }
    let resolutions: Vec<Resolution> = conflicts_of(state, batch)?
        .into_iter()
        .filter_map(|c| c.suggestions.into_iter().next())
        .collect();
    let progress = |stage: &'static str, done: usize, total: usize| {
        send(InstallProgress {
            stage,
            done,
            total,
            bytes: false,
        });
    };
    let db = lock(&state.db);
    let prepared = mod_install::prepare_install_with(
        &db,
        &game.root,
        &state.paths.build_dir(),
        batch,
        &resolutions,
        DEFAULT_CARS_PER_PACK,
        &|done, total| progress("building", done, total),
    )?;
    // GTAForge's gameconfig rides along in the same transaction (A32).
    let gameconfig = gtaforge_core::gameconfig::auto(
        &db,
        &game.root,
        &state.paths.gameconfig_cache(),
        &state.paths.build_dir(),
        game.build
            .and_then(gtaforge_core::limits::for_build)
            .as_ref(),
        mod_install::batch_usage(batch),
        true,
    )
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "gameconfig not managed for this install");
        None
    });
    let prepared = prepared.with_gameconfig(gameconfig);
    let gameconfig_value = prepared.gameconfig_value();
    let packs = prepared.packs.clone();
    let skipped = prepared.skipped.clone();
    let kept = prepared.kept.clone();
    let restored = prepared.restored.clone();
    // Large unchanged files come from the store as hard links when it is on
    // the game's disk (A47); what is copied must fit there (A49).
    let store = crate::commands::store(&db, state);
    let same_disk = gtaforge_core::backup_location::same_volume(
        &store,
        &game.root,
        &gtaforge_core::doctor::SystemProbes,
    ) == Some(true);
    let journal = Journal::new(&db, crate::commands::backups(&db, state)).with_links(&store);
    let t0 = std::time::Instant::now();
    let last = std::sync::Mutex::new(None::<std::time::Instant>);
    let tx = mod_install::commit_install_with(
        &db,
        |plan| {
            use gtaforge_core::doctor::DiskProbe;
            gtaforge_core::journal::check_space(
                plan,
                same_disk.then_some(store.as_path()),
                gtaforge_core::doctor::SystemProbes.free_bytes(&game.root),
            )?;
            journal.apply_with_bytes(&game.root, plan, &|done, total| {
                let mut l = lock(&last);
                if done == total
                    || l.is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(150))
                {
                    *l = Some(std::time::Instant::now());
                    send(InstallProgress {
                        stage: "writing",
                        done: usize::try_from(done).unwrap_or(usize::MAX),
                        total: usize::try_from(total).unwrap_or(usize::MAX),
                        bytes: true,
                    });
                }
            })
        },
        prepared,
    )
    .inspect_err(|e| {
        tracing::error!(error = %e, "install failed");
    })?;
    tracing::info!(%tx, packs = ?packs, skipped = skipped.len(), gameconfig = ?gameconfig_value, secs = t0.elapsed().as_secs_f64(), "mods installed");
    let msaa_was = match sync_game_settings(state, &db) {
        Some(gtaforge_core::game_settings::Synced::TurnedOff((a, b))) => Some(format!("{a},{b}")),
        _ => None,
    };
    Ok(ModsInstallOutcome {
        tx_id: tx,
        packs,
        skipped,
        kept,
        restored,
        msaa_was,
    })
}

#[tauri::command]
pub async fn mods_installed(app: AppHandle) -> CmdResult<Vec<InstalledView>> {
    blocking(app, |_, state| installed_views(state)).await
}

/// The work of [`mods_installed`]: only what the database, the pictures and
/// small game files say. Reading the stored mods took most of the 2.8 s of a
/// first opening with 100 mods (2026-12-22): [`mods_installed_checks`].
fn installed_views(state: &AppState) -> CmdResult<Vec<InstalledView>> {
    let t = std::time::Instant::now();
    let thumbs = state.paths.thumbs();
    backfill(state, &thumbs);
    refresh_package_names(state);
    let list = mod_install::installed(&lock(&state.db))?;
    let disabled = mod_install::disabled(&lock(&state.db))?;
    let links = mod_install::update_links(&lock(&state.db)).unwrap_or_default();
    let root = crate::commands::game_now(state)
        .as_ref()
        .map(|g| g.root.clone());
    let clashes = root
        .as_deref()
        .map(gtaforge_core::script_needs::installed_key_conflicts)
        .unwrap_or_default();
    let clash_of = |m: &InstalledMod| -> Option<(String, String)> {
        let has = |f: &str| {
            m.parts
                .iter()
                .any(|p| p.files.iter().any(|x| x.eq_ignore_ascii_case(f)))
        };
        clashes.iter().find_map(|(id, key)| {
            let files: &[&str] = if *id == "conflict:key-ragecoop-menyoo" {
                &["scripts/RageCoop/RageCoop.Client.dll", "Menyoo.asi"]
            } else {
                &["ELSV2.asi", "scripts/MapEditor.dll"]
            };
            files
                .iter()
                .any(|f| has(f))
                .then(|| ((*id).to_string(), key.clone()))
        })
    };
    let out: Vec<InstalledView> = list
        .into_iter()
        .map(|m| {
            let menu_key = root.as_ref().and_then(|r| {
                let files: Vec<String> = m
                    .parts
                    .iter()
                    .filter(|p| p.kind.starts_with("script"))
                    .flat_map(|p| p.files.clone())
                    .collect();
                gtaforge_core::handlers::script::menu_key(r, &files)
            });
            let version = library_version(state, &m);
            let reshade_build = mod_install::reshade_build_choice(&lock(&state.db), &m.id)
                .ok()
                .flatten();
            let msaa_off = mod_install::msaa_choice(&lock(&state.db), &m.id)
                .ok()
                .flatten();
            let addons = mod_install::installed_addons(&lock(&state.db), &m.id).unwrap_or_default();
            let reshade_presets = root.as_deref().and_then(|r| {
                mod_install::reshade_presets(&lock(&state.db), r, &m.id)
                    .ok()
                    .flatten()
                    .map(|(options, current)| PresetView { options, current })
            });
            InstalledView {
                key_conflict: clash_of(&m),
                update_of: links
                    .iter()
                    .find(|l| l.update == m.id)
                    .map(|l| presentation::clean_name(&l.base_name)),
                updated_by: links
                    .iter()
                    .find(|l| l.base == m.id)
                    .map(|l| presentation::clean_name(&l.update_name)),
                reshade_presets,
                version,
                reshade_build,
                msaa_off,
                addons,
                clean_name: presentation::clean_name(&m.name),
                thumbnail: presentation::thumbnail_url(&thumbs, &m.id),
                ped_pictures: ped_pictures(
                    &thumbs,
                    &m.id,
                    m.parts.iter().flat_map(|p| p.peds.iter()),
                ),
                menu_key,
                disabled: false,
                installed: m,
            }
        })
        .chain(disabled.into_iter().map(|d| InstalledView {
            key_conflict: None,
            update_of: None,
            updated_by: None,
            reshade_presets: None,
            reshade_build: None,
            msaa_off: None,
            addons: Vec::new(),
            version: library_version(state, &d.snapshot),
            clean_name: presentation::clean_name(&d.snapshot.name),
            thumbnail: presentation::thumbnail_url(&thumbs, &d.snapshot.id),
            ped_pictures: ped_pictures(
                &thumbs,
                &d.snapshot.id,
                d.snapshot.parts.iter().flat_map(|p| p.peds.iter()),
            ),
            menu_key: None,
            disabled: true,
            installed: InstalledMod {
                size_bytes: d.stored_bytes,
                needed_by: Vec::new(),
                used_by: Vec::new(),
                ..d.snapshot
            },
        }))
        .collect();
    timed("list", out.len(), t);
    Ok(out)
}

/// Developer builds only (owner, 2026-12-21).
fn timed(step: &str, mods: usize, since: std::time::Instant) {
    if cfg!(debug_assertions) {
        let ms = since.elapsed().as_millis() as u64;
        tracing::info!(step, mods, ms, "garage timed");
    }
}

/// What the Garage learns from the stored mods themselves; the cards are
/// already on the screen and get it when it is ready.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledChecks {
    /// Why the mod looks risky on this game build (M3.5), if it does.
    pub risk: Option<gtaforge_core::compat::Compat>,
    /// Where it is in the game, when GTAForge knows (M4 close).
    pub location: Option<gtaforge_core::mod_facts::Location>,
    /// Settings the user should know about, with the game's values.
    pub settings: Vec<SettingView>,
    /// What the mod's package left out (owner, 2026-12-20): shown as
    /// "partly installed" with the reasons.
    pub left_out: Vec<gtaforge_core::oiv::Skipped>,
}

type Checks = std::collections::BTreeMap<String, InstalledChecks>;

/// The checks of every installed and disabled mod, by id.
#[tauri::command]
pub async fn mods_installed_checks(app: AppHandle) -> CmdResult<Checks> {
    blocking(app, |_, state| installed_checks(state)).await
}

/// The work of [`mods_installed_checks`].
fn installed_checks(state: &AppState) -> CmdResult<Checks> {
    let t = std::time::Instant::now();
    let stored = mod_install::stored_mods(&lock(&state.db))?;
    let disabled = mod_install::disabled(&lock(&state.db))?;
    read_trees(&stored);
    let root = crate::commands::game_now(state).map(|g| g.root);
    let mut risks = installed_risks(state);
    let mut out = Checks::new();
    for (id, name, store) in &stored {
        let off = disabled.iter().find(|d| d.snapshot.id == *id);
        let mut c = InstalledChecks {
            risk: match off {
                Some(d) => disabled_risk(state, d),
                None => risks.remove(id),
            },
            ..InstalledChecks::default()
        };
        if let Ok(tree) = stored_tree(id, name, store) {
            (c.location, c.settings) = mod_extras(&tree, root.as_deref());
            if off.is_some() {
                c.settings.clear();
            } else if let Ok(Some(p)) = mod_install::oiv_installed(&lock(&state.db), id) {
                c.left_out = p.left_out(&tree);
            }
        }
        out.insert(id.clone(), c);
    }
    timed("checks", out.len(), t);
    Ok(out)
}

/// Fills [`stored_tree`]'s memory, four mods at a time: opening thousands of
/// small files one after another is what takes long after a start.
fn read_trees(mods: &[(String, String, PathBuf)]) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((id, name, store)) = mods.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let _ = stored_tree(id, name, store);
                }
            });
        }
    });
}

/// Mods installed before names, sizes and thumbnails were recorded get
/// them once, from their stored copy.
/// A stored mod's files, read once per app run: a store does not change
/// after it is written, and reading Redux's 1072 files took about half a
/// second each time the Garage opened (twice per opening).
fn stored_tree(id: &str, name: &str, store: &Path) -> std::io::Result<std::sync::Arc<ModTree>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    type Cache = Mutex<HashMap<(String, PathBuf), Arc<ModTree>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let key = (id.to_string(), store.to_path_buf());
    let cache = CACHE.get_or_init(Cache::default);
    if let Some(t) = lock(cache).get(&key) {
        return Ok(Arc::clone(t));
    }
    let t = Arc::new(ModTree::from_dir(id, name, store)?);
    lock(cache).insert(key, Arc::clone(&t));
    Ok(t)
}

/// Once per database: mods with several OIV packages (JulioNIB's
/// Superman V2, Thor) installed before the several-packages rule (A112)
/// kept one package's name ("… props by JulioNIB (Replace)"); their
/// shown name is worked out again from the stored copy.
fn refresh_package_names(state: &AppState) {
    const KEY: &str = "names_refreshed_v1";
    if lock(&state.db).get_meta(KEY).ok().flatten().is_some() {
        return;
    }
    let Ok(list) = mod_install::stored_mods(&lock(&state.db)) else {
        return;
    };
    for (id, name, store) in list {
        let Ok(tree) = ModTree::from_dir(&id, &name, &store) else {
            continue;
        };
        let packages = tree
            .files
            .iter()
            .filter(|f| f.name().eq_ignore_ascii_case("assembly.xml"))
            .count();
        if packages < 2 {
            continue;
        }
        let analysis = analyse(state, &tree);
        if let Some(display) = presentation::display_name(&tree, &analysis) {
            let _ = mod_install::set_display_name(&lock(&state.db), &id, &display);
        }
    }
    let _ = lock(&state.db).set_meta(KEY, "1");
}

fn backfill(state: &AppState, thumbs: &Path) {
    let Ok(list) = mod_install::installed(&lock(&state.db)) else {
        return;
    };
    for m in list.into_iter().filter(|m| m.size_bytes == 0) {
        let Ok(Some((name, store))) = mod_install::store_of(&lock(&state.db), &m.id) else {
            continue;
        };
        let Ok(tree) = ModTree::from_dir(&m.id, &name, &store) else {
            continue;
        };
        let bm = BatchMod {
            analysis: analyse(state, &tree),
            mapped: stored_mappings(state, &tree.id),
            tree,
        };
        ensure_thumbnail(thumbs, &bm);
        ensure_ped_thumbs(thumbs, &bm);
        let display = presentation::display_name(&bm.tree, &bm.analysis);
        let size = bm.tree.files.iter().map(|f| f.size).sum::<u64>().max(1);
        let _ = mod_install::set_presentation(&lock(&state.db), &m.id, display.as_deref(), size);
    }
}

/// An installed mod with what the UI shows for it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledView {
    #[serde(flatten)]
    pub installed: InstalledMod,
    pub clean_name: String,
    pub thumbnail: Option<String>,
    /// Outfit pictures of its add-on peds, model → `data:` URL (A105).
    pub ped_pictures: std::collections::BTreeMap<String, String>,
    /// The key that opens a script's menu, when its `.ini` says so.
    pub menu_key: Option<String>,
    /// A key clash with another installed mod (A133, A145): the clash's id
    /// and the shared key.
    pub key_conflict: Option<(String, String)>,
    /// Disabled for a while (M3.5): out of the game, stored copy kept.
    pub disabled: bool,
    /// A library mod's version (shown instead of its archive name).
    pub version: Option<String>,
    /// A92: the package's own ReShade build is in use (`true`) or can be
    /// switched on (`false`); `None` when the mod has none.
    pub reshade_build: Option<bool>,
    /// A94: the mod asks for in-game MSAA off; whether GTAForge keeps it
    /// off for it.
    pub msaa_off: Option<bool>,
    /// M6a: the mod's optional add-ons; `selected` = installed.
    pub addons: Vec<gtaforge_core::oiv::Addon>,
    /// A135: the package's ReShade presets and the one in use.
    pub reshade_presets: Option<PresetView>,
    /// A137: the installed mod whose file this one updated.
    pub update_of: Option<String>,
    /// A137: the installed mod that updated this one's file; it goes first.
    pub updated_by: Option<String>,
}

/// A135: an installed package's ReShade presets.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetView {
    pub options: Vec<String>,
    /// The one ReShade uses now; "" = none of them.
    pub current: String,
}

/// The version of a library-only mod, from its stored copy (M4 close).
pub(crate) fn library_version(state: &AppState, m: &InstalledMod) -> Option<String> {
    if !m.parts.iter().all(|p| p.kind == "scriptLibrary") {
        return None;
    }
    let target = m
        .parts
        .iter()
        .flat_map(|p| p.files.iter())
        .find(|f| f.to_ascii_lowercase().ends_with(".dll"))?;
    let (name, store) = mod_install::store_of(&lock(&state.db), &m.id)
        .ok()
        .flatten()?;
    let tree = stored_tree(&m.id, &name, &store).ok()?;
    presentation::library_version(&tree, target, &gtaforge_core::game::PeVersionReader)
}

/// Sets a mod setting the owner's data lists (`data/mod-facts.json`) to
/// its suggested value (`apply`) or back to the mod's own value, through
/// the journal (M4 close). Only listed settings of installed mods.
#[tauri::command]
pub async fn mods_set_setting(
    app: AppHandle,
    id: String,
    file: String,
    key: String,
    apply: bool,
) -> CmdResult<()> {
    blocking(app, move |_, state| {
        set_setting(state, &id, &file, &key, apply)
    })
    .await
}

/// The work of [`mods_set_setting`].
pub(crate) fn set_setting(
    state: &AppState,
    id: &str,
    file: &str,
    key: &str,
    apply: bool,
) -> CmdResult<()> {
    ensure_game_closed()?;
    let game = current_game(state)?;
    let (name, store) = mod_install::store_of(&lock(&state.db), id)?
        .ok_or_else(|| CommandError::new("E_MOD_NOT_INSTALLED", id))?;
    let tree = ModTree::from_dir(id, &name, &store).map_err(|e| CommandError::new("E_IO", e))?;
    let entry = facts_of(&tree).ok_or_else(|| CommandError::new("E_NO_SETTING", key))?;
    let fact = entry
        .settings
        .iter()
        .find(|s| s.file.eq_ignore_ascii_case(file) && s.key.eq_ignore_ascii_case(key))
        .ok_or_else(|| CommandError::new("E_NO_SETTING", key))?;
    let value = if apply {
        fact.suggested.clone()
    } else {
        shipped_value(&tree, fact).ok_or_else(|| CommandError::new("E_NO_SETTING", key))?
    };
    let work = state.paths.build_dir().join("settings");
    let plan = gtaforge_core::mod_facts::setting_plan(&game.root, &work, fact, &value)
        .map_err(|e| CommandError::new("E_SETTING", e))?;
    let db = lock(&state.db);
    let tx = Journal::new(&db, crate::commands::backups(&db, state)).apply(&game.root, &plan)?;
    tracing::info!(%tx, mod_id = %id, %key, %value, "mod setting changed");
    Ok(())
}

/// Makes one of an installed package's ReShade presets ReShade's preset
/// ("" = the one ReShade had before), through the journal (A135).
#[tauri::command]
pub async fn mods_reshade_preset(app: AppHandle, id: String, preset: String) -> CmdResult<()> {
    blocking(app, move |_, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let db = lock(&state.db);
        let backups = crate::commands::backups(&db, state);
        let work = state.paths.build_dir().join("reshade-preset");
        let Some(p) = mod_install::prepare_reshade_preset(&db, &game.root, &work, &id, &preset)?
        else {
            return Ok(());
        };
        let journal = Journal::new(&db, backups);
        let tx = mod_install::commit_reshade_build(&db, |plan| journal.apply(&game.root, plan), p)?;
        tracing::info!(%tx, mod_id = %id, "ReShade preset set");
        Ok(())
    })
    .await
}

/// Switches an installed OIV package between its own ReShade build and the
/// user's ReShade (A92), through the journal, without a re-install.
#[tauri::command]
pub async fn mods_reshade_build(app: AppHandle, id: String, use_build: bool) -> CmdResult<()> {
    blocking(app, move |_, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let db = lock(&state.db);
        let backups = crate::commands::backups(&db, state);
        let work = state.paths.build_dir().join("reshade-build");
        let Some(p) =
            mod_install::prepare_reshade_build(&db, &game.root, &work, &backups, &id, use_build)?
        else {
            return Ok(());
        };
        let journal = Journal::new(&db, backups);
        let tx = mod_install::commit_reshade_build(&db, |plan| journal.apply(&game.root, plan), p)?;
        tracing::info!(%tx, mod_id = %id, use_build, "ReShade build switched");
        Ok(())
    })
    .await
}

/// Adds or removes an optional add-on of an installed mod (M6a), through
/// the journal, without a re-install. Adding one removes the installed
/// add-ons it cannot go with.
#[tauri::command]
pub async fn mods_oiv_addon(app: AppHandle, id: String, dir: String, on: bool) -> CmdResult<()> {
    blocking(app, move |_, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let db = lock(&state.db);
        let backups = crate::commands::backups(&db, state);
        let work = state.paths.build_dir().join(format!("oiv-addon-{id}"));
        let Some(p) =
            mod_install::prepare_oiv_addon(&db, &game.root, &work, &backups, &id, &dir, on)?
        else {
            return Ok(());
        };
        let journal = Journal::new(&db, backups).with_links(crate::commands::store(&db, state));
        let tx = mod_install::commit_oiv_addon(&db, |plan| journal.apply(&game.root, plan), p)?;
        let _ = std::fs::remove_dir_all(&work);
        tracing::info!(%tx, mod_id = %id, %dir, on, "add-on switched");
        Ok(())
    })
    .await
}

/// The replacement groups of an installed mod's OIV packages (M4.5b).
#[tauri::command]
pub async fn mods_oiv_file_groups(
    app: AppHandle,
    id: String,
) -> CmdResult<Vec<gtaforge_core::oiv_files::FileGroup>> {
    blocking(app, move |_, state| {
        let game = current_game(state)?;
        let db = lock(&state.db);
        Ok(mod_install::oiv_file_groups(&db, &game.root, &id)?)
    })
    .await
}

/// Switches one replacement group of an installed OIV package off or on
/// without a re-install (M4.5b).
#[tauri::command]
pub async fn mods_oiv_files(
    app: AppHandle,
    id: String,
    part: usize,
    folder: String,
    key: String,
    on: bool,
) -> CmdResult<()> {
    blocking(app, move |_, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let db = lock(&state.db);
        let backups = crate::commands::backups(&db, state);
        let work = state.paths.build_dir().join(format!("oiv-files-{id}"));
        let Some(p) =
            mod_install::prepare_oiv_files(&db, &game.root, &work, &id, part, &folder, &key, on)?
        else {
            return Ok(());
        };
        let journal = Journal::new(&db, backups);
        let tx = mod_install::commit_oiv_files(&db, |plan| journal.apply(&game.root, plan), p)?;
        let _ = std::fs::remove_dir_all(&work);
        tracing::info!(%tx, mod_id = %id, %folder, %key, on, "file group switched");
        Ok(())
    })
    .await
}

/// Turns in-game MSAA off for an installed mod that asks for it, or keeps
/// the user's MSAA (A94). Returns the MSAA values `settings.xml` has now.
#[tauri::command]
pub async fn mods_msaa_off(app: AppHandle, id: String, off: bool) -> CmdResult<Option<String>> {
    blocking(app, move |_, state| {
        ensure_game_closed()?;
        let Some(dir) = state.settings_dir.clone() else {
            return Err(CommandError::new(
                "E_NO_SETTINGS",
                "Documents folder not known",
            ));
        };
        let db = lock(&state.db);
        if !mod_install::set_msaa_choice(&db, &id, off)? {
            return Err(CommandError::new(
                "E_BAD_ANSWER",
                "the mod does not ask for MSAA off",
            ));
        }
        let journal = Journal::new(&db, crate::commands::backups(&db, state));
        let s = gtaforge_core::game_settings::sync(
            &db,
            &dir,
            &state.paths.build_dir().join("game-settings"),
            |root, plan| journal.apply(root, plan),
        )?;
        tracing::info!(mod_id = %id, off, ?s, "MSAA choice");
        let now = std::fs::read(dir.join(gtaforge_core::game_settings::FILE))
            .ok()
            .and_then(|b| gtaforge_core::game_settings::msaa(&String::from_utf8_lossy(&b)))
            .map(|(a, b)| format!("{a},{b}"));
        Ok(now)
    })
    .await
}

/// Installed replacements of base-game models, grouped by model; the last
/// part of each is the one the game uses (M5a).
#[tauri::command]
pub async fn mods_replaced(
    app: AppHandle,
) -> CmdResult<Vec<gtaforge_core::replace_install::ReplacedModel>> {
    blocking(app, move |_, state| {
        Ok(gtaforge_core::replace_install::replaced_models(&lock(
            &state.db,
        ))?)
    })
    .await
}

/// Makes one installed replacement the one the game uses (M5a): it moves
/// to the end of LML's load order, through the journal.
#[tauri::command]
pub async fn mods_replace_winner(app: AppHandle, mod_id: String, part: usize) -> CmdResult<()> {
    blocking(app, move |_, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let work = state.paths.build_dir().join("replace-order");
        let db = lock(&state.db);
        let Some(p) = gtaforge_core::replace_install::prepare_set_winner(
            &db, &game.root, &work, &mod_id, part,
        )?
        else {
            return Ok(());
        };
        let journal = Journal::new(&db, crate::commands::backups(&db, state));
        gtaforge_core::replace_install::commit_set_winner(
            &db,
            |plan| journal.apply(&game.root, plan),
            p,
        )?;
        tracing::info!(%mod_id, part, "replace winner set");
        Ok(())
    })
    .await
}

/// Lets the user pick their own picture for a mod (analysed or installed);
/// returns the new thumbnail.
#[tauri::command]
pub async fn mods_set_image(app: AppHandle, id: String) -> CmdResult<Option<String>> {
    blocking(app, move |app, state| {
        if !id.chars().all(|c| c.is_ascii_hexdigit()) || id.is_empty() {
            return Err(CommandError::new("E_BAD_ID", &id));
        }
        let Some(picked) = app
            .dialog()
            .file()
            .add_filter("Image", &["jpg", "jpeg", "png", "webp"])
            .blocking_pick_file()
            .and_then(|p| p.into_path().ok())
        else {
            return Ok(None);
        };
        let thumbs = state.paths.thumbs();
        let (_, custom) = presentation::thumb_paths(&thumbs, &id);
        presentation::make_thumbnail(&picked, &custom)
            .map_err(|e| CommandError::new("E_IMAGE", e))?;
        Ok(presentation::thumbnail_url(&thumbs, &id))
    })
    .await
}

#[tauri::command]
pub async fn mods_uninstall(app: AppHandle, id: String) -> CmdResult<String> {
    blocking(app, move |app, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        uninstall_many(state, &game.root, &[id], &|p| {
            let _ = app.emit("mods://remove-progress", p);
        })
        .map(Option::unwrap_or_default)
    })
    .await
}

/// Progress of a removal, sent as `mods://remove-progress`: `building`
/// (packs that keep some cars, rebuilt once each) then `writing` (journal
/// steps). `mods` is the number of mods being removed.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveProgress {
    pub stage: &'static str,
    /// `building`: packs; `writing`: bytes copied or backed up so far.
    pub done: u64,
    pub total: u64,
    pub mods: usize,
    /// Packs rebuilt in this removal (the first half of the work when > 0).
    pub rebuilds: usize,
}

/// Removes mods in **one** journal transaction: every pack is rebuilt at
/// most once, packs that lose all their cars are deleted. `None` when
/// `ids` is empty.
pub(crate) fn uninstall_many(
    state: &AppState,
    game_root: &Path,
    ids: &[String],
    send: &(dyn Fn(RemoveProgress) + Sync),
) -> CmdResult<Option<String>> {
    remove_mods(state, game_root, ids, send, false)
}

/// [`uninstall_many`]; `keep_store` keeps the stored copies (disable).
fn remove_mods(
    state: &AppState,
    game_root: &Path,
    ids: &[String],
    send: &(dyn Fn(RemoveProgress) + Sync),
    keep_store: bool,
) -> CmdResult<Option<String>> {
    if ids.is_empty() {
        return Ok(None);
    }
    let mods = ids.len();
    let t0 = std::time::Instant::now();
    let db = lock(&state.db);
    let p = mod_install::prepare_uninstall_many(
        &db,
        game_root,
        &state.paths.build_dir(),
        &crate::commands::backups(&db, state),
        ids,
        &|done, total| {
            send(RemoveProgress {
                stage: "building",
                done: done as u64,
                total: total as u64,
                mods,
                rebuilds: total,
            });
        },
    )?;
    let rebuilt = p.rebuilt_packs.len();
    // Writing is measured in bytes (copies and backups), not in steps, so
    // the time left is not too hopeful when a few big packs are written.
    let size = |path: &Path| std::fs::metadata(path).map_or(0, |m| m.len());
    let mut cumulative = vec![0u64];
    for op in &p.plan.ops {
        let w = match op {
            gtaforge_core::journal::Op::Put { rel, source, .. } => {
                size(source) + size(&game_root.join(rel))
            }
            gtaforge_core::journal::Op::Remove { rel } => size(&game_root.join(rel)),
            _ => 0,
        } + 4096;
        let last = *cumulative.last().unwrap_or(&0);
        cumulative.push(last + w);
    }
    let bytes_total = *cumulative.last().unwrap_or(&0);
    // Never lowered on removal; only keeps it up (e.g. a gameconfig mod
    // that appeared since is disabled), A32.
    let build = crate::commands::game_now(state)
        .as_ref()
        .and_then(|g| g.build);
    let gameconfig = gtaforge_core::gameconfig::auto(
        &db,
        game_root,
        &state.paths.gameconfig_cache(),
        &state.paths.build_dir(),
        build.and_then(gtaforge_core::limits::for_build).as_ref(),
        Default::default(),
        false,
    )
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "gameconfig not managed for this removal");
        None
    });
    let p = p.with_gameconfig(gameconfig);
    let p = if keep_store { p.keeping_store() } else { p };
    let journal = Journal::new(&db, crate::commands::backups(&db, state));
    let tx = mod_install::commit_uninstall_with(
        &db,
        |plan| {
            journal.apply_with_progress(game_root, plan, &|done, _total| {
                send(RemoveProgress {
                    stage: "writing",
                    done: cumulative.get(done).copied().unwrap_or(bytes_total),
                    total: bytes_total,
                    mods,
                    rebuilds: rebuilt,
                });
            })
        },
        p,
    )
    .inspect_err(|e| {
        tracing::error!(error = %e, "uninstall failed");
    })?;
    tracing::info!(%tx, mods, rebuilt, secs = t0.elapsed().as_secs_f64(), "mods removed");
    sync_game_settings(state, &db);
    // A disabled mod keeps its picture (owner, M3.5 test K5).
    for id in ids.iter().filter(|_| !keep_store) {
        let (auto, custom) = presentation::thumb_paths(&state.paths.thumbs(), id);
        let _ = std::fs::remove_file(auto);
        let _ = std::fs::remove_file(custom);
    }
    Ok(Some(tx))
}

/// What "son kurulumu geri al" and "her şeyi temiz duruma döndür" would do.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RollbackPreview {
    /// Mods of the most recent install (still installed), and when.
    pub last: Vec<RollbackMod>,
    pub last_at: Option<i64>,
    /// Every installed GTAForge mod.
    pub all: Vec<RollbackMod>,
    /// GTAForge's gameconfig (its value) and the mods it would give back.
    pub gameconfig: Option<gtaforge_core::gameconfig::Installed>,
    /// Dependencies GTAForge installed.
    pub deps: Vec<String>,
    /// GTAForge folders in `lml/` no installed mod owns.
    pub orphans: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RollbackMod {
    pub id: String,
    pub name: String,
}

#[tauri::command]
pub async fn rollback_preview(app: AppHandle) -> CmdResult<RollbackPreview> {
    blocking(app, |_, state| {
        let db = lock(&state.db);
        let all: Vec<RollbackMod> = mod_install::installed(&db)?
            .into_iter()
            .map(|m| RollbackMod {
                name: m
                    .display_name
                    .unwrap_or_else(|| presentation::clean_name(&m.name)),
                id: m.id,
            })
            .collect();
        let (last, last_at) = match mod_install::last_install(&db)? {
            Some((_, at, ids)) => (
                all.iter()
                    .filter(|m| ids.contains(&m.id))
                    .map(|m| RollbackMod {
                        id: m.id.clone(),
                        name: m.name.clone(),
                    })
                    .collect(),
                Some(at),
            ),
            None => (Vec::new(), None),
        };
        // A dependency installed after the last mods is undone first.
        let (last, last_at) = match crate::dropped::last_dependency(state, &db)? {
            Some((id, name, at)) if last_at.is_none_or(|t| at > t) => {
                (vec![RollbackMod { id, name }], Some(at))
            }
            _ => (last, last_at),
        };
        let gameconfig = gtaforge_core::gameconfig::installed(&db)
            .map_err(|e| CommandError::new(e.code(), e))?;
        let deps = gtaforge_core::deps::install::installed_deps(&db)?
            .into_keys()
            .collect();
        let orphans = match crate::commands::game_now(state).as_ref() {
            Some(g) => mod_install::orphan_folders(&db, &g.root)?
                .into_iter()
                .map(|o| o.folder)
                .collect(),
            None => Vec::new(),
        };
        Ok(RollbackPreview {
            last,
            last_at,
            all,
            gameconfig,
            deps,
            orphans,
        })
    })
    .await
}

/// Removes the mods of the most recent install. Returns how many.
#[tauri::command]
pub async fn rollback_last(app: AppHandle) -> CmdResult<usize> {
    blocking(app, move |app, state| {
        rollback_last_in(state, &|p| {
            let _ = app.emit("mods://remove-progress", p);
        })
    })
    .await
}

/// The work of [`rollback_last`] (also used by tests and the M2-final run).
pub(crate) fn rollback_last_in(
    state: &AppState,
    send: &(dyn Fn(RemoveProgress) + Sync),
) -> CmdResult<usize> {
    ensure_game_closed()?;
    let game = current_game(state)?;
    let last = mod_install::last_install(&lock(&state.db))?;
    {
        let db = lock(&state.db);
        if let Some((id, _, at)) = crate::dropped::last_dependency(state, &db)?
            && last.as_ref().is_none_or(|(_, t, _)| at > *t)
        {
            let journal = Journal::new(&db, crate::commands::backups(&db, state));
            gtaforge_core::deps::install::uninstall(&journal, &db, &id, false)?;
            tracing::info!(dep = %id, "last install undone");
            return Ok(1);
        }
    }
    let ids = last.map(|(_, _, ids)| ids).unwrap_or_default();
    uninstall_many(state, &game.root, &ids, send)?;
    tracing::info!(mods = ids.len(), "last install undone");
    Ok(ids.len())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RollbackOutcome {
    pub mods: usize,
    /// Disabled mods whose stored copies were removed (M3.5).
    pub disabled: usize,
    pub gameconfig: bool,
    pub deps: usize,
    pub folders: usize,
}

/// Puts the game back to the state before GTAForge: removes every GTAForge
/// mod, its gameconfig (bringing back the mods it disabled), optionally the
/// dependencies GTAForge installed, and orphan GTAForge folders. Every step
/// goes through the journal; it stops at the first failure.
#[tauri::command]
pub async fn rollback_all(app: AppHandle, include_deps: bool) -> CmdResult<RollbackOutcome> {
    blocking(app, move |app, state| {
        rollback_all_in(state, include_deps, &|p| {
            let _ = app.emit("mods://remove-progress", p);
        })
    })
    .await
}

/// The work of [`rollback_all`].
pub(crate) fn rollback_all_in(
    state: &AppState,
    include_deps: bool,
    send: &(dyn Fn(RemoveProgress) + Sync),
) -> CmdResult<RollbackOutcome> {
    ensure_game_closed()?;
    let game = current_game(state)?;
    let ids: Vec<String> = mod_install::installed(&lock(&state.db))?
        .into_iter()
        .map(|m| m.id)
        .collect();
    uninstall_many(state, &game.root, &ids, send)?;
    let db = lock(&state.db);
    let journal = Journal::new(&db, crate::commands::backups(&db, state));
    let gameconfig =
        gtaforge_core::gameconfig::remove(&db, &journal, &game.root, &state.paths.build_dir())
            .map_err(|e| CommandError::new(e.code(), e))?;
    let mut deps = 0;
    if include_deps {
        for (id, _) in gtaforge_core::deps::install::newest_first(&db)? {
            gtaforge_core::deps::install::uninstall(&journal, &db, &id, false)?;
            deps += 1;
        }
    }
    let disabled_ids: Vec<String> = mod_install::disabled(&db)?
        .into_iter()
        .map(|d| d.snapshot.id)
        .collect();
    for id in &disabled_ids {
        mod_install::forget_disabled(&db, id, true)?;
    }
    let disabled_n = disabled_ids.len();
    // A clean state keeps none of the user's old mod settings either.
    let _ = gtaforge_core::kept_settings::forget_all(&db);
    let orphans: Vec<String> = mod_install::orphan_folders(&db, &game.root)?
        .into_iter()
        .map(|o| o.folder)
        .collect();
    if !orphans.is_empty() {
        let plan = mod_install::orphan_clean_plan(&db, &game.root, &orphans)?;
        journal.apply(&game.root, &plan)?;
    }
    tracing::info!(
        mods = ids.len(),
        gameconfig,
        deps,
        folders = orphans.len(),
        "reset to a clean state"
    );
    Ok(RollbackOutcome {
        disabled: disabled_n,
        mods: ids.len(),
        gameconfig,
        deps,
        folders: orphans.len(),
    })
}

/// A report may not be saved inside the game folder.
pub(crate) fn export_target_ok(state: &AppState, path: &Path) -> CmdResult<()> {
    match crate::commands::game_now(state).as_ref() {
        Some(game) if path.starts_with(&game.root) => Err(CommandError::new(
            "E_EXPORT_GAME_DIR",
            "not inside the game folder",
        )),
        _ => Ok(()),
    }
}

/// What "Arşiv seç" shows: archives, OIV packages and the first part of a
/// multi-part set (`.r00`, `.7z.001`, `.zip.001`; `.part1.rar` is a `.rar`).
pub(crate) const PICK_EXTS: &[&str] = &["zip", "7z", "rar", "oiv", "r00", "001"];

/// Lets the user pick archives.
#[tauri::command]
pub async fn mods_pick_files(app: AppHandle) -> CmdResult<Vec<String>> {
    blocking(app, move |app, _| {
        let picked = app
            .dialog()
            .file()
            .add_filter("Mod", PICK_EXTS)
            .add_filter("*", &["*"])
            .blocking_pick_files()
            .unwrap_or_default();
        Ok(picked
            .into_iter()
            .filter_map(|p| p.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned())
            .collect())
    })
    .await
}

/// Lets the user pick a mod folder.
#[tauri::command]
pub async fn mods_pick_folder(app: AppHandle) -> CmdResult<Vec<String>> {
    blocking(app, move |app, _| {
        Ok(app
            .dialog()
            .file()
            .blocking_pick_folder()
            .and_then(|p| p.into_path().ok())
            .map(|p| vec![p.to_string_lossy().into_owned()])
            .unwrap_or_default())
    })
    .await
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{
        PICK_EXTS, analyze_paths, dedupe_paths, install_batch, natural_cmp, rollback_all_in,
        sort_natural,
    };
    use crate::AppState;

    #[test]
    fn a_store_is_read_once() {
        let t = tempfile::tempdir().expect("tmp");
        std::fs::write(t.path().join("a.txt"), "a").expect("w");
        let one = super::stored_tree("cache-test", "m", t.path()).expect("tree");
        std::fs::write(t.path().join("b.txt"), "b").expect("w");
        let two = super::stored_tree("cache-test", "m", t.path()).expect("tree");
        assert!(std::sync::Arc::ptr_eq(&one, &two));
        assert_eq!(two.files.len(), 1);
    }

    #[test]
    fn the_picker_shows_every_kind_the_intake_reads() {
        for ext in ["zip", "7z", "rar", "oiv", "r00", "001"] {
            assert!(PICK_EXTS.contains(&ext), "{ext}");
        }
    }

    #[test]
    fn names_sort_the_way_people_count() {
        let mut v = vec![
            "bcps10.zip",
            "bcps9.zip",
            "bcps100.zip",
            "BCPS01.zip",
            "bcps02.zip",
        ];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            v,
            [
                "BCPS01.zip",
                "bcps02.zip",
                "bcps9.zip",
                "bcps10.zip",
                "bcps100.zip"
            ]
        );
        let paths: Vec<String> = ["d/x/bcps09.zip", "d/y/bcps01.zip", "d/bcps100.zip"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            sort_natural(paths),
            ["d/y/bcps01.zip", "d/x/bcps09.zip", "d/bcps100.zip"]
        );
    }

    /// A small add-on car pack (same shape as the core fixtures).
    pub(crate) fn car_pack(model: &str) -> Vec<u8> {
        use gtaforge_core::rpf::Builder;
        let rsc = |version: u32, payload: &[u8]| {
            let mut v = b"RSC7".to_vec();
            v.extend_from_slice(&version.to_le_bytes());
            v.extend_from_slice(&0u32.to_le_bytes());
            v.extend_from_slice(&0u32.to_le_bytes());
            v.extend_from_slice(payload);
            v
        };
        let mut veh = Builder::new();
        veh.add_file(&format!("{model}.yft"), rsc(162, model.as_bytes()))
            .expect("add");
        veh.add_file(&format!("{model}_hi.yft"), rsc(162, b"hi"))
            .expect("add");
        veh.add_file(&format!("{model}.ytd"), rsc(13, b"tex"))
            .expect("add");
        let mut b = Builder::new();
        b.add_file(
            "setup2.xml",
            format!("<SSetupData><deviceName>dlc_{model}</deviceName><nameHash>{model}</nameHash></SSetupData>").into_bytes(),
        )
        .expect("add");
        b.add_file(
            "content.xml",
            format!(
                "<CDataFileMgr__ContentsOfDataFileXml><dataFiles>\
                 <Item><filename>dlc_{model}:/common/data/vehicles.meta</filename><fileType>VEHICLE_METADATA_FILE</fileType></Item>\
                 <Item><filename>dlc_{model}:/%PLATFORM%/levels/gta5/vehicles/vehicles.rpf</filename><fileType>RPF_FILE</fileType></Item>\
                 </dataFiles></CDataFileMgr__ContentsOfDataFileXml>"
            )
            .into_bytes(),
        )
        .expect("add");
        b.add_file(
            "common/data/vehicles.meta",
            format!("<CVehicleModelInfo__InitDataList><InitDatas><Item><modelName>{model}</modelName><txdName>{model}</txdName><handlingId>{model}</handlingId><gameName>{model}</gameName><vehicleClass>VC_SPORT</vehicleClass></Item></InitDatas></CVehicleModelInfo__InitDataList>").into_bytes(),
        )
        .expect("add");
        b.add_nested("x64/levels/gta5/vehicles/vehicles.rpf", veh)
            .expect("nest");
        b.to_bytes().expect("build")
    }

    /// M4.5a: a multi-part set dropped as several files is one item (A45),
    /// and after the store moved (A46) new imports land in the new folder.
    #[test]
    fn byte_progress_covers_reading_and_unpacking_in_one_steady_ratio() {
        use super::Bytes;
        use gtaforge_core::intake::Phase;
        // The two phases meet without a jump.
        let end_of_reading = Bytes::of(Phase::Reading, 300, 300, 700);
        let start_of_unpacking = Bytes::of(Phase::Unpacking, 0, 300, 700);
        assert!((end_of_reading.ratio - 0.3).abs() < 1e-9);
        assert!((start_of_unpacking.ratio - end_of_reading.ratio).abs() < 1e-9);
        assert!((Bytes::of(Phase::Unpacking, 700, 300, 700).ratio - 1.0).abs() < 1e-9);
        // Nested archives go past the estimate: the bytes keep growing,
        // the ratio stays full.
        let past = Bytes::of(Phase::Unpacking, 900, 300, 700);
        assert_eq!((past.done, past.total), (900, 700));
        assert!((past.ratio - 1.0).abs() < 1e-9);

        // Owner re-test 2026-12-04: the strip stood still while the archive
        // was read for its id. A real analysis sends reading events first,
        // then unpacking events, with a ratio that never goes back.
        let t = tempfile::tempdir().expect("tmp");
        let z = t.path().join("big.zip");
        {
            use std::io::Write;
            let mut w = zip::ZipWriter::new(std::fs::File::create(&z).expect("zip"));
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            w.start_file("noise.bin", opts).expect("entry");
            let mut x = 0x9e37_79b9_u32;
            let noise: Vec<u8> = (0..(6 << 20))
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    x.to_le_bytes()[0]
                })
                .collect();
            w.write_all(&noise).expect("write");
            w.finish().expect("finish");
        }
        let state = AppState::for_test(&t.path().join("app"), None);
        let seen = std::sync::Mutex::new(Vec::new());
        analyze_paths(&state, vec![z.to_string_lossy().into_owned()], &[], &|p| {
            if let Some(r) = p.ratio {
                super::lock(&seen).push((p.stage, r, p.done_bytes, p.total_bytes));
            }
        })
        .expect("analysis");
        let seen = seen.into_inner().expect("seen");
        let first_unpacking = seen.iter().position(|e| e.0 == "unpacking");
        assert!(seen.first().is_some_and(|e| e.0 == "reading"), "{seen:?}");
        assert!(first_unpacking.is_some(), "{seen:?}");
        assert!(
            seen[first_unpacking.unwrap_or(0)..]
                .iter()
                .all(|e| e.0 == "unpacking"),
            "{seen:?}"
        );
        assert!(seen.windows(2).all(|w| w[0].1 <= w[1].1), "{seen:?}");
        assert!(
            seen.iter()
                .all(|e| (0.0..=1.0).contains(&e.1) && e.2.is_some() && e.3.is_some())
        );
    }

    #[test]
    fn a_rar_set_is_one_item_and_imports_follow_the_moved_store() {
        use super::{lock, precheck};
        use gtaforge_core::backup_location::{self as bl, Which};
        let t = tempfile::tempdir().expect("tmp");
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../fixtures/archives/rar-multipart");
        let drop = t.path().join("drop");
        std::fs::create_dir_all(&drop).expect("drop");
        for n in ["set.part1.rar", "set.part2.rar", "set.part3.rar"] {
            std::fs::copy(fixtures.join(n), drop.join(n)).expect("copy");
        }
        let state = AppState::for_test(&t.path().join("app"), None);
        let all: Vec<String> = ["set.part3.rar", "set.part1.rar", "set.part2.rar"]
            .iter()
            .map(|n| drop.join(n).to_string_lossy().into_owned())
            .collect();
        let pc = precheck(&state, all.clone());
        assert_eq!(pc.items.len(), 1, "{pc:?}");
        let item = &pc.items[0];
        assert_eq!((item.name.as_str(), item.parts), ("set.part1.rar", 3));
        assert!(!item.needs_confirm && item.code.is_none());
        assert!(pc.enough_space);
        assert!(
            pc.same_disk_suggestion.is_none(),
            "small mods get no suggestion"
        );
        // Move the (empty) store, then analyse: the import goes there.
        let target = t.path().join("D");
        std::fs::create_dir_all(&target).expect("D");
        // The move stores the folder's long form; CI's TEMP is an 8.3 short
        // path (`RUNNER~1`), so compare against the long form too.
        let target = {
            let c = std::fs::canonicalize(&target).expect("canon");
            let s = c.to_string_lossy().into_owned();
            s.strip_prefix(r"\\?\")
                .filter(|r| r.as_bytes().get(1) == Some(&b':'))
                .map_or(c.clone(), std::path::PathBuf::from)
        };
        {
            let db = lock(&state.db);
            std::fs::create_dir_all(state.paths.mod_store()).expect("store");
            let plan = bl::plan_move_of(
                Which::Store,
                &db,
                &state.paths,
                &target,
                None,
                &gtaforge_core::doctor::SystemProbes,
            )
            .expect("plan");
            bl::move_backups(&db, &plan, &|_, _| {}, &|_| Ok(())).expect("move");
        }
        let report = analyze_paths(&state, vec![all[0].clone()], &[], &|_| {}).expect("analysis");
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let root = lock(&state.batch)[0].tree.root.clone();
        assert!(
            root.starts_with(target.join(bl::STORE_FOLDER_NAME)),
            "{}",
            root.display()
        );
        assert!(root.join("data.bin").is_file());
        // A store move is refused while the report is open.
        let busy = crate::commands::plan_backup_move(&state, Which::Store, &t.path().join("E"));
        assert_eq!(busy.err().as_ref().map(|e| e.code()), Some("E_STORE_BUSY"));
    }

    /// A114: a streamed ped's alternative part is a valid answer and is
    /// installed; an unknown part is refused.
    #[test]
    fn streamed_ped_parts_are_answered_and_installed() {
        use super::answer;
        use gtaforge_core::game::{GameEdition, GameInstall};
        let t = tempfile::tempdir().expect("tmp");
        let game_root = t.path().join("game");
        std::fs::create_dir_all(game_root.join("lml")).expect("game");
        std::fs::write(game_root.join("GTA5.exe"), b"MZ").expect("exe");
        let rsc = |ver: u32, body: &[u8]| {
            let mut v = b"RSC7".to_vec();
            v.extend_from_slice(&ver.to_le_bytes());
            v.extend_from_slice(&[0; 8]);
            let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            std::io::Write::write_all(&mut e, body).expect("deflate");
            v.extend(e.finish().expect("deflate"));
            v
        };
        let root = t.path().join("drop").join("Lara");
        let put = |rel: &str, data: Vec<u8>| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(p, data).expect("w");
        };
        put("Ped/LaraX.yft", rsc(162, b"yft"));
        put("Ped/LaraX.ymt", rsc(2, b"ymt"));
        put("Ped/LaraX/berd_001_u.ydd", rsc(165, b"own"));
        put(
            "Extras/Alternative Sunglasses/berd_001_u.ydd",
            rsc(165, b"alt"),
        );
        put(
            "ReadMe.txt",
            b"Ped Type: Female\nIs Streamed: True\n".to_vec(),
        );
        let game = GameInstall {
            root: game_root.clone(),
            edition: GameEdition::Legacy,
            sources: Vec::new(),
            exe_version: None,
            build: Some(3889),
        };
        let state = AppState::for_test(&t.path().join("app"), Some(game));
        let r = analyze_paths(
            &state,
            vec![root.to_string_lossy().into_owned()],
            &[],
            &|_| {},
        )
        .expect("analysis");
        let id = r.mods[0].analysis.mod_id.clone();
        answer(
            &state,
            id.clone(),
            "variant:ped-part:larax:extras_alternative_sunglasses".into(),
            "on".into(),
        )
        .expect("part");
        assert!(
            answer(
                &state,
                id.clone(),
                "variant:ped-part:larax:nothing".into(),
                "on".into()
            )
            .is_err()
        );
        install_batch(&state, &[], &|_| {}).expect("install");
        assert!(game_root.join("lml/gtaforge_gfped_larax/dlc.rpf").is_file());
    }

    /// copy; enabling puts it back; a reset removes disabled mods too.
    /// Owner, M6: unticking an outfit, changing its female / male choice
    /// and the closed-eyes tick box were refused as "no longer valid";
    /// each must change in place, and the install then takes one outfit.
    #[test]
    fn ped_ticks_and_gender_change_in_place_then_one_outfit_installs() {
        use super::answer;
        use gtaforge_core::game::{GameEdition, GameInstall};
        let t = tempfile::tempdir().expect("tmp");
        let game_root = t.path().join("game");
        std::fs::create_dir_all(game_root.join("lml")).expect("game");
        std::fs::write(game_root.join("GTA5.exe"), b"MZ").expect("exe");
        let rsc = |ver: u32, body: &[u8]| {
            let mut v = b"RSC7".to_vec();
            v.extend_from_slice(&ver.to_le_bytes());
            v.extend_from_slice(&[0; 8]);
            let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            std::io::Write::write_all(&mut e, body).expect("deflate");
            v.extend(e.finish().expect("deflate"));
            v
        };
        let root = t.path().join("drop").join("Hero");
        for (dir, m) in [("Home", "HeroHome"), ("Sym", "HeroSym")] {
            std::fs::create_dir_all(root.join(dir).join("Closed Eyes")).expect("dir");
            for (ext, ver) in [("yft", 162), ("ydd", 165), ("ytd", 13), ("ymt", 2)] {
                std::fs::write(
                    root.join(dir).join(format!("{m}.{ext}")),
                    rsc(ver, m.as_bytes()),
                )
                .expect("w");
            }
            std::fs::write(
                root.join(dir).join("Closed Eyes").join(format!("{m}.ytd")),
                rsc(13, b"closed"),
            )
            .expect("w");
        }
        let game = GameInstall {
            root: game_root.clone(),
            edition: GameEdition::Legacy,
            sources: Vec::new(),
            exe_version: None,
            build: Some(3889),
        };
        let state = AppState::for_test(&t.path().join("app"), Some(game));
        let r = analyze_paths(
            &state,
            vec![root.to_string_lossy().into_owned()],
            &[],
            &|_| {},
        )
        .expect("analysis");
        let id = r.mods[0].analysis.mod_id.clone();
        for (k, v) in [
            ("variant:ped-gender", "male"),
            ("variant:ped:herosym", "female"),
            ("variant:ped:herosym", "male"),
            ("variant:ped-alt:herohome", "on"),
            ("variant:ped-alt:herohome", "off"),
            ("variant:ped-off:herosym", "skip"),
            ("variant:ped-off:herosym", "install"),
            ("variant:ped-off:herosym", "skip"),
        ] {
            answer(&state, id.clone(), k.into(), v.into())
                .unwrap_or_else(|e| panic!("{k}={v}: {e:?}"));
        }
        // The card's choice drops an outfit's own exception, in one answer.
        answer(
            &state,
            id.clone(),
            "variant:ped:herohome".into(),
            "female".into(),
        )
        .expect("own");
        answer(
            &state,
            id.clone(),
            "variant:ped-gender".into(),
            "male".into(),
        )
        .expect("card");
        let left = gtaforge_core::answers::load(&super::lock(&state.db), &id).expect("answers");
        assert!(!left.contains_key("variant:ped:herohome"), "{left:?}");
        assert!(
            answer(
                &state,
                id.clone(),
                "variant:ped-off:nobody".into(),
                "skip".into()
            )
            .is_err(),
            "an unknown outfit is still refused"
        );
        install_batch(&state, &[], &|_| {}).expect("install");
        let lml: Vec<String> = std::fs::read_dir(game_root.join("lml"))
            .expect("lml")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("gtaforge_gfped_"))
            .collect();
        assert_eq!(lml, ["gtaforge_gfped_herohome"], "one outfit");
        // The Garage names the outfit left out as the report did.
        let list = gtaforge_core::mod_install::installed(&super::lock(&state.db)).expect("list");
        assert_eq!(list[0].peds_left_out, ["Sym"]);

        // A new drop: every outfit ticked again, except one on the owner's
        // known-problem list, even though it was ticked before (owner, M6).
        let ydd = root.join("Home").join("HeroHome.ydd");
        let sha = gtaforge_core::compat::cached_sha256(&ydd).expect("sha");
        let size = std::fs::metadata(&ydd).expect("size").len();
        gtaforge_core::answers::save(
            &super::lock(&state.db),
            &id,
            "variant:ped-off:herohome",
            Some("install"),
        )
        .expect("ticked before");
        *super::lock(&super::TEST_OUTFIT_ISSUES) = vec![gtaforge_core::compat::KnownIssue {
            sha256: sha,
            size: Some(size),
            name: "test".into(),
            no_patch: false,
            patch_fixes: false,
            note: None,
            note_en: None,
            issue_en: None,
            builds: serde_json::from_str(r#"{"listed":[3889]}"#).expect("builds"),
            verdict: gtaforge_core::compat::Verdict::default(),
            issue: "hangs".into(),
            source: "test".into(),
            outfit: true,
            package: false,
        }];
        let r = analyze_paths(
            &state,
            vec![root.to_string_lossy().into_owned()],
            &[],
            &|_| {},
        )
        .expect("analysis");
        let off: Vec<(String, bool)> = r.mods[0]
            .analysis
            .claims
            .iter()
            .map(|c| (c.title.clone(), c.is_off()))
            .collect();
        assert!(
            off.iter().any(|(t, o)| t.contains("HeroSym") && !o),
            "{off:?}"
        );
        assert!(
            off.iter().any(|(t, o)| t.contains("HeroHome") && *o),
            "{off:?}"
        );
        let home = r.mods[0]
            .analysis
            .claims
            .iter()
            .find(|c| c.title.contains("HeroHome"))
            .expect("home");
        assert!(home.warnings.iter().any(|n| n.code == "ped_known_issue"));
        super::lock(&super::TEST_OUTFIT_ISSUES).clear();
    }

    /// Owner, M6: six archives dropped, one already installed; the batch
    /// stopped with "Bu mod zaten kurulu." and no name. The report names
    /// it, the install leaves it out and installs the rest; asked to, it
    /// installs it again.
    #[test]
    fn an_installed_archive_never_stops_the_batch_and_can_be_installed_again() {
        use super::{install_batch_again, lock};
        use gtaforge_core::game::{GameEdition, GameInstall};
        let t = tempfile::tempdir().expect("tmp");
        let game_root = t.path().join("game");
        std::fs::create_dir_all(game_root.join("lml")).expect("game");
        std::fs::write(game_root.join("GTA5.exe"), b"MZ").expect("exe");
        let car = |model: &str| {
            let dir = t
                .path()
                .join("drop")
                .join(format!("Car {model}"))
                .join(model);
            std::fs::create_dir_all(&dir).expect("dir");
            std::fs::write(dir.join("dlc.rpf"), car_pack(model)).expect("pack");
            dir.parent().expect("parent").to_string_lossy().into_owned()
        };
        let (a, b) = (car("aga1"), car("aga2"));
        let game = GameInstall {
            root: game_root.clone(),
            edition: GameEdition::Legacy,
            sources: Vec::new(),
            exe_version: None,
            build: Some(3889),
        };
        let state = AppState::for_test(&t.path().join("app"), Some(game));
        analyze_paths(&state, vec![a.clone()], &[], &|_| {}).expect("analysis");
        install_batch_again(&state, &[], &[], &|_| {}).expect("first install");
        let count = || {
            gtaforge_core::mod_install::installed(&lock(&state.db))
                .expect("list")
                .len()
        };
        assert_eq!(count(), 1);

        // The same archive again, with a new one.
        let r = analyze_paths(&state, vec![a, b], &[], &|_| {}).expect("analysis");
        let old = r
            .mods
            .iter()
            .find(|m| m.clean_name.contains("aga1"))
            .expect("aga1");
        let new = r
            .mods
            .iter()
            .find(|m| m.clean_name.contains("aga2"))
            .expect("aga2");
        assert!(
            old.installed_as.is_some(),
            "the report names the installed one"
        );
        assert!(new.installed_as.is_none());
        let old_id = old.analysis.mod_id.clone();
        install_batch_again(&state, &[], &[], &|_| {}).expect("the rest installs");
        assert_eq!(count(), 2);

        // "Yine de yeniden kur" that fails: the installed copy stays.
        let pack = || std::fs::read(game_root.join("lml/gtaforge_gfveh001/dlc.rpf")).ok();
        let before = pack();
        analyze_paths(&state, vec![car("aga1")], &[], &|_| {}).expect("analysis");
        super::FAIL_NEXT_INSTALL.with(|f| f.set(true));
        assert!(install_batch_again(&state, &[], std::slice::from_ref(&old_id), &|_| {}).is_err());
        assert_eq!(count(), 2, "the old copy is back");
        assert!(
            gtaforge_core::mod_install::disabled(&lock(&state.db))
                .expect("disabled")
                .is_empty()
        );
        assert_eq!(pack().map(|p| p.len()), before.map(|p| p.len()));

        // "Yine de yeniden kur" that succeeds.
        let r = analyze_paths(&state, vec![car("aga1")], &[], &|_| {}).expect("analysis");
        assert_eq!(r.mods[0].analysis.mod_id, old_id);
        install_batch_again(&state, &[], std::slice::from_ref(&old_id), &|_| {})
            .expect("installed again");
        assert_eq!(count(), 2);
        assert!(
            gtaforge_core::mod_install::disabled(&lock(&state.db))
                .expect("disabled")
                .is_empty(),
            "no disabled record left after a reinstall"
        );
        assert!(
            gtaforge_core::mod_install::installed(&lock(&state.db))
                .expect("list")
                .iter()
                .any(|m| m.id == old_id)
        );
    }

    /// A112: a superhero script package names the models its suits want
    /// (installed or not) and hints at the optional Dismemberment mod.
    #[test]
    fn suits_name_their_models_and_dismemberment_is_a_hint() {
        let t = tempfile::tempdir().expect("tmp");
        let oiv = t.path().join("drop").join("Hero").join("Hero.oiv");
        std::fs::create_dir_all(oiv.join("content").join("Suits")).expect("dir");
        std::fs::write(
            oiv.join("assembly.xml"),
            r#"<?xml version="1.0"?>
<package version="2.0" target="Five"><metadata><name>Hero</name></metadata>
  <content>
    <add source="Hero.ndll">Scripts\Hero.ndll</add>
    <add source="Suits\a.ini">Scripts\Hero files\Suits\a.ini</add>
    <add source="Suits\b.ini">Scripts\Hero files\Suits\b.ini</add>
  </content>
</package>"#,
        )
        .expect("asm");
        std::fs::write(
            oiv.join("content").join("Hero.ndll"),
            b"MZ..DismembermentASI.asi..",
        )
        .expect("ndll");
        std::fs::write(
            oiv.join("content").join("Suits").join("a.ini"),
            "[general]\r\nname=Keep Player\r\nmodel=player\r\n[parts_1]\r\nmodel=\r\n",
        )
        .expect("ini");
        std::fs::write(
            oiv.join("content").join("Suits").join("b.ini"),
            "[general]\r\nmodel=Brightburn\r\nname=Brightburn\r\n",
        )
        .expect("ini");
        let state = AppState::for_test(&t.path().join("app"), None);
        let r = analyze_paths(
            &state,
            vec![
                t.path()
                    .join("drop")
                    .join("Hero")
                    .to_string_lossy()
                    .into_owned(),
            ],
            &[],
            &|_| {},
        )
        .expect("analysis");
        let m = &r.mods[0];
        let suits: Vec<(&str, &str, Option<bool>)> = m
            .suit_models
            .iter()
            .map(|s| (s.suit.as_str(), s.model.as_str(), s.installed))
            .collect();
        assert_eq!(
            suits,
            [
                ("Keep Player", "player", None),
                ("Brightburn", "Brightburn", Some(false))
            ]
        );
        assert!(
            m.analysis
                .claims
                .iter()
                .any(|c| c.infos.iter().any(|n| n.code == "optional_dismemberment"))
        );
    }

    /// A112: a JulioNIB script (`.ndll`) needs NIBSHDotNet; its package in
    /// the same batch satisfies it, and both install side by side even
    /// though both bring the same `Scripts/NAudio.dll`.
    #[test]
    fn ndll_scripts_need_nibshdotnet_and_install_beside_it() {
        use super::{install_batch_again, lock};
        use gtaforge_core::game::{GameEdition, GameInstall};
        let t = tempfile::tempdir().expect("tmp");
        let game_root = t.path().join("game");
        std::fs::create_dir_all(game_root.join("lml")).expect("game");
        std::fs::create_dir_all(game_root.join("scripts")).expect("scripts");
        std::fs::write(game_root.join("GTA5.exe"), b"MZ").expect("exe");
        let oiv = |dir: &str, name: &str, files: &[(&str, &str, &[u8])]| {
            let root = t.path().join("drop").join(dir);
            let pkg = root.join(format!("{name}.oiv"));
            let mut adds = String::new();
            for (src, dest, data) in files {
                let p = pkg.join("content").join(src);
                std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
                std::fs::write(&p, data).expect("file");
                adds.push_str(&format!("<add source=\"{src}\">{dest}</add>\n"));
            }
            std::fs::write(
                pkg.join("assembly.xml"),
                format!(
                    "<?xml version=\"1.0\"?>\n<package version=\"2.0\" target=\"Five\"><metadata><name>{name}</name></metadata>\n<content>\n{adds}</content>\n</package>"
                ),
            )
            .expect("asm");
            root.to_string_lossy().into_owned()
        };
        let naudio: &[u8] = b"MZ naudio";
        let hero = oiv(
            "Hero",
            "Hero",
            &[
                ("Hero.ndll", "Scripts\\Hero.ndll", b"MZ hero"),
                ("NAudio.dll", "Scripts\\NAudio.dll", naudio),
            ],
        );
        let nib = oiv(
            "Nib",
            "NIBSHDotNet and NIBMods Menu",
            &[
                (
                    "NIBSHDotNet_loader.asi",
                    "NIBSHDotNet_loader.asi",
                    b"MZ loader",
                ),
                ("NIBSHDotNet.dll", "NIBSHDotNet.dll", b"MZ nib"),
                (
                    "Scripts\\NIBMods.net.ndll",
                    "Scripts\\NIBMods.net.ndll",
                    b"MZ menu",
                ),
                ("Scripts\\NAudio.dll", "Scripts\\NAudio.dll", naudio),
            ],
        );
        let game = GameInstall {
            root: game_root.clone(),
            edition: GameEdition::Legacy,
            sources: Vec::new(),
            exe_version: None,
            build: Some(3889),
        };
        let state = AppState::for_test(&t.path().join("app"), Some(game));
        let need = |r: &super::BatchReport| {
            r.script_needs
                .iter()
                .find(|n| n.id == "nibshdotnet")
                .map(|n| (n.state, n.mods.clone()))
        };
        let alone = analyze_paths(&state, vec![hero.clone()], &[], &|_| {}).expect("analysis");
        let (st, mods) = need(&alone).expect("need");
        assert_eq!(st, gtaforge_core::script_needs::NeedState::Missing);
        assert_eq!(mods.len(), 1, "the NIB package does not need itself");
        let both = analyze_paths(&state, vec![hero, nib], &[], &|_| {}).expect("analysis");
        assert_eq!(
            need(&both).map(|n| n.0),
            Some(gtaforge_core::script_needs::NeedState::InBatch)
        );
        install_batch_again(&state, &[], &[], &|_| {}).expect("both install");
        assert!(game_root.join("NIBSHDotNet_loader.asi").is_file());
        assert!(game_root.join("scripts").join("Hero.ndll").is_file());
        assert_eq!(
            std::fs::read(game_root.join("scripts").join("NAudio.dll")).expect("naudio"),
            naudio
        );
        let list = gtaforge_core::mod_install::installed(&lock(&state.db)).expect("list");
        assert_eq!(list.len(), 2);
        // Removing one keeps the shared library for the other; removing the
        // last takes it away.
        let nib_id = list
            .iter()
            .find(|m| m.name.contains("Nib"))
            .expect("nib")
            .id
            .clone();
        let hero_id = list
            .iter()
            .find(|m| m.id != nib_id)
            .expect("hero")
            .id
            .clone();
        super::uninstall_many(&state, &game_root, &[nib_id], &|_| {}).expect("remove nib");
        assert!(game_root.join("scripts").join("NAudio.dll").is_file());
        assert!(!game_root.join("NIBSHDotNet_loader.asi").exists());
        super::uninstall_many(&state, &game_root, &[hero_id], &|_| {}).expect("remove hero");
        assert!(!game_root.join("scripts").join("NAudio.dll").exists());

        // The other order: the menu installed first, the mod later.
        let hero = oiv(
            "Hero2",
            "Hero",
            &[
                ("Hero.ndll", "Scripts\\Hero.ndll", b"MZ hero"),
                ("NAudio.dll", "Scripts\\NAudio.dll", naudio),
            ],
        );
        let nib = t
            .path()
            .join("drop")
            .join("Nib")
            .to_string_lossy()
            .into_owned();
        analyze_paths(&state, vec![nib], &[], &|_| {}).expect("analysis");
        install_batch_again(&state, &[], &[], &|_| {}).expect("menu");
        let r = analyze_paths(&state, vec![hero], &[], &|_| {}).expect("analysis");
        // Installed; not yet tested on this build by the owner.
        assert_eq!(
            need(&r).map(|n| n.0),
            Some(gtaforge_core::script_needs::NeedState::Unverified)
        );
        install_batch_again(&state, &[], &[], &|_| {}).expect("mod after the menu");
        assert!(game_root.join("scripts").join("Hero.ndll").is_file());
    }

    #[test]
    fn disable_enable_and_reset() {
        use super::{disable_mod, enable_mod, lock};
        use gtaforge_core::game::{GameEdition, GameInstall};
        let t = tempfile::tempdir().expect("tmp");
        let game_root = t.path().join("game");
        std::fs::create_dir_all(game_root.join("lml")).expect("game");
        std::fs::write(game_root.join("GTA5.exe"), b"MZ").expect("exe");
        let mut paths = Vec::new();
        for i in 1..=3 {
            let model = format!("dis{i}");
            let dir = t
                .path()
                .join("drop")
                .join(format!("Car {model}"))
                .join(&model);
            std::fs::create_dir_all(&dir).expect("dir");
            std::fs::write(dir.join("dlc.rpf"), car_pack(&model)).expect("pack");
            paths.push(dir.parent().expect("parent").to_string_lossy().into_owned());
        }
        let game = GameInstall {
            root: game_root.clone(),
            edition: GameEdition::Legacy,
            sources: Vec::new(),
            exe_version: None,
            build: Some(3889),
        };
        let state = AppState::for_test(&t.path().join("app"), Some(game));
        analyze_paths(&state, paths, &[], &|_| {}).expect("analysis");
        install_batch(&state, &[], &|_| {}).expect("install");
        let installed = || gtaforge_core::mod_install::installed(&lock(&state.db)).expect("list");
        let id = installed()
            .into_iter()
            .find(|m| m.name.contains("dis2"))
            .expect("dis2")
            .id;
        let pack = || std::fs::read(game_root.join("lml/gtaforge_gfveh001/dlc.rpf")).expect("pack");
        let with_three = pack();
        // First install date and picture survive disable / enable.
        gtaforge_core::mod_install::restore_installed_at(&lock(&state.db), &id, 1_000)
            .expect("date");
        let (_, custom) = gtaforge_core::presentation::thumb_paths(&state.paths.thumbs(), &id);
        std::fs::create_dir_all(custom.parent().expect("dir")).expect("thumbs");
        std::fs::write(&custom, b"img").expect("thumb");
        disable_mod(&state, &id, &|_| {}).expect("disable");
        assert!(custom.exists(), "picture kept while disabled");
        assert_eq!(installed().len(), 2);
        let disabled = gtaforge_core::mod_install::disabled(&lock(&state.db)).expect("disabled");
        assert_eq!(disabled.len(), 1);
        assert!(disabled[0].stored_bytes > 0, "stored copy kept");
        assert_ne!(pack(), with_three, "pack rebuilt without it");
        enable_mod(&state, &id, &|_| {}).expect("enable");
        assert_eq!(installed().len(), 3);
        let back = installed().into_iter().find(|m| m.id == id).expect("back");
        assert_eq!(back.installed_at, 1_000, "first install date kept");
        assert!(custom.exists(), "picture kept after enable");
        assert!(
            gtaforge_core::mod_install::disabled(&lock(&state.db))
                .expect("d")
                .is_empty()
        );
        disable_mod(&state, &id, &|_| {}).expect("disable again");
        let store = gtaforge_core::mod_install::disabled(&lock(&state.db)).expect("d")[0]
            .store_dir
            .clone();
        let r = rollback_all_in(&state, false, &|_| {}).expect("reset");
        assert_eq!((r.mods, r.disabled), (2, 1));
        assert!(
            !std::path::Path::new(&store).exists(),
            "stored copy removed by the reset"
        );
    }

    /// M2-final D3 finding: resetting 100 installed cars took minutes
    /// (every pack rewritten once per removed car). Now one transaction
    /// deletes the packs: limit 10 s, with progress events.
    #[test]
    fn resetting_hundred_cars_is_quick() {
        use gtaforge_core::game::{GameEdition, GameInstall};
        const LIMIT_SECS: f64 = 10.0;
        let t = tempfile::tempdir().expect("tmp");
        let game_root = t.path().join("game");
        std::fs::create_dir_all(game_root.join("lml")).expect("game");
        std::fs::write(game_root.join("GTA5.exe"), b"MZ").expect("exe");
        let mut paths = Vec::new();
        for i in 1..=100 {
            let model = format!("rst{i:03}");
            let dir = t
                .path()
                .join("drop")
                .join(format!("Car {model}"))
                .join(&model);
            std::fs::create_dir_all(&dir).expect("dir");
            std::fs::write(dir.join("dlc.rpf"), car_pack(&model)).expect("pack");
            paths.push(dir.parent().expect("parent").to_string_lossy().into_owned());
        }
        let game = GameInstall {
            root: game_root.clone(),
            edition: GameEdition::Legacy,
            sources: Vec::new(),
            exe_version: None,
            build: Some(3889),
        };
        let state = AppState::for_test(&t.path().join("app"), Some(game));
        analyze_paths(&state, paths, &[], &|_| {}).expect("analysis");
        let out = install_batch(&state, &[], &|_| {}).expect("install");
        assert_eq!(out.packs.len(), 10);
        let events = std::sync::Mutex::new(Vec::new());
        let t0 = std::time::Instant::now();
        let r = rollback_all_in(&state, false, &|p| {
            events
                .lock()
                .expect("events")
                .push((p.stage, p.done, p.total, p.mods));
        })
        .expect("reset");
        let secs = t0.elapsed().as_secs_f64();
        let events = events.into_inner().expect("events");
        println!(
            "reset of 100 cars: {secs:.2} s, {} progress events",
            events.len()
        );
        assert!(secs < LIMIT_SECS, "took {secs:.1} s, limit {LIMIT_SECS} s");
        assert_eq!(r.mods, 100);
        assert!(events.iter().all(|e| e.3 == 100));
        assert!(events.iter().all(|e| e.0 == "writing"), "no pack rebuilt");
        assert_eq!(
            events.last().map(|e| (e.1, e.2)).map(|(d, t)| d == t),
            Some(true)
        );
        let left: Vec<_> = std::fs::read_dir(game_root.join("lml"))
            .expect("lml")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("gtaforge_gfveh"))
            .collect();
        assert!(left.is_empty(), "packs left: {left:?}");
    }

    /// M2-final A1: 100 cars dropped at once, with a game selected, give a
    /// report in time. The first version deadlocked right after the last
    /// item (a lock taken twice while building the report).
    #[test]
    fn hundred_cars_give_a_report_within_the_limit() {
        use gtaforge_core::game::{GameEdition, GameInstall};
        const LIMIT_SECS: u64 = 30;
        let t = tempfile::tempdir().expect("tmp");
        let game_root = t.path().join("game");
        std::fs::create_dir_all(game_root.join("lml")).expect("game");
        std::fs::write(game_root.join("GTA5.exe"), b"MZ").expect("exe");
        let mut paths = Vec::new();
        for i in (1..=100).rev() {
            let model = format!("perf{i:03}");
            let dir = t
                .path()
                .join("drop")
                .join(format!("Car {model}"))
                .join(&model);
            std::fs::create_dir_all(&dir).expect("dir");
            std::fs::write(dir.join("dlc.rpf"), car_pack(&model)).expect("pack");
            paths.push(dir.parent().expect("parent").to_string_lossy().into_owned());
        }
        let game = GameInstall {
            root: game_root,
            edition: GameEdition::Legacy,
            sources: Vec::new(),
            exe_version: None,
            build: Some(3889),
        };
        let state = std::sync::Arc::new(AppState::for_test(&t.path().join("app"), Some(game)));
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::sync::Arc::clone(&state);
        let t0 = std::time::Instant::now();
        std::thread::spawn(move || {
            let events = std::sync::Mutex::new(0usize);
            let r = analyze_paths(&worker, paths, &[], &|_| {
                *events.lock().expect("events") += 1;
            });
            let _ = tx.send((r, *events.lock().expect("events")));
        });
        let (report, events) = rx
            .recv_timeout(std::time::Duration::from_secs(LIMIT_SECS * 2))
            .expect("no report: the analysis hangs (deadlock?)");
        let secs = t0.elapsed().as_secs_f64();
        let report = report.expect("report");
        println!("100 cars: report after {secs:.2} s, {events} progress events");
        assert!(
            secs < LIMIT_SECS as f64,
            "took {secs:.1} s, limit {LIMIT_SECS} s"
        );
        assert_eq!(report.mods.len(), 100);
        assert_eq!(report.installable, 100);
        assert!(report.failures.is_empty());
        assert!(events >= 300, "queued, unpacking, analysing, done per item");
        // Natural order, whatever order the paths came in.
        assert_eq!(report.mods[0].analysis.mod_name, "Car perf001");
        assert_eq!(report.mods[99].analysis.mod_name, "Car perf100");
    }

    #[test]
    fn repeated_paths_are_dropped() {
        let dir = std::env::temp_dir().join(format!("gtaforge-dedupe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let a = dir.join("a.zip");
        std::fs::write(&a, b"x").expect("write");
        let a = a.to_string_lossy().into_owned();
        let other = dir.join("b.zip").to_string_lossy().into_owned();
        let out = dedupe_paths(vec![a.clone(), a.to_uppercase(), other.clone(), a.clone()]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(out, vec![a, other]);
    }
}

/// Most an exported report may weigh.
const MAX_EXPORT: usize = 32 << 20;

/// Saves an exported report (JSON or HTML text built by the UI) where the
/// user chooses. Never writes into the game folder. Returns the file name,
/// or `None` if the user cancelled.
#[tauri::command]
pub async fn mods_export_report(
    app: AppHandle,
    kind: String,
    content: String,
) -> CmdResult<Option<String>> {
    blocking(app, move |app, state| {
        let ext = match kind.as_str() {
            "json" => "json",
            "html" => "html",
            _ => return Err(CommandError::new("E_BAD_ANSWER", &kind)),
        };
        if content.len() > MAX_EXPORT {
            return Err(CommandError::new("E_EXPORT_TOO_LARGE", content.len()));
        }
        let Some(path) = app
            .dialog()
            .file()
            .set_file_name(format!("gtaforge-report.{ext}"))
            .add_filter(ext.to_uppercase(), &[ext])
            .blocking_save_file()
            .and_then(|p| p.into_path().ok())
        else {
            return Ok(None);
        };
        export_target_ok(state, &path)?;
        std::fs::write(&path, content).map_err(|e| CommandError::new("E_IO", e))?;
        tracing::info!(kind = %ext, "report exported");
        Ok(path.file_name().map(|n| n.to_string_lossy().into_owned()))
    })
    .await
}

/// The sound screen (A115): installed add-on cars with their sounds, the
/// sounds installed mods bring, and the last batch that can be undone.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarSoundsView {
    pub cars: Vec<mod_install::CarSound>,
    pub sounds: Vec<mod_install::InstalledSound>,
    /// The game's own sounds by vehicle class (A118).
    pub base_sounds: Vec<gtaforge_core::vanilla::SoundClass>,
    /// The last sound change, if undoing it would still change a car:
    /// its transaction and the cars with their sound now and back.
    pub last_batch: Option<SoundUndo>,
}

/// What "undo" would do (A115).
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundUndo {
    pub tx: String,
    pub cars: Vec<mod_install::SoundUndoCar>,
}

#[tauri::command]
pub async fn sounds_list(app: AppHandle) -> CmdResult<CarSoundsView> {
    blocking(app, move |_, state| {
        let db = lock(&state.db);
        Ok(CarSoundsView {
            cars: mod_install::car_sounds(&db)?,
            sounds: mod_install::installed_sounds(&db)?,
            base_sounds: gtaforge_core::vanilla::base_sounds(),
            last_batch: mod_install::last_sound_batch(&db)?
                .map(|(tx, _, cars)| SoundUndo { tx, cars }),
        })
    })
    .await
}

/// Sets the sounds of several cars as one journal transaction (A115);
/// `sound` `None` puts a car's own sound back. Returns the transaction.
#[tauri::command]
pub async fn sounds_set(
    app: AppHandle,
    list: Vec<mod_install::SoundAssignment>,
) -> CmdResult<String> {
    blocking(app, move |_, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let db = lock(&state.db);
        let backups = crate::commands::backups(&db, state);
        let work = state.paths.build_dir().join("car-sounds");
        let p = mod_install::prepare_set_sounds(&db, &work, &list)?;
        let (cars, packs) = (p.cars, p.packs.len());
        let journal = Journal::new(&db, backups);
        let tx = mod_install::commit_set_sounds(&db, &journal, &game.root, p)?;
        let _ = std::fs::remove_dir_all(&work);
        tracing::info!(%tx, cars, packs, "car sounds set");
        Ok(tx)
    })
    .await
}

/// Undoes sound batch `tx` in one step (one new transaction).
#[tauri::command]
pub async fn sounds_undo(app: AppHandle, tx: String) -> CmdResult<()> {
    blocking(app, move |_, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let db = lock(&state.db);
        let backups = crate::commands::backups(&db, state);
        let work = state.paths.build_dir().join("car-sounds");
        match mod_install::prepare_undo_sounds(&db, &work, &tx) {
            Ok(p) => {
                let journal = Journal::new(&db, backups);
                let done = mod_install::commit_undo_sounds(&db, &journal, &game.root, &tx, p)?;
                let _ = std::fs::remove_dir_all(&work);
                tracing::info!(%tx, %done, "car sounds undone");
            }
            // The cars already have those sounds (or are gone): nothing to do.
            Err(mod_install::InstallError::Nothing) => {
                mod_install::forget_sound_batch(&db, &tx)?;
            }
            Err(e) => return Err(e.into()),
        }
        Ok(())
    })
    .await
}

/// Times the Garage's data on a copy of an app folder (never the real one):
/// `GTAFORGE_GARAGE_COPY` holds `gtaforge.sqlite`, `thumbs` and the stored
/// mods and game files its database points at.
#[cfg(test)]
mod garage_timing {
    use super::*;

    #[test]
    #[ignore = "needs a copy of an app folder via GTAFORGE_GARAGE_COPY"]
    fn garage_timing() {
        let dir = PathBuf::from(std::env::var("GTAFORGE_GARAGE_COPY").expect("folder"));
        let state = AppState::for_run(&dir, None);
        let root = lock(&state.db)
            .get_meta(gtaforge_core::db::keys::SELECTED_GAME)
            .expect("meta")
            .expect("game");
        assert!(Path::new(&root).starts_with(&dir), "not a copy");
        let game = gtaforge_core::game::inspect(
            Path::new(&root),
            &gtaforge_core::game::PeVersionReader,
            gtaforge_core::game::InstallSource::Manual,
        );
        *lock(&state.game) = Some(game.expect("game"));
        for run in 1..=2 {
            let t = std::time::Instant::now();
            let mods = installed_views(&state).expect("views").len();
            let list = t.elapsed().as_millis();
            let t = std::time::Instant::now();
            installed_checks(&state).expect("checks");
            let checks = t.elapsed().as_millis();
            println!("run {run}: {mods} mods, list {list} ms, checks {checks} ms");
        }
    }
}
