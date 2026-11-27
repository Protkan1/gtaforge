//! Typed engine commands. One struct per wire command.
//!
//! M0 only has `ping` and the `debug.*` helpers; RPF/DLC commands arrive in M1+.

use serde::{Deserialize, Serialize};

use super::protocol::EngineCommand;

/// `ping` — liveness check; also reports engine and protocol versions.
#[derive(Debug, Default, Clone, Serialize)]
pub struct Ping {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PingResult {
    pub pong: bool,
    pub engine_version: String,
    pub protocol_version: u32,
}

impl EngineCommand for Ping {
    const NAME: &'static str = "ping";
    type Output = PingResult;
}

/// `debug.progress` — emits `steps` progress events `delay_ms` apart, then returns.
/// Used to exercise the progress pipeline end-to-end (engine → Rust → UI).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugProgress {
    pub steps: u32,
    pub delay_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugProgressResult {
    pub steps: u32,
}

impl EngineCommand for DebugProgress {
    const NAME: &'static str = "debug.progress";
    type Output = DebugProgressResult;
}
