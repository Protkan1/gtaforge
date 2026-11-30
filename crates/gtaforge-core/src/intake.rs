//! Intake: copy dropped mods into a private staging folder and unpack them.
//!
//! A dropped item is a folder or an archive (zip, 7z, rar). Everything is
//! untrusted:
//! - every entry name must pass [`crate::policy::rel_path`] (no `..`, no
//!   absolute paths, drive letters, reserved names) — this blocks zip-slip;
//! - symbolic links and reparse points are refused;
//! - entry count, per-file size, total size and the compression ratio are
//!   limited, counted on the bytes really written;
//! - archives inside archives are unpacked too, up to a depth limit;
//! - encrypted (password) archives and multi-volume RAR sets are refused;
//! - nothing is ever executed.
//!
//! The result is a staging folder `<staging>/<id>/files/` plus the list of
//! files in it. A nested archive `a/b.zip` is replaced by a folder `a/b.zip/`
//! holding its contents. Nothing here touches the game folder.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::deps::archive::{self, ArchiveError, Limits};
use crate::hash::sha256_file;

/// What a dropped item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    Folder,
    Zip,
    SevenZip,
    Rar,
}

/// Limits for one dropped item, nested archives included.
#[derive(Debug, Clone, Copy)]
pub struct IntakeLimits {
    pub archive: Limits,
    /// How many archive levels below the dropped item are unpacked.
    pub max_depth: u32,
}

impl Default for IntakeLimits {
    fn default() -> Self {
        Self {
            archive: Limits::default(),
            max_depth: 3,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum IntakeError {
    #[error(transparent)]
    Archive(#[from] ArchiveError),
    #[error("not a folder or a supported archive (zip, 7z, rar): {0}")]
    Unsupported(String),
    #[error("archive is password-protected: {0}")]
    Encrypted(String),
    #[error("multi-part RAR archives are not supported: {0}")]
    MultiVolume(String),
    #[error("cancelled")]
    Cancelled,
    #[error("no files found in {0}")]
    Empty(String),
    #[error("archives are nested deeper than {0} levels")]
    TooDeep(u32),
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
}

impl IntakeError {
    pub fn code(&self) -> &'static str {
        match self {
            IntakeError::Archive(e) => e.code(),
            IntakeError::Unsupported(_) => "E_INTAKE_UNSUPPORTED",
            IntakeError::Encrypted(_) => "E_INTAKE_ENCRYPTED",
            IntakeError::MultiVolume(_) => "E_INTAKE_MULTIVOLUME",
            IntakeError::TooDeep(_) => "E_INTAKE_TOO_DEEP",
            IntakeError::Empty(_) => "E_INTAKE_EMPTY",
            IntakeError::Cancelled => "E_CANCELLED",
            IntakeError::Io(_) => "E_IO",
        }
    }

    /// A Windows file lock or a scanner holding the file for a moment
    /// (access denied, sharing / lock violation). Worth a short retry.
    pub fn is_transient(&self) -> bool {
        let io = match self {
            IntakeError::Io(e) | IntakeError::Archive(ArchiveError::Io(e)) => e,
            _ => return false,
        };
        // 5 = access denied, 32 = sharing violation, 33 = lock violation.
        matches!(io.raw_os_error(), Some(5 | 32 | 33))
            || io.kind() == io::ErrorKind::PermissionDenied
    }
}

/// Waits between attempts when a source or staging file is briefly locked.
pub const TRANSIENT_RETRY_DELAYS_MS: [u64; 4] = [100, 250, 500, 1000];

/// One unpacked file, relative to [`Imported::root`], `/`-separated.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedFile {
    pub rel: String,
    pub size: u64,
}

/// A dropped item after intake.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    /// sha256 of the archive, or of the folder's file list for folders.
    pub id: String,
    pub source_name: String,
    pub kind: SourceKind,
    pub root: PathBuf,
    /// Sorted by `rel`.
    pub files: Vec<ImportedFile>,
}

/// Recognises an archive by its magic bytes (never by its extension).
pub fn sniff_archive(path: &Path) -> io::Result<Option<SourceKind>> {
    let mut head = [0u8; 8];
    let mut f = fs::File::open(path)?;
    let n = read_up_to(&mut f, &mut head)?;
    let head = &head[..n];
    Ok(
        if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
            Some(SourceKind::Zip)
        } else if head.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
            Some(SourceKind::SevenZip)
        } else if head.starts_with(b"Rar!\x1A\x07") {
            Some(SourceKind::Rar)
        } else {
            None
        },
    )
}

fn read_up_to(r: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// Imports one dropped folder or archive into `<staging>/<id>/files/`.
/// An earlier import of the same item is replaced.
pub fn import(
    source: &Path,
    staging: &Path,
    limits: IntakeLimits,
) -> Result<Imported, IntakeError> {
    import_cancellable(source, staging, limits, &AtomicBool::new(false))
}

/// [`import`] that stops with [`IntakeError::Cancelled`] soon after
/// `cancel` becomes true (checked per entry and per MiB written). The
/// partial staging folder is removed.
pub fn import_cancellable(
    source: &Path,
    staging: &Path,
    limits: IntakeLimits,
    cancel: &AtomicBool,
) -> Result<Imported, IntakeError> {
    let mut r = import_inner(source, staging, limits, cancel);
    // A transient lock is retried a few times; every attempt starts from a
    // clean staging folder (import_inner removes an existing one).
    for delay in TRANSIENT_RETRY_DELAYS_MS {
        match &r {
            Err(e) if e.is_transient() && !cancel.load(Ordering::Relaxed) => {
                tracing::info!(source = %source.display(), error = %e, delay_ms = delay, "transient I/O error, retrying");
                std::thread::sleep(std::time::Duration::from_millis(delay));
                r = import_inner(source, staging, limits, cancel);
            }
            _ => break,
        }
    }
    if let Err(IntakeError::Cancelled) = &r
        && let Ok(id) = item_id(source)
    {
        let _ = fs::remove_dir_all(staging.join(id));
    }
    r
}

fn item_id(source: &Path) -> Result<String, IntakeError> {
    Ok(if fs::symlink_metadata(source)?.is_dir() {
        folder_id(source)?
    } else {
        sha256_file(source)?
    })
}

fn import_inner(
    source: &Path,
    staging: &Path,
    limits: IntakeLimits,
    cancel: &AtomicBool,
) -> Result<Imported, IntakeError> {
    let source_name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let meta = fs::symlink_metadata(source)?;
    if meta.file_type().is_symlink() {
        return Err(ArchiveError::Symlink(source_name).into());
    }
    let (kind, id) = if meta.is_dir() {
        (SourceKind::Folder, folder_id(source)?)
    } else {
        let kind =
            sniff_archive(source)?.ok_or_else(|| IntakeError::Unsupported(source_name.clone()))?;
        (kind, sha256_file(source)?)
    };
    let base = staging.join(&id);
    if base.exists() {
        fs::remove_dir_all(&base)?;
    }
    let root = base.join("files");
    let mut budget = Budget::new(limits.archive, cancel);
    match kind {
        SourceKind::Folder => copy_folder(source, &root, &mut budget)?,
        _ => unpack(kind, source, &root, &mut budget, &source_name)?,
    }
    unpack_nested(&root, &root, &mut budget, limits.max_depth, 1)?;
    let mut files = Vec::new();
    list_files(&root, &root, &mut files)?;
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    if files.is_empty() {
        let _ = fs::remove_dir_all(&base);
        return Err(IntakeError::Empty(source_name));
    }
    Ok(Imported {
        id,
        source_name,
        kind,
        root,
        files,
    })
}

/// Running totals for one import, shared by all nested archives.
struct Budget<'c> {
    limits: Limits,
    entries: usize,
    total: u64,
    cancel: &'c AtomicBool,
}

impl<'c> Budget<'c> {
    fn new(limits: Limits, cancel: &'c AtomicBool) -> Self {
        Self {
            limits,
            entries: 0,
            total: 0,
            cancel,
        }
    }

    fn check(&self) -> Result<(), IntakeError> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(IntakeError::Cancelled)
        } else {
            Ok(())
        }
    }

    fn add_entry(&mut self) -> Result<(), ArchiveError> {
        self.entries += 1;
        if self.entries > self.limits.max_entries {
            return Err(ArchiveError::TooLarge(format!(
                "more than {} files",
                self.limits.max_entries
            )));
        }
        Ok(())
    }

    fn remaining(&self) -> u64 {
        self.limits
            .max_file_bytes
            .min(self.limits.max_total_bytes.saturating_sub(self.total))
    }

    /// Copies `r` to a new file at `target`, enforcing the limits on the
    /// bytes actually written.
    fn write(&mut self, r: &mut dyn Read, target: &Path, name: &str) -> Result<u64, IntakeError> {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        self.check()?;
        let cap = self.remaining() + 1;
        let mut w = io::BufWriter::with_capacity(1 << 20, fs::File::create(target)?);
        let mut r = r.take(cap);
        let mut buf = vec![0u8; 1 << 20];
        let mut written = 0u64;
        loop {
            let n = r.read(&mut buf)?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n])?;
            written += n as u64;
            if self.cancel.load(Ordering::Relaxed) {
                drop(w);
                let _ = fs::remove_file(target);
                return Err(IntakeError::Cancelled);
            }
        }
        w.flush()?;
        if written >= cap {
            drop(w);
            let _ = fs::remove_file(target);
            return Err(ArchiveError::TooLarge(format!("{name}: file or total size limit")).into());
        }
        self.total += written;
        Ok(written)
    }
}

/// Validates an entry name and returns its target path under `dest`.
fn target_for(dest: &Path, raw: &str) -> Result<(PathBuf, String), IntakeError> {
    let trimmed = raw.replace('\\', "/");
    let trimmed = trimmed.trim_end_matches('/');
    let rel =
        crate::policy::rel_path(trimmed).map_err(|_| ArchiveError::UnsafeName(raw.to_string()))?;
    Ok((dest.join(rel.as_str()), rel.as_str().to_string()))
}

/// Windows attribute for reparse points (symlinks, junctions).
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

fn unpack(
    kind: SourceKind,
    archive_path: &Path,
    dest: &Path,
    budget: &mut Budget,
    name: &str,
) -> Result<(), IntakeError> {
    budget.check()?;
    fs::create_dir_all(dest)?;
    let before = budget.total;
    match kind {
        SourceKind::Zip => {
            let limits = Limits {
                max_entries: budget.limits.max_entries.saturating_sub(budget.entries),
                max_file_bytes: budget.limits.max_file_bytes,
                max_total_bytes: budget.limits.max_total_bytes.saturating_sub(budget.total),
                max_ratio: budget.limits.max_ratio,
            };
            let files = archive::extract_zip(archive_path, dest, limits)?;
            for f in &files {
                budget.add_entry()?;
                budget.total += fs::metadata(dest.join(f))?.len();
            }
        }
        SourceKind::SevenZip => unpack_7z(archive_path, dest, budget, name)?,
        SourceKind::Rar => unpack_rar(archive_path, dest, budget, name)?,
        SourceKind::Folder => return Err(IntakeError::Unsupported(name.to_string())),
    }
    // Whole-archive compression ratio (7z/rar are often solid, so a
    // per-entry ratio is not available).
    let packed = fs::metadata(archive_path)?.len().max(1);
    if (budget.total - before) / packed > budget.limits.max_ratio {
        return Err(ArchiveError::TooLarge(format!("{name}: compression ratio")).into());
    }
    Ok(())
}

fn unpack_7z(path: &Path, dest: &Path, budget: &mut Budget, name: &str) -> Result<(), IntakeError> {
    use sevenz_rust2::{ArchiveReader, Password};
    // Buffered: the LZMA decoder reads the archive in tiny pieces; an
    // unbuffered File made extraction about 60x slower (measured).
    let file = io::BufReader::with_capacity(1 << 20, fs::File::open(path)?);
    let mut reader = ArchiveReader::new(file, Password::empty()).map_err(|e| {
        let msg = e.to_string();
        if msg.to_ascii_lowercase().contains("password") {
            IntakeError::Encrypted(name.to_string())
        } else {
            ArchiveError::Invalid(msg).into()
        }
    })?;
    let mut failure: Option<IntakeError> = None;
    let result = reader.for_each_entries(|entry, data| {
        let step = (|| -> Result<(), IntakeError> {
            budget.check()?;
            if entry.is_anti_item() {
                return Ok(());
            }
            let attrs = if entry.has_windows_attributes {
                entry.windows_attributes()
            } else {
                0
            };
            let unix_link = attrs & 0x8000 != 0 && (attrs >> 16) & 0xF000 == 0xA000;
            if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 || unix_link {
                return Err(ArchiveError::Symlink(entry.name().to_string()).into());
            }
            let (target, _) = target_for(dest, entry.name())?;
            if entry.is_directory() {
                fs::create_dir_all(&target)?;
                return Ok(());
            }
            budget.add_entry()?;
            if entry.size() > budget.limits.max_file_bytes {
                return Err(ArchiveError::TooLarge(format!(
                    "{}: {} bytes",
                    entry.name(),
                    entry.size()
                ))
                .into());
            }
            budget.write(data, &target, entry.name())?;
            Ok(())
        })();
        match step {
            Ok(()) => Ok(true),
            Err(e) => {
                failure = Some(e);
                Ok(false)
            }
        }
    });
    if let Some(e) = failure {
        return Err(e);
    }
    result.map_err(|e| {
        let msg = e.to_string();
        if msg.to_ascii_lowercase().contains("password") {
            IntakeError::Encrypted(name.to_string())
        } else {
            ArchiveError::Invalid(msg).into()
        }
    })
}

fn unpack_rar(
    path: &Path,
    dest: &Path,
    budget: &mut Budget,
    name: &str,
) -> Result<(), IntakeError> {
    let invalid = |e: unrar::error::UnrarError| -> IntakeError {
        ArchiveError::Invalid(e.to_string()).into()
    };
    let archive = unrar::Archive::new(path);
    if archive.is_multipart() {
        return Err(IntakeError::MultiVolume(name.to_string()));
    }
    let mut open = archive.open_for_processing().map_err(invalid)?;
    if open.has_encrypted_headers() {
        return Err(IntakeError::Encrypted(name.to_string()));
    }
    loop {
        budget.check()?;
        let Some(header) = open.read_header().map_err(invalid)? else {
            break;
        };
        let entry = header.entry();
        let raw = entry
            .filename
            .to_str()
            .ok_or_else(|| ArchiveError::UnsafeName("<non-UTF-8 entry name>".into()))?
            .to_string();
        if entry.is_encrypted() {
            return Err(IntakeError::Encrypted(name.to_string()));
        }
        if entry.is_split() {
            return Err(IntakeError::MultiVolume(name.to_string()));
        }
        if entry.file_attr & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(ArchiveError::Symlink(raw).into());
        }
        let (target, _) = target_for(dest, &raw)?;
        if entry.is_directory() {
            fs::create_dir_all(&target)?;
            open = header.skip().map_err(invalid)?;
            continue;
        }
        budget.add_entry()?;
        if entry.unpacked_size > budget.remaining() {
            return Err(
                ArchiveError::TooLarge(format!("{raw}: {} bytes", entry.unpacked_size)).into(),
            );
        }
        let (data, next) = header.read().map_err(invalid)?;
        budget.write(&mut data.as_slice(), &target, &raw)?;
        open = next;
    }
    Ok(())
}

fn copy_folder(src: &Path, dest: &Path, budget: &mut Budget) -> Result<(), IntakeError> {
    fs::create_dir_all(dest)?;
    let mut items: Vec<_> = fs::read_dir(src)?.collect::<io::Result<_>>()?;
    items.sort_by_key(|e| e.file_name());
    for item in items {
        budget.check()?;
        let name = item
            .file_name()
            .into_string()
            .map_err(|n| ArchiveError::UnsafeName(format!("{n:?}")))?;
        let meta = fs::symlink_metadata(item.path())?;
        if meta.file_type().is_symlink() {
            return Err(ArchiveError::Symlink(name).into());
        }
        let (target, _) = target_for(dest, &name)?;
        if meta.is_dir() {
            copy_folder(&item.path(), &target, budget)?;
        } else {
            budget.add_entry()?;
            let mut f = fs::File::open(item.path())?;
            budget.write(&mut f, &target, &name)?;
        }
    }
    Ok(())
}

/// Zip-based documents and packages (Word, NuGet, …) are files, not
/// archives the mod is made of: they are never unpacked.
fn is_zip_document(path: &Path) -> bool {
    const EXTS: &[&str] = &[
        "docx", "xlsx", "pptx", "odt", "ods", "epub", "nupkg", "jar", "apk", "vsix",
    ];
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Replaces every archive below `dir` with a folder of the same name that
/// holds its contents, recursively up to `max_depth` levels.
fn unpack_nested(
    root: &Path,
    dir: &Path,
    budget: &mut Budget,
    max_depth: u32,
    depth: u32,
) -> Result<(), IntakeError> {
    let mut items: Vec<_> = fs::read_dir(dir)?.collect::<io::Result<_>>()?;
    items.sort_by_key(|e| e.file_name());
    for item in items {
        let path = item.path();
        if item.file_type()?.is_dir() {
            unpack_nested(root, &path, budget, max_depth, depth)?;
            continue;
        }
        if is_zip_document(&path) {
            continue;
        }
        let Some(kind) = sniff_archive(&path)? else {
            continue;
        };
        if depth > max_depth {
            return Err(IntakeError::TooDeep(max_depth));
        }
        let name = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let tmp = path.with_extension("gtaforge-unpack");
        if tmp.exists() {
            fs::remove_dir_all(&tmp)?;
        }
        // The archive's own bytes no longer count once it is unpacked.
        let size = fs::metadata(&path)?.len();
        unpack(kind, &path, &tmp, budget, &name)?;
        budget.total = budget.total.saturating_sub(size);
        budget.entries = budget.entries.saturating_sub(1);
        fs::remove_file(&path)?;
        fs::rename(&tmp, &path)?;
        unpack_nested(root, &path, budget, max_depth, depth + 1)?;
    }
    Ok(())
}

fn list_files(root: &Path, dir: &Path, out: &mut Vec<ImportedFile>) -> io::Result<()> {
    for item in fs::read_dir(dir)? {
        let item = item?;
        let path = item.path();
        if item.file_type()?.is_dir() {
            list_files(root, &path, out)?;
        } else {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(ImportedFile {
                rel,
                size: item.metadata()?.len(),
            });
        }
    }
    Ok(())
}

/// Stable id for a folder: sha256 over its sorted relative paths and sizes.
fn folder_id(dir: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut files = Vec::new();
    list_files(dir, dir, &mut files)?;
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    let mut h = Sha256::new();
    h.update(b"folder\0");
    for f in &files {
        h.update(f.rel.as_bytes());
        h.update(f.size.to_le_bytes());
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
