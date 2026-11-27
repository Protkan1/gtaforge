//! `tracing` setup: rolling daily log files in GTAForge's AppData `logs/` folder,
//! plus stderr output in debug builds.

use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;

/// Number of daily log files kept.
pub const MAX_LOG_FILES: usize = 14;

/// Keeps the background log writer alive; drop it on shutdown to flush.
#[derive(Debug)]
pub struct LogGuard {
    _guard: WorkerGuard,
}

#[derive(Debug, thiserror::Error)]
pub enum LoggingError {
    #[error("could not create log directory: {0}")]
    Io(#[from] std::io::Error),
    #[error("could not create log file appender: {0}")]
    Appender(#[from] tracing_appender::rolling::InitError),
    #[error("a global logger is already installed")]
    AlreadyInstalled,
}

/// Install the global subscriber. Level defaults to `info` (override with
/// `GTAFORGE_LOG`, e.g. `GTAFORGE_LOG=debug,engine=trace`).
pub fn init(log_dir: &Path) -> Result<LogGuard, LoggingError> {
    std::fs::create_dir_all(log_dir)?;
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("gtaforge")
        .filename_suffix("log")
        .max_log_files(MAX_LOG_FILES)
        .build(log_dir)?;
    let (writer, guard) = tracing_appender::non_blocking(appender);

    let filter = EnvFilter::try_from_env("GTAFORGE_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    let file_layer = fmt::layer().with_ansi(false).with_writer(writer);
    let stderr_layer = cfg!(debug_assertions).then(|| fmt::layer().with_writer(std::io::stderr));

    tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .with(stderr_layer)
        .try_init()
        .map_err(|_| LoggingError::AlreadyInstalled)?;
    Ok(LogGuard { _guard: guard })
}
