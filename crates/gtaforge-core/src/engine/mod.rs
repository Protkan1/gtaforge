//! Client for the `RpfEngine` sidecar process.
//!
//! The wire protocol is documented in `docs/protocol.md`. In short: one JSON object
//! per line on stdin (requests) and stdout (responses + progress events).

mod client;
pub mod commands;
mod error;
pub mod protocol;

pub use client::{EngineClient, EngineConfig, EngineStatus};
pub use error::EngineError;
pub use protocol::{EngineCommand, PROTOCOL_VERSION, Progress};
