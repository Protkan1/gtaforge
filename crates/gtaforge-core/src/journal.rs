//! Install journal: the only code path that writes into the game folder.
//!
//! Every change runs as a transaction. Each step goes through these stages:
//! 1. Path policy check (`crate::policy`), for **all** steps, before anything
//!    is touched.
//! 2. If the target exists, copy it into a content-addressed backup
//!    (`backups/<sha256>`).
//! 3. Write to a temp file next to the target, verify its sha256, then rename
//!    it atomically over the target.
//! 4. Record the step as done in SQLite (`synchronous=FULL`).
//!
//! If any step fails, the steps already done are rolled back in reverse
//! order. If the app crashes, [`Journal::recover`] rolls back every
//! transaction that was not committed. Each step is marked `started` before
//! any file is touched, so recovery knows which targets may have changed.
//!
//! With [`Journal::with_links`] a large file installed unchanged from the
//! mod store is hard-linked instead of copied when both are on one volume
//! (A47). Every link is recorded in `store_link`; before a recorded source
//! is used again its content is compared with the recorded hash, because an
//! edit of the game file also changes the store copy.

use std::io;
use std::path::{Path, PathBuf};

use rusqlite::params;

use crate::db::{Db, DbError, now_unix};
use crate::hash::{is_sha256, sha256_file};
use crate::policy::{PolicyError, RelPath, check_write, rel_path};

#[derive(Debug, thiserror::Error)]
pub enum JournalError {
    #[error(transparent)]
    Policy(#[from] PolicyError),
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("file operation failed on {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: io::Error,
    },
    #[error("written file {0} does not match its source (hash mismatch)")]
    Verify(String),
    #[error("{0} was changed after GTAForge installed it; refusing to remove it")]
    Modified(String),
    #[error("transaction {0} not found or not in the expected state")]
    BadTx(String),
    #[error(
        "ROLLBACK FAILED for {failed} step(s) of {tx}: {first}. Backups are kept in the backups folder."
    )]
    RollbackFailed {
        tx: String,
        failed: usize,
        first: String,
    },
    #[error("tools are turned off for the launch check")]
    LaunchCheck,
    #[error("the backups are being moved; installing and removing wait until it is done")]
    BackupsMoving,
    #[error("the mod store is being moved; installing and removing wait until it is done")]
    StoreMoving,
    #[error(
        "GTAForge's stored copy {0} changed since it was linked into the game (the game file was probably edited)"
    )]
    StoreModified(String),
    #[error("not enough free space on the game's disk: {need} bytes needed, {free} free")]
    NoSpace { need: u64, free: u64 },
    #[error("{0}")]
    Other(String),
}

impl From<rusqlite::Error> for JournalError {
    fn from(e: rusqlite::Error) -> Self {
        JournalError::Db(DbError::Sqlite(e))
    }
}

impl JournalError {
    pub fn code(&self) -> &str {
        match self {
            JournalError::Policy(p) => p.code(),
            JournalError::Db(_) => "E_DB",
            JournalError::Io { .. } => "E_IO",
            JournalError::Verify(_) => "E_VERIFY",
            JournalError::Modified(_) => "E_TX_MODIFIED",
            JournalError::BadTx(_) => "E_TX_STATE",
            JournalError::RollbackFailed { .. } => "E_ROLLBACK_FAILED",
            JournalError::LaunchCheck => "E_LAUNCH_CHECK",
            JournalError::BackupsMoving => "E_BACKUPS_MOVING",
            JournalError::StoreMoving => "E_STORE_MOVING",
            JournalError::StoreModified(_) => "E_STORE_MODIFIED",
            JournalError::NoSpace { .. } => "E_NO_SPACE",
            JournalError::Other(_) => "E_INTERNAL",
        }
    }
}

fn io_err(path: &Path) -> impl FnOnce(io::Error) -> JournalError + '_ {
    move |source| JournalError::Io {
        path: path.display().to_string(),
        source,
    }
}

/// One planned change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// Create `rel` from `source`, or replace it. Replacing an existing root
    /// file needs `expected_replace`.
    Put {
        rel: String,
        source: PathBuf,
        expected_replace: bool,
    },
    /// Delete `rel` (its old content is backed up first).
    Remove { rel: String },
    /// Delete the **empty** folder `rel` (at least two levels deep, e.g.
    /// `lml/gtaforge_gfveh001`). Rollback and revert create it again.
    RemoveDir { rel: String },
    /// Create the folder `rel` (used when a `RemoveDir` is reverted).
    MakeDir { rel: String },
}

impl Op {
    fn rel(&self) -> &str {
        match self {
            Op::Put { rel, .. }
            | Op::Remove { rel }
            | Op::RemoveDir { rel }
            | Op::MakeDir { rel } => rel,
        }
    }
}

/// A list of changes that are applied all together or not at all.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    pub kind: String,
    pub label: String,
    pub ops: Vec<Op>,
    /// Script data folders in the game folder this plan may write and
    /// remove (A34, e.g. `menyooStuff`); each must pass
    /// `policy::data_folder_ok`. Empty for everything else.
    pub data_folders: Vec<String>,
}

/// Points where tests can inject a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    AfterBackup,
    AfterWriteTmp,
    AfterRename,
    AfterStep,
}

type FaultFn<'a> = &'a dyn Fn(usize, Stage) -> io::Result<()>;

#[derive(Debug)]
pub struct Journal<'a> {
    db: &'a Db,
    backups: PathBuf,
    /// The mod store, when installs from it may be hard-linked (A47).
    link_root: Option<PathBuf>,
}

/// Smallest file that is hard-linked instead of copied (A47).
pub const LINK_MIN: u64 = 16 << 20;
/// Text and settings files are always copied, so a user editing one never
/// changes the store copy (A47).
const NEVER_LINK: &[&str] = &[
    "ini", "xml", "meta", "json", "txt", "cfg", "toml", "yaml", "yml", "lua", "log",
];

/// Whether a `Put` from `source` may be hard-linked when `link_root` is the
/// store (size and type only; the volume decides when the link is made).
pub fn may_link(source: &Path, size: u64, link_root: &Path) -> bool {
    let ext_ok = source
        .extension()
        .and_then(|e| e.to_str())
        .is_none_or(|e| !NEVER_LINK.iter().any(|x| e.eq_ignore_ascii_case(x)));
    let lower = |p: &Path| p.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    let root = lower(link_root);
    size >= LINK_MIN
        && ext_ok
        && lower(source).starts_with(&format!("{}\\", root.trim_end_matches('\\')))
}

/// Bytes of new files a plan writes (for the free-space check, A49);
/// files that will be hard-linked count as zero when `links` is the store
/// on the game's volume.
pub fn bytes_to_write(plan: &Plan, links: Option<&Path>) -> u64 {
    plan.ops
        .iter()
        .filter_map(|op| match op {
            Op::Put { source, .. } => std::fs::metadata(source).ok().map(|m| (source, m.len())),
            _ => None,
        })
        .filter(|(src, size)| !links.is_some_and(|root| may_link(src, *size, root)))
        .map(|(_, size)| size)
        .sum()
}

/// Free space kept on the game's disk on top of what an install writes
/// (A49).
pub const SPACE_MARGIN: u64 = 1 << 30;

/// Refuses a plan whose new files do not fit on the game's disk (`free`
/// from the caller's disk probe; `None` skips the check). A49.
pub fn check_space(
    plan: &Plan,
    links: Option<&Path>,
    free: Option<u64>,
) -> Result<(), JournalError> {
    let need = bytes_to_write(plan, links) + SPACE_MARGIN;
    match free {
        Some(free) if free < need => Err(JournalError::NoSpace { need, free }),
        _ => Ok(()),
    }
}

/// Bytes of all `Put` sources of a plan (the progress total).
pub fn bytes_total(plan: &Plan) -> u64 {
    bytes_to_write(plan, None)
}

/// Copies `src` to `dst`, hashing what it reads; reports bytes as it goes.
fn copy_hashing(src: &Path, dst: &Path, on_bytes: &dyn Fn(u64)) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    let mut r = std::fs::File::open(src)?;
    let mut w = io::BufWriter::with_capacity(1 << 20, std::fs::File::create(dst)?);
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        w.write_all(&buf[..n])?;
        on_bytes(n as u64);
    }
    w.flush()?;
    w.into_inner()
        .map_err(io::IntoInnerError::into_error)?
        .sync_all()?;
    Ok(crate::hash::hex(&h.finalize()))
}

struct StepRow {
    idx: i64,
    op: String,
    rel: String,
    backup: Option<String>,
    new_sha: Option<String>,
    existed: bool,
    state: String,
}

fn tmp_path(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    target.with_file_name(format!(".{name}.gtaforge-tmp"))
}

/// Copy `src` to `dst` via a temp file + rename, then verify the hash.
fn copy_verified(src: &Path, dst: &Path, expected_sha: &str) -> Result<String, JournalError> {
    let tmp = tmp_path(dst);
    std::fs::copy(src, &tmp).map_err(io_err(&tmp))?;
    let got = sha256_file(&tmp).map_err(io_err(&tmp))?;
    if got != expected_sha {
        let _ = std::fs::remove_file(&tmp);
        return Err(JournalError::Verify(dst.display().to_string()));
    }
    std::fs::rename(&tmp, dst).map_err(io_err(dst))?;
    Ok(got)
}

impl<'a> Journal<'a> {
    pub fn new(db: &'a Db, backups_dir: impl Into<PathBuf>) -> Self {
        Self {
            db,
            backups: backups_dir.into(),
            link_root: None,
        }
    }

    /// Allows hard links for large files installed from `store` (A47).
    #[must_use]
    pub fn with_links(mut self, store: impl Into<PathBuf>) -> Self {
        self.link_root = Some(store.into());
        self
    }

    pub fn backups_dir(&self) -> &Path {
        &self.backups
    }

    /// Apply `plan` to the game at `game_root`. Returns the transaction id.
    pub fn apply(&self, game_root: &Path, plan: &Plan) -> Result<String, JournalError> {
        self.apply_with_faults(game_root, plan, &|_, _| Ok(()))
    }

    /// [`Journal::apply`] that reports `(steps done, steps)` after every step.
    pub fn apply_with_progress(
        &self,
        game_root: &Path,
        plan: &Plan,
        on_step: &dyn Fn(usize, usize),
    ) -> Result<String, JournalError> {
        let total = plan.ops.len();
        self.apply_inner(
            game_root,
            plan,
            &|i, stage| {
                if matches!(stage, Stage::AfterStep) {
                    on_step(i + 1, total);
                }
                Ok(())
            },
            true,
        )
    }

    /// [`Journal::apply`] that reports `(bytes done, bytes in all)` of the
    /// files it writes (A49), after every MiB and every step.
    pub fn apply_with_bytes(
        &self,
        game_root: &Path,
        plan: &Plan,
        on_bytes: &dyn Fn(u64, u64),
    ) -> Result<String, JournalError> {
        let total = bytes_total(plan);
        let done = std::cell::Cell::new(0u64);
        let add = |n: u64| {
            done.set(done.get() + n);
            on_bytes(done.get().min(total), total);
        };
        self.apply_full(game_root, plan, &|_, _| Ok(()), true, &add)
    }

    #[doc(hidden)]
    pub fn apply_with_faults(
        &self,
        game_root: &Path,
        plan: &Plan,
        faults: FaultFn<'_>,
    ) -> Result<String, JournalError> {
        self.apply_inner(game_root, plan, faults, true)
    }

    /// Test hook: like a crash, a fault stops the transaction **without**
    /// rolling back, leaving it `pending` for [`Journal::recover`].
    #[doc(hidden)]
    pub fn apply_then_crash(
        &self,
        game_root: &Path,
        plan: &Plan,
        faults: FaultFn<'_>,
    ) -> Result<String, JournalError> {
        self.apply_inner(game_root, plan, faults, false)
    }

    fn apply_inner(
        &self,
        game_root: &Path,
        plan: &Plan,
        faults: FaultFn<'_>,
        rollback_on_error: bool,
    ) -> Result<String, JournalError> {
        self.apply_full(game_root, plan, faults, rollback_on_error, &|_| {})
    }

    fn apply_full(
        &self,
        game_root: &Path,
        plan: &Plan,
        faults: FaultFn<'_>,
        rollback_on_error: bool,
        on_bytes: &dyn Fn(u64),
    ) -> Result<String, JournalError> {
        // 0. No writes while the backups move to another folder: a backup
        // made now could land in the folder being emptied. Same for the
        // store, whose files the plan may read or link.
        if crate::backup_location::moving(self.db)? {
            return Err(JournalError::BackupsMoving);
        }
        if crate::backup_location::moving_of(crate::backup_location::Which::Store, self.db)? {
            return Err(JournalError::StoreMoving);
        }
        // Nothing is installed into a game whose tools are off for the
        // moment: undoing that would mix with the new files.
        if ![crate::launch_check::KIND, crate::launch_check::UNDO_KIND]
            .contains(&plan.kind.as_str())
            && crate::launch_check::is_open(self.db)?
        {
            return Err(JournalError::LaunchCheck);
        }
        // 1. Validate every step before touching anything.
        for f in &plan.data_folders {
            if !crate::policy::data_folder_ok(f) {
                return Err(JournalError::Other(format!("not a data folder: {f}")));
            }
        }
        let in_data = |rel: &RelPath| {
            plan.data_folders.iter().any(|f| {
                f.eq_ignore_ascii_case(rel.first_component()) && rel.as_str().len() >= f.len()
            })
        };
        let mut validated: Vec<(RelPath, &Op)> = Vec::with_capacity(plan.ops.len());
        for op in &plan.ops {
            let rel = rel_path(op.rel())?;
            let target = game_root.join(rel.as_str());
            let exists = target.is_file();
            if plan.kind == crate::game_settings::KIND {
                // A94: the game's `settings.xml` (root: its folder), and
                // only replacing that one existing file.
                let ok = matches!(
                    op,
                    Op::Put {
                        expected_replace: true,
                        source,
                        ..
                    } if source.is_file()
                ) && exists
                    && rel
                        .as_str()
                        .eq_ignore_ascii_case(crate::game_settings::FILE);
                if !ok {
                    return Err(JournalError::Other(format!(
                        "a settings change may only replace {}: {rel}",
                        crate::game_settings::FILE
                    )));
                }
                validated.push((rel, op));
                continue;
            }
            if in_data(&rel) {
                // A34: a script's data folder; the overwrite rule still holds.
                let expected = match op {
                    Op::Put {
                        expected_replace, ..
                    } => *expected_replace,
                    _ => true,
                };
                if exists && !expected {
                    return Err(
                        crate::policy::PolicyError::UnexpectedOverwrite(rel.to_string()).into(),
                    );
                }
                if let Op::Put { source, .. } = op
                    && !source.is_file()
                {
                    return Err(JournalError::Io {
                        path: source.display().to_string(),
                        source: io::Error::from(io::ErrorKind::NotFound),
                    });
                }
                validated.push((rel, op));
                continue;
            }
            let expected = match op {
                Op::Put {
                    expected_replace, ..
                } => *expected_replace,
                Op::Remove { .. } | Op::RemoveDir { .. } | Op::MakeDir { .. } => true,
            };
            if matches!(op, Op::RemoveDir { .. } | Op::MakeDir { .. })
                && (rel.as_str().matches('/').count() < 1 || rel.is_root_file())
            {
                return Err(JournalError::Other(format!(
                    "folder steps need a folder below an allowed area: {rel}"
                )));
            }
            if asi_companion(game_root, plan, &rel) {
                // A85: `<name>.bin` next to `<name>.asi`; the overwrite
                // rule still holds.
                if exists && !expected {
                    return Err(
                        crate::policy::PolicyError::UnexpectedOverwrite(rel.to_string()).into(),
                    );
                }
            } else {
                check_write(&rel, exists, expected)?;
            }
            if let Op::Put { source, .. } = op
                && !source.is_file()
            {
                return Err(JournalError::Io {
                    path: source.display().to_string(),
                    source: io::Error::from(io::ErrorKind::NotFound),
                });
            }
            validated.push((rel, op));
        }

        let id = uuid::Uuid::new_v4().to_string();
        {
            let tx = self.db.conn.unchecked_transaction()?;
            tx.execute(
                "INSERT INTO tx (id, kind, label, game_root, state, created_at) VALUES (?1, ?2, ?3, ?4, 'pending', ?5)",
                params![id, plan.kind, plan.label, game_root.display().to_string(), now_unix()],
            )?;
            for (i, (rel, op)) in validated.iter().enumerate() {
                let (kind, source) = match op {
                    Op::Put { source, .. } => ("put", Some(source.display().to_string())),
                    Op::Remove { .. } => ("remove", None),
                    Op::RemoveDir { .. } => ("rmdir", None),
                    Op::MakeDir { .. } => ("mkdir", None),
                };
                tx.execute(
                    "INSERT INTO tx_step (tx_id, idx, op, rel_path, source, state) VALUES (?1, ?2, ?3, ?4, ?5, 'planned')",
                    params![id, i64::try_from(i).unwrap_or(i64::MAX), kind, rel.as_str(), source],
                )?;
            }
            tx.commit()?;
        }

        for (i, (rel, op)) in validated.iter().enumerate() {
            if let Err(e) = self.run_step(&id, game_root, i, rel, op, faults, on_bytes) {
                if rollback_on_error {
                    tracing::warn!(tx = %id, step = i, error = %e, "step failed, rolling back");
                    self.rollback(&id, game_root)?;
                }
                return Err(e);
            }
        }

        self.db
            .conn
            .execute("UPDATE tx SET state = 'committed' WHERE id = ?1", [&id])?;
        tracing::info!(tx = %id, kind = %plan.kind, steps = plan.ops.len(), "transaction committed");
        remove_emptied_dirs(game_root, plan);
        Ok(id)
    }

    #[allow(clippy::too_many_arguments)]
    fn run_step(
        &self,
        tx: &str,
        root: &Path,
        i: usize,
        rel: &RelPath,
        op: &Op,
        faults: FaultFn<'_>,
        on_bytes: &dyn Fn(u64),
    ) -> Result<(), JournalError> {
        let idx = i64::try_from(i).unwrap_or(i64::MAX);
        let target = root.join(rel.as_str());
        let existed = target.is_file();
        let backup = if existed {
            Some(self.backup(&target)?)
        } else {
            None
        };
        self.db.conn.execute(
            "UPDATE tx_step SET state = 'started', backup = ?3, existed = ?4 WHERE tx_id = ?1 AND idx = ?2",
            params![tx, idx, backup, existed],
        )?;
        faults(i, Stage::AfterBackup).map_err(io_err(&target))?;

        let new_sha = match op {
            Op::Put { source, .. } => {
                self.create_parents(tx, root, &target)?;
                let tmp = tmp_path(&target);
                let size = std::fs::metadata(source).map_err(io_err(source))?.len();
                let recorded = self.link_record(source)?;
                let linked = self
                    .link_root
                    .as_deref()
                    .is_some_and(|r| may_link(source, size, r))
                    && {
                        let _ = std::fs::remove_file(&tmp);
                        std::fs::hard_link(source, &tmp).is_ok()
                    };
                let got = if linked {
                    // One content under two names: hash it once.
                    let sha = sha256_file(&tmp).map_err(io_err(&tmp))?;
                    on_bytes(size);
                    sha
                } else {
                    let src_sha = copy_hashing(source, &tmp, on_bytes).map_err(io_err(&tmp))?;
                    faults(i, Stage::AfterWriteTmp).map_err(io_err(&target))?;
                    let got = sha256_file(&tmp).map_err(io_err(&tmp))?;
                    if got != src_sha {
                        let _ = std::fs::remove_file(&tmp);
                        return Err(JournalError::Verify(target.display().to_string()));
                    }
                    got
                };
                if let Some(want) = recorded
                    && want != got
                {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(JournalError::StoreModified(source.display().to_string()));
                }
                if linked {
                    faults(i, Stage::AfterWriteTmp).map_err(io_err(&target))?;
                    self.db.conn.execute(
                        "INSERT INTO store_link (source, sha256, size, linked_at) VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT(source) DO UPDATE SET sha256 = excluded.sha256, size = excluded.size, linked_at = excluded.linked_at",
                        params![source.display().to_string(), got, i64::try_from(size).unwrap_or(i64::MAX), now_unix()],
                    )?;
                }
                std::fs::rename(&tmp, &target).map_err(io_err(&target))?;
                faults(i, Stage::AfterRename).map_err(io_err(&target))?;
                Some(got)
            }
            Op::Remove { .. } => {
                if existed {
                    std::fs::remove_file(&target).map_err(io_err(&target))?;
                }
                None
            }
            Op::RemoveDir { .. } => {
                // `remove_dir` fails on a folder that is not empty.
                if target.is_dir() {
                    std::fs::remove_dir(&target).map_err(io_err(&target))?;
                }
                None
            }
            Op::MakeDir { .. } => {
                // Records the folder in `tx_dir`, so undoing removes it again.
                self.create_parents(tx, root, &target.join("_"))?;
                None
            }
        };
        self.db.conn.execute(
            "UPDATE tx_step SET state = 'done', new_sha = ?3 WHERE tx_id = ?1 AND idx = ?2",
            params![tx, idx, new_sha],
        )?;
        faults(i, Stage::AfterStep).map_err(io_err(&target))?;
        Ok(())
    }

    /// The hash recorded when `source` was hard-linked (A47), if it was.
    fn link_record(&self, source: &Path) -> Result<Option<String>, JournalError> {
        use rusqlite::OptionalExtension;
        Ok(self
            .db
            .conn
            .query_row(
                "SELECT sha256 FROM store_link WHERE source = ?1",
                [source.display().to_string()],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Record and create the missing parent folders of `target`, so a
    /// rollback can remove the empty ones again.
    fn create_parents(&self, tx: &str, root: &Path, target: &Path) -> Result<(), JournalError> {
        let mut missing = Vec::new();
        let mut dir = target.parent();
        while let Some(d) = dir {
            if d == root || d.is_dir() {
                break;
            }
            missing.push(d.to_path_buf());
            dir = d.parent();
        }
        for d in missing.iter().rev() {
            let rel = d
                .strip_prefix(root)
                .unwrap_or(d)
                .to_string_lossy()
                .replace('\\', "/");
            self.db.conn.execute(
                "INSERT OR IGNORE INTO tx_dir (tx_id, rel_path) VALUES (?1, ?2)",
                params![tx, rel],
            )?;
            std::fs::create_dir(d).map_err(io_err(d))?;
        }
        Ok(())
    }

    fn backup(&self, file: &Path) -> Result<String, JournalError> {
        let sha = sha256_file(file).map_err(io_err(file))?;
        std::fs::create_dir_all(&self.backups).map_err(io_err(&self.backups))?;
        let dst = self.backups.join(&sha);
        if !dst.is_file() {
            copy_verified(file, &dst, &sha)?;
        }
        Ok(sha)
    }

    fn steps(&self, tx: &str) -> Result<Vec<StepRow>, JournalError> {
        let mut stmt = self.db.conn.prepare(
            "SELECT idx, op, rel_path, backup, new_sha, existed, state FROM tx_step WHERE tx_id = ?1 ORDER BY idx",
        )?;
        let rows = stmt
            .query_map([tx], |r| {
                Ok(StepRow {
                    idx: r.get(0)?,
                    op: r.get(1)?,
                    rel: r.get(2)?,
                    backup: r.get(3)?,
                    new_sha: r.get(4)?,
                    existed: r.get(5)?,
                    state: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// The files `tx` wrote (game-relative) with the sha256 it wrote.
    pub fn written_files(&self, tx: &str) -> Result<Vec<(String, Option<String>)>, JournalError> {
        Ok(self
            .steps(tx)?
            .into_iter()
            .filter(|s| s.op == "put" && s.state == "done")
            .map(|s| (s.rel, s.new_sha))
            .collect())
    }

    /// Undo every started step of `tx`, newest first, then remove the folders
    /// it created if they are empty.
    fn rollback(&self, tx: &str, root: &Path) -> Result<(), JournalError> {
        let mut failures: Vec<String> = Vec::new();
        for step in self.steps(tx)?.iter().rev() {
            if step.state != "started" && step.state != "done" {
                continue;
            }
            let target = root.join(&step.rel);
            let _ = std::fs::remove_file(tmp_path(&target));
            let result = match &step.backup {
                Some(sha) if is_sha256(sha) => {
                    copy_verified(&self.backups.join(sha), &target, sha).map(|_| ())
                }
                Some(_) => Err(JournalError::Other(format!(
                    "bad backup id for {}",
                    step.rel
                ))),
                None if step.op == "put" && !step.existed => match std::fs::remove_file(&target) {
                    Ok(()) => Ok(()),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                    Err(e) => Err(io_err(&target)(e)),
                },
                None if step.op == "rmdir" => {
                    std::fs::create_dir_all(&target).map_err(|e| io_err(&target)(e))
                }
                None => Ok(()),
            };
            match result {
                Ok(()) => {
                    self.db.conn.execute(
                        "UPDATE tx_step SET state = 'undone' WHERE tx_id = ?1 AND idx = ?2",
                        params![tx, step.idx],
                    )?;
                }
                Err(e) => failures.push(e.to_string()),
            }
        }

        let mut dirs: Vec<String> = {
            let mut stmt = self
                .db
                .conn
                .prepare("SELECT rel_path FROM tx_dir WHERE tx_id = ?1")?;
            stmt.query_map([tx], |r| r.get(0))?
                .collect::<Result<_, _>>()?
        };
        dirs.sort_by_key(|d: &String| std::cmp::Reverse(d.matches('/').count()));
        for d in dirs {
            let _ = std::fs::remove_dir(root.join(d)); // only succeeds if empty
        }

        if let Some(first) = failures.first() {
            tracing::error!(tx, failed = failures.len(), "rollback incomplete");
            return Err(JournalError::RollbackFailed {
                tx: tx.to_owned(),
                failed: failures.len(),
                first: first.clone(),
            });
        }
        self.db
            .conn
            .execute("UPDATE tx SET state = 'rolled_back' WHERE id = ?1", [tx])?;
        Ok(())
    }

    /// Roll back every transaction left `pending` by a crash. Call at startup.
    pub fn recover(&self) -> Result<usize, JournalError> {
        let pending: Vec<(String, String)> = {
            let mut stmt = self
                .db
                .conn
                .prepare("SELECT id, game_root FROM tx WHERE state = 'pending'")?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?
        };
        for (id, root) in &pending {
            tracing::warn!(tx = %id, "recovering unfinished transaction");
            self.rollback(id, Path::new(root))?;
        }
        Ok(pending.len())
    }

    /// Undo a committed transaction (uninstall). Every file it wrote must
    /// still have the content it wrote, unless `force` is set.
    pub fn revert(&self, tx: &str, force: bool) -> Result<String, JournalError> {
        let (state, root, label, kind): (String, String, String, String) = self
            .db
            .conn
            .query_row(
                "SELECT state, game_root, label, kind FROM tx WHERE id = ?1",
                [tx],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .map_err(|_| JournalError::BadTx(tx.to_owned()))?;
        if state != "committed" {
            return Err(JournalError::BadTx(tx.to_owned()));
        }
        let root = PathBuf::from(root);
        let steps = self.steps(tx)?;
        let mut ops = Vec::new();
        for s in steps.iter().rev().filter(|s| s.state == "done") {
            let target = root.join(&s.rel);
            if s.op == "put" && !force {
                let current = if target.is_file() {
                    sha256_file(&target).ok()
                } else {
                    None
                };
                if current.is_some() && current != s.new_sha {
                    return Err(JournalError::Modified(s.rel.clone()));
                }
            }
            match &s.backup {
                Some(sha) => ops.push(Op::Put {
                    rel: s.rel.clone(),
                    source: self.backups.join(sha),
                    expected_replace: true,
                }),
                None if s.op == "put" && target.is_file() => {
                    ops.push(Op::Remove { rel: s.rel.clone() })
                }
                None if s.op == "rmdir" => ops.push(Op::MakeDir { rel: s.rel.clone() }),
                None => {}
            }
        }
        // Data folders the original transaction was allowed to write (A34).
        let mut data_folders: Vec<String> = Vec::new();
        for s in &steps {
            if let Ok(rel) = rel_path(&s.rel) {
                let first = rel.first_component().to_string();
                if !rel.is_root_file()
                    && check_write(&rel, false, true).is_err()
                    && crate::policy::data_folder_ok(&first)
                    && !data_folders.contains(&first)
                {
                    data_folders.push(first);
                }
            }
        }
        let new_tx = self.apply(
            &root,
            &Plan {
                // A settings change is undone under the same narrow rule.
                kind: if kind == crate::game_settings::KIND {
                    kind
                } else if kind == crate::launch_check::KIND {
                    crate::launch_check::UNDO_KIND.into()
                } else {
                    "revert".into()
                },
                label: format!("Revert: {label}"),
                ops,
                data_folders,
            },
        )?;
        // Folders the original transaction created are removed if now empty.
        let mut dirs: Vec<String> = {
            let mut stmt = self
                .db
                .conn
                .prepare("SELECT rel_path FROM tx_dir WHERE tx_id = ?1")?;
            stmt.query_map([tx], |r| r.get(0))?
                .collect::<Result<_, _>>()?
        };
        dirs.sort_by_key(|d: &String| std::cmp::Reverse(d.matches('/').count()));
        for d in dirs {
            let _ = std::fs::remove_dir(root.join(d));
        }
        self.db
            .conn
            .execute("UPDATE tx SET state = 'reverted' WHERE id = ?1", [tx])?;
        Ok(new_tx)
    }

    /// Steps that put back what the committed `tx` removed in `folder`:
    /// its folders again, then its files from their backups. A disabled mod
    /// can be given back this way without undoing the rest of `tx`.
    pub fn restore_removed(&self, tx: &str, folder: &str) -> Result<Vec<Op>, JournalError> {
        let folder = folder.trim_end_matches('/');
        let prefix = format!("{folder}/");
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        for s in self.steps(tx)? {
            if s.state != "done" || !(s.rel == folder || s.rel.starts_with(&prefix)) {
                continue;
            }
            match (s.op.as_str(), &s.backup) {
                ("remove", Some(sha)) => files.push(Op::Put {
                    rel: s.rel,
                    source: self.backups.join(sha),
                    expected_replace: false,
                }),
                ("rmdir", _) => dirs.push(s.rel),
                _ => {}
            }
        }
        dirs.sort_by_key(|d| d.matches('/').count());
        Ok(dirs
            .into_iter()
            .map(|rel| Op::MakeDir { rel })
            .chain(files)
            .collect())
    }

    /// Every transaction as `(id, kind, state)`, oldest first.
    pub fn transactions(&self) -> Result<Vec<(String, String, String)>, JournalError> {
        let mut stmt = self
            .db
            .conn
            .prepare("SELECT id, kind, state FROM tx ORDER BY rowid")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn tx_state(&self, tx: &str) -> Result<Option<String>, JournalError> {
        use rusqlite::OptionalExtension;
        Ok(self
            .db
            .conn
            .query_row("SELECT state FROM tx WHERE id = ?1", [tx], |r| r.get(0))
            .optional()?)
    }
}

/// A85 (M6a, NVE): a game-root `.bin` file is allowed when an `.asi` of the
/// same name is in the game folder or written / removed by the same plan
/// (`NVE.bin` next to `NVE.asi`).
fn asi_companion(game_root: &Path, plan: &Plan, rel: &RelPath) -> bool {
    if !rel.is_root_file() {
        return false;
    }
    let lower = rel.as_str().to_ascii_lowercase();
    let Some(stem) = lower.strip_suffix(".bin") else {
        return false;
    };
    if stem.is_empty() || stem.contains('.') {
        return false;
    }
    let asi = format!("{stem}.asi");
    game_root.join(&asi).is_file()
        || plan.ops.iter().any(|o| match o {
            Op::Put { rel, .. } | Op::Remove { rel } => rel.eq_ignore_ascii_case(&asi),
            _ => false,
        })
}

/// After a committed plan, removes folders its `Remove` steps left empty
/// (e.g. `lml/gtaforge_gfveh001/` once its pack is gone). Only folders at
/// least two levels deep are touched, so `lml/`, `mods/` and `scripts/`
/// themselves always stay, and `remove_dir` only succeeds on an empty
/// folder. A revert recreates them through `create_parents`.
fn remove_emptied_dirs(root: &Path, plan: &Plan) {
    let mut dirs = std::collections::BTreeSet::new();
    for op in &plan.ops {
        if let Op::Remove { rel } = op {
            let mut parts: Vec<&str> = rel.split('/').collect();
            parts.pop();
            while parts.len() >= 2 {
                dirs.insert(parts.join("/"));
                parts.pop();
            }
        }
    }
    let mut dirs: Vec<String> = dirs.into_iter().collect();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.matches('/').count()));
    for d in dirs {
        if std::fs::remove_dir(root.join(&d)).is_ok() {
            tracing::info!(dir = %d, "empty folder removed");
        }
    }
}
