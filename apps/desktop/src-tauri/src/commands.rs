//! Tauri commands exposed to the frontend. Errors are returned as
//! `{ code, message }` so the UI can translate them by code.

use std::time::Instant;

use gtaforge_core::engine::commands::{DebugProgress, Ping};
use gtaforge_core::engine::{EngineError, EngineStatus, PROTOCOL_VERSION};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::AppState;

#[derive(Debug, Serialize)]
pub struct CommandError {
    code: String,
    message: String,
}

impl From<EngineError> for CommandError {
    fn from(e: EngineError) -> Self {
        // Messages may contain local paths; they are shown only locally. The
        // bug-report exporter (M1+) runs them through `PathMasker`.
        Self {
            code: e.code().to_owned(),
            message: e.to_string(),
        }
    }
}

type CmdResult<T> = Result<T, CommandError>;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    app_version: &'static str,
    core_version: &'static str,
    protocol_version: u32,
}

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo {
        app_version: env!("CARGO_PKG_VERSION"),
        core_version: gtaforge_core::CORE_VERSION,
        protocol_version: PROTOCOL_VERSION,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PingReport {
    pong: bool,
    engine_version: String,
    protocol_version: u32,
    expected_protocol_version: u32,
    protocol_matches: bool,
    latency_ms: f64,
    status: EngineStatus,
}

#[tauri::command]
pub async fn engine_ping(state: State<'_, AppState>) -> CmdResult<PingReport> {
    let started = Instant::now();
    let r = state.engine.call(&Ping {}).await?;
    let latency_ms = started.elapsed().as_secs_f64() * 1000.0;
    Ok(PingReport {
        pong: r.pong,
        protocol_matches: r.protocol_version == PROTOCOL_VERSION,
        engine_version: r.engine_version,
        protocol_version: r.protocol_version,
        expected_protocol_version: PROTOCOL_VERSION,
        latency_ms,
        status: state.engine.status().await,
    })
}

#[tauri::command]
pub async fn engine_status(state: State<'_, AppState>) -> CmdResult<EngineStatus> {
    Ok(state.engine.status().await)
}

#[tauri::command]
pub async fn engine_restart(state: State<'_, AppState>) -> CmdResult<EngineStatus> {
    Ok(state.engine.restart().await?)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressEvent {
    task: &'static str,
    progress: f64,
    message: Option<String>,
}

/// Runs `debug.progress` on the engine and forwards each progress event to the
/// UI as `engine://progress`. Verifies the whole progress pipeline.
#[tauri::command]
pub async fn engine_selftest(app: AppHandle, state: State<'_, AppState>) -> CmdResult<u32> {
    let r = state
        .engine
        .call_with_progress(
            &DebugProgress {
                steps: 20,
                delay_ms: 50,
            },
            None,
            |p| {
                let _ = app.emit(
                    "engine://progress",
                    ProgressEvent {
                        task: "selftest",
                        progress: p.progress,
                        message: p.message,
                    },
                );
            },
        )
        .await?;
    Ok(r.steps)
}
