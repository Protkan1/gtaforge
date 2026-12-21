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
//! - encrypted (password) archives are refused;
//! - nothing is ever executed.
//!
//! Multi-part sets (`.part1.rar`, `.r00`, `.7z.001`, `.zip.001`) are read
//! from their first part, whichever part was dropped (A45, [`crate::multipart`]).
//! [`estimate`] reads an archive's own listing without unpacking, so a large
//! mod can be confirmed first (A44); [`IntakeLimits::confirmed`] gives the
//! limits for a confirmed one.
//!
//! The result is a staging folder `<staging>/<id>/files/` plus the list of
//! files in it. A nested archive `a/b.zip` is replaced by a folder `a/b.zip/`
//! holding its contents. Nothing here touches the game folder.

use std::fs;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::deps::archive::{ArchiveError, Limits};
use crate::multipart::{self, PartsReader, Set};

mod rar_worker;
pub use rar_worker::{use_rar_worker, worker_main as rar_worker_main};

/// Above this estimated unpacked size a mod is only unpacked after the user
/// confirms (A44).
pub const CONFIRM_ABOVE: u64 = 2 << 30;
/// Free space kept on the store's disk on top of the estimate (A44).
pub const SPACE_MARGIN: u64 = 1 << 30;
/// RAR entries larger than this are written by the RAR library straight to
/// disk instead of through memory.
const RAR_STREAM_ABOVE: u64 = 64 << 20;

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
    /// RAR entries larger than this are written by the RAR library straight
    /// to disk instead of through memory.
    pub rar_stream_above: u64,
}

impl Default for IntakeLimits {
    fn default() -> Self {
        Self {
            archive: Limits::default(),
            max_depth: 3,
            rar_stream_above: RAR_STREAM_ABOVE,
        }
    }
}

impl IntakeLimits {
    /// Limits for a mod the user confirmed after seeing its estimated size
    /// (A44): the estimate plus the default total, for the whole import and
    /// for one file. The ratio check is unchanged.
    pub fn confirmed(estimate: u64) -> Self {
        let d = Self::default();
        let cap = estimate.saturating_add(d.archive.max_total_bytes);
        Self {
            archive: Limits {
                max_entries: 200_000,
                max_file_bytes: cap.max(d.archive.max_file_bytes),
                max_total_bytes: cap,
                max_ratio: d.archive.max_ratio,
            },
            ..d
        }
    }

    /// Limits for one item: the default unless it is above
    /// [`CONFIRM_ABOVE`], then [`IntakeLimits::confirmed`].
    pub fn for_estimate(unpacked: u64) -> Self {
        if unpacked > CONFIRM_ABOVE {
            Self::confirmed(unpacked)
        } else {
            Self::default()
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
    #[error("a part of the multi-part archive is missing or damaged: {0}")]
    MissingPart(String),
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
            IntakeError::MissingPart(_) => "E_INTAKE_MISSING_PART",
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
    Ok(sniff_head(&head[..n]))
}

/// The archive kind of the first bytes of a file, if any.
fn sniff_head(head: &[u8]) -> Option<SourceKind> {
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        Some(SourceKind::Zip)
    } else if head.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
        Some(SourceKind::SevenZip)
    } else if head.starts_with(b"Rar!\x1A\x07") {
        Some(SourceKind::Rar)
    } else {
        None
    }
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

/// What [`estimate`] found out about a dropped item before unpacking it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Estimate {
    /// The file or folder that will be read (the first part of a set).
    pub path: PathBuf,
    pub name: String,
    pub kind: SourceKind,
    /// Number of files of a multi-part set (1 otherwise).
    pub parts: usize,
    /// Size on disk (all parts).
    pub packed: u64,
    /// Size of the listed content. Archives inside the archive count with
    /// their packed size here; their content is in `nested`.
    pub unpacked: u64,
    pub entries: usize,
    /// Content of the archives inside the archive, which are unpacked too
    /// (owner, 2026-12-12: NVE's three `.oiv` packages). Read from their
    /// own listings without unpacking where they are stored uncompressed in
    /// a zip; otherwise their packed size stands for it (an estimate).
    pub nested: u64,
    /// Number of archives inside the archive.
    pub nested_count: usize,
    /// True when every nested size was read from a listing.
    pub nested_exact: bool,
}

impl Estimate {
    /// What unpacking needs at most: the content plus the content of the
    /// archives inside (a nested archive is unpacked next to itself before
    /// it is deleted). The safety budget and the space check use this.
    pub fn budget(&self) -> u64 {
        self.unpacked.saturating_add(self.nested)
    }

    /// Needs the user's confirmation before unpacking (A44).
    pub fn needs_confirmation(&self) -> bool {
        self.budget() > CONFIRM_ABOVE
    }
}

/// A dropped item resolved to what is read: a folder, one archive or a set.
struct Source {
    path: PathBuf,
    name: String,
    kind: SourceKind,
    set: Option<Set>,
}

impl Source {
    fn resolve(dropped: &Path) -> Result<Self, IntakeError> {
        let path = multipart::first_part(dropped);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            return Err(ArchiveError::Symlink(name).into());
        }
        if meta.is_dir() {
            return Ok(Self {
                path,
                name,
                kind: SourceKind::Folder,
                set: None,
            });
        }
        let kind = sniff_archive(&path)?.ok_or_else(|| IntakeError::Unsupported(name.clone()))?;
        let set = multipart::set_of(&path);
        Ok(Self {
            path,
            name,
            kind,
            set,
        })
    }

    fn parts(&self) -> Vec<PathBuf> {
        self.set
            .as_ref()
            .map_or_else(|| vec![self.path.clone()], |s| s.parts.clone())
    }

    fn packed(&self) -> io::Result<u64> {
        self.parts()
            .iter()
            .map(|p| fs::metadata(p).map(|m| m.len()))
            .sum()
    }

    fn missing(&self) -> IntakeError {
        IntakeError::MissingPart(
            self.set
                .as_ref()
                .map_or_else(|| self.name.clone(), Set::next_missing),
        )
    }

    /// sha256 of the archive (all parts in order) or of the folder listing.
    /// The content id: the sha256 of the archive (of all parts in order),
    /// read once with progress ([`Phase::Reading`]) and cancel.
    fn id_with(
        &self,
        progress: &(dyn Fn(Phase, u64) + Sync),
        cancel: &AtomicBool,
    ) -> Result<String, IntakeError> {
        use sha2::{Digest, Sha256};
        if self.kind == SourceKind::Folder {
            return Ok(folder_id(&self.path)?);
        }
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 1 << 20];
        let mut done = 0u64;
        for p in self.parts() {
            let mut f = fs::File::open(&p)?;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(IntakeError::Cancelled);
                }
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                done += n as u64;
                progress(Phase::Reading, done);
            }
        }
        Ok(crate::hash::hex(&h.finalize()))
    }

    /// A byte-split set as one stream; a 7z set cut short is noticed here.
    fn split_reader(&self) -> Result<PartsReader, IntakeError> {
        let mut r = PartsReader::open(&self.parts())?;
        if self.kind == SourceKind::SevenZip
            && let Some(need) = multipart::sevenz_needed_len(&mut r)?
            && need > r.len()
        {
            return Err(self.missing());
        }
        r.rewind()?;
        Ok(r)
    }

    fn is_split(&self) -> bool {
        self.set.as_ref().is_some_and(|s| !s.is_rar())
    }
}

/// Reads the archive's own listing (or walks the folder) without
/// unpacking anything (A44). Multi-part sets are resolved first (A45).
pub fn estimate(dropped: &Path) -> Result<Estimate, IntakeError> {
    let src = Source::resolve(dropped)?;
    let (unpacked, entries) = listing(&src)?;
    let nested = if src.kind == SourceKind::Zip && !src.is_split() {
        let r = io::BufReader::new(fs::File::open(&src.path)?);
        let mut zip = zip::ZipArchive::new(r).map_err(|e| ArchiveError::Invalid(e.to_string()))?;
        zip_nested(&mut zip, &src.path, 0, 1)?
    } else {
        Nested::default()
    };
    Ok(Estimate {
        nested: nested.bytes,
        nested_count: nested.count,
        nested_exact: nested.exact,
        parts: src.set.as_ref().map_or(1, |s| s.parts.len()),
        packed: src.packed()?,
        path: src.path,
        name: src.name,
        kind: src.kind,
        unpacked,
        entries,
    })
}

/// Content size and file count as the source lists them (nothing unpacked).
fn listing(src: &Source) -> Result<(u64, usize), IntakeError> {
    Ok(match src.kind {
        SourceKind::Folder => {
            let mut files = Vec::new();
            list_files(&src.path, &src.path, &mut files)?;
            (files.iter().map(|f| f.size).sum(), files.len())
        }
        SourceKind::Zip => {
            if src.is_split() {
                let r = io::BufReader::new(src.split_reader()?);
                zip_listing(&mut zip::ZipArchive::new(r).map_err(|_| src.missing())?)?
            } else {
                let r = io::BufReader::new(fs::File::open(&src.path)?);
                zip_listing(
                    &mut zip::ZipArchive::new(r)
                        .map_err(|e| ArchiveError::Invalid(e.to_string()))?,
                )?
            }
        }
        SourceKind::SevenZip => {
            let archive = if src.is_split() {
                let r = io::BufReader::with_capacity(1 << 20, src.split_reader()?);
                sevenz_rust2::ArchiveReader::new(r, sevenz_rust2::Password::empty())
                    .map_err(|e| sevenz_error(&e, &src.name))?
                    .archive()
                    .clone()
            } else {
                let r = io::BufReader::with_capacity(1 << 20, fs::File::open(&src.path)?);
                sevenz_rust2::ArchiveReader::new(r, sevenz_rust2::Password::empty())
                    .map_err(|e| sevenz_error(&e, &src.name))?
                    .archive()
                    .clone()
            };
            let files: Vec<_> = archive.files.iter().filter(|f| !f.is_directory).collect();
            (
                files
                    .iter()
                    .map(|f| f.size())
                    .fold(0u64, u64::saturating_add),
                files.len(),
            )
        }
        SourceKind::Rar => rar_worker::listing(src)?,
    })
}

/// RAR listing in this process (the UnRAR library); see [`rar_worker`].
fn rar_listing_here(src: &Source) -> Result<(u64, usize), IntakeError> {
    let invalid = |e: unrar::error::UnrarError| -> IntakeError {
        if src.set.is_some() {
            src.missing()
        } else {
            ArchiveError::Invalid(e.to_string()).into()
        }
    };
    let mut open = unrar::Archive::new(&src.path)
        .open_for_listing()
        .map_err(invalid)?;
    if open.has_encrypted_headers() {
        return Err(IntakeError::Encrypted(src.name.clone()));
    }
    let (mut sum, mut n) = (0u64, 0usize);
    while let Some(h) = open.read_header().map_err(invalid)? {
        let e = h.entry();
        if !e.is_directory() {
            sum = sum.saturating_add(e.unpacked_size);
            n += 1;
        }
        open = h.skip().map_err(invalid)?;
    }
    Ok((sum, n))
}

/// Archives inside an archive, as [`estimate`] sees them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Nested {
    bytes: u64,
    count: usize,
    exact: bool,
}

impl Default for Nested {
    fn default() -> Self {
        Self {
            bytes: 0,
            count: 0,
            exact: true,
        }
    }
}

/// A window of a file: the bytes of a zip entry stored without
/// compression, readable as a zip of its own.
struct Window {
    file: fs::File,
    start: u64,
    len: u64,
    pos: u64,
}

impl Read for Window {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.len.saturating_sub(self.pos);
        let want = usize::try_from(left).unwrap_or(usize::MAX).min(buf.len());
        if want == 0 {
            return Ok(0);
        }
        self.file.seek(io::SeekFrom::Start(self.start + self.pos))?;
        let n = self.file.read(&mut buf[..want])?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for Window {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        let next = match to {
            io::SeekFrom::Start(n) => i128::from(n),
            io::SeekFrom::End(d) => i128::from(self.len) + i128::from(d),
            io::SeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
        };
        if next < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek before start",
            ));
        }
        self.pos = u64::try_from(next).unwrap_or(u64::MAX);
        Ok(self.pos)
    }
}

/// Content of the archives inside a zip, without unpacking: each entry's
/// first bytes say whether it is an archive (the same test the unpacker
/// uses). A zip stored uncompressed is listed in place, its own nested
/// archives too (up to the unpack depth); any other archive counts with
/// its own size. `base` is the offset of this zip in `path`.
fn zip_nested<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    path: &Path,
    base: u64,
    depth: u32,
) -> Result<Nested, IntakeError> {
    let mut out = Nested::default();
    for i in 0..zip.len() {
        let (name, size, stored, start) = {
            let Ok(e) = zip.by_index_raw(i) else { continue };
            if e.is_dir() {
                continue;
            }
            (
                e.name()
                    .map(std::borrow::Cow::into_owned)
                    .unwrap_or_default(),
                e.size(),
                e.compression() == zip::CompressionMethod::Stored,
                e.data_start(),
            )
        };
        if is_zip_document(Path::new(&name)) {
            continue;
        }
        let mut head = [0u8; 8];
        let n = match zip.by_index(i) {
            Ok(mut e) => read_up_to(&mut e, &mut head).unwrap_or(0),
            Err(_) => continue,
        };
        let Some(kind) = sniff_head(&head[..n]) else {
            continue;
        };
        out.count += 1;
        let listed = match (kind, stored, start) {
            (SourceKind::Zip, true, Some(start)) if depth <= IntakeLimits::default().max_depth => {
                let window = Window {
                    file: fs::File::open(path)?,
                    start: base + start,
                    len: size,
                    pos: 0,
                };
                zip::ZipArchive::new(io::BufReader::new(window))
                    .ok()
                    .and_then(|mut inner| {
                        let (bytes, _) = zip_listing(&mut inner).ok()?;
                        let deeper = zip_nested(&mut inner, path, base + start, depth + 1).ok()?;
                        Some((bytes, deeper))
                    })
            }
            _ => None,
        };
        match listed {
            Some((bytes, deeper)) => {
                out.bytes = out.bytes.saturating_add(bytes).saturating_add(deeper.bytes);
                out.count += deeper.count;
                out.exact &= deeper.exact;
            }
            None => {
                out.bytes = out.bytes.saturating_add(size);
                out.exact = false;
            }
        }
    }
    Ok(out)
}

/// Content size and file count from a zip's central directory.
fn zip_listing<R: Read + Seek>(zip: &mut zip::ZipArchive<R>) -> Result<(u64, usize), IntakeError> {
    let mut sum = 0u64;
    let mut n = 0;
    for i in 0..zip.len() {
        let e = zip
            .by_index_raw(i)
            .map_err(|e| ArchiveError::Invalid(e.to_string()))?;
        if !e.is_dir() {
            sum = sum.saturating_add(e.size());
            n += 1;
        }
    }
    Ok((sum, n))
}

fn sevenz_error(e: &sevenz_rust2::Error, name: &str) -> IntakeError {
    let msg = e.to_string();
    if msg.to_ascii_lowercase().contains("password") {
        IntakeError::Encrypted(name.to_string())
    } else {
        ArchiveError::Invalid(msg).into()
    }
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
    import_with_progress(source, staging, limits, cancel, &|_, _| {})
}

/// What an import is doing when it reports bytes (A49).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Reading the archive once for its id: bytes of the packed size.
    Reading,
    /// Unpacking: bytes written, of the unpacked size.
    Unpacking,
}

/// [`import_cancellable`] that reports its progress: first the archive
/// read for its id ([`Phase::Reading`], about every MiB), then the bytes
/// written ([`Phase::Unpacking`], about every MiB; for very large RAR
/// entries a few times per second).
pub fn import_with_progress(
    source: &Path,
    staging: &Path,
    limits: IntakeLimits,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Phase, u64) + Sync),
) -> Result<Imported, IntakeError> {
    // The id is read once, not again for a retry or the cleanup.
    let id = std::sync::OnceLock::new();
    let mut r = import_inner(source, staging, limits, cancel, progress, &id);
    // A transient lock is retried a few times; every attempt starts from a
    // clean staging folder (import_inner removes an existing one).
    for delay in TRANSIENT_RETRY_DELAYS_MS {
        match &r {
            Err(e) if e.is_transient() && !cancel.load(Ordering::Relaxed) => {
                tracing::info!(source = %source.display(), error = %e, delay_ms = delay, "transient I/O error, retrying");
                std::thread::sleep(std::time::Duration::from_millis(delay));
                r = import_inner(source, staging, limits, cancel, progress, &id);
            }
            _ => break,
        }
    }
    if let Err(IntakeError::Cancelled) = &r
        && let Some(id) = id.get()
    {
        let _ = fs::remove_dir_all(staging.join(id));
    }
    r
}

fn import_inner(
    dropped: &Path,
    staging: &Path,
    limits: IntakeLimits,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Phase, u64) + Sync),
    id_once: &std::sync::OnceLock<String>,
) -> Result<Imported, IntakeError> {
    let src = Source::resolve(dropped)?;
    let id = match id_once.get() {
        Some(id) => id.clone(),
        None => {
            let id = src.id_with(progress, cancel)?;
            let _ = id_once.set(id.clone());
            id
        }
    };
    let base = staging.join(&id);
    if base.exists() {
        fs::remove_dir_all(&base)?;
    }
    let root = base.join("files");
    let mut budget = Budget::new(limits, cancel, progress);
    match src.kind {
        SourceKind::Folder => copy_folder(&src.path, &root, &mut budget)?,
        _ => unpack(&src, &root, &mut budget)?,
    }
    unpack_nested(&root, &root, &mut budget, limits.max_depth, 1)?;
    let mut files = Vec::new();
    list_files(&root, &root, &mut files)?;
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    if files.is_empty() {
        let _ = fs::remove_dir_all(&base);
        return Err(IntakeError::Empty(src.name));
    }
    Ok(Imported {
        id,
        source_name: src.name,
        kind: src.kind,
        root,
        files,
    })
}

/// Running totals for one import, shared by all nested archives.
struct Budget<'c> {
    limits: Limits,
    rar_stream_above: u64,
    entries: usize,
    total: u64,
    /// Every byte written so far, never lowered (progress only; `total`
    /// drops when a nested archive is replaced by its content).
    written: u64,
    cancel: &'c AtomicBool,
    progress: &'c (dyn Fn(Phase, u64) + Sync),
}

impl<'c> Budget<'c> {
    fn new(
        limits: IntakeLimits,
        cancel: &'c AtomicBool,
        progress: &'c (dyn Fn(Phase, u64) + Sync),
    ) -> Self {
        Self {
            limits: limits.archive,
            rar_stream_above: limits.rar_stream_above,
            entries: 0,
            total: 0,
            written: 0,
            cancel,
            progress,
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
            (self.progress)(Phase::Unpacking, self.written + written);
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
        self.written += written;
        Ok(written)
    }
}

/// Drops the trailing spaces and dots of every part of an entry name, as
/// Windows itself does when it creates the file (`v2/1 teddy /x.ytd` in
/// Franklin's New Face V2). A part that is nothing but spaces and dots stays
/// empty, so it is still refused.
fn windows_name(name: &str) -> String {
    name.split('/')
        .map(|p| {
            if p == "." || p == ".." {
                p
            } else {
                p.trim_end_matches([' ', '.'])
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Validates an entry name and returns its target path under `dest`.
fn target_for(dest: &Path, raw: &str) -> Result<(PathBuf, String), IntakeError> {
    let trimmed = raw.replace('\\', "/");
    let trimmed = windows_name(trimmed.trim_end_matches('/'));
    let rel =
        crate::policy::rel_path(&trimmed).map_err(|_| ArchiveError::UnsafeName(raw.to_string()))?;
    Ok((dest.join(rel.as_str()), rel.as_str().to_string()))
}

/// Windows attribute for reparse points (symlinks, junctions).
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

fn unpack(src: &Source, dest: &Path, budget: &mut Budget) -> Result<(), IntakeError> {
    budget.check()?;
    fs::create_dir_all(dest)?;
    let before = budget.total;
    let name = src.name.as_str();
    // 7z and rar are often solid, so there is no per-entry ratio; their
    // listing gives the whole-archive ratio before anything is written.
    // The check after unpacking stays for listings that lie.
    if matches!(src.kind, SourceKind::Rar | SourceKind::SevenZip) {
        let (listed, _) = listing(src)?;
        if listed / src.packed()?.max(1) > budget.limits.max_ratio {
            return Err(ArchiveError::TooLarge(format!("{name}: compression ratio")).into());
        }
    }
    match src.kind {
        SourceKind::Zip if src.is_split() => {
            let r = io::BufReader::with_capacity(1 << 20, src.split_reader()?);
            let zip = zip::ZipArchive::new(r).map_err(|_| src.missing())?;
            unpack_zip(zip, dest, budget)?;
        }
        SourceKind::Zip => {
            let r = io::BufReader::with_capacity(1 << 20, fs::File::open(&src.path)?);
            let zip = zip::ZipArchive::new(r).map_err(|e| ArchiveError::Invalid(e.to_string()))?;
            unpack_zip(zip, dest, budget)?;
        }
        SourceKind::SevenZip if src.is_split() => {
            let r = io::BufReader::with_capacity(1 << 20, src.split_reader()?);
            unpack_7z(r, dest, budget, name)?;
        }
        SourceKind::SevenZip => {
            // Buffered: the LZMA decoder reads the archive in tiny pieces; an
            // unbuffered File made extraction about 60x slower (measured).
            let r = io::BufReader::with_capacity(1 << 20, fs::File::open(&src.path)?);
            unpack_7z(r, dest, budget, name)?;
        }
        SourceKind::Rar => rar_worker::unpack(src, dest, budget)?,
        SourceKind::Folder => return Err(IntakeError::Unsupported(name.to_string())),
    }
    // Whole-archive compression ratio (7z/rar are often solid, so a
    // per-entry ratio is not available).
    let packed = src.packed()?.max(1);
    if (budget.total - before) / packed > budget.limits.max_ratio {
        return Err(ArchiveError::TooLarge(format!("{name}: compression ratio")).into());
    }
    Ok(())
}

/// Zip entries through [`Budget::write`] (limits, cancel, progress).
fn unpack_zip<R: Read + Seek>(
    mut zip: zip::ZipArchive<R>,
    dest: &Path,
    budget: &mut Budget,
) -> Result<(), IntakeError> {
    if zip.len() > budget.limits.max_entries.saturating_sub(budget.entries) {
        return Err(ArchiveError::TooLarge(format!("{} entries", zip.len())).into());
    }
    for i in 0..zip.len() {
        budget.check()?;
        let mut entry = zip
            .by_index(i)
            .map_err(|e| ArchiveError::Invalid(e.to_string()))?;
        let raw = entry
            .name()
            .map(std::borrow::Cow::into_owned)
            .map_err(|_| ArchiveError::UnsafeName("<non-UTF-8 entry name>".into()))?;
        if entry.is_symlink() {
            return Err(ArchiveError::Symlink(raw).into());
        }
        if entry.is_dir() {
            if !raw.trim_end_matches('/').is_empty() {
                let (target, _) = target_for(dest, &raw)?;
                fs::create_dir_all(target)?;
            }
            continue;
        }
        // Our own validation, on top of the zip crate's `enclosed_name`.
        let (target, rel) = target_for(dest, &raw)?;
        // The zip crate also refuses a part ending in a space; ours dropped
        // it (as Windows would) and checked the result, which is stricter.
        let trimmed_by_us = rel != raw.replace('\\', "/").trim_end_matches('/');
        if entry.enclosed_name().is_none()
            && !crate::policy::device_named_file(&rel)
            && !trimmed_by_us
        {
            return Err(ArchiveError::UnsafeName(raw).into());
        }
        let declared = entry.size();
        let compressed = entry.compressed_size().max(1);
        if declared > budget.remaining()
            || (declared > crate::deps::archive::RATIO_FLOOR
                && declared / compressed > budget.limits.max_ratio)
        {
            return Err(ArchiveError::TooLarge(format!("{raw}: {declared} bytes")).into());
        }
        budget.add_entry()?;
        budget.write(&mut entry, &target, &raw)?;
    }
    Ok(())
}

fn unpack_7z<R: Read + Seek>(
    r: R,
    dest: &Path,
    budget: &mut Budget,
    name: &str,
) -> Result<(), IntakeError> {
    use sevenz_rust2::{ArchiveReader, Password};
    let mut reader =
        ArchiveReader::new(r, Password::empty()).map_err(|e| sevenz_error(&e, name))?;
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
    result.map_err(|e| sevenz_error(&e, name))
}

/// RAR, one file or a multi-volume set (the RAR library opens the next
/// volume itself and fails when it is missing).
fn unpack_rar_here(src: &Source, dest: &Path, budget: &mut Budget) -> Result<(), IntakeError> {
    let name = src.name.as_str();
    let invalid = |e: unrar::error::UnrarError| -> IntakeError {
        if src.set.is_some() {
            src.missing()
        } else {
            ArchiveError::Invalid(e.to_string()).into()
        }
    };
    let mut open = unrar::Archive::new(&src.path)
        .open_for_processing()
        .map_err(invalid)?;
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
        let size = entry.unpacked_size;
        if size > budget.remaining() {
            return Err(ArchiveError::TooLarge(format!("{raw}: {size} bytes")).into());
        }
        if size <= budget.rar_stream_above {
            let (data, next) = header.read().map_err(invalid)?;
            budget.write(&mut data.as_slice(), &target, &raw)?;
            open = next;
            continue;
        }
        // Large entry: the library writes it to disk (never whole in
        // memory). It sets the file to its full size first, so the file's
        // size says nothing; a watcher reports the bytes this process has
        // written since (other workers' writes may count too: an estimate,
        // capped at the entry's size, corrected when the entry is done).
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let done = AtomicBool::new(false);
        let base = budget.written;
        let progress = budget.progress;
        let next = std::thread::scope(|s| {
            s.spawn(|| {
                let start = process_written();
                while !done.load(Ordering::Relaxed) {
                    if let (Some(a), Some(b)) = (start, process_written()) {
                        progress(Phase::Unpacking, base + b.saturating_sub(a).min(size));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
            });
            let r = header.extract_to(&target);
            done.store(true, Ordering::Relaxed);
            r
        })
        .map_err(invalid)?;
        let written = fs::metadata(&target)?.len();
        if written != size || written > budget.remaining() {
            let _ = fs::remove_file(&target);
            return Err(ArchiveError::TooLarge(format!("{raw}: more data than declared")).into());
        }
        budget.total += written;
        budget.written += written;
        progress(Phase::Unpacking, budget.written);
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
        let nested = Source {
            path: path.clone(),
            name: name.clone(),
            kind,
            set: None,
        };
        unpack(&nested, &tmp, budget)?;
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

/// Bytes this process has written to disk so far (OS I/O counters).
fn process_written() -> Option<u64> {
    let pid = sysinfo::get_current_pid().ok()?;
    let mut sys = sysinfo::System::new();
    sys.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[pid]),
        false,
        sysinfo::ProcessRefreshKind::nothing().with_disk_usage(),
    );
    sys.process(pid).map(|p| p.disk_usage().total_written_bytes)
}

#[cfg(test)]
mod entry_name_tests {
    use super::*;

    #[test]
    fn trailing_spaces_and_dots_of_entry_parts_are_dropped_as_windows_does() {
        let d = Path::new("x");
        assert_eq!(
            target_for(d, "v2/1 teddy /a.ytd").expect("accepted").1,
            "v2/1 teddy/a.ytd"
        );
        assert_eq!(
            target_for(d, "v2/4  bonus. /a.ytd").expect("accepted").1,
            "v2/4  bonus/a.ytd"
        );
        assert!(target_for(d, "v2/ /a.ytd").is_err());
        assert!(target_for(d, "v2/../a.ytd").is_err());
        assert!(target_for(d, "v2/ .. /a.ytd").is_err());
    }
}
