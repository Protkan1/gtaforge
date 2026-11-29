//! Tauri commands exposed to the frontend. Errors are returned as
//! `{ code, message }` so the UI can translate them by code.
//!
//! Anything slow or blocking (file I/O, hashing, downloads, dialogs) runs in
//! `spawn_blocking`, so the UI thread never stalls.

use std::path::{Path, PathBuf};

use gtaforge_core::db::keys;
use gtaforge_core::deps::install::{self, Prepared, Preview};
use gtaforge_core::deps::{self, DepStatus, download};
use gtaforge_core::doctor::{self, Check, DoctorInput, GAME_PROCESSES, ProcessProbe, SystemProbes};
use gtaforge_core::game::{
    DiscoveryEnv, GameInstall, InstallSource, PeVersionReader, RealGameFs, SystemRegistry,
    discover, inspect,
};
use gtaforge_core::journal::Journal;
use gtaforge_core::rpf::Capabilities;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::AppState;

#[derive(Debug, Serialize)]
pub struct CommandError {
    code: String,
    message: String,
}

impl CommandError {
    pub(crate) fn new(code: &str, message: impl ToString) -> Self {
        Self {
            code: code.to_owned(),
            message: message.to_string(),
        }
    }
}

macro_rules! from_coded {
    ($($t:ty),*) => {$(
        impl From<$t> for CommandError {
            fn from(e: $t) -> Self {
                Self::new(e.code(), &e)
            }
        }
    )*};
}
from_coded!(
    gtaforge_core::game::GameError,
    gtaforge_core::journal::JournalError,
    gtaforge_core::mods_folder::ModsFolderError,
    install::InstallError,
    download::DownloadError
);

impl From<gtaforge_core::db::DbError> for CommandError {
    fn from(e: gtaforge_core::db::DbError) -> Self {
        Self::new("E_DB", e)
    }
}

pub(crate) type CmdResult<T> = Result<T, CommandError>;

pub(crate) fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Run blocking work off the UI thread with access to the app state.
pub(crate) async fn blocking<T, F>(app: AppHandle, f: F) -> CmdResult<T>
where
    T: Send + 'static,
    F: FnOnce(&AppHandle, &AppState) -> CmdResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        f(&app, &state)
    })
    .await
    .map_err(|e| CommandError::new("E_INTERNAL", e))?
}

pub(crate) fn current_game(state: &AppState) -> CmdResult<GameInstall> {
    lock(&state.game)
        .clone()
        .ok_or_else(|| CommandError::new("E_NO_GAME", "no game selected"))
}

pub(crate) fn ensure_game_closed() -> CmdResult<()> {
    let running = SystemProbes.running(GAME_PROCESSES);
    if running.is_empty() {
        Ok(())
    } else {
        Err(CommandError::new("E_GAME_RUNNING", running.join(", ")))
    }
}

// ---------------------------------------------------------------- system

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildChange {
    from: u32,
    to: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    app_version: &'static str,
    core_version: &'static str,
    rpf_version: &'static str,
    rpf_capabilities: Capabilities,
    game: Option<GameInstall>,
    build_change: Option<BuildChange>,
}

#[tauri::command]
pub async fn system_info(app: AppHandle) -> CmdResult<SystemInfo> {
    blocking(app, |_, state| {
        let game = lock(&state.game).clone();
        let build_change = match game.as_ref().and_then(|g| g.build) {
            Some(b) => {
                doctor::track_build(&lock(&state.db), b)?.map(|(from, to)| BuildChange { from, to })
            }
            None => None,
        };
        Ok(SystemInfo {
            app_version: env!("CARGO_PKG_VERSION"),
            core_version: gtaforge_core::CORE_VERSION,
            rpf_version: gtaforge_core::rpf::VERSION,
            rpf_capabilities: gtaforge_core::rpf::capabilities(),
            game,
            build_change,
        })
    })
    .await
}

// ---------------------------------------------------------------- game

#[tauri::command]
pub async fn detect_games(app: AppHandle) -> CmdResult<Vec<GameInstall>> {
    blocking(app, |_, _| {
        let env = DiscoveryEnv {
            registry: &SystemRegistry,
            versions: &PeVersionReader,
            program_data: std::env::var_os("ProgramData").map(PathBuf::from),
        };
        Ok(discover(&env))
    })
    .await
}

fn select(state: &AppState, root: &Path) -> CmdResult<GameInstall> {
    let game = inspect(root, &PeVersionReader, InstallSource::Manual)?;
    game.require_legacy()?;
    let db = lock(&state.db);
    db.set_meta(keys::SELECTED_GAME, &game.root.display().to_string())?;
    if let Some(b) = game.build {
        doctor::track_build(&db, b)?;
    }
    lock(&state.pending).clear();
    *lock(&state.game) = Some(game.clone());
    tracing::info!(root = %game.root.display(), build = ?game.build, "game selected");
    Ok(game)
}

#[tauri::command]
pub async fn select_game(app: AppHandle, root: String) -> CmdResult<GameInstall> {
    blocking(app, move |_, state| select(state, Path::new(&root))).await
}

#[tauri::command]
pub async fn pick_game_folder(app: AppHandle) -> CmdResult<Option<GameInstall>> {
    blocking(app, |app, state| {
        let Some(picked) = app
            .dialog()
            .file()
            .set_title("GTA V")
            .blocking_pick_folder()
        else {
            return Ok(None);
        };
        let path = picked
            .into_path()
            .map_err(|e| CommandError::new("E_IO", e))?;
        select(state, &path).map(Some)
    })
    .await
}

// ---------------------------------------------------------------- doctor

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoctorReport {
    game: Option<GameInstall>,
    checks: Vec<Check>,
}

fn dep_statuses(state: &AppState, game: &GameInstall) -> CmdResult<Vec<DepStatus>> {
    let installed = install::installed_deps(&lock(&state.db))?;
    let fs = RealGameFs::new(&game.root);
    Ok(deps::statuses(
        &state.manifest,
        &fs,
        &PeVersionReader,
        game.build,
        &installed,
    ))
}

#[tauri::command]
pub async fn doctor_run(app: AppHandle) -> CmdResult<DoctorReport> {
    blocking(app, |_, state| {
        let Some(game) = lock(&state.game).clone() else {
            return Ok(DoctorReport {
                game: None,
                checks: Vec::new(),
            });
        };
        let deps = dep_statuses(state, &game)?;
        let build_change = match game.build {
            Some(b) => doctor::track_build(&lock(&state.db), b)?,
            None => None,
        };
        let fs = RealGameFs::new(&game.root);
        let orphans = gtaforge_core::mod_install::orphan_folders(&lock(&state.db), &game.root)
            .unwrap_or_default();
        let usage =
            gtaforge_core::mod_install::installed_usage(&lock(&state.db)).unwrap_or_default();
        let limits =
            gtaforge_core::limits::advise(game.build, &game.root, usage, Default::default());
        let gameconfig = gtaforge_core::gameconfig::installed(&lock(&state.db))
            .ok()
            .flatten();
        let checks = doctor::run(
            &DoctorInput {
                game: &game,
                fs: &fs,
                deps: &deps,
                build_change,
                orphans: &orphans,
                limits: Some(&limits),
                gameconfig: gameconfig.as_ref(),
            },
            &SystemProbes,
            &SystemProbes,
        );
        Ok(DoctorReport {
            game: Some(game),
            checks,
        })
    })
    .await
}

#[tauri::command]
pub async fn ack_build_change(app: AppHandle) -> CmdResult<()> {
    blocking(app, |_, state| {
        Ok(doctor::acknowledge_build_change(&lock(&state.db))?)
    })
    .await
}

#[tauri::command]
pub async fn prepare_mods_folder(app: AppHandle) -> CmdResult<String> {
    blocking(app, |_, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let db = lock(&state.db);
        let journal = Journal::new(&db, state.paths.backups());
        Ok(gtaforge_core::mods_folder::prepare_mods_update_rpf(
            &journal, &game.root,
        )?)
    })
    .await
}

// ---------------------------------------------------------------- dependencies

#[tauri::command]
pub async fn deps_status(app: AppHandle) -> CmdResult<Vec<DepStatus>> {
    blocking(app, |_, state| dep_statuses(state, &current_game(state)?)).await
}

fn dependency<'a>(state: &'a AppState, id: &str) -> CmdResult<&'a deps::Dependency> {
    state
        .manifest
        .get(id)
        .ok_or_else(|| CommandError::new("E_UNKNOWN_DEP", id))
}

/// Only opens the official page listed in the manifest, never an arbitrary URL.
#[tauri::command]
pub async fn deps_open_page(app: AppHandle, id: String) -> CmdResult<()> {
    blocking(app, move |app, state| {
        let url = dependency(state, &id)?.official_page.clone();
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| CommandError::new("E_OPEN_URL", e))
    })
    .await
}

/// Opens the selected game's folder in Explorer, for manual installs
/// (dependencies GTAForge does not install itself, such as LML).
#[tauri::command]
pub async fn open_game_folder(app: AppHandle) -> CmdResult<()> {
    blocking(app, move |app, state| {
        let root = current_game(state)?.root;
        app.opener()
            .open_path(root.to_string_lossy(), None::<&str>)
            .map_err(|e| CommandError::new("E_OPEN_PATH", e))
    })
    .await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadProgress {
    id: String,
    received: u64,
    total: Option<u64>,
}

fn prepare_and_hold(state: &AppState, id: &str, file: &Path) -> CmdResult<Preview> {
    let game = current_game(state)?;
    let dep = dependency(state, id)?;
    let release = dep
        .latest()
        .ok_or_else(|| CommandError::new("E_NOT_INSTALLABLE", id))?;
    let staging = state.paths.root().join("cache").join("staging");
    let prepared = install::prepare(dep, release, file, &game.root, &staging)?;
    let preview = prepared.preview().clone();
    lock(&state.pending).insert(id.to_owned(), prepared);
    Ok(preview)
}

/// Download (only if allowed and hash-pinned), verify, and prepare. Returns a
/// preview for the user to confirm.
#[tauri::command]
pub async fn deps_download(app: AppHandle, id: String) -> CmdResult<Preview> {
    blocking(app, move |app, state| {
        let dep = dependency(state, &id)?;
        let release = dep
            .downloadable()
            .ok_or_else(|| CommandError::new("E_NO_DIRECT_DOWNLOAD", &dep.name))?;
        let url = release.download_url.clone().unwrap_or_default();
        let sha = release.sha256.clone().unwrap_or_default();
        let file_name = format!("{sha}.download");
        let dest = state.paths.root().join("cache").join("downloads");
        let req = download::DownloadRequest {
            url: &url,
            expected_sha256: &sha,
            file_name: &file_name,
            dest_dir: &dest,
            max_bytes: 512 * 1024 * 1024,
        };
        let path = dest.join(&file_name);
        let path = if path.is_file()
            && gtaforge_core::hash::sha256_file(&path).ok().as_deref() == Some(sha.as_str())
        {
            path
        } else {
            let mut last = 0u64;
            download::download_verified(&req, |received, total| {
                if received - last >= 256 * 1024 || Some(received) == total {
                    last = received;
                    let _ = app.emit(
                        "deps://progress",
                        DownloadProgress {
                            id: id.clone(),
                            received,
                            total,
                        },
                    );
                }
            })?
        };
        prepare_and_hold(state, &id, &path)
    })
    .await
}

/// Let the user pick a file they downloaded from the official page.
#[tauri::command]
pub async fn deps_pick_file(app: AppHandle, id: String) -> CmdResult<Option<Preview>> {
    blocking(app, move |app, state| {
        let name = dependency(state, &id)?.name.clone();
        let Some(picked) = app.dialog().file().set_title(name).blocking_pick_file() else {
            return Ok(None);
        };
        let path = picked
            .into_path()
            .map_err(|e| CommandError::new("E_IO", e))?;
        prepare_and_hold(state, &id, &path).map(Some)
    })
    .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallOutcome {
    tx_id: Option<String>,
    launched_installer: bool,
}

#[tauri::command]
pub async fn deps_confirm_install(app: AppHandle, id: String) -> CmdResult<InstallOutcome> {
    blocking(app, move |_, state| {
        let prepared = lock(&state.pending)
            .remove(&id)
            .ok_or_else(|| CommandError::new("E_NOTHING_PENDING", &id))?;
        match prepared {
            Prepared::Copy { plan, preview } => {
                ensure_game_closed()?;
                let game = current_game(state)?;
                let db = lock(&state.db);
                let journal = Journal::new(&db, state.paths.backups());
                let tx = install::install(&journal, &db, &game.root, &plan, &preview)?;
                Ok(InstallOutcome {
                    tx_id: Some(tx),
                    launched_installer: false,
                })
            }
            Prepared::Installer { exe, .. } => {
                install::launch_installer(&exe).map_err(|e| CommandError::new("E_LAUNCH", e))?;
                Ok(InstallOutcome {
                    tx_id: None,
                    launched_installer: true,
                })
            }
        }
    })
    .await
}

#[tauri::command]
pub async fn deps_cancel(app: AppHandle, id: String) -> CmdResult<()> {
    blocking(app, move |_, state| {
        lock(&state.pending).remove(&id);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn deps_uninstall(app: AppHandle, id: String) -> CmdResult<String> {
    blocking(app, move |_, state| {
        ensure_game_closed()?;
        let db = lock(&state.db);
        let journal = Journal::new(&db, state.paths.backups());
        Ok(install::uninstall(&journal, &db, &id, false)?)
    })
    .await
}

// ---------------------------------------------------------------- first run

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirstRun {
    has_game: bool,
    missing_required: Vec<String>,
    show_dependencies: bool,
}

/// On start: should the UI send the user to the Dependencies tab?
#[tauri::command]
pub async fn first_run_check(app: AppHandle) -> CmdResult<FirstRun> {
    blocking(app, |_, state| {
        let Some(game) = lock(&state.game).clone() else {
            return Ok(FirstRun {
                has_game: false,
                missing_required: Vec::new(),
                show_dependencies: false,
            });
        };
        // Release the db lock before `dep_statuses` takes it again.
        let dismissed = lock(&state.db)
            .get_meta(keys::DEPS_PROMPT_DISMISSED)?
            .is_some();
        let statuses = dep_statuses(state, &game)?;
        let missing: Vec<String> = deps::missing_required(&statuses)
            .iter()
            .map(|s| s.id.clone())
            .collect();
        Ok(FirstRun {
            has_game: true,
            show_dependencies: !missing.is_empty() && !dismissed,
            missing_required: missing,
        })
    })
    .await
}

#[tauri::command]
pub async fn dismiss_deps_prompt(app: AppHandle) -> CmdResult<()> {
    blocking(app, |_, state| {
        Ok(lock(&state.db).set_meta(keys::DEPS_PROMPT_DISMISSED, "1")?)
    })
    .await
}

/// GTAForge folders in `lml/` that no installed mod owns (for the clean-up
/// dialogs: file count and size).
#[tauri::command]
pub async fn doctor_orphans(
    app: AppHandle,
) -> CmdResult<Vec<gtaforge_core::mod_install::OrphanFolder>> {
    blocking(app, |_, state| {
        let game = current_game(state)?;
        Ok(gtaforge_core::mod_install::orphan_folders(
            &lock(&state.db),
            &game.root,
        )?)
    })
    .await
}

/// Removes the given orphan GTAForge folders through the journal (undoable).
/// Only folders that are orphans right now are accepted.
#[tauri::command]
pub async fn doctor_clean_orphans(app: AppHandle, folders: Vec<String>) -> CmdResult<String> {
    blocking(app, move |_, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let db = lock(&state.db);
        let plan = gtaforge_core::mod_install::orphan_clean_plan(&db, &game.root, &folders)?;
        let journal = gtaforge_core::journal::Journal::new(&db, state.paths.backups());
        let tx = journal.apply(&game.root, &plan)?;
        tracing::info!(%tx, folders = ?folders, "GTAForge folders cleaned");
        Ok(tx)
    })
    .await
}

/// What installing GTAForge's gameconfig would do: the value, and the
/// other gameconfig mods that would be disabled (shown before confirming).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameconfigPreview {
    pub current: Option<u32>,
    pub value: Option<u32>,
    pub source_available: bool,
    pub others: Vec<gtaforge_core::gameconfig::OtherMod>,
    pub installed: Option<gtaforge_core::gameconfig::Installed>,
}

fn gameconfig_need(
    state: &AppState,
    game: &GameInstall,
) -> CmdResult<(gtaforge_core::limits::BuildLimits, u32)> {
    let limits = game
        .build
        .and_then(gtaforge_core::limits::for_build)
        .ok_or_else(|| {
            CommandError::new("E_GAMECONFIG_BUILD", "no measured limits for this build")
        })?;
    let usage = gtaforge_core::mod_install::installed_usage(&lock(&state.db))?;
    let needed = gtaforge_core::limits::needed_chandling(&limits, usage.handling);
    Ok((limits, needed))
}

#[tauri::command]
pub async fn gameconfig_preview(app: AppHandle) -> CmdResult<GameconfigPreview> {
    blocking(app, |_, state| {
        let game = current_game(state)?;
        let installed = gtaforge_core::gameconfig::installed(&lock(&state.db))
            .map_err(|e| CommandError::new(e.code(), e))?;
        let current =
            gtaforge_core::limits::find_gameconfig(&game.root).and_then(|g| g.chandlingobject);
        let Ok((limits, needed)) = gameconfig_need(state, &game) else {
            return Ok(GameconfigPreview {
                current,
                value: None,
                source_available: false,
                others: Vec::new(),
                installed,
            });
        };
        let source = gtaforge_core::gameconfig::pinned_source(
            &game.root,
            &state.paths.gameconfig_cache(),
            &limits,
        );
        let community = source
            .as_ref()
            .and_then(|b| gtaforge_core::limits::read_values(&String::from_utf8_lossy(b)).0)
            .unwrap_or(0);
        Ok(GameconfigPreview {
            current,
            value: Some(needed.max(community)),
            source_available: source.is_some(),
            others: gtaforge_core::gameconfig::other_mods(
                &game.root,
                Some(&limits.gameconfig_sha256),
            ),
            installed,
        })
    })
    .await
}

/// Installs (or raises) GTAForge's gameconfig mod as one journal
/// transaction that also disables other gameconfig mods. A raise first
/// undoes GTAForge's previous gameconfig transaction.
#[tauri::command]
pub async fn gameconfig_apply(app: AppHandle) -> CmdResult<u32> {
    blocking(app, |_, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let (limits, needed) = gameconfig_need(state, &game)?;
        let db = lock(&state.db);
        let journal = gtaforge_core::journal::Journal::new(&db, state.paths.backups());
        if let Some(old) = gtaforge_core::gameconfig::installed(&db).map_err(|e| CommandError::new(e.code(), e))? {
            journal.revert(&old.tx, false)?;
            gtaforge_core::gameconfig::record(&db, None).map_err(|e| CommandError::new(e.code(), e))?;
        }
        let p = gtaforge_core::gameconfig::prepare(
            &game.root,
            &state.paths.gameconfig_cache(),
            &state.paths.build_dir(),
            &limits,
            needed,
        )
        .map_err(|e| CommandError::new(e.code(), e))?;
        let tx = journal.apply(&game.root, &p.plan)?;
        let _ = std::fs::remove_dir_all(&p.work);
        gtaforge_core::gameconfig::record(
            &db,
            Some(&gtaforge_core::gameconfig::Installed { tx: tx.clone(), chandlingobject: p.value, disabled: p.disable.clone() }),
        )
        .map_err(|e| CommandError::new(e.code(), e))?;
        tracing::info!(%tx, value = p.value, disabled = ?p.disable, "GTAForge gameconfig installed");
        Ok(p.value)
    })
    .await
}

/// Removes GTAForge's gameconfig and brings back the mods it disabled.
#[tauri::command]
pub async fn gameconfig_remove(app: AppHandle) -> CmdResult<()> {
    blocking(app, |_, state| {
        ensure_game_closed()?;
        let db = lock(&state.db);
        let Some(old) = gtaforge_core::gameconfig::installed(&db)
            .map_err(|e| CommandError::new(e.code(), e))?
        else {
            return Err(CommandError::new(
                "E_GAMECONFIG_NOT_INSTALLED",
                "not installed",
            ));
        };
        let journal = gtaforge_core::journal::Journal::new(&db, state.paths.backups());
        journal.revert(&old.tx, false)?;
        gtaforge_core::gameconfig::record(&db, None).map_err(|e| CommandError::new(e.code(), e))?;
        tracing::info!(tx = %old.tx, "GTAForge gameconfig removed, disabled mods restored");
        Ok(())
    })
    .await
}
