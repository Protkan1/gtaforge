//! Tauri shell. Holds as little logic as possible: it connects `gtaforge-core`
//! to the frontend through commands and events. Everything testable lives in
//! core.

mod app_update;
mod commands;
mod dropped;
mod gameconfig_fix;
mod launch_check;
#[cfg(test)]
mod m2final;
mod mods;
mod packs;

use std::collections::HashMap;
use std::sync::Mutex;

use gtaforge_core::db::{Db, keys};
use gtaforge_core::deps::Manifest;
use gtaforge_core::deps::install::Prepared;
use gtaforge_core::game::{GameInstall, inspect_within};
use gtaforge_core::journal::Journal;
use gtaforge_core::paths::AppPaths;
use tauri::Manager;

/// State shared across the app.
pub struct AppState {
    pub paths: AppPaths,
    pub db: Mutex<Db>,
    pub manifest: Manifest,
    pub game: Mutex<Option<GameInstall>>,
    /// Verified, prepared installs waiting for the user's confirmation, keyed
    /// by dependency id.
    pub pending: Mutex<HashMap<String, Prepared>>,
    /// The analysed mods waiting on the Install screen.
    pub batch: Mutex<Vec<gtaforge_core::mod_install::BatchMod>>,
    /// Dependency downloads of the last drop (LML, Script Hook V, the
    /// gameconfig package); they never enter the mod store.
    pub dropped: Mutex<dropped::DroppedBatch>,
    /// Set by `mods_cancel` to stop a running analysis.
    pub cancel: std::sync::atomic::AtomicBool,
    /// Set while `mods_analyze` runs; a second call is refused (the mod
    /// store is shared, two runs would trip over each other's files).
    pub analysing: std::sync::atomic::AtomicBool,
    /// Set to stop the search for the game.
    pub find_cancel: std::sync::atomic::AtomicBool,
    /// The "Oyun açılmıyor" helper runs in this program; without it, groups
    /// still off were left behind and are put back.
    pub launch_check: std::sync::atomic::AtomicBool,
    /// Held for reading by every running command, for writing while an update
    /// of the app is installed (`app_update`).
    pub work: std::sync::RwLock<()>,
    /// The game's settings folder (Documents\Rockstar Games\GTA V), A94;
    /// `None` when Documents is not known (and in tests).
    pub settings_dir: Option<std::path::PathBuf>,
    _log_guard: Option<gtaforge_core::logging::LogGuard>,
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("paths", &self.paths)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
impl AppState {
    /// A state over a temporary app folder and an in-memory database.
    pub(crate) fn for_test(app_dir: &std::path::Path, game: Option<GameInstall>) -> Self {
        Self {
            paths: AppPaths::new(app_dir),
            db: Mutex::new(Db::open_in_memory().expect("db")),
            manifest: Manifest::embedded().expect("manifest"),
            game: Mutex::new(game),
            pending: Mutex::new(HashMap::new()),
            batch: Mutex::new(Vec::new()),
            dropped: Mutex::default(),
            cancel: std::sync::atomic::AtomicBool::new(false),
            analysing: std::sync::atomic::AtomicBool::new(false),
            find_cancel: std::sync::atomic::AtomicBool::new(false),
            launch_check: std::sync::atomic::AtomicBool::new(false),
            work: std::sync::RwLock::default(),
            settings_dir: None,
            _log_guard: None,
        }
    }
    /// A state over a prepared app folder with its own database file
    /// (M2-final run on a copy of the app's data).
    pub(crate) fn for_run(app_dir: &std::path::Path, game: Option<GameInstall>) -> Self {
        let paths = AppPaths::new(app_dir);
        let db = Db::open(&paths.database()).expect("db");
        Self {
            db: Mutex::new(db),
            ..Self::for_test(app_dir, game)
        }
    }
}

fn setup_state(app: &tauri::App) -> Result<AppState, Box<dyn std::error::Error>> {
    let paths = AppPaths::new(app.path().app_data_dir()?);
    let log_guard = match gtaforge_core::logging::init(&paths.logs()) {
        Ok(g) => Some(g),
        Err(e) => {
            eprintln!("logging disabled: {e}");
            None
        }
    };
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        rpf = gtaforge_core::rpf::VERSION,
        "GTAForge starting"
    );

    let db = Db::open(&paths.database())?;
    // A backup move cut short is undone or finished first: the journal's
    // recovery needs the backups where the setting says they are.
    for which in [
        gtaforge_core::backup_location::Which::Backups,
        gtaforge_core::backup_location::Which::Store,
    ] {
        match gtaforge_core::backup_location::resume_of(which, &db) {
            Ok(None) => {}
            Ok(Some(r)) => tracing::warn!(?which, ?r, "resumed an interrupted folder move"),
            Err(e) => tracing::error!(?which, error = %e, "folder move recovery failed"),
        }
    }
    let backups =
        gtaforge_core::backup_location::dir(&db, &paths).unwrap_or_else(|_| paths.backups());
    // Roll back anything a previous crash left half-done, before any new work.
    match Journal::new(&db, backups).recover() {
        Ok(0) => {}
        Ok(n) => tracing::warn!(count = n, "rolled back unfinished transactions"),
        Err(e) => tracing::error!(error = %e, "journal recovery failed"),
    }

    // A104: irrKlang copies mapped by hand join the shared record.
    match gtaforge_core::mod_install::link_irrklang(&db) {
        Ok(0) => {}
        Ok(n) => tracing::info!(records = n, "irrKlang linked as a shared library"),
        Err(e) => tracing::warn!(error = %e, "could not link irrKlang"),
    }

    let manifest = Manifest::embedded().map_err(|e| format!("dependencies.json: {e}"))?;

    // A sleeping game disk must not hold the window back; `system_info`
    // tries again without a limit.
    let game = db.get_meta(keys::SELECTED_GAME)?.and_then(|root| {
        inspect_within(
            std::path::Path::new(&root),
            std::time::Duration::from_secs(3),
        )
    });
    if let Some(g) = &game
        && let Some(b) = g.build
        && let Err(e) = gtaforge_core::doctor::track_build(&db, b)
    {
        tracing::warn!(error = %e, "could not record build");
    }

    Ok(AppState {
        paths,
        db: Mutex::new(db),
        manifest,
        game: Mutex::new(game),
        pending: Mutex::new(HashMap::new()),
        batch: Mutex::new(Vec::new()),
        dropped: Mutex::default(),
        cancel: std::sync::atomic::AtomicBool::new(false),
        analysing: std::sync::atomic::AtomicBool::new(false),
        find_cancel: std::sync::atomic::AtomicBool::new(false),
        launch_check: std::sync::atomic::AtomicBool::new(false),
        work: std::sync::RwLock::default(),
        settings_dir: app
            .path()
            .document_dir()
            .ok()
            .map(|d| gtaforge_core::game_settings::dir_in(&d)),
        _log_guard: log_guard,
    })
}

/// First argument that makes the executable a RAR worker instead of the app
/// (`gtaforge_core::intake::use_rar_worker`).
pub const RAR_WORKER_FLAG: &str = "--gtaforge-rar-worker";

/// Runs the RAR worker if the arguments ask for it; returns its exit code.
pub fn rar_worker_from_args() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != RAR_WORKER_FLAG {
        return None;
    }
    let rest: Vec<_> = args.collect();
    Some(gtaforge_core::intake::rar_worker_main(&rest))
}

pub fn run() {
    // RAR archives are read in a child process (this executable with the
    // worker flag), so a crash while reading one cannot close the app.
    if let Ok(exe) = std::env::current_exe() {
        gtaforge_core::intake::use_rar_worker(exe, vec![RAR_WORKER_FLAG.into()]);
    }
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let state = setup_state(app)?;
            app.manage(state);
            #[cfg(feature = "updater")]
            app_update::on::register(app.handle())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system_info,
            commands::detect_games,
            commands::cancel_detect_games,
            commands::select_game,
            commands::pick_game_folder,
            commands::doctor_run,
            commands::support_report,
            commands::ack_build_change,
            commands::deps_status,
            commands::deps_open_page,
            commands::runtime_open_page,
            commands::open_game_folder,
            mods::mods_analyze,
            mods::mods_precheck,
            mods::mods_cancel,
            mods::mods_current,
            mods::mods_pending,
            mods::mods_discard,
            mods::mods_disable,
            mods::mods_enable,
            mods::mods_forget_disabled,
            mods::mods_install,
            mods::mods_installed,
            mods::mods_installed_checks,
            packs::pack_preview,
            packs::pack_set_link,
            packs::pack_export,
            packs::pack_open,
            packs::pack_pick,
            packs::pack_open_link,
            packs::pack_reveal,
            packs::packs_list,
            packs::packs_forget,
            mods::disk_usage_cached,
            mods::disk_usage_scan,
            mods::mods_uninstall,
            mods::mods_replaced,
            mods::mods_replace_winner,
            mods::mods_reshade_build,
            mods::mods_reshade_preset,
            mods::mods_msaa_off,
            mods::mods_oiv_addon,
            mods::mods_oiv_file_groups,
            mods::mods_oiv_files,
            mods::sounds_list,
            mods::sounds_set,
            mods::sounds_undo,
            mods::mods_set_image,
            mods::mods_set_setting,
            mods::mods_answer,
            mods::mods_choose_conflict,
            mods::mods_map_file,
            mods::mods_export_report,
            mods::rollback_preview,
            mods::rollback_last,
            mods::rollback_all,
            commands::doctor_orphans,
            commands::doctor_clean_orphans,
            commands::reshade_move_to_asi,
            commands::reshade_auto_fix,
            commands::reshade_auto_setting,
            commands::reshade_set_auto,
            commands::backup_info,
            commands::backup_cleanup_plan,
            commands::backup_cleanup_run,
            commands::backup_pick_folder,
            commands::backup_plan_move,
            commands::backup_move,
            commands::limits_setting,
            commands::limits_set_managed,
            mods::mods_pick_files,
            mods::mods_pick_folder,
            dropped::deps_install_dropped,
            dropped::enhanced_loader_aside,
            dropped::enhanced_loader_restore,
            gameconfig_fix::gameconfig_fix_preview,
            gameconfig_fix::gameconfig_fix,
            gameconfig_fix::gameconfig_fix_undo,
            launch_check::launch_check_state,
            launch_check::launch_check_next,
            launch_check::launch_check_opened,
            launch_check::launch_check_stop,
            commands::deps_download,
            commands::deps_pick_file,
            commands::deps_confirm_install,
            commands::deps_cancel,
            commands::deps_uninstall,
            commands::first_run_check,
            commands::dismiss_deps_prompt,
            app_update::app_update_settings,
            app_update::app_update_set_auto,
            app_update::app_update_check,
            app_update::app_update_download,
            app_update::app_update_install,
        ])
        .build(tauri::generate_context!());

    match result {
        Ok(app) => app.run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit)
                && let Some(state) = app.try_state::<AppState>()
            {
                launch_check::on_exit(&state);
            }
        }),
        Err(e) => {
            eprintln!("failed to start GTAForge: {e}");
            std::process::exit(1);
        }
    }
}
