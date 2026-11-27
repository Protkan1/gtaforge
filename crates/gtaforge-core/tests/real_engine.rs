//! End-to-end tests against the real published C# `RpfEngine.exe`.
//!
//! Skipped unless `GTAFORGE_ENGINE_EXE` points at the exe, e.g. after
//! `scripts/build-engine.ps1`:
//!   $env:GTAFORGE_ENGINE_EXE = "apps\desktop\src-tauri\binaries\RpfEngine-x86_64-pc-windows-msvc.exe"
//! CI sets it.

use std::time::Duration;

use gtaforge_core::engine::commands::{DebugProgress, Ping};
use gtaforge_core::engine::{EngineClient, EngineConfig, EngineError, PROTOCOL_VERSION};
use serde_json::json;

fn real_client() -> Option<EngineClient> {
    let exe = std::env::var_os("GTAFORGE_ENGINE_EXE")?;
    let mut cfg = EngineConfig::new(exe);
    cfg.timeout = Duration::from_secs(30); // first start of a single-file exe extracts itself
    Some(EngineClient::new(cfg))
}

macro_rules! require_engine {
    () => {
        match real_client() {
            Some(c) => c,
            None => {
                eprintln!("GTAFORGE_ENGINE_EXE not set; skipping");
                return;
            }
        }
    };
}

#[tokio::test]
async fn real_engine_ping_and_protocol_version() {
    let c = require_engine!();
    let r = c.call(&Ping {}).await.expect("ping");
    assert!(r.pong);
    assert_eq!(
        r.protocol_version, PROTOCOL_VERSION,
        "Rust and C# protocol versions differ"
    );
    assert!(!r.engine_version.is_empty());
}

#[tokio::test]
async fn real_engine_streams_progress() {
    let c = require_engine!();
    let mut seen = Vec::new();
    let r = c
        .call_with_progress(
            &DebugProgress {
                steps: 4,
                delay_ms: 10,
            },
            None,
            |p| seen.push(p.progress),
        )
        .await
        .expect("progress");
    assert_eq!(r.steps, 4);
    assert_eq!(seen, vec![0.25, 0.5, 0.75, 1.0]);
}

#[tokio::test]
async fn real_engine_unknown_command() {
    let c = require_engine!();
    let r = c.call_raw("does.not.exist", json!({}), None, |_| {}).await;
    match r {
        Err(e @ EngineError::Remote { .. }) => assert_eq!(e.code(), "E_UNKNOWN_COMMAND"),
        other => panic!("unexpected {other:?}"),
    }
}

#[cfg(windows)]
#[tokio::test]
async fn real_engine_is_restarted_after_being_killed() {
    let c = require_engine!();
    c.call(&Ping {}).await.expect("first ping");
    let pid = c.status().await.pid.expect("pid");

    let status = std::process::Command::new("taskkill")
        .args(["/F", "/PID", &pid.to_string()])
        .output()
        .expect("taskkill");
    assert!(status.status.success(), "taskkill failed: {status:?}");

    // Wait until the client notices the dead process.
    for _ in 0..50 {
        if !c.status().await.running {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    c.call(&Ping {}).await.expect("ping after kill");
    let st = c.status().await;
    assert!(st.running);
    assert_eq!(st.restarts, 1);
    assert_ne!(st.pid, Some(pid));
}
