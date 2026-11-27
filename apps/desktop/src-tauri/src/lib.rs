//! Tauri shell. Holds as little logic as possible: it connects `gtaforge-core`
//! to the frontend through commands and events. Everything testable lives in
//! core.

mod commands;

use gtaforge_core::paths::AppPaths;
use tauri::Manager;

/// State shared across the app.
#[derive(Debug)]
pub struct AppState {
    pub paths: AppPaths,
    _log_guard: Option<gtaforge_core::logging::LogGuard>,
}

pub fn run() {
    let result = tauri::Builder::default()
        .setup(|app| {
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
            app.manage(AppState {
                paths,
                _log_guard: log_guard,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![commands::system_info])
        .run(tauri::generate_context!());

    if let Err(e) = result {
        eprintln!("failed to start GTAForge: {e}");
        std::process::exit(1);
    }
}
