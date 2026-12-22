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
    GameInstall, InstallSource, PeVersionReader, RealGameFs, SearchEnv, SearchResult, disk_present,
    inspect,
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

    pub(crate) fn code(&self) -> &str {
        &self.code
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
    gtaforge_core::backup_cleanup::CleanupError,
    gtaforge_core::backup_location::MoveError,
    gtaforge_core::game::GameError,
    gtaforge_core::journal::JournalError,
    install::InstallError,
    download::DownloadError
);

impl From<gtaforge_core::db::DbError> for CommandError {
    fn from(e: gtaforge_core::db::DbError) -> Self {
        Self::new("E_DB", e)
    }
}

pub(crate) type CmdResult<T> = Result<T, CommandError>;

/// Locks `m`; a wait of more than half a second is logged with the caller,
/// so a slow screen shows which lock it waited for (Garage, 2026-12-21).
/// Developer builds only (owner, 2026-12-21).
#[track_caller]
pub(crate) fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    if !cfg!(debug_assertions) {
        return m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    }
    if let Ok(g) = m.try_lock() {
        return g;
    }
    let at = std::panic::Location::caller();
    let t = std::time::Instant::now();
    let g = m.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let waited = t.elapsed();
    if waited.as_millis() > 500 {
        tracing::warn!(at = %at, ms = waited.as_millis() as u64, "slow lock wait");
    }
    g
}

/// Run blocking work off the UI thread with access to the app state.
pub(crate) async fn blocking<T, F>(app: AppHandle, f: F) -> CmdResult<T>
where
    T: Send + 'static,
    F: FnOnce(&AppHandle, &AppState) -> CmdResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        in_state(&state, |s| f(&app, s))
    })
    .await
    .map_err(|e| CommandError::new("E_INTERNAL", e))?
}

/// Runs one command. The selected game is picked up again before every
/// command: the page asks several things at once when the game's disk is
/// back, and none of them may still see "no game".
fn in_state<T>(state: &AppState, f: impl FnOnce(&AppState) -> T) -> T {
    let _work = state
        .work
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    reconnect(state);
    f(state)
}

/// The folder the journal backs files up into (the user's choice, or the
/// AppData default).
pub(crate) fn backups(db: &gtaforge_core::db::Db, state: &AppState) -> PathBuf {
    gtaforge_core::backup_location::dir(db, &state.paths).unwrap_or_else(|_| state.paths.backups())
}

/// The mod store (the user's choice, or the AppData default; A46).
pub(crate) fn store(db: &gtaforge_core::db::Db, state: &AppState) -> PathBuf {
    gtaforge_core::backup_location::dir_of(
        gtaforge_core::backup_location::Which::Store,
        db,
        &state.paths,
    )
    .unwrap_or_else(|_| state.paths.mod_store())
}

pub(crate) fn current_game(state: &AppState) -> CmdResult<GameInstall> {
    game_now(state).ok_or_else(|| {
        // `try_lock`: a caller may hold the database.
        let known = lock(&state.game).as_ref().map(|g| g.root.clone());
        let known = known.or_else(|| {
            let db = state.db.try_lock().ok()?;
            db.get_meta(keys::SELECTED_GAME).ok()?.map(PathBuf::from)
        });
        if known.is_some_and(|root| !disk_present(&root)) {
            CommandError::new("E_GAME_OFFLINE", "the game's disk is not attached")
        } else {
            CommandError::new("E_NO_GAME", "no game selected")
        }
    })
}

/// The selected game, while its disk is attached. Without the disk it is as
/// if no game were selected: nothing is checked, reported missing or
/// forgotten.
pub(crate) fn game_now(state: &AppState) -> Option<GameInstall> {
    lock(&state.game).clone().filter(|g| disk_present(&g.root))
}

/// The selected game's folder when it cannot be reached now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnreachableGame {
    root: String,
    /// The whole disk is not there; otherwise only the folder is missing.
    disk_missing: bool,
}

pub(crate) fn offline_game(state: &AppState) -> Option<UnreachableGame> {
    if game_now(state).is_some() {
        return None;
    }
    let root = lock(&state.db).get_meta(keys::SELECTED_GAME).ok()??;
    let disk_missing = !disk_present(Path::new(&root));
    Some(UnreachableGame { root, disk_missing })
}

/// Picks up the selected game again when its disk came back (or answered
/// too late at the start).
fn reconnect(state: &AppState) {
    if lock(&state.game).is_some() {
        return;
    }
    let root = lock(&state.db).get_meta(keys::SELECTED_GAME);
    if let Ok(Some(root)) = root
        && let Ok(g) = inspect(Path::new(&root), &PeVersionReader, InstallSource::Manual)
        && g.require_legacy().is_ok()
    {
        tracing::info!(build = ?g.build, "the selected game can be reached again");
        *lock(&state.game) = Some(g);
    }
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
    unreachable_game: Option<UnreachableGame>,
    build_change: Option<BuildChange>,
}

#[tauri::command]
pub async fn system_info(app: AppHandle) -> CmdResult<SystemInfo> {
    blocking(app, |_, state| {
        let game = game_now(state);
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
            unreachable_game: offline_game(state),
            build_change,
        })
    })
    .await
}

// ---------------------------------------------------------------- game

#[tauri::command]
pub async fn detect_games(app: AppHandle) -> CmdResult<SearchResult> {
    blocking(app, |_, state| {
        state
            .find_cancel
            .store(false, std::sync::atomic::Ordering::Relaxed);
        Ok(gtaforge_core::game::search(
            &SearchEnv::system(),
            &state.find_cancel,
        ))
    })
    .await
}

/// Stops [`detect_games`].
#[tauri::command]
pub async fn cancel_detect_games(app: AppHandle) -> CmdResult<()> {
    app.state::<AppState>()
        .find_cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
    Ok(())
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
    /// GTAForge just moved ReShade to an ASI by itself (A75).
    reshade_fixed: bool,
}

pub(crate) fn dep_statuses(state: &AppState, game: &GameInstall) -> CmdResult<Vec<DepStatus>> {
    let installed = install::installed_deps(&lock(&state.db))?;
    let fs = RealGameFs::new(&game.root);
    let mut list = deps::statuses(
        &state.manifest,
        &fs,
        &PeVersionReader,
        game.build,
        &installed,
    );
    // What LML would load, whatever the folder is called; GTAForge's own
    // gameconfig counts too (A32).
    let managed = gtaforge_core::gameconfig::installed(&lock(&state.db))
        .ok()
        .flatten()
        .map(|g| g.chandlingobject);
    let pin = game
        .build
        .and_then(gtaforge_core::limits::for_build)
        .map(|l| l.gameconfig_sha256);
    deps::status::with_gameconfig(
        &mut list,
        managed,
        &gtaforge_core::gameconfig::other_mods(&game.root, pin.as_deref()),
    );
    Ok(list)
}

#[tauri::command]
pub async fn doctor_run(app: AppHandle) -> CmdResult<DoctorReport> {
    blocking(app, |_, state| {
        let Some(game) = game_now(state) else {
            return Ok(DoctorReport {
                game: None,
                checks: Vec::new(),
                reshade_fixed: false,
            });
        };
        let reshade_fixed = reshade_auto_fix_now(state).is_some();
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
        let limits_managed = gtaforge_core::gameconfig::managed(&lock(&state.db));
        let gameconfig_source = limits_can_manage(state, &game);
        // Installed whole data files and map collision replacements, listed after
        // a game update (A63, M5d E6).
        let data_files: Vec<String> =
            gtaforge_core::replace_install::installed_replaces(&lock(&state.db))
                .unwrap_or_default()
                .into_iter()
                .filter(|r| {
                    matches!(
                        r.category,
                        gtaforge_core::handlers::replace::ReplaceCategory::Data
                            | gtaforge_core::handlers::replace::ReplaceCategory::Map
                    )
                })
                .map(|r| format!("{} ({})", r.model, r.mod_name))
                .collect();
        // Every value that needs the database lock is read here, one lock at a
        // time. A guard taken inside the `doctor::run(...)` statement lives
        // until the statement ends, so a second `lock(&state.db)` in it waits
        // for itself forever and every other command waits behind it (the
        // Doctor / disk usage / analysis hang of 2026-12-12).
        let risky_mods = crate::mods::installed_risks(state).len();
        let disabled_mods = gtaforge_core::mod_install::disabled(&lock(&state.db))
            .map(|d| (d.len(), d.iter().map(|x| x.stored_bytes).sum()))
            .unwrap_or((0, 0));
        let reshade_auto = gtaforge_core::reshade::auto_fix(&lock(&state.db));
        let checks = doctor::run(
            &DoctorInput {
                game: &game,
                fs: &fs,
                deps: &deps,
                build_change,
                orphans: &orphans,
                limits: Some(&limits),
                gameconfig: gameconfig.as_ref(),
                limits_managed,
                gameconfig_source,
                risky_mods,
                disabled_mods,
                data_files: &data_files,
                reshade_auto,
            },
            &SystemProbes,
            &SystemProbes,
        );
        let mut checks = checks;
        checks.extend(doctor::runtime_checks(
            &fs,
            &gtaforge_core::game::SystemRegistry,
        ));
        for which in [
            gtaforge_core::backup_location::Which::Backups,
            gtaforge_core::backup_location::Which::Store,
        ] {
            if let Ok(info) = gtaforge_core::backup_location::info_of(
                which,
                &lock(&state.db),
                &state.paths,
                &SystemProbes,
            ) {
                checks.push(gtaforge_core::backup_location::doctor_check(&info));
            }
        }
        checks.extend(crate::gameconfig_fix::doctor_checks(state));
        let aside = crate::dropped::loader_aside(&lock(&state.db)).is_some();
        if aside && !checks.iter().any(|c| c.id == "enhancedAsiLoader") {
            checks.push(doctor::enhanced_loader_aside());
        }
        Ok(DoctorReport {
            game: Some(game),
            checks,
            reshade_fixed,
        })
    })
    .await
}

/// Facts for "Sorun raporunu kopyala"; the page puts them into words.
pub(crate) fn support_report_of(
    state: &AppState,
    env: &SearchEnv,
) -> CmdResult<gtaforge_core::support_report::SupportReport> {
    use gtaforge_core::support_report as report;
    let game = current_game(state)?;
    let deps = dep_statuses(state, &game)?;
    let store = gtaforge_core::game::store_of(&game.root, env);
    let disk = report::disk_place(&game.root, std::time::Duration::from_secs(4));
    let db = lock(&state.db);
    Ok(report::build(
        env!("CARGO_PKG_VERSION"),
        &game,
        store,
        disk,
        &deps,
        (
            &gtaforge_core::mod_install::installed(&db)?,
            &gtaforge_core::mod_install::disabled(&db)?,
        ),
        &gtaforge_core::mask::PathMasker::from_env(),
    ))
}

#[tauri::command]
pub async fn support_report(
    app: AppHandle,
) -> CmdResult<gtaforge_core::support_report::SupportReport> {
    blocking(app, |_, state| {
        support_report_of(state, &SearchEnv::system())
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

// ---------------------------------------------------------------- dependencies

#[tauri::command]
pub async fn deps_status(app: AppHandle) -> CmdResult<Vec<DepStatus>> {
    blocking(app, |_, state| dep_statuses(state, &current_game(state)?)).await
}

pub(crate) fn dependency<'a>(state: &'a AppState, id: &str) -> CmdResult<&'a deps::Dependency> {
    state
        .manifest
        .get(id)
        .ok_or_else(|| CommandError::new("E_UNKNOWN_DEP", id))
}

/// Opens Microsoft's download page of a runtime Doctor found missing.
#[tauri::command]
pub async fn runtime_open_page(app: AppHandle, which: String) -> CmdResult<()> {
    blocking(app, move |app, _| {
        let url = match which.as_str() {
            "vcRedist" => doctor::VC_REDIST_PAGE,
            "dotnet48" => doctor::DOTNET_48_PAGE,
            _ => return Err(CommandError::new("E_OPEN_URL", which)),
        };
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| CommandError::new("E_OPEN_URL", e))
    })
    .await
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

/// GTAForge's own gameconfig is in the game (A32).
fn gameconfig_managed(state: &AppState) -> bool {
    matches!(
        gtaforge_core::gameconfig::installed(&lock(&state.db)),
        Ok(Some(_))
    )
}

fn prepare_and_hold(state: &AppState, id: &str, file: &Path) -> CmdResult<Preview> {
    let game = current_game(state)?;
    let dep = dependency(state, id)?;
    let release = dep
        .for_build(game.build)
        .ok_or_else(|| CommandError::new("E_NOT_INSTALLABLE", id))?;
    let staging = state.paths.root().join("cache").join("staging");
    let prepared = if id == deps::dropped::GAMECONFIG {
        let managed = gameconfig_managed(state);
        install::prepare_gameconfig(dep, game.build, file, &game.root, managed, &staging)?
    } else {
        install::prepare(dep, release, file, &game.root, &staging)?
    };
    let preview = prepared.preview().clone();
    lock(&state.pending).insert(id.to_owned(), prepared);
    Ok(preview)
}

/// Downloads a pinned release and verifies it; a verified copy from before is
/// used again.
pub(crate) fn download_release(
    app: &AppHandle,
    state: &AppState,
    id: &str,
    release: &deps::Release,
) -> CmdResult<PathBuf> {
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
    if path.is_file()
        && gtaforge_core::hash::sha256_file(&path).ok().as_deref() == Some(sha.as_str())
    {
        return Ok(path);
    }
    let mut last = 0u64;
    Ok(download::download_verified(&req, |received, total| {
        if received - last >= 256 * 1024 || Some(received) == total {
            last = received;
            let _ = app.emit(
                "deps://progress",
                DownloadProgress {
                    id: id.to_owned(),
                    received,
                    total,
                },
            );
        }
    })?)
}

/// Download (only if allowed and hash-pinned), verify, and prepare. Returns a
/// preview for the user to confirm.
#[tauri::command]
pub async fn deps_download(app: AppHandle, id: String) -> CmdResult<Preview> {
    blocking(app, move |app, state| {
        let dep = dependency(state, &id)?;
        let build = game_now(state).as_ref().and_then(|g| g.build);
        if id == deps::dropped::GAMECONFIG {
            // Checked before anything is downloaded.
            install::gameconfig_release(dep, build)?;
            install::no_gameconfig_yet(&current_game(state)?.root, gameconfig_managed(state))?;
        }
        let release = dep
            .downloadable_for(build)
            .ok_or_else(|| CommandError::new("E_NO_DIRECT_DOWNLOAD", &dep.name))?;
        let path = download_release(app, state, &id, release)?;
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
                if id == deps::dropped::GAMECONFIG {
                    install::no_gameconfig_yet(&game.root, gameconfig_managed(state))?;
                }
                let db = lock(&state.db);
                let journal = Journal::new(&db, crate::commands::backups(&db, state));
                let tx = install::install(&journal, &db, &game.root, &plan, &preview)?;
                if id == deps::dropped::GAMECONFIG {
                    // A lone gameconfig.xml in the open report is settled.
                    lock(&state.dropped).bare_gameconfig = false;
                }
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
        let journal = Journal::new(&db, crate::commands::backups(&db, state));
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
        let Some(game) = game_now(state) else {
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
        let journal =
            gtaforge_core::journal::Journal::new(&db, crate::commands::backups(&db, state));
        let tx = journal.apply(&game.root, &plan)?;
        tracing::info!(%tx, folders = ?folders, "GTAForge folders cleaned");
        Ok(tx)
    })
    .await
}

/// Moves ReShade from its proxy DLL (ignored by Legacy) to `ReShade.asi`
/// and sets the overlay key to End if it is still Home (A72). Journaled.
#[tauri::command]
pub async fn reshade_move_to_asi(app: AppHandle) -> CmdResult<String> {
    blocking(app, move |_, state| move_reshade(state)).await
}

/// Moves ReShade by itself when the setting is on, the game is Legacy and
/// closed, and the move is safe (`reshade::can_move`); otherwise nothing.
/// Called at start-up and on every Doctor run (A75). The transaction id.
pub(crate) fn reshade_auto_fix_now(state: &AppState) -> Option<String> {
    let game = game_now(state)?;
    if game.edition != gtaforge_core::game::GameEdition::Legacy
        || !gtaforge_core::reshade::auto_fix(&lock(&state.db))
        || !gtaforge_core::reshade::can_move(&gtaforge_core::reshade::state(&RealGameFs::new(
            &game.root,
        )))
        || ensure_game_closed().is_err()
    {
        return None;
    }
    match move_reshade(state) {
        Ok(tx) => Some(tx),
        Err(e) => {
            tracing::warn!(error = %e.message, "ReShade auto-fix failed");
            None
        }
    }
}

/// Start-up check (A75): true when ReShade was just moved.
#[tauri::command]
pub async fn reshade_auto_fix(app: AppHandle) -> CmdResult<bool> {
    blocking(app, move |_, state| {
        Ok(reshade_auto_fix_now(state).is_some())
    })
    .await
}

#[tauri::command]
pub async fn reshade_auto_setting(app: AppHandle) -> CmdResult<bool> {
    blocking(app, move |_, state| {
        Ok(gtaforge_core::reshade::auto_fix(&lock(&state.db)))
    })
    .await
}

#[tauri::command]
pub async fn reshade_set_auto(app: AppHandle, on: bool) -> CmdResult<bool> {
    blocking(app, move |_, state| {
        gtaforge_core::reshade::set_auto_fix(&lock(&state.db), on)?;
        Ok(on)
    })
    .await
}

/// The journaled move of ReShade's proxy DLL to `ReShade.asi`.
pub(crate) fn move_reshade(state: &AppState) -> CmdResult<String> {
    {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let fs = RealGameFs::new(&game.root);
        let proxy = gtaforge_core::reshade::state(&fs)
            .proxies
            .into_iter()
            .next()
            .ok_or_else(|| CommandError::new("E_NO_RESHADE", "no ReShade proxy DLL"))?;
        let staging = state
            .paths
            .root()
            .join("cache")
            .join("staging")
            .join("reshade");
        let m = gtaforge_core::reshade::move_to_asi(&fs, &proxy, &staging)
            .map_err(|e| CommandError::new("E_RESHADE_MOVE", format!("{e:?}")))?;
        std::fs::create_dir_all(&staging).map_err(|e| CommandError::new("E_INTERNAL", e))?;
        for (p, b) in &m.files {
            std::fs::write(p, b).map_err(|e| CommandError::new("E_INTERNAL", e))?;
        }
        let db = lock(&state.db);
        let journal = Journal::new(&db, crate::commands::backups(&db, state));
        let tx = journal.apply(&game.root, &m.plan);
        let _ = std::fs::remove_dir_all(&staging);
        let tx = tx?;
        tracing::info!(%tx, key_changed = m.key_changed, "ReShade moved to ASI");
        Ok(tx)
    }
}

/// GTAForge can manage the gameconfig for this game: management is on, the
/// build has measured limits, and GTAForge's gameconfig is installed or the
/// pinned community file is there to build it from (A32).
pub(crate) fn limits_can_manage(state: &AppState, game: &GameInstall) -> bool {
    let db = lock(&state.db);
    if !gtaforge_core::gameconfig::managed(&db) {
        return false;
    }
    let Some(limits) = game.build.and_then(gtaforge_core::limits::for_build) else {
        return false;
    };
    matches!(gtaforge_core::gameconfig::installed(&db), Ok(Some(_)))
        || gtaforge_core::gameconfig::pinned_source(
            &game.root,
            &state.paths.gameconfig_cache(),
            &limits,
        )
        .is_some()
}

/// Settings → Advanced: "Oyun limitlerini GTAForge yönetsin".
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitsSetting {
    pub managed: bool,
    pub installed: Option<gtaforge_core::gameconfig::Installed>,
}

#[tauri::command]
pub async fn limits_setting(app: AppHandle) -> CmdResult<LimitsSetting> {
    blocking(app, |_, state| {
        let db = lock(&state.db);
        Ok(LimitsSetting {
            managed: gtaforge_core::gameconfig::managed(&db),
            installed: gtaforge_core::gameconfig::installed(&db)
                .map_err(|e| CommandError::new(e.code(), e))?,
        })
    })
    .await
}

/// Turns automatic limit management on or off. Off removes GTAForge's
/// gameconfig and brings back the mods it disabled; on installs it right
/// away when cars are installed. Both through the journal.
#[tauri::command]
pub async fn limits_set_managed(app: AppHandle, managed: bool) -> CmdResult<LimitsSetting> {
    blocking(app, move |_, state| set_limits_managed(state, managed)).await
}

/// The work of [`limits_set_managed`] (also used by tests and the M2-final run).
pub(crate) fn set_limits_managed(state: &AppState, managed: bool) -> CmdResult<LimitsSetting> {
    let game = game_now(state);
    let db = lock(&state.db);
    let err = |e: gtaforge_core::gameconfig::GameconfigError| CommandError::new(e.code(), e);
    if let Some(game) = &game {
        let journal = Journal::new(&db, crate::commands::backups(&db, state));
        if managed {
            gtaforge_core::gameconfig::set_managed(&db, true).map_err(err)?;
            let usage = gtaforge_core::mod_install::installed_usage(&db)?;
            let ours = gtaforge_core::gameconfig::installed(&db)
                .map_err(err)?
                .is_some();
            if usage.cars > 0 || ours {
                ensure_game_closed()?;
                if let Some(u) = gtaforge_core::gameconfig::auto(
                    &db,
                    &game.root,
                    &state.paths.gameconfig_cache(),
                    &state.paths.build_dir(),
                    game.build
                        .and_then(gtaforge_core::limits::for_build)
                        .as_ref(),
                    Default::default(),
                    true,
                )
                .map_err(err)?
                {
                    let tx = journal
                        .apply(
                            &game.root,
                            &gtaforge_core::journal::Plan {
                                kind: "gameconfig".into(),
                                label: format!("GTAForge gameconfig, chandlingobject {}", u.value),
                                ops: u.ops.clone(),
                                ..Default::default()
                            },
                        )
                        .inspect_err(|_| u.discard())?;
                    gtaforge_core::gameconfig::commit_upkeep(&db, &tx, &u).map_err(err)?;
                    tracing::info!(%tx, value = u.value, disabled = ?u.disables(), "GTAForge gameconfig installed");
                }
            }
        } else {
            if gtaforge_core::gameconfig::installed(&db)
                .map_err(err)?
                .is_some()
            {
                ensure_game_closed()?;
                gtaforge_core::gameconfig::remove(
                    &db,
                    &journal,
                    &game.root,
                    &state.paths.build_dir(),
                )
                .map_err(err)?;
                tracing::info!("GTAForge gameconfig removed, disabled mods restored");
            }
            gtaforge_core::gameconfig::set_managed(&db, false).map_err(err)?;
        }
    } else {
        gtaforge_core::gameconfig::set_managed(&db, managed).map_err(err)?;
    }
    Ok(LimitsSetting {
        managed: gtaforge_core::gameconfig::managed(&db),
        installed: gtaforge_core::gameconfig::installed(&db).map_err(err)?,
    })
}

// ------------------------------------------------- backups and mod store

use gtaforge_core::backup_location::Which;

/// A move error with the code of the folder it is about (`E_STORE_*`).
fn move_err(which: Which) -> impl Fn(gtaforge_core::backup_location::MoveError) -> CommandError {
    move |e| CommandError::new(e.code_in(which), &e)
}

/// Where the backups (or the mod store, A46) are, their size and the free
/// space on their disk.
#[tauri::command]
pub async fn backup_info(
    app: AppHandle,
    which: Option<Which>,
) -> CmdResult<gtaforge_core::backup_location::BackupInfo> {
    blocking(app, move |_, state| {
        Ok(gtaforge_core::backup_location::info_of(
            which.unwrap_or_default(),
            &lock(&state.db),
            &state.paths,
            &SystemProbes,
        )?)
    })
    .await
}

pub(crate) fn plan_backup_move(
    state: &AppState,
    which: Which,
    folder: &Path,
) -> CmdResult<gtaforge_core::backup_location::MovePlan> {
    if which == Which::Store
        && (state.analysing.load(std::sync::atomic::Ordering::Acquire)
            || !lock(&state.batch).is_empty())
    {
        // The open report's mods live in the store (A46).
        return Err(CommandError::new(
            "E_STORE_BUSY",
            "close the report before moving the mod store",
        ));
    }
    let game = game_now(state);
    gtaforge_core::backup_location::plan_move_of(
        which,
        &lock(&state.db),
        &state.paths,
        folder,
        game.as_ref().map(|g| g.root.as_path()),
        &SystemProbes,
    )
    .map_err(move_err(which))
}

/// Lets the user pick a folder and checks a move there (nothing moves yet).
#[tauri::command]
pub async fn backup_pick_folder(
    app: AppHandle,
    title: String,
    which: Option<Which>,
) -> CmdResult<Option<gtaforge_core::backup_location::MovePlan>> {
    blocking(app, move |app, state| {
        let Some(picked) = app.dialog().file().set_title(title).blocking_pick_folder() else {
            return Ok(None);
        };
        let path = picked
            .into_path()
            .map_err(|e| CommandError::new("E_IO", e))?;
        plan_backup_move(state, which.unwrap_or_default(), &path).map(Some)
    })
    .await
}

/// What "Eski yedekleri temizle" would delete; changes nothing.
#[tauri::command]
pub async fn backup_cleanup_plan(
    app: AppHandle,
) -> CmdResult<gtaforge_core::backup_cleanup::Cleanup> {
    blocking(app, |_, state| {
        let db = lock(&state.db);
        let dir = backups(&db, state);
        Ok(gtaforge_core::backup_cleanup::plan(&db, &dir)?)
    })
    .await
}

/// Deletes the old backups the user was shown and confirmed. The database
/// stays locked, so no installation can start meanwhile.
#[tauri::command]
pub async fn backup_cleanup_run(
    app: AppHandle,
    files: u64,
    bytes: u64,
) -> CmdResult<gtaforge_core::backup_cleanup::Cleanup> {
    blocking(app, move |_, state| {
        let db = lock(&state.db);
        let dir = backups(&db, state);
        Ok(gtaforge_core::backup_cleanup::run(&db, &dir, files, bytes)?)
    })
    .await
}

/// Checks a move to a known folder (the Doctor's or the report's suggestion).
#[tauri::command]
pub async fn backup_plan_move(
    app: AppHandle,
    folder: String,
    which: Option<Which>,
) -> CmdResult<gtaforge_core::backup_location::MovePlan> {
    blocking(app, move |_, state| {
        plan_backup_move(state, which.unwrap_or_default(), Path::new(&folder))
    })
    .await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BackupProgress {
    which: Which,
    done: usize,
    total: usize,
}

/// Moves the backups (or the store) into `folder` (checked again first).
/// The database is held only for the bookkeeping steps; installing and
/// removing are refused by the journal while the move is recorded.
#[tauri::command]
pub async fn backup_move(
    app: AppHandle,
    folder: String,
    which: Option<Which>,
) -> CmdResult<gtaforge_core::backup_location::BackupInfo> {
    use gtaforge_core::backup_location as bl;
    let which = which.unwrap_or_default();
    blocking(app, move |app, state| {
        let plan = plan_backup_move(state, which, Path::new(&folder))?;
        let mut rec = bl::begin(&lock(&state.db), &plan).map_err(move_err(which))?;
        tracing::info!(
            ?which,
            files = plan.files,
            bytes = plan.bytes,
            "moving folder"
        );
        let copied = bl::copy_all(
            &rec,
            &|done, total| {
                let _ = app.emit("backups://progress", BackupProgress { which, done, total });
            },
            &|_| Ok(()),
        );
        let db = lock(&state.db);
        if let Err(e) = copied {
            bl::abort(&db, &rec).map_err(move_err(which))?;
            tracing::warn!(?which, error = %e, "folder move failed, nothing changed");
            return Err(move_err(which)(e));
        }
        bl::switch(&db, &mut rec).map_err(move_err(which))?;
        bl::finish(&db, &rec, &|_| Ok(())).map_err(move_err(which))?;
        tracing::info!(?which, "folder moved");
        Ok(bl::info_of(which, &db, &state.paths, &SystemProbes)?)
    })
    .await
}

#[cfg(test)]
mod game_disk_tests {
    use super::*;
    use gtaforge_core::game::GameEdition;

    #[cfg(windows)]
    #[test]
    fn a_missing_game_disk_is_said_and_nothing_is_forgotten() {
        let tmp = tempfile::tempdir().expect("tmp");
        let root = ('A'..='Z')
            .rev()
            .map(|c| PathBuf::from(format!("{c}:\\Games\\GTAV")))
            .find(|p| !disk_present(p))
            .expect("a free letter");
        let game = GameInstall {
            root: root.clone(),
            edition: GameEdition::Legacy,
            sources: vec![InstallSource::Manual],
            exe_version: None,
            build: Some(3889),
        };
        // Unplugged while the app runs, and unplugged since the start.
        for selected in [Some(game), None] {
            let state = AppState::for_test(tmp.path(), selected);
            assert_eq!(offline_game(&state), None);
            let text = root.display().to_string();
            lock(&state.db)
                .set_meta(keys::SELECTED_GAME, &text)
                .expect("meta");
            reconnect(&state);
            assert!(game_now(&state).is_none());
            assert_eq!(
                current_game(&state).expect_err("offline").code,
                "E_GAME_OFFLINE"
            );
            let want = UnreachableGame {
                root: text.clone(),
                disk_missing: true,
            };
            assert_eq!(offline_game(&state), Some(want));
            let kept = lock(&state.db).get_meta(keys::SELECTED_GAME).expect("meta");
            assert_eq!(kept, Some(text));
        }
    }

    #[test]
    fn the_support_report_holds_no_path_and_no_user_name() {
        use gtaforge_core::game::{FakeRegistry, FakeVersionReader};
        let tmp = tempfile::tempdir().expect("tmp");
        let root = tmp.path().join("JDoe Games");
        std::fs::create_dir_all(root.join(".egstore")).expect("mkdir");
        std::fs::write(root.join("dinput8.dll"), b"x").expect("dll");
        let game = GameInstall {
            root: root.clone(),
            edition: GameEdition::Legacy,
            sources: vec![InstallSource::Manual],
            exe_version: None,
            build: Some(3889),
        };
        let state = AppState::for_test(tmp.path(), Some(game));
        let env = SearchEnv {
            registry: std::sync::Arc::new(FakeRegistry::default()),
            versions: std::sync::Arc::new(FakeVersionReader::default()),
            program_data: None,
            disks: std::sync::Arc::new(Vec::new),
            limit: std::time::Duration::from_secs(1),
        };
        let r = support_report_of(&state, &env).expect("report");
        assert_eq!((r.build, r.store), (Some(3889), Some(InstallSource::Epic)));
        assert!(r.deps.iter().any(|d| d.name.contains("ASI Loader")));
        let text = serde_json::to_string(&r).expect("json");
        for bad in ["JDoe", ":\\", "Users", "dinput8"] {
            assert!(!text.contains(bad), "{bad}: {text}");
        }
        if let Ok(user) = std::env::var("USERNAME") {
            let word = |c: char| !c.is_alphanumeric();
            assert!(!text.split(word).any(|w| w.eq_ignore_ascii_case(&user)));
        }
    }

    #[test]
    fn the_game_is_picked_up_again_only_when_it_is_really_there() {
        let tmp = tempfile::tempdir().expect("tmp");
        let state = AppState::for_test(tmp.path(), None);
        assert_eq!(current_game(&state).expect_err("none").code, "E_NO_GAME");
        let root = tmp.path().join("GTAV");
        let text = root.display().to_string();
        lock(&state.db)
            .set_meta(keys::SELECTED_GAME, &text)
            .expect("meta");
        reconnect(&state);
        assert!(!offline_game(&state).expect("folder missing").disk_missing);
        assert_eq!(current_game(&state).expect_err("none").code, "E_NO_GAME");
        // The disk is back: the first command sees the game, whichever it is.
        std::fs::create_dir_all(&root).expect("mkdir");
        let exe = std::env::current_exe().expect("test exe");
        std::fs::copy(exe, root.join("GTA5.exe")).expect("exe");
        let seen = in_state(&state, |s| current_game(s).map(|g| g.root));
        assert_eq!(seen.expect("game"), root);
    }
}
