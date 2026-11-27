use std::time::Duration;

/// Everything that can go wrong talking to the engine.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("engine could not be started ({program}): {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },

    #[error("engine I/O failed: {0}")]
    Io(#[from] std::io::Error),

    #[error("engine process exited unexpectedly{}", .detail.as_deref().map(|d| format!(": {d}")).unwrap_or_default())]
    Crashed { detail: Option<String> },

    #[error("engine command `{cmd}` timed out after {after:?} without a response")]
    Timeout { cmd: String, after: Duration },

    #[error("engine returned error {code}: {message}")]
    Remote { code: String, message: String },

    #[error("engine protocol violation: {0}")]
    Protocol(String),

    #[error("engine result could not be decoded: {0}")]
    Decode(#[from] serde_json::Error),

    #[error("engine crashed {count} times within {window:?}; giving up until restarted manually")]
    RestartLimit { count: usize, window: Duration },
}

impl EngineError {
    /// Stable machine-readable code, forwarded to the UI for i18n.
    pub fn code(&self) -> &str {
        match self {
            EngineError::Spawn { .. } => "E_ENGINE_SPAWN",
            EngineError::Io(_) => "E_ENGINE_IO",
            EngineError::Crashed { .. } => "E_ENGINE_CRASHED",
            EngineError::Timeout { .. } => "E_ENGINE_TIMEOUT",
            EngineError::Remote { code, .. } => code,
            EngineError::Protocol(_) => "E_ENGINE_PROTOCOL",
            EngineError::Decode(_) => "E_ENGINE_DECODE",
            EngineError::RestartLimit { .. } => "E_ENGINE_RESTART_LIMIT",
        }
    }
}
