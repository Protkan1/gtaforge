//! Process management and request multiplexing for the engine sidecar.
//!
//! Design:
//! - One child process, spawned lazily on the first call.
//! - A writer task owns stdin; a reader task owns stdout and routes each line to
//!   the waiting caller by `id`; a third task forwards stderr to `tracing` and keeps
//!   the last few lines for crash diagnostics.
//! - Timeouts are *idle* timeouts: every progress event for a request resets the
//!   clock, so long operations that keep reporting progress never time out.
//! - If the process dies, all in-flight calls fail with [`EngineError::Crashed`] and
//!   the next call transparently respawns it — up to `max_restarts` within
//!   `restart_window`, after which [`EngineError::RestartLimit`] is returned until
//!   [`EngineClient::restart`] is called explicitly.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStderr, ChildStdout, Command};
use tokio::sync::{Mutex, mpsc, oneshot};

use super::error::EngineError;
use super::protocol::{EngineCommand, Incoming, Progress, Request};

type Reply = Result<Value, EngineError>;

struct PendingEntry {
    reply: oneshot::Sender<Reply>,
    progress: mpsc::UnboundedSender<Progress>,
}

type PendingMap = Arc<StdMutex<HashMap<String, PendingEntry>>>;
type StderrTail = Arc<StdMutex<VecDeque<String>>>;

const STDERR_TAIL_LINES: usize = 20;

/// How to launch and supervise the engine.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    /// Path to the engine executable (`RpfEngine.exe` in production).
    pub program: PathBuf,
    /// Extra command-line arguments.
    pub args: Vec<String>,
    /// Default idle timeout per call.
    pub timeout: Duration,
    /// Maximum automatic restarts within `restart_window`.
    pub max_restarts: usize,
    pub restart_window: Duration,
}

impl EngineConfig {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            timeout: Duration::from_secs(30),
            max_restarts: 3,
            restart_window: Duration::from_secs(60),
        }
    }
}

/// Snapshot of the engine process for the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub running: bool,
    pub pid: Option<u32>,
    /// Automatic restarts since the client was created.
    pub restarts: u64,
}

struct Running {
    // Held only so `kill_on_drop` fires when this `Running` is replaced or dropped.
    _child: Child,
    pid: Option<u32>,
    writer: mpsc::UnboundedSender<String>,
    pending: PendingMap,
    alive: Arc<AtomicBool>,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    spawned_once: bool,
    restarts_total: u64,
    recent_restarts: Vec<Instant>,
}

/// Typed, supervised client for the engine sidecar. Cheap to share via `Arc`.
pub struct EngineClient {
    config: EngineConfig,
    state: Mutex<State>,
    next_id: AtomicU64,
}

impl std::fmt::Debug for EngineClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineClient")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

fn lock<T>(m: &StdMutex<T>) -> MutexGuard<'_, T> {
    // A panic while holding these locks cannot leave the data inconsistent
    // (insert/remove of whole entries), so poisoning is safe to ignore.
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl EngineClient {
    pub fn new(config: EngineConfig) -> Self {
        Self {
            config,
            state: Mutex::new(State::default()),
            next_id: AtomicU64::new(1),
        }
    }

    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    /// Run a typed command with the default timeout.
    pub async fn call<C: EngineCommand>(&self, cmd: &C) -> Result<C::Output, EngineError> {
        self.call_with_progress(cmd, None, |_| {}).await
    }

    /// Run a typed command, receiving progress events. `timeout` overrides the
    /// default idle timeout.
    pub async fn call_with_progress<C, F>(
        &self,
        cmd: &C,
        timeout: Option<Duration>,
        on_progress: F,
    ) -> Result<C::Output, EngineError>
    where
        C: EngineCommand,
        F: FnMut(Progress) + Send,
    {
        let args = serde_json::to_value(cmd)?;
        let value = self.call_raw(C::NAME, args, timeout, on_progress).await?;
        Ok(serde_json::from_value(value)?)
    }

    /// Untyped call. Prefer [`EngineClient::call`].
    pub async fn call_raw<F>(
        &self,
        cmd: &str,
        args: Value,
        timeout: Option<Duration>,
        mut on_progress: F,
    ) -> Result<Value, EngineError>
    where
        F: FnMut(Progress) + Send,
    {
        let (writer, pending) = self.ensure_running().await?;
        let id = format!("r{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        let (reply_tx, mut reply_rx) = oneshot::channel();
        let (prog_tx, mut prog_rx) = mpsc::unbounded_channel();
        lock(&pending).insert(
            id.clone(),
            PendingEntry {
                reply: reply_tx,
                progress: prog_tx,
            },
        );

        let line = serde_json::to_string(&Request {
            id: &id,
            cmd,
            args: &args,
        })?;
        tracing::trace!(target: "engine", %id, %cmd, "→ request");
        if writer.send(line).is_err() {
            lock(&pending).remove(&id);
            return Err(EngineError::Crashed {
                detail: Some("engine stdin closed".into()),
            });
        }

        let timeout = timeout.unwrap_or(self.config.timeout);
        loop {
            tokio::select! {
                biased;
                reply = &mut reply_rx => {
                    // Progress lines precede the final response on the wire; hand over
                    // any that are still buffered before returning.
                    while let Ok(p) = prog_rx.try_recv() {
                        on_progress(p);
                    }
                    return reply.unwrap_or(Err(EngineError::Crashed { detail: None }));
                }
                Some(p) = prog_rx.recv() => {
                    on_progress(p);
                }
                () = tokio::time::sleep(timeout) => {
                    lock(&pending).remove(&id);
                    tracing::warn!(target: "engine", %id, %cmd, ?timeout, "request timed out");
                    return Err(EngineError::Timeout { cmd: cmd.to_owned(), after: timeout });
                }
            }
        }
    }

    /// Current process state.
    pub async fn status(&self) -> EngineStatus {
        let st = self.state.lock().await;
        let (running, pid) = match &st.running {
            Some(r) if r.alive.load(Ordering::SeqCst) => (true, r.pid),
            _ => (false, None),
        };
        EngineStatus {
            running,
            pid,
            restarts: st.restarts_total,
        }
    }

    /// Kill the current process (if any), reset the restart budget and start fresh.
    pub async fn restart(&self) -> Result<EngineStatus, EngineError> {
        {
            let mut st = self.state.lock().await;
            st.running = None;
            st.recent_restarts.clear();
            st.spawned_once = false;
        }
        self.ensure_running().await?;
        Ok(self.status().await)
    }

    /// Stop the engine process. The next call starts it again.
    pub async fn shutdown(&self) {
        let mut st = self.state.lock().await;
        if let Some(r) = st.running.take() {
            fail_all(&r.pending, || EngineError::Crashed {
                detail: Some("engine shut down".into()),
            });
        }
        st.spawned_once = false;
    }

    async fn ensure_running(
        &self,
    ) -> Result<(mpsc::UnboundedSender<String>, PendingMap), EngineError> {
        let mut st = self.state.lock().await;
        if let Some(r) = &st.running
            && r.alive.load(Ordering::SeqCst)
        {
            return Ok((r.writer.clone(), r.pending.clone()));
        }

        if st.spawned_once {
            let now = Instant::now();
            let window = self.config.restart_window;
            st.recent_restarts
                .retain(|t| now.duration_since(*t) < window);
            if st.recent_restarts.len() >= self.config.max_restarts {
                return Err(EngineError::RestartLimit {
                    count: st.recent_restarts.len(),
                    window,
                });
            }
            st.recent_restarts.push(now);
            st.restarts_total += 1;
            tracing::warn!(target: "engine", restarts = st.restarts_total, "restarting engine");
        }

        st.running = None; // drops the old child → killed
        let running = self.spawn()?;
        let handles = (running.writer.clone(), running.pending.clone());
        tracing::info!(target: "engine", pid = ?running.pid, program = %self.config.program.display(), "engine started");
        st.running = Some(running);
        st.spawned_once = true;
        Ok(handles)
    }

    fn spawn(&self) -> Result<Running, EngineError> {
        let mut cmd = Command::new(&self.config.program);
        cmd.args(&self.config.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().map_err(|source| EngineError::Spawn {
            program: self.config.program.display().to_string(),
            source,
        })?;
        let missing = |what: &str| EngineError::Protocol(format!("engine {what} not captured"));
        let mut stdin = child.stdin.take().ok_or_else(|| missing("stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| missing("stdout"))?;
        let stderr = child.stderr.take().ok_or_else(|| missing("stderr"))?;

        let pending: PendingMap = Arc::default();
        let alive = Arc::new(AtomicBool::new(true));
        let tail: StderrTail = Arc::default();
        let (writer, mut rx) = mpsc::unbounded_channel::<String>();

        {
            let pending = pending.clone();
            let alive = alive.clone();
            tokio::spawn(async move {
                while let Some(mut line) = rx.recv().await {
                    line.push('\n');
                    let res = async {
                        stdin.write_all(line.as_bytes()).await?;
                        stdin.flush().await
                    }
                    .await;
                    if let Err(e) = res {
                        tracing::warn!(target: "engine", error = %e, "write to engine failed");
                        alive.store(false, Ordering::SeqCst);
                        fail_all(&pending, || EngineError::Crashed {
                            detail: Some(format!("write failed: {e}")),
                        });
                        break;
                    }
                }
            });
        }
        tokio::spawn(stderr_loop(stderr, tail.clone()));
        tokio::spawn(reader_loop(stdout, pending.clone(), alive.clone(), tail));

        Ok(Running {
            pid: child.id(),
            _child: child,
            writer,
            pending,
            alive,
        })
    }
}

fn fail_all(pending: &PendingMap, err: impl Fn() -> EngineError) {
    for (_, entry) in lock(pending).drain() {
        let _ = entry.reply.send(Err(err()));
    }
}

async fn reader_loop(
    stdout: ChildStdout,
    pending: PendingMap,
    alive: Arc<AtomicBool>,
    tail: StderrTail,
) {
    let mut lines = BufReader::new(stdout).lines();
    loop {
        match lines.next_line().await {
            Ok(Some(line)) => route_line(&line, &pending),
            Ok(None) => break,
            Err(e) => {
                tracing::warn!(target: "engine", error = %e, "reading engine stdout failed");
                break;
            }
        }
    }
    alive.store(false, Ordering::SeqCst);
    // Give the stderr task a moment to catch the dying words.
    tokio::time::sleep(Duration::from_millis(50)).await;
    let detail = {
        let t = lock(&tail);
        if t.is_empty() {
            None
        } else {
            let skip = t.len().saturating_sub(5);
            Some(t.iter().skip(skip).cloned().collect::<Vec<_>>().join(" | "))
        }
    };
    tracing::warn!(target: "engine", ?detail, "engine stdout closed");
    fail_all(&pending, || EngineError::Crashed {
        detail: detail.clone(),
    });
}

fn route_line(line: &str, pending: &PendingMap) {
    let line = line.trim();
    if line.is_empty() {
        return;
    }
    let msg: Incoming = match serde_json::from_str(line) {
        Ok(m) => m,
        Err(e) => {
            // Stray output (e.g. a library printing to stdout) must never break the
            // channel; log it and move on.
            tracing::warn!(target: "engine", error = %e, line, "ignoring non-protocol stdout line");
            return;
        }
    };
    match msg {
        Incoming::Progress {
            id,
            progress,
            message,
        } => {
            if let Some(entry) = lock(pending).get(&id) {
                let _ = entry.progress.send(Progress { progress, message });
            }
        }
        Incoming::Response {
            id,
            ok,
            result,
            error,
        } => {
            let Some(entry) = lock(pending).remove(&id) else {
                tracing::debug!(target: "engine", %id, "response for unknown/expired request");
                return;
            };
            let reply = if ok {
                Ok(result.unwrap_or(Value::Null))
            } else {
                match error {
                    Some(e) => Err(EngineError::Remote {
                        code: e.code,
                        message: e.message,
                    }),
                    None => Err(EngineError::Protocol(format!(
                        "response {id} has ok=false but no error"
                    ))),
                }
            };
            let _ = entry.reply.send(reply);
        }
    }
}

async fn stderr_loop(stderr: ChildStderr, tail: StderrTail) {
    let mut lines = BufReader::new(stderr).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        tracing::debug!(target: "rpf_engine", "{line}");
        let mut t = lock(&tail);
        if t.len() == STDERR_TAIL_LINES {
            t.pop_front();
        }
        t.push_back(line);
    }
}
