//! Integration tests for `EngineClient` against the mock engine binary.

use std::sync::Arc;
use std::time::Duration;

use gtaforge_core::engine::commands::{DebugProgress, Ping};
use gtaforge_core::engine::{EngineClient, EngineConfig, EngineError};
use serde_json::{Value, json};

fn mock_config() -> EngineConfig {
    let mut c = EngineConfig::new(env!("CARGO_BIN_EXE_gtaforge-mock-engine"));
    c.timeout = Duration::from_secs(10);
    c
}

fn client() -> EngineClient {
    EngineClient::new(mock_config())
}

async fn raw(c: &EngineClient, cmd: &str, args: Value) -> Result<Value, EngineError> {
    c.call_raw(cmd, args, None, |_| {}).await
}

#[tokio::test]
async fn ping_returns_versions() {
    let c = client();
    let r = c.call(&Ping {}).await.expect("ping");
    assert!(r.pong);
    assert_eq!(r.engine_version, "mock-1");
    assert_eq!(r.protocol_version, gtaforge_core::engine::PROTOCOL_VERSION);
    assert!(c.status().await.running);
}

#[tokio::test]
async fn progress_events_arrive_in_order_before_result() {
    let c = client();
    let mut seen = Vec::new();
    let r = c
        .call_with_progress(
            &DebugProgress {
                steps: 5,
                delay_ms: 5,
            },
            None,
            |p| seen.push(p),
        )
        .await
        .expect("progress call");
    assert_eq!(r.steps, 5);
    let fractions: Vec<f64> = seen.iter().map(|p| p.progress).collect();
    assert_eq!(fractions, vec![0.2, 0.4, 0.6, 0.8, 1.0]);
    assert_eq!(seen[0].message.as_deref(), Some("step 1"));
}

#[tokio::test]
async fn progress_resets_idle_timeout() {
    let c = client();
    // 6 steps × 100 ms = 600 ms total, but never more than ~100 ms idle.
    let r = c
        .call_with_progress(
            &DebugProgress {
                steps: 6,
                delay_ms: 100,
            },
            Some(Duration::from_millis(400)),
            |_| {},
        )
        .await;
    assert!(r.is_ok(), "{r:?}");
}

#[tokio::test]
async fn remote_error_is_mapped() {
    let c = client();
    match raw(&c, "debug.fail", json!({})).await {
        Err(EngineError::Remote { code, .. }) => assert_eq!(code, "E_TEST"),
        other => panic!("unexpected {other:?}"),
    }
    match raw(&c, "no.such.command", json!({})).await {
        Err(e @ EngineError::Remote { .. }) => assert_eq!(e.code(), "E_UNKNOWN_COMMAND"),
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test]
async fn timeout_then_engine_keeps_working() {
    let c = client();
    let r = c
        .call_raw(
            "debug.sleep",
            json!({"ms": 800}),
            Some(Duration::from_millis(100)),
            |_| {},
        )
        .await;
    assert!(matches!(r, Err(EngineError::Timeout { .. })), "{r:?}");
    // The late response for the timed-out request must be ignored; the next call
    // gets its own answer once the engine is free again.
    let p = c.call(&Ping {}).await.expect("ping after timeout");
    assert!(p.pong);
}

#[tokio::test]
async fn crash_fails_inflight_call_and_next_call_restarts() {
    let c = client();
    c.call(&Ping {}).await.expect("first ping");
    let pid_before = c.status().await.pid;

    match raw(&c, "debug.crash", json!({})).await {
        Err(EngineError::Crashed { detail }) => {
            assert!(detail.unwrap_or_default().contains("crashing on purpose"));
        }
        other => panic!("unexpected {other:?}"),
    }

    c.call(&Ping {}).await.expect("ping after crash");
    let st = c.status().await;
    assert!(st.running);
    assert_eq!(st.restarts, 1);
    assert_ne!(st.pid, pid_before);
}

#[tokio::test]
async fn restart_limit_then_manual_restart() {
    let mut cfg = mock_config();
    cfg.max_restarts = 2;
    let c = EngineClient::new(cfg);

    // spawn #1 crashes, restart #1 crashes, restart #2 crashes → budget exhausted.
    for _ in 0..3 {
        let r = raw(&c, "debug.crash", json!({})).await;
        assert!(matches!(r, Err(EngineError::Crashed { .. })), "{r:?}");
    }
    let r = c.call(&Ping {}).await;
    assert!(matches!(r, Err(EngineError::RestartLimit { .. })), "{r:?}");

    let st = c.restart().await.expect("manual restart");
    assert!(st.running);
    c.call(&Ping {}).await.expect("ping after manual restart");
}

#[tokio::test]
async fn non_protocol_stdout_lines_are_ignored() {
    let c = client();
    let r = raw(&c, "debug.garbage", json!({}))
        .await
        .expect("garbage call");
    assert_eq!(r, json!("survived"));
}

#[tokio::test]
async fn concurrent_calls_are_routed_by_id() {
    let c = Arc::new(client());
    let mut handles = Vec::new();
    for i in 0..16u32 {
        let c = c.clone();
        handles.push(tokio::spawn(async move {
            let r = c
                .call_with_progress(
                    &DebugProgress {
                        steps: i % 4 + 1,
                        delay_ms: 1,
                    },
                    None,
                    |_| {},
                )
                .await
                .expect("call");
            assert_eq!(r.steps, i % 4 + 1);
        }));
    }
    for h in handles {
        h.await.expect("task");
    }
}

#[tokio::test]
async fn missing_program_reports_spawn_error() {
    let c = EngineClient::new(EngineConfig::new(r"Z:\definitely\not\here\RpfEngine.exe"));
    match c.call(&Ping {}).await {
        Err(e @ EngineError::Spawn { .. }) => assert_eq!(e.code(), "E_ENGINE_SPAWN"),
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test]
async fn shutdown_stops_process_and_next_call_starts_it() {
    let c = client();
    c.call(&Ping {}).await.expect("ping");
    c.shutdown().await;
    assert!(!c.status().await.running);
    c.call(&Ping {}).await.expect("ping after shutdown");
    // An intentional shutdown is not counted as a crash restart.
    assert_eq!(c.status().await.restarts, 0);
}
