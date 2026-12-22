//! RAR archives are read in a child process ([`super::rar`]): if the reader
//! stops on a damaged or hostile archive, or uses too much memory, only that
//! child dies and the import fails with "could not be read" instead of the
//! app closing.
//!
//! The app registers its own executable once ([`use_rar_worker`], with an
//! argument its `main` checks first) and calls [`worker_main`] there. If no
//! worker is registered (tests of other crates, tools), RAR is read in this
//! process.
//!
//! Protocol: one JSON request as the last argument; the child writes JSON
//! lines to stdout: `{"p":bytes}` (progress), then `{"ok":…}` or
//! `{"err":{"kind":…,"msg":…}}`. The child runs the same checks as before
//! (names, symlinks, limits on the bytes written, cancel = the parent kills
//! it). No output and a failed exit = a crash.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write as _};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};

use super::{
    ArchiveError, Budget, IntakeError, Limits, Path, PathBuf, Phase, Source, SourceKind, multipart,
};
use std::sync::atomic::{AtomicBool, Ordering};

static WORKER: OnceLock<(PathBuf, Vec<OsString>)> = OnceLock::new();

/// Reads RAR archives in a child process started as `program args… <request>`.
/// The first call wins.
pub fn use_rar_worker(program: PathBuf, args: Vec<OsString>) {
    let _ = WORKER.set((program, args));
}

pub(super) fn listing(src: &Source) -> Result<(u64, usize), IntakeError> {
    let Some(worker) = WORKER.get() else {
        return super::rar::listing_here(src);
    };
    let req = json!({"op": "list", "path": src.path, "name": src.name, "set": src.set.is_some()});
    let ok = run(worker, &req, src, &AtomicBool::new(false), &|_| {})?;
    Ok((
        num(&ok, "sum")?,
        usize::try_from(num(&ok, "n")?).unwrap_or(usize::MAX),
    ))
}

pub(super) fn unpack(src: &Source, dest: &Path, budget: &mut Budget) -> Result<(), IntakeError> {
    let Some(worker) = WORKER.get() else {
        return super::rar::unpack_here(src, dest, budget);
    };
    let l = budget.limits;
    let req = json!({
        "op": "unpack",
        "path": src.path,
        "name": src.name,
        "set": src.set.is_some(),
        "dest": dest,
        "max_entries": l.max_entries,
        "max_file_bytes": l.max_file_bytes,
        "max_total_bytes": l.max_total_bytes,
        "max_ratio": l.max_ratio,
        "total": budget.total,
        "written": budget.written,
        "entries": budget.entries,
    });
    let progress = budget.progress;
    let ok = run(worker, &req, src, budget.cancel, &|n| {
        progress(Phase::Unpacking, n);
    })?;
    budget.total = num(&ok, "total")?;
    budget.written = num(&ok, "written")?;
    budget.entries = usize::try_from(num(&ok, "entries")?).unwrap_or(usize::MAX);
    progress(Phase::Unpacking, budget.written);
    Ok(())
}

fn num(v: &Value, key: &str) -> Result<u64, IntakeError> {
    v.get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| ArchiveError::Invalid(format!("RAR worker: no {key}")).into())
}

/// Starts the child, forwards progress, kills it on cancel, decodes the
/// result. A child that ends without a result crashed.
fn run(
    worker: &(PathBuf, Vec<OsString>),
    req: &Value,
    src: &Source,
    cancel: &AtomicBool,
    on_progress: &dyn Fn(u64),
) -> Result<Value, IntakeError> {
    let mut cmd = Command::new(&worker.0);
    cmd.args(&worker.1)
        .arg(req.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| ArchiveError::Invalid("RAR worker: no output".into()))?;
    let (tx, rx) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut result: Option<Result<Value, IntakeError>> = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => {
                let Ok(v) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                if let Some(n) = v.get("p").and_then(Value::as_u64) {
                    on_progress(n);
                } else if let Some(ok) = v.get("ok") {
                    result = Some(Ok(ok.clone()));
                } else if let Some(err) = v.get("err") {
                    result = Some(Err(decode(err)));
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if cancel.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return Err(IntakeError::Cancelled);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait()?;
    let _ = reader.join();
    match result {
        Some(r) => r,
        None => {
            tracing::warn!(archive = %src.name, ?status, "RAR worker ended without a result");
            Err(ArchiveError::Invalid(format!(
                "{}: the RAR library stopped while reading it (damaged archive?)",
                src.name
            ))
            .into())
        }
    }
}

fn encode(e: &IntakeError) -> Value {
    let io =
        |e: &std::io::Error| json!({"kind": "io", "msg": e.to_string(), "os": e.raw_os_error()});
    match e {
        IntakeError::Archive(ArchiveError::Invalid(m)) => json!({"kind": "invalid", "msg": m}),
        IntakeError::Archive(ArchiveError::UnsafeName(m)) => json!({"kind": "unsafe", "msg": m}),
        IntakeError::Archive(ArchiveError::Symlink(m)) => json!({"kind": "symlink", "msg": m}),
        IntakeError::Archive(ArchiveError::TooLarge(m)) => json!({"kind": "limits", "msg": m}),
        IntakeError::Archive(ArchiveError::Io(e)) | IntakeError::Io(e) => io(e),
        IntakeError::Unsupported(m) => json!({"kind": "unsupported", "msg": m}),
        IntakeError::Encrypted(m) => json!({"kind": "encrypted", "msg": m}),
        IntakeError::MissingPart(m) => json!({"kind": "missing", "msg": m}),
        IntakeError::Damaged(m) => json!({"kind": "damaged", "msg": m}),
        IntakeError::Unreadable { name, why } => {
            json!({"kind": "unreadable", "msg": name, "why": why})
        }
        IntakeError::Cancelled => json!({"kind": "cancelled", "msg": ""}),
        IntakeError::Empty(m) => json!({"kind": "empty", "msg": m}),
        IntakeError::TooDeep(n) => json!({"kind": "deep", "msg": n.to_string()}),
    }
}

fn decode(v: &Value) -> IntakeError {
    let msg = v
        .get("msg")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    match v.get("kind").and_then(Value::as_str).unwrap_or("") {
        "unsafe" => ArchiveError::UnsafeName(msg).into(),
        "symlink" => ArchiveError::Symlink(msg).into(),
        "limits" => ArchiveError::TooLarge(msg).into(),
        "io" => match v
            .get("os")
            .and_then(Value::as_i64)
            .and_then(|c| i32::try_from(c).ok())
        {
            Some(code) => IntakeError::Io(std::io::Error::from_raw_os_error(code)),
            None => IntakeError::Io(std::io::Error::other(msg)),
        },
        "unsupported" => IntakeError::Unsupported(msg),
        "encrypted" => IntakeError::Encrypted(msg),
        "missing" => IntakeError::MissingPart(msg),
        "damaged" => IntakeError::Damaged(msg),
        "unreadable" => IntakeError::Unreadable {
            name: msg,
            why: v
                .get("why")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        },
        "cancelled" => IntakeError::Cancelled,
        "empty" => IntakeError::Empty(msg),
        "deep" => IntakeError::TooDeep(msg.parse().unwrap_or(0)),
        _ => ArchiveError::Invalid(msg).into(),
    }
}

fn emit(v: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

/// The child side: `args` are the arguments after the app's worker flag;
/// the last one is the request. Returns the process exit code.
pub fn worker_main(args: &[OsString]) -> i32 {
    let Some(req) = args
        .last()
        .and_then(|a| a.to_str())
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
    else {
        return 2;
    };
    let result = serve(&req);
    match result {
        Ok(v) => emit(&json!({ "ok": v })),
        Err(e) => emit(&json!({ "err": encode(&e) })),
    }
    0
}

fn serve(req: &Value) -> Result<Value, IntakeError> {
    let s = |k: &str| req.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let n = |k: &str| req.get(k).and_then(Value::as_u64).unwrap_or(0);
    let path = PathBuf::from(s("path"));
    let src = Source {
        set: if req.get("set").and_then(Value::as_bool) == Some(true) {
            multipart::set_of(&path)
        } else {
            None
        },
        path,
        name: s("name"),
        kind: SourceKind::Rar,
    };
    match s("op").as_str() {
        "list" => {
            let (sum, count) = super::rar::listing_here(&src)?;
            Ok(json!({"sum": sum, "n": count}))
        }
        "unpack" => {
            let cancel = AtomicBool::new(false);
            let last = std::sync::atomic::AtomicU64::new(0);
            // At most one progress line per MiB.
            let progress = |_: Phase, bytes: u64| {
                if bytes >= last.load(Ordering::Relaxed) + (1 << 20) {
                    last.store(bytes, Ordering::Relaxed);
                    emit(&json!({ "p": bytes }));
                }
            };
            let mut budget = Budget {
                limits: Limits {
                    max_entries: usize::try_from(n("max_entries")).unwrap_or(usize::MAX),
                    max_file_bytes: n("max_file_bytes"),
                    max_total_bytes: n("max_total_bytes"),
                    max_ratio: n("max_ratio"),
                },
                entries: usize::try_from(n("entries")).unwrap_or(usize::MAX),
                total: n("total"),
                written: n("written"),
                cancel: &cancel,
                progress: &progress,
            };
            super::rar::unpack_here(&src, Path::new(&s("dest")), &mut budget)?;
            Ok(json!({"total": budget.total, "written": budget.written, "entries": budget.entries}))
        }
        other => Err(ArchiveError::Invalid(format!("RAR worker: unknown op {other:?}")).into()),
    }
}
