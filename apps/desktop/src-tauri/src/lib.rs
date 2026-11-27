//! Tauri shell. Keeps as little logic as possible: it wires `gtaforge-core` to
//! the frontend through commands and events. Everything testable lives in core.

mod commands;

use std::path::PathBuf;
use std::sync::Arc;

use gtaforge_core::engine::{EngineClient, EngineConfig};
use gtaforge_core::paths::AppPaths;
use tauri::Manager;

/// Shared application state.
#[derive(Debug)]
pub struct AppState {
    pub engine: Arc<EngineClient>,
    pub paths: AppPaths,
    _log_guard: Option<gtaforge_core::logging::LogGuard>,
}

/// File name of the sidecar next to the app exe. Tauri copies
/// `binaries/RpfEngine-<triple>.exe` there (without the triple) both in
/// `tauri dev` and in installed builds.
const ENGINE_EXE: &str = "RpfEngine.exe";

fn resolve_engine_path() -> PathBuf {
    if let Some(p) = std::env::var_os("GTAFORGE_ENGINE_PATH") {
        return PathBuf::from(p);
    }
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(ENGINE_EXE)))
        .unwrap_or_else(|| PathBuf::from(ENGINE_EXE))
}

pub fn run() {
    let app = tauri::Builder::default()
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let paths = AppPaths::new(data_dir);
            let log_guard = match gtaforge_core::logging::init(&paths.logs()) {
                Ok(g) => Some(g),
                Err(e) => {
                    eprintln!("logging disabled: {e}");
                    None
                }
            };
            let engine_path = resolve_engine_path();
            tracing::info!(
                version = env!("CARGO_PKG_VERSION"),
                engine = %engine_path.display(),
                "GTAForge starting"
            );
            let engine = Arc::new(EngineClient::new(EngineConfig::new(engine_path)));
            app.manage(AppState {
                engine,
                paths,
                _log_guard: log_guard,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::engine_ping,
            commands::engine_status,
            commands::engine_restart,
            commands::engine_selftest,
        ])
        .build(tauri::generate_context!());

    let app = match app {
        Ok(app) => app,
        Err(e) => {
            eprintln!("failed to start GTAForge: {e}");
            std::process::exit(1);
        }
    };

    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            // Child processes are not killed automatically on Windows when the
            // parent exits; stop the engine explicitly.
            let state = handle.state::<AppState>();
            tauri::async_runtime::block_on(state.engine.shutdown());
            tracing::info!("GTAForge exited");
        }
    });
}
