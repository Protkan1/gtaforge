//! Wire types for the JSON-Lines protocol. See `docs/protocol.md`.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Protocol version spoken by this client. The engine reports its own in `ping`;
/// a mismatch is surfaced to the UI as an error.
pub const PROTOCOL_VERSION: u32 = 1;

/// A typed engine command. Each command is a serializable argument struct that
/// names its wire command and its result type.
pub trait EngineCommand: Serialize {
    /// Wire name, e.g. `"ping"` or `"rpf.list"`.
    const NAME: &'static str;
    /// Shape of the `result` object on success.
    type Output: DeserializeOwned;
}

/// Outgoing request line.
#[derive(Debug, Serialize)]
pub struct Request<'a> {
    pub id: &'a str,
    pub cmd: &'a str,
    pub args: &'a Value,
}

/// Error object carried by a failed response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
}

/// Progress event for a long-running request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    /// Fraction in `0.0..=1.0`.
    pub progress: f64,
    #[serde(default)]
    pub message: Option<String>,
}

/// Any line the engine may write to stdout.
///
/// `untagged`: a line with a `progress` field is a progress event, a line with `ok`
/// is a final response. Order matters — progress is tried first.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Incoming {
    Progress {
        id: String,
        progress: f64,
        #[serde(default)]
        message: Option<String>,
    },
    Response {
        id: String,
        ok: bool,
        #[serde(default)]
        result: Option<Value>,
        #[serde(default)]
        error: Option<ErrorBody>,
    },
}

impl Incoming {
    pub fn id(&self) -> &str {
        match self {
            Incoming::Progress { id, .. } | Incoming::Response { id, .. } => id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_success_response() {
        let line = r#"{"id":"r1","ok":true,"result":{"pong":true}}"#;
        let msg: Incoming = serde_json::from_str(line).expect("valid line");
        match msg {
            Incoming::Response {
                id,
                ok,
                result,
                error,
            } => {
                assert_eq!(id, "r1");
                assert!(ok);
                assert_eq!(result, Some(serde_json::json!({"pong": true})));
                assert!(error.is_none());
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn parses_error_response() {
        let line = r#"{"id":"r2","ok":false,"error":{"code":"E_X","message":"boom"}}"#;
        let msg: Incoming = serde_json::from_str(line).expect("valid line");
        match msg {
            Incoming::Response { ok, error, .. } => {
                assert!(!ok);
                assert_eq!(
                    error,
                    Some(ErrorBody {
                        code: "E_X".into(),
                        message: "boom".into()
                    })
                );
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn parses_progress_event() {
        let line = r#"{"id":"r3","progress":0.42,"message":"packing"}"#;
        let msg: Incoming = serde_json::from_str(line).expect("valid line");
        match msg {
            Incoming::Progress {
                id,
                progress,
                message,
            } => {
                assert_eq!(id, "r3");
                assert!((progress - 0.42).abs() < f64::EPSILON);
                assert_eq!(message.as_deref(), Some("packing"));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn rejects_line_without_ok_or_progress() {
        let line = r#"{"id":"r4","result":{}}"#;
        assert!(serde_json::from_str::<Incoming>(line).is_err());
    }

    #[test]
    fn serializes_request() {
        let args = serde_json::json!({"a": 1});
        let req = Request {
            id: "r9",
            cmd: "ping",
            args: &args,
        };
        let s = serde_json::to_string(&req).expect("serializable");
        assert_eq!(s, r#"{"id":"r9","cmd":"ping","args":{"a":1}}"#);
    }
}
