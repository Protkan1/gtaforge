//! Test double for the C# RpfEngine. Speaks the JSON-Lines protocol from
//! `docs/protocol.md` with a few extra `debug.*` commands to provoke failures.
//! Only used by `gtaforge-core` integration tests.

use std::io::{BufRead, Write};
use std::time::Duration;

use serde_json::{Value, json};

fn send(out: &mut impl Write, v: &Value) {
    if writeln!(out, "{v}").and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

fn main() {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("mock: bad json: {e}");
                continue;
            }
        };
        let id = req["id"].as_str().unwrap_or_default().to_owned();
        let args = &req["args"];
        match req["cmd"].as_str().unwrap_or_default() {
            "ping" => send(
                &mut out,
                &json!({"id": id, "ok": true, "result": {"pong": true, "engineVersion": "mock-1", "protocolVersion": 1}}),
            ),
            "debug.progress" => {
                let steps = args["steps"].as_u64().unwrap_or(3);
                let delay = args["delayMs"].as_u64().unwrap_or(0);
                for i in 1..=steps {
                    std::thread::sleep(Duration::from_millis(delay));
                    #[allow(clippy::cast_precision_loss)]
                    let p = i as f64 / steps as f64;
                    send(
                        &mut out,
                        &json!({"id": id, "progress": p, "message": format!("step {i}")}),
                    );
                }
                send(
                    &mut out,
                    &json!({"id": id, "ok": true, "result": {"steps": steps}}),
                );
            }
            "debug.sleep" => {
                std::thread::sleep(Duration::from_millis(args["ms"].as_u64().unwrap_or(0)));
                send(&mut out, &json!({"id": id, "ok": true, "result": null}));
            }
            "debug.fail" => send(
                &mut out,
                &json!({"id": id, "ok": false, "error": {"code": "E_TEST", "message": "requested failure"}}),
            ),
            "debug.garbage" => {
                let _ = writeln!(out, "this is not json");
                send(
                    &mut out,
                    &json!({"id": "nobody-asked", "ok": true, "result": 1}),
                );
                send(
                    &mut out,
                    &json!({"id": id, "ok": true, "result": "survived"}),
                );
            }
            "debug.crash" => {
                eprintln!("mock: crashing on purpose");
                std::process::exit(3);
            }
            other => send(
                &mut out,
                &json!({"id": id, "ok": false, "error": {"code": "E_UNKNOWN_COMMAND", "message": format!("unknown command: {other}")}}),
            ),
        }
    }
}
