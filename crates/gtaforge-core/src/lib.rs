//! GTAForge core library.
//!
//! Pure Rust, no Tauri dependency, so everything here is unit/integration testable
//! without a window or a real game install.
//!
//! Module map (grows milestone by milestone):
//! - [`engine`]  — typed client for the C# `RpfEngine` sidecar (JSON-Lines over stdio)
//! - [`mask`]    — personal path masking for logs and bug reports
//! - [`logging`] — `tracing` setup with rolling log files
//! - [`paths`]   — layout of GTAForge's own AppData directory

pub mod engine;
pub mod logging;
pub mod mask;
pub mod paths;

/// Version of the core crate, shown in the About screen.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");
