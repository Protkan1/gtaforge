//! Where the journal keeps its backups and where the mod store is, and
//! moving either to another folder (owner requests 2026-12-02, A43, and
//! 2026-12-03, A46: the defaults are under `%APPDATA%`, usually on C:, which
//! can be small; the store on the game's disk allows hard links, A47).
//! [`Which`] picks the folder; the functions without `_of` are the backups'.
//!
//! A move is crash-safe:
//! 1. it is recorded in `meta` (phase `copying`) before any file is touched;
//! 2. every file is copied (temp file, rename, SHA-256 of source and copy
//!    compared) into a new, empty `GTAForge Backups` folder;
//! 3. in one database transaction the setting switches to the new folder
//!    and the record to phase `deleting`;
//! 4. only then are the old copies deleted, and the record removed.
//!
//! While the record exists the journal refuses every write ([`moving`]).
//! [`resume`] at startup undoes an interrupted copy (the old folder is
//! still complete and still in use) or finishes an interrupted delete.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::db::{Db, DbError, keys};
use crate::doctor::{Check, DISK_ERROR_BELOW, DISK_WARN_BELOW, DiskProbe, Fix, Severity};
use crate::hash::sha256_file;
use crate::paths::AppPaths;

/// The folder created inside the one the user picks (backups).
pub const FOLDER_NAME: &str = "GTAForge Backups";
/// The same for the mod store.
pub const STORE_FOLDER_NAME: &str = "GTAForge Mods";

/// Which movable folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Which {
    #[default]
    Backups,
    /// GTAForge's full copy of every mod (`AppPaths::mod_store`).
    Store,
}

impl Which {
    pub fn folder_name(self) -> &'static str {
        match self {
            Which::Backups => FOLDER_NAME,
            Which::Store => STORE_FOLDER_NAME,
        }
    }

    fn dir_key(self) -> &'static str {
        match self {
            Which::Backups => keys::BACKUP_DIR,
            Which::Store => keys::STORE_DIR,
        }
    }

    fn move_key(self) -> &'static str {
        match self {
            Which::Backups => keys::BACKUP_MOVE,
            Which::Store => keys::STORE_MOVE,
        }
    }

    fn default_dir(self, paths: &AppPaths) -> PathBuf {
        match self {
            Which::Backups => paths.backups(),
            Which::Store => paths.mod_store(),
        }
    }

    /// The Doctor check id.
    pub fn check_id(self) -> &'static str {
        match self {
            Which::Backups => "backups",
            Which::Store => "store",
        }
    }
}
/// Free space kept on the new disk on top of the backups' size.
pub const MARGIN: u64 = 256 * 1024 * 1024;

const TMP_SUFFIX: &str = ".gtaforge-tmp";

#[derive(Debug, thiserror::Error)]
pub enum MoveError {
    #[error("folder not found: {0}")]
    NoFolder(String),
    #[error("the backups are already in {0}")]
    Same(String),
    #[error("the new folder cannot be inside the old one or contain it")]
    Nested,
    #[error("backups cannot go into the game folder")]
    InGame,
    #[error("{0} already exists and is not empty")]
    NotEmpty(String),
    #[error("not enough free space: {need} bytes needed, {free} free")]
    NoSpace { need: u64, free: u64 },
    #[error("the backups are already being moved")]
    AlreadyMoving,
    #[error("an install or removal is still running")]
    Busy,
    #[error("copy failed for {path}: {reason}")]
    Copy { path: String, reason: String },
    #[error(transparent)]
    Db(#[from] DbError),
}

impl MoveError {
    /// The code for a move of `which` (`E_STORE_*` for the store).
    pub fn code_in(&self, which: Which) -> &'static str {
        if which == Which::Backups {
            return self.code();
        }
        match self {
            MoveError::NoFolder(_) => "E_STORE_NO_FOLDER",
            MoveError::Same(_) => "E_STORE_SAME",
            MoveError::Nested => "E_STORE_NESTED",
            MoveError::InGame => "E_STORE_IN_GAME",
            MoveError::NotEmpty(_) => "E_STORE_NOT_EMPTY",
            MoveError::NoSpace { .. } => "E_STORE_NO_SPACE",
            MoveError::AlreadyMoving => "E_STORE_MOVING",
            MoveError::Busy => "E_STORE_BUSY",
            MoveError::Copy { .. } => "E_STORE_COPY",
            MoveError::Db(_) => "E_DB",
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            MoveError::NoFolder(_) => "E_BACKUP_NO_FOLDER",
            MoveError::Same(_) => "E_BACKUP_SAME",
            MoveError::Nested => "E_BACKUP_NESTED",
            MoveError::InGame => "E_BACKUP_IN_GAME",
            MoveError::NotEmpty(_) => "E_BACKUP_NOT_EMPTY",
            MoveError::NoSpace { .. } => "E_BACKUP_NO_SPACE",
            MoveError::AlreadyMoving => "E_BACKUPS_MOVING",
            MoveError::Busy => "E_BACKUP_BUSY",
            MoveError::Copy { .. } => "E_BACKUP_COPY",
            MoveError::Db(_) => "E_DB",
        }
    }
}

impl From<rusqlite::Error> for MoveError {
    fn from(e: rusqlite::Error) -> Self {
        MoveError::Db(DbError::Sqlite(e))
    }
}

/// The folder the journal backs files up into now.
pub fn dir(db: &Db, paths: &AppPaths) -> Result<PathBuf, DbError> {
    dir_of(Which::Backups, db, paths)
}

/// The folder of `which` now.
pub fn dir_of(which: Which, db: &Db, paths: &AppPaths) -> Result<PathBuf, DbError> {
    Ok(db
        .get_meta(which.dir_key())?
        .map_or_else(|| which.default_dir(paths), PathBuf::from))
}

/// A backup move is recorded (running, or interrupted and not yet resumed).
pub fn moving(db: &Db) -> Result<bool, DbError> {
    moving_of(Which::Backups, db)
}

/// A move of `which` is recorded.
pub fn moving_of(which: Which, db: &Db) -> Result<bool, DbError> {
    Ok(db.get_meta(which.move_key())?.is_some())
}

/// A volume (drive) and its free space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub mount: PathBuf,
    pub free: u64,
}

/// Lists the fixed volumes, for suggesting where backups could go.
pub trait VolumeProbe: DiskProbe {
    fn volumes(&self) -> Vec<Volume>;
}

impl VolumeProbe for crate::doctor::SystemProbes {
    fn volumes(&self) -> Vec<Volume> {
        sysinfo::Disks::new_with_refreshed_list()
            .list()
            .iter()
            .filter(|d| !d.is_removable())
            .map(|d| Volume {
                mount: d.mount_point().to_path_buf(),
                free: d.available_space(),
            })
            .collect()
    }
}

fn lower(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").to_ascii_lowercase()
}

/// The volume holding `path` (longest mount point that is a prefix).
fn volume_of<'a>(path: &Path, vols: &'a [Volume]) -> Option<&'a Volume> {
    let p = lower(path);
    vols.iter()
        .filter(|v| p.starts_with(&lower(&v.mount)))
        .max_by_key(|v| v.mount.as_os_str().len())
}

/// When the backups' disk is tight (below the Doctor's warning level) and
/// another disk has more room (at least that level), a folder there.
pub fn suggestion(current: &Path, disks: &dyn VolumeProbe) -> Option<PathBuf> {
    suggestion_of(Which::Backups, current, disks)
}

fn suggestion_of(which: Which, current: &Path, disks: &dyn VolumeProbe) -> Option<PathBuf> {
    let free = disks.free_bytes(current)?;
    if free >= DISK_WARN_BELOW {
        return None;
    }
    let vols = disks.volumes();
    let own = volume_of(current, &vols).map(|v| lower(&v.mount));
    vols.iter()
        .filter(|v| Some(lower(&v.mount)) != own && v.free > free && v.free >= DISK_WARN_BELOW)
        .max_by_key(|v| v.free)
        .map(|v| v.mount.join(which.folder_name()))
}

/// Whether `a` and `b` are on one volume (`None` when either is unknown).
pub fn same_volume(a: &Path, b: &Path, disks: &dyn VolumeProbe) -> Option<bool> {
    let vols = disks.volumes();
    let va = volume_of(a, &vols)?;
    let vb = volume_of(b, &vols)?;
    Some(lower(&va.mount) == lower(&vb.mount))
}

/// A `which` folder on the volume of `game_root` when `current` is on
/// another volume (the store next to the game allows hard links, A46/A47).
pub fn other_volume_folder(
    current: &Path,
    game_root: &Path,
    which: Which,
    disks: &dyn VolumeProbe,
) -> Option<PathBuf> {
    if same_volume(current, game_root, disks)? {
        return None;
    }
    let vols = disks.volumes();
    volume_of(game_root, &vols).map(|v| v.mount.join(which.folder_name()))
}

/// Number of files and total size below `dir` (0 if it does not exist).
pub fn usage(dir: &Path) -> (u64, u64) {
    let mut files = 0;
    let mut bytes = 0;
    for rel in list(dir) {
        if let Ok(m) = std::fs::metadata(dir.join(&rel)) {
            files += 1;
            bytes += m.len();
        }
    }
    (files, bytes)
}

/// Relative paths of the regular files below `dir`, sorted; links are not
/// followed.
fn list(dir: &Path) -> Vec<PathBuf> {
    fn walk(base: &Path, rel: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(base.join(rel)) else {
            return;
        };
        for e in rd.flatten() {
            let Ok(t) = e.file_type() else { continue };
            let r = rel.join(e.file_name());
            if t.is_dir() {
                walk(base, &r, out);
            } else if t.is_file() {
                out.push(r);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, Path::new(""), &mut out);
    out.sort();
    out
}

/// What the Doctor and Settings show about the backups (or the store).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub which: Which,
    pub path: String,
    /// The user chose this folder (not the default in AppData).
    pub custom: bool,
    pub files: u64,
    pub bytes: u64,
    /// Free space on its disk, if known.
    pub free: Option<u64>,
    /// A folder on a roomier disk, when the default's disk is tight.
    pub suggestion: Option<String>,
    pub moving: bool,
}

pub fn info(db: &Db, paths: &AppPaths, disks: &dyn VolumeProbe) -> Result<BackupInfo, DbError> {
    info_of(Which::Backups, db, paths, disks)
}

pub fn info_of(
    which: Which,
    db: &Db,
    paths: &AppPaths,
    disks: &dyn VolumeProbe,
) -> Result<BackupInfo, DbError> {
    let path = dir_of(which, db, paths)?;
    let custom = db.get_meta(which.dir_key())?.is_some();
    let (files, bytes) = usage(&path);
    // The folder may not exist yet; its disk is what counts.
    let probe = path.ancestors().find(|p| p.exists()).unwrap_or(&path);
    Ok(BackupInfo {
        free: disks.free_bytes(probe),
        suggestion: if custom {
            None
        } else {
            suggestion_of(which, probe, disks).map(|p| p.display().to_string())
        },
        moving: moving_of(which, db)?,
        which,
        path: path.display().to_string(),
        custom,
        files,
        bytes,
    })
}

/// The Doctor's line about the backups' (or the store's) disk.
pub fn doctor_check(i: &BackupInfo) -> Check {
    const GB: u64 = 1024 * 1024 * 1024;
    let (code, severity) = match (i.free, &i.suggestion) {
        (_, Some(_)) => ("suggest", Severity::Warning),
        (Some(f), None) if f < DISK_ERROR_BELOW => ("low", Severity::Warning),
        (Some(f), None) if f < DISK_WARN_BELOW => ("tight", Severity::Warning),
        (Some(_), None) => ("ok", Severity::Ok),
        (None, None) => ("unknown", Severity::Info),
    };
    let mut params = std::collections::BTreeMap::new();
    params.insert("path", i.path.clone());
    params.insert("size", crate::doctor::human_bytes(i.bytes));
    params.insert(
        "freeGb",
        i.free.map_or("—".into(), |f| (f / GB).to_string()),
    );
    if let Some(s) = &i.suggestion {
        params.insert("suggestion", s.clone());
    }
    let fix = match i.which {
        Which::Backups => Fix::ChangeBackupLocation,
        Which::Store => Fix::ChangeStoreLocation,
    };
    Check {
        id: i.which.check_id(),
        code,
        severity,
        params,
        fix: (severity == Severity::Warning).then_some(fix),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    Copying,
    Deleting,
}

/// The `meta` record of a move.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveRecord {
    #[serde(default)]
    which: Which,
    from: PathBuf,
    to: PathBuf,
    phase: Phase,
}

impl MoveRecord {
    pub fn to(&self) -> &Path {
        &self.to
    }
}

/// What a move will do, shown before the user confirms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovePlan {
    pub which: Which,
    pub from: String,
    pub to: String,
    pub files: u64,
    pub bytes: u64,
    /// Free space on the new folder's disk, if known.
    pub free: Option<u64>,
}

/// Canonical form without Windows' `\\?\` prefix for drive paths (shown to
/// the user and stored).
fn canon(p: &Path) -> PathBuf {
    let c = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = c.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => c,
    }
}

fn under(a: &Path, b: &Path) -> bool {
    let (a, b) = (lower(a), lower(b));
    a == b || a.starts_with(&format!("{}\\", b.trim_end_matches('\\')))
}

/// Checks a move to the folder the user picked (`chosen`; the backups go
/// into `chosen/GTAForge Backups`, or into `chosen` itself when it already
/// has that name).
pub fn plan_move(
    db: &Db,
    paths: &AppPaths,
    chosen: &Path,
    game_root: Option<&Path>,
    disks: &dyn DiskProbe,
) -> Result<MovePlan, MoveError> {
    plan_move_of(Which::Backups, db, paths, chosen, game_root, disks)
}

/// [`plan_move`] for `which`. Only one move (of either folder) at a time.
pub fn plan_move_of(
    which: Which,
    db: &Db,
    paths: &AppPaths,
    chosen: &Path,
    game_root: Option<&Path>,
    disks: &dyn DiskProbe,
) -> Result<MovePlan, MoveError> {
    let folder = which.folder_name();
    if moving_of(Which::Backups, db)? || moving_of(Which::Store, db)? {
        return Err(MoveError::AlreadyMoving);
    }
    let pending: i64 =
        db.conn
            .query_row("SELECT COUNT(*) FROM tx WHERE state = 'pending'", [], |r| {
                r.get(0)
            })?;
    if pending > 0 {
        return Err(MoveError::Busy);
    }
    let named = |p: &Path| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(folder))
    };
    let to = if chosen.is_dir() {
        let base = canon(chosen);
        if named(&base) {
            base
        } else {
            base.join(folder)
        }
    } else {
        // A suggestion (`D:\GTAForge Backups`) that does not exist yet.
        match chosen.parent() {
            Some(parent) if named(chosen) && parent.is_dir() => canon(parent).join(folder),
            _ => return Err(MoveError::NoFolder(chosen.display().to_string())),
        }
    };
    let from = dir_of(which, db, paths)?;
    let from_c = canon(&from);
    if lower(&to) == lower(&from_c) {
        return Err(MoveError::Same(from.display().to_string()));
    }
    if under(&to, &from_c) || under(&from_c, &to) {
        return Err(MoveError::Nested);
    }
    if game_root.is_some_and(|g| under(&to, &canon(g))) {
        return Err(MoveError::InGame);
    }
    if to.exists()
        && std::fs::read_dir(&to)
            .map(|mut d| d.next().is_some())
            .unwrap_or(true)
    {
        return Err(MoveError::NotEmpty(to.display().to_string()));
    }
    let (files, bytes) = usage(&from);
    let free = disks.free_bytes(to.parent().unwrap_or(&to));
    if let Some(f) = free
        && f < bytes + MARGIN
    {
        return Err(MoveError::NoSpace {
            need: bytes + MARGIN,
            free: f,
        });
    }
    Ok(MovePlan {
        which,
        from: from.display().to_string(),
        to: to.display().to_string(),
        files,
        bytes,
        free,
    })
}

/// Step 1: records the move (from here on the journal refuses writes).
pub fn begin(db: &Db, plan: &MovePlan) -> Result<MoveRecord, MoveError> {
    if moving_of(Which::Backups, db)? || moving_of(Which::Store, db)? {
        return Err(MoveError::AlreadyMoving);
    }
    let rec = MoveRecord {
        which: plan.which,
        from: PathBuf::from(&plan.from),
        to: PathBuf::from(&plan.to),
        phase: Phase::Copying,
    };
    save(db, &rec)?;
    Ok(rec)
}

fn save(db: &Db, rec: &MoveRecord) -> Result<(), DbError> {
    let json = serde_json::to_string(rec).unwrap_or_default();
    db.set_meta(rec.which.move_key(), &json)
}

fn load(which: Which, db: &Db) -> Result<Option<MoveRecord>, DbError> {
    Ok(db
        .get_meta(which.move_key())?
        .and_then(|s| serde_json::from_str::<MoveRecord>(&s).ok())
        .map(|mut r| {
            r.which = which;
            r
        }))
}

/// Points where tests stop a move, as a crash or an I/O error would.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovePoint {
    /// After the n-th file (0-based) was copied and verified.
    Copied(usize),
    /// After the setting switched, before anything old was deleted.
    Switched,
    /// After the n-th old file was deleted.
    Deleted(usize),
}

type Faults<'a> = &'a dyn Fn(MovePoint) -> io::Result<()>;

fn copy_err(p: &Path) -> impl Fn(io::Error) -> MoveError + '_ {
    move |e| MoveError::Copy {
        path: p.display().to_string(),
        reason: e.to_string(),
    }
}

/// Step 2: copies and verifies every file; no database access, so the
/// caller need not hold the database while it runs. `progress(done, total)`.
pub fn copy_all(
    rec: &MoveRecord,
    progress: &dyn Fn(usize, usize),
    faults: Faults<'_>,
) -> Result<(), MoveError> {
    let files = list(&rec.from);
    std::fs::create_dir_all(&rec.to).map_err(copy_err(&rec.to))?;
    for (i, rel) in files.iter().enumerate() {
        let src = rec.from.join(rel);
        let dst = rec.to.join(rel);
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(copy_err(parent))?;
        }
        let mut tmp = dst.clone().into_os_string();
        tmp.push(TMP_SUFFIX);
        let tmp = PathBuf::from(tmp);
        std::fs::copy(&src, &tmp).map_err(copy_err(&src))?;
        let a = sha256_file(&src).map_err(copy_err(&src))?;
        let b = sha256_file(&tmp).map_err(copy_err(&tmp))?;
        if a != b {
            let _ = std::fs::remove_file(&tmp);
            return Err(MoveError::Copy {
                path: dst.display().to_string(),
                reason: "hash mismatch".into(),
            });
        }
        std::fs::rename(&tmp, &dst).map_err(copy_err(&dst))?;
        faults(MovePoint::Copied(i)).map_err(copy_err(&dst))?;
        progress(i + 1, files.len());
    }
    Ok(())
}

/// Step 3: the new folder is now the backups folder (one database
/// transaction for the setting and the record). For the store the paths
/// of installed and disabled mods and of hard links (A47) are rewritten in
/// the same transaction.
pub fn switch(db: &Db, rec: &mut MoveRecord) -> Result<(), MoveError> {
    rec.phase = Phase::Deleting;
    let json = serde_json::to_string(rec).unwrap_or_default();
    let t = db.conn.unchecked_transaction()?;
    if rec.which == Which::Store {
        let from = rec.from.display().to_string();
        let to = rec.to.display().to_string();
        for (table, col) in [
            ("installed_mod", "store_dir"),
            ("disabled_mod", "store_dir"),
            ("store_link", "source"),
        ] {
            // Only values below `from` (the next character is a separator).
            t.execute(
                &format!(
                    "UPDATE {table} SET {col} = ?2 || substr({col}, length(?1) + 1)
                     WHERE lower(substr({col}, 1, length(?1))) = lower(?1)
                       AND substr({col}, length(?1) + 1, 1) IN ('\\', '/')"
                ),
                rusqlite::params![from, to],
            )?;
        }
    }
    for (k, v) in [
        (rec.which.dir_key(), rec.to.display().to_string()),
        (rec.which.move_key(), json),
    ] {
        t.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params![k, v],
        )?;
    }
    t.commit()?;
    Ok(())
}

/// Step 4: deletes the old copies that have a copy in the new folder, then
/// the record.
pub fn finish(db: &Db, rec: &MoveRecord, faults: Faults<'_>) -> Result<(), MoveError> {
    for (i, rel) in list(&rec.to).iter().enumerate() {
        let old = rec.from.join(rel);
        if old.is_file() {
            std::fs::remove_file(&old).map_err(copy_err(&old))?;
        }
        faults(MovePoint::Deleted(i)).map_err(copy_err(&old))?;
    }
    remove_empty_dirs(&rec.from);
    db.delete_meta(rec.which.move_key())?;
    Ok(())
}

/// Undoes step 2 after a failure: the copies (and temp files) go, the old
/// folder stays in use.
pub fn abort(db: &Db, rec: &MoveRecord) -> Result<(), MoveError> {
    for rel in list(&rec.to) {
        let p = rec.to.join(&rel);
        let tmp = p.to_string_lossy().ends_with(TMP_SUFFIX);
        if tmp || rec.from.join(&rel).is_file() {
            let _ = std::fs::remove_file(&p);
        }
    }
    remove_empty_dirs(&rec.to);
    db.delete_meta(rec.which.move_key())?;
    Ok(())
}

fn remove_empty_dirs(root: &Path) {
    fn walk(p: &Path) {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    walk(&e.path());
                }
            }
        }
        let _ = std::fs::remove_dir(p);
    }
    walk(root);
}

/// Steps 1–4 in one call (tests, tools). The app runs them itself so the
/// database is not held during the copy.
pub fn move_backups(
    db: &Db,
    plan: &MovePlan,
    progress: &dyn Fn(usize, usize),
    faults: Faults<'_>,
) -> Result<(), MoveError> {
    let mut rec = begin(db, plan)?;
    if let Err(e) = copy_all(&rec, progress, faults) {
        abort(db, &rec)?;
        return Err(e);
    }
    switch(db, &mut rec)?;
    faults(MovePoint::Switched).map_err(copy_err(&rec.to))?;
    finish(db, &rec, faults)
}

/// What [`resume`] did with an interrupted move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resumed {
    /// It stopped while copying: the copies were removed, the old folder is
    /// still the backups folder.
    Undone,
    /// It stopped after the switch: the old copies were deleted.
    Finished,
}

/// Call at startup, before the journal's own recovery.
pub fn resume(db: &Db) -> Result<Option<Resumed>, MoveError> {
    resume_of(Which::Backups, db)
}

/// [`resume`] for `which`.
pub fn resume_of(which: Which, db: &Db) -> Result<Option<Resumed>, MoveError> {
    let Some(rec) = load(which, db)? else {
        if moving_of(which, db)? {
            // Unreadable record: nothing was switched without a readable
            // one, so the current folder is complete.
            db.delete_meta(which.move_key())?;
        }
        return Ok(None);
    };
    match rec.phase {
        Phase::Copying => {
            abort(db, &rec)?;
            Ok(Some(Resumed::Undone))
        }
        Phase::Deleting => {
            finish(db, &rec, &|_| Ok(()))?;
            Ok(Some(Resumed::Finished))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Disks {
        vols: Vec<Volume>,
    }
    impl DiskProbe for Disks {
        fn free_bytes(&self, path: &Path) -> Option<u64> {
            volume_of(path, &self.vols).map(|v| v.free)
        }
    }
    impl VolumeProbe for Disks {
        fn volumes(&self) -> Vec<Volume> {
            self.vols.clone()
        }
    }
    const GB: u64 = 1024 * 1024 * 1024;

    fn plenty(t: &Path) -> Disks {
        Disks {
            vols: vec![Volume {
                mount: t.to_path_buf(),
                free: 100 * GB,
            }],
        }
    }

    struct Env {
        _t: tempfile::TempDir,
        root: PathBuf,
        db: Db,
        paths: AppPaths,
    }

    /// AppData with three backups (one in a subfolder) and an empty target.
    fn env() -> Env {
        let t = tempfile::tempdir().expect("tmp");
        // Canonical (long-name) form: CI's TEMP can be an 8.3 short path
        // (`RUNNER~1`) while `plan_move` canonicalizes the target, so a
        // fake volume mounted at the short form would not match it.
        let root = canon(t.path());
        let paths = AppPaths::new(root.join("appdata"));
        let b = paths.backups();
        std::fs::create_dir_all(b.join("sub")).expect("mkdir");
        std::fs::write(b.join("aaa"), b"first backup").expect("w");
        std::fs::write(b.join("bbb"), b"second").expect("w");
        std::fs::write(b.join("sub/ccc"), b"third, nested").expect("w");
        std::fs::create_dir_all(root.join("D")).expect("mkdir");
        Env {
            db: Db::open_in_memory().expect("db"),
            _t: t,
            root,
            paths,
        }
    }

    fn contents(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        list(dir)
            .into_iter()
            .map(|r| {
                let c = std::fs::read(dir.join(&r)).expect("read");
                (r, c)
            })
            .collect()
    }

    #[test]
    fn backups_move_with_their_contents_and_the_journal_uses_the_new_folder() {
        let e = env();
        let before = contents(&e.paths.backups());
        let plan =
            plan_move(&e.db, &e.paths, &e.root.join("D"), None, &plenty(&e.root)).expect("plan");
        assert_eq!((plan.files, plan.bytes), (3, 12 + 6 + 13));
        let to = PathBuf::from(&plan.to);
        assert!(to.ends_with(FOLDER_NAME));
        assert!(!plan.to.starts_with(r"\\?\"), "{}", plan.to);
        let steps = Cell::new(0);
        move_backups(
            &e.db,
            &plan,
            &|d, n| {
                steps.set(d);
                assert_eq!(n, 3);
            },
            &|_| Ok(()),
        )
        .expect("move");
        assert_eq!(steps.get(), 3);
        assert_eq!(contents(&to), before);
        assert!(
            !e.paths.backups().exists(),
            "old folder emptied and removed"
        );
        assert_eq!(canon(&dir(&e.db, &e.paths).expect("dir")), canon(&to));
        assert!(!moving(&e.db).expect("moving"));
        let i = info(&e.db, &e.paths, &plenty(&e.root)).expect("info");
        assert!(i.custom && i.files == 3 && !i.moving);
    }

    #[test]
    fn a_failed_copy_leaves_the_old_folder_in_use_and_cleans_up() {
        let e = env();
        let before = contents(&e.paths.backups());
        let plan =
            plan_move(&e.db, &e.paths, &e.root.join("D"), None, &plenty(&e.root)).expect("plan");
        let err = move_backups(&e.db, &plan, &|_, _| {}, &|p| {
            if p == MovePoint::Copied(1) {
                Err(io::Error::other("disk full"))
            } else {
                Ok(())
            }
        })
        .expect_err("fails");
        assert_eq!(err.code(), "E_BACKUP_COPY");
        assert_eq!(contents(&e.paths.backups()), before);
        assert_eq!(dir(&e.db, &e.paths).expect("dir"), e.paths.backups());
        assert!(list(Path::new(&plan.to)).is_empty(), "copies removed");
        assert!(!moving(&e.db).expect("moving"));
    }

    #[test]
    fn a_crash_while_copying_is_undone_at_startup() {
        let e = env();
        let before = contents(&e.paths.backups());
        let plan =
            plan_move(&e.db, &e.paths, &e.root.join("D"), None, &plenty(&e.root)).expect("plan");
        let rec = begin(&e.db, &plan).expect("begin");
        // Crash after two files and a half-written temp file.
        let _ = copy_all(&rec, &|_, _| {}, &|p| {
            if p == MovePoint::Copied(1) {
                Err(io::Error::other("power cut"))
            } else {
                Ok(())
            }
        });
        std::fs::write(rec.to().join("sub-x.gtaforge-tmp"), b"half").expect("w");
        assert!(
            moving(&e.db).expect("moving"),
            "the record survives the crash"
        );
        // The journal refuses writes until the move is resolved.
        let j = crate::journal::Journal::new(&e.db, e.paths.backups());
        let err = j
            .apply(&e.root, &crate::journal::Plan::default())
            .expect_err("locked");
        assert_eq!(err.code(), "E_BACKUPS_MOVING");
        assert_eq!(resume(&e.db).expect("resume"), Some(Resumed::Undone));
        assert_eq!(contents(&e.paths.backups()), before);
        assert_eq!(dir(&e.db, &e.paths).expect("dir"), e.paths.backups());
        assert!(list(rec.to()).is_empty());
        assert!(!moving(&e.db).expect("moving"));
        assert_eq!(resume(&e.db).expect("again"), None);
    }

    #[test]
    fn a_crash_after_the_switch_is_finished_at_startup() {
        for crash in [MovePoint::Switched, MovePoint::Deleted(0)] {
            let e = env();
            let before = contents(&e.paths.backups());
            let plan = plan_move(&e.db, &e.paths, &e.root.join("D"), None, &plenty(&e.root))
                .expect("plan");
            let _ = move_backups(&e.db, &plan, &|_, _| {}, &|p| {
                if p == crash {
                    Err(io::Error::other("power cut"))
                } else {
                    Ok(())
                }
            });
            let to = PathBuf::from(&plan.to);
            assert_eq!(canon(&dir(&e.db, &e.paths).expect("dir")), canon(&to));
            assert_eq!(
                contents(&to),
                before,
                "{crash:?}: the new folder is complete"
            );
            assert_eq!(resume(&e.db).expect("resume"), Some(Resumed::Finished));
            assert!(!e.paths.backups().exists(), "{crash:?}");
            assert_eq!(contents(&to), before);
        }
    }

    #[test]
    fn bad_targets_are_refused_before_anything_happens() {
        let e = env();
        let d = plenty(&e.root);
        let code = |chosen: &Path, game: Option<&Path>, disks: &dyn DiskProbe| {
            plan_move(&e.db, &e.paths, chosen, game, disks)
                .expect_err("refused")
                .code()
        };
        assert_eq!(code(&e.root.join("nope"), None, &d), "E_BACKUP_NO_FOLDER");
        assert_eq!(
            code(&e.root.join("nope").join(FOLDER_NAME), None, &d),
            "E_BACKUP_NO_FOLDER"
        );
        // A suggested folder that does not exist yet is fine.
        let s = plan_move(
            &e.db,
            &e.paths,
            &e.root.join("D").join(FOLDER_NAME),
            None,
            &d,
        )
        .expect("suggested folder");
        assert!(
            s.to.ends_with(FOLDER_NAME) && !s.to.contains(&format!("{FOLDER_NAME}\\{FOLDER_NAME}"))
        );
        assert_eq!(code(&e.paths.backups(), None, &d), "E_BACKUP_NESTED");
        let game = e.root.join("Game");
        std::fs::create_dir_all(game.join("mods")).expect("mkdir");
        assert_eq!(
            code(&game.join("mods"), Some(&game), &d),
            "E_BACKUP_IN_GAME"
        );
        std::fs::create_dir_all(e.root.join("D").join(FOLDER_NAME)).expect("mkdir");
        std::fs::write(e.root.join("D").join(FOLDER_NAME).join("x"), b"x").expect("w");
        assert_eq!(code(&e.root.join("D"), None, &d), "E_BACKUP_NOT_EMPTY");
        std::fs::create_dir_all(e.root.join("E")).expect("mkdir");
        let small = Disks {
            vols: vec![Volume {
                mount: e.root.clone(),
                free: MARGIN,
            }],
        };
        assert_eq!(code(&e.root.join("E"), None, &small), "E_BACKUP_NO_SPACE");
        // Nothing was recorded or moved.
        assert!(!moving(&e.db).expect("moving"));
        assert_eq!(usage(&e.paths.backups()).0, 3);
    }

    #[test]
    fn a_move_waits_for_a_running_install() {
        let e = env();
        e.db.conn
            .execute(
                "INSERT INTO tx (id, kind, label, game_root, state, created_at)
                 VALUES ('t1', 'install', 'x', 'g', 'pending', 0)",
                [],
            )
            .expect("tx");
        let err = plan_move(&e.db, &e.paths, &e.root.join("D"), None, &plenty(&e.root))
            .expect_err("busy");
        assert_eq!(err.code(), "E_BACKUP_BUSY");
    }

    #[test]
    fn a_roomier_disk_is_suggested_when_the_default_disk_is_tight() {
        let c = Volume {
            mount: PathBuf::from("C:\\"),
            free: 3 * GB,
        };
        let d = Volume {
            mount: PathBuf::from("D:\\"),
            free: 400 * GB,
        };
        let e = Volume {
            mount: PathBuf::from("E:\\"),
            free: 50 * GB,
        };
        let appdata = Path::new("C:\\Users\\JDoe\\AppData\\Roaming\\GTAForge\\backups");
        let disks = Disks {
            vols: vec![c.clone(), d, e.clone()],
        };
        assert_eq!(
            suggestion(appdata, &disks),
            Some(PathBuf::from("D:\\").join(FOLDER_NAME))
        );
        // Enough room on C: → nothing to suggest.
        let roomy = Disks {
            vols: vec![
                Volume {
                    free: 80 * GB,
                    ..c.clone()
                },
                e,
            ],
        };
        assert_eq!(suggestion(appdata, &roomy), None);
        // No other disk with room → nothing either.
        let alone = Disks { vols: vec![c] };
        assert_eq!(suggestion(appdata, &alone), None);
    }

    #[test]
    fn the_doctor_warns_when_the_backup_disk_runs_low() {
        let base = BackupInfo {
            which: Which::Backups,
            path: "<BACKUP_DIR>".into(),
            custom: true,
            files: 2,
            bytes: 2048,
            free: Some(50 * GB),
            suggestion: None,
            moving: false,
        };
        let c = doctor_check(&base);
        assert_eq!((c.code, c.severity, c.fix), ("ok", Severity::Ok, None));
        let tight = doctor_check(&BackupInfo {
            free: Some(5 * GB),
            ..base.clone()
        });
        assert_eq!(
            (tight.code, tight.severity, tight.fix),
            ("tight", Severity::Warning, Some(Fix::ChangeBackupLocation))
        );
        let low = doctor_check(&BackupInfo {
            free: Some(GB),
            ..base.clone()
        });
        assert_eq!(low.code, "low");
        let suggest = doctor_check(&BackupInfo {
            free: Some(GB),
            custom: false,
            suggestion: Some("D:\\GTAForge Backups".into()),
            ..base
        });
        assert_eq!(suggest.code, "suggest");
        assert_eq!(suggest.params["suggestion"], "D:\\GTAForge Backups");
    }

    #[test]
    fn the_store_moves_and_the_stored_paths_follow() {
        let e = env();
        let store = e.paths.mod_store();
        let files = store.join("abc").join("files");
        std::fs::create_dir_all(&files).expect("mkdir");
        std::fs::write(files.join("dlc.rpf"), b"pack").expect("w");
        let old_dir = files.display().to_string();
        e.db.conn
            .execute_batch(
                "INSERT INTO tx (id, kind, label, game_root, state, created_at)
                 VALUES ('t', 'k', 'l', 'g', 'committed', 0);",
            )
            .expect("tx");
        e.db.conn
            .execute(
                "INSERT INTO installed_mod (id, name, store_dir, tx_id, installed_at) VALUES ('abc', 'm', ?1, 't', 0)",
                [&old_dir],
            )
            .expect("mod");
        e.db.conn
            .execute(
                "INSERT INTO disabled_mod (id, name, store_dir, snapshot_json, disabled_at) VALUES ('d', 'm', ?1, '{}', 0)",
                [&old_dir],
            )
            .expect("disabled");
        e.db.conn
            .execute(
                "INSERT INTO store_link (source, sha256, size, linked_at) VALUES (?1, 'x', 4, 0)",
                [files.join("dlc.rpf").display().to_string()],
            )
            .expect("link");
        // A path that only starts with the same letters is not rewritten.
        let lookalike = format!(r"{}2\other", store.display());
        e.db.conn
            .execute(
                "INSERT INTO installed_mod (id, name, store_dir, tx_id, installed_at) VALUES ('z', 'z', ?1, 't', 0)",
                [&lookalike],
            )
            .expect("lookalike");
        let plan = plan_move_of(
            Which::Store,
            &e.db,
            &e.paths,
            &e.root.join("D"),
            None,
            &plenty(&e.root),
        )
        .expect("plan");
        assert!(plan.to.ends_with(STORE_FOLDER_NAME));
        assert_eq!(plan.which, Which::Store);
        let backups_before = contents(&e.paths.backups());
        move_backups(&e.db, &plan, &|_, _| {}, &|_| Ok(())).expect("move");
        let to = PathBuf::from(&plan.to);
        assert_eq!(dir_of(Which::Store, &e.db, &e.paths).expect("dir"), to);
        assert_eq!(
            std::fs::read(to.join("abc/files/dlc.rpf")).expect("r"),
            b"pack"
        );
        assert!(!store.join("abc").exists());
        let q = |sql: &str| -> String { e.db.conn.query_row(sql, [], |r| r.get(0)).expect("q") };
        let new_dir = to.join("abc").join("files").display().to_string();
        assert_eq!(
            q("SELECT store_dir FROM installed_mod WHERE id = 'abc'"),
            new_dir
        );
        assert_eq!(
            q("SELECT store_dir FROM disabled_mod WHERE id = 'd'"),
            new_dir
        );
        assert_eq!(
            q("SELECT source FROM store_link"),
            to.join("abc")
                .join("files")
                .join("dlc.rpf")
                .display()
                .to_string()
        );
        assert_eq!(
            q("SELECT store_dir FROM installed_mod WHERE id = 'z'"),
            lookalike
        );
        // The backups did not move.
        assert_eq!(contents(&e.paths.backups()), backups_before);
        assert_eq!(dir(&e.db, &e.paths).expect("b"), e.paths.backups());
        let i = info_of(Which::Store, &e.db, &e.paths, &plenty(&e.root)).expect("info");
        assert!(i.custom && !i.moving);
        assert_eq!(doctor_check(&i).id, "store");
        let err = plan_move_of(Which::Store, &e.db, &e.paths, &to, None, &plenty(&e.root))
            .expect_err("same");
        assert_eq!(err.code_in(Which::Store), "E_STORE_SAME");
    }

    #[test]
    fn one_move_at_a_time_and_an_interrupted_store_move_is_undone() {
        let e = env();
        std::fs::create_dir_all(e.paths.mod_store().join("m")).expect("mkdir");
        std::fs::write(e.paths.mod_store().join("m/f"), b"x").expect("w");
        let b = plan_move(&e.db, &e.paths, &e.root.join("D"), None, &plenty(&e.root)).expect("b");
        let _rec = begin(&e.db, &b).expect("begin");
        std::fs::create_dir_all(e.root.join("E")).expect("mkdir");
        let err = plan_move_of(
            Which::Store,
            &e.db,
            &e.paths,
            &e.root.join("E"),
            None,
            &plenty(&e.root),
        )
        .expect_err("busy");
        assert_eq!(err.code_in(Which::Store), "E_STORE_MOVING");
        assert_eq!(resume(&e.db).expect("resume"), Some(Resumed::Undone));
        let s = plan_move_of(
            Which::Store,
            &e.db,
            &e.paths,
            &e.root.join("E"),
            None,
            &plenty(&e.root),
        )
        .expect("store plan");
        let rec = begin(&e.db, &s).expect("begin store");
        let _ = copy_all(&rec, &|_, _| {}, &|p| {
            if p == MovePoint::Copied(0) {
                Err(io::Error::other("power cut"))
            } else {
                Ok(())
            }
        });
        assert!(moving_of(Which::Store, &e.db).expect("m"));
        assert_eq!(
            resume_of(Which::Store, &e.db).expect("r"),
            Some(Resumed::Undone)
        );
        assert_eq!(
            dir_of(Which::Store, &e.db, &e.paths).expect("d"),
            e.paths.mod_store()
        );
        assert_eq!(
            std::fs::read(e.paths.mod_store().join("m/f")).expect("r"),
            b"x"
        );
        assert!(!moving_of(Which::Store, &e.db).expect("m"));
    }

    #[test]
    fn a_folder_on_the_games_disk_is_offered_only_from_another_disk() {
        let disks = Disks {
            vols: vec![
                Volume {
                    mount: PathBuf::from("C:\\"),
                    free: 10 * GB,
                },
                Volume {
                    mount: PathBuf::from("D:\\"),
                    free: 500 * GB,
                },
            ],
        };
        let c = Path::new(r"C:\Users\JDoe\AppData\Roaming\GTAForge\mods");
        let game = Path::new(r"D:\Games\GTA V");
        assert_eq!(same_volume(c, game, &disks), Some(false));
        assert_eq!(
            other_volume_folder(c, game, Which::Store, &disks),
            Some(PathBuf::from(r"D:\GTAForge Mods"))
        );
        let d = Path::new(r"D:\GTAForge Mods");
        assert_eq!(other_volume_folder(d, game, Which::Store, &disks), None);
        assert_eq!(same_volume(Path::new(r"X:\a"), game, &disks), None);
    }
}
