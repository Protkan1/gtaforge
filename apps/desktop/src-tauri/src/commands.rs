//! Tauri commands exposed to the frontend. Errors are returned as
//! `{ code, message }` so the UI can translate them by code.

use gtaforge_core::rpf::Capabilities;
use serde::Serialize;

/// Error shape shared by all commands. Used from M1 on.
#[derive(Debug, Serialize)]
#[allow(dead_code)]
pub struct CommandError {
    code: String,
    message: String,
}

/// Game install info. Always `None` until game detection lands in M1.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    edition: String,
    build: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    app_version: &'static str,
    core_version: &'static str,
    rpf_version: &'static str,
    rpf_capabilities: Capabilities,
    game: Option<GameInfo>,
}

#[tauri::command]
pub fn system_info() -> SystemInfo {
    SystemInfo {
        app_version: env!("CARGO_PKG_VERSION"),
        core_version: gtaforge_core::CORE_VERSION,
        rpf_version: gtaforge_core::rpf::VERSION,
        rpf_capabilities: gtaforge_core::rpf::capabilities(),
        game: None,
    }
}
