//! RAR archives through `rar-reader`, a Rust port of libarchive's RAR 4 and
//! RAR 5 readers (BSD-2, no `unsafe`; release-blockers 41). It verifies the
//! checksum of every file it unpacks.
//!
//! What is added here:
//! - entry names go through the same check as every other archive, and links
//!   that point outside the archive are refused;
//! - an archive or volume that stops before its closing block is refused:
//!   the reader accepts a file cut off exactly between two entries, which
//!   would silently leave files out ([`closing_block`]);
//! - everything that can be known from the headers (passwords, unreadable
//!   kinds, links, names) is refused before the first file is written.

use std::fs;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use rar_reader::{
    Archive, Entry, EntryKind, Error, Format, HostOs, LimitKind, Method, Unsupported,
};

use super::{
    ArchiveError, Budget, FILE_ATTRIBUTE_REPARSE_POINT, IntakeError, Phase, Source, target_for,
};
use crate::multipart;

type Reader = BufReader<fs::File>;

/// Memory one archive may ask for: a 1 GiB dictionary, the largest one
/// WinRAR offers for ordinary use. Pages are only touched as it fills.
const MAX_MEMORY: u64 = (1 << 30) + (64 << 20);

fn open_file(p: &Path) -> io::Result<Reader> {
    Ok(BufReader::with_capacity(1 << 20, fs::File::open(p)?))
}

/// The file name of volume `i` (0-based) of `src`.
fn volume_name(src: &Source, i: u32) -> String {
    if let Some(set) = &src.set {
        return set.part_name(i as usize);
    }
    rar_reader::volume_path(&src.path, i)
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| src.name.clone())
}

fn unreadable(src: &Source, why: &str) -> IntakeError {
    IntakeError::Unreadable {
        name: src.name.clone(),
        why: why.to_string(),
    }
}

/// `entry`: the entry being read, if any (its volumes are the suspects).
fn error(src: &Source, e: Error, entry: Option<&Entry>) -> IntakeError {
    match e {
        Error::Io(e) | Error::Output(e) => IntakeError::Io(e),
        Error::NotRar => ArchiveError::Invalid(format!("{}: not a RAR archive", src.name)).into(),
        Error::MissingVolume(n) | Error::WrongVolume { expected: n, .. } => {
            IntakeError::MissingPart(volume_name(src, n))
        }
        Error::NotFirstVolume => IntakeError::MissingPart(
            multipart::first_name(&src.path).unwrap_or_else(|| src.name.clone()),
        ),
        Error::Unsupported(Unsupported::EncryptedData | Unsupported::EncryptedHeaders) => {
            IntakeError::Encrypted(src.name.clone())
        }
        Error::Limit(LimitKind::Memory) => unreadable(src, "its dictionary is too large"),
        Error::Limit(k) => ArchiveError::TooLarge(format!("{}: {k}", src.name)).into(),
        Error::Unsupported(u) => unreadable(src, &u.to_string()),
        // Corrupt, Truncated, ChecksumMismatch, and anything added later.
        _ => damaged(src, entry),
    }
}

/// Damaged data: in a set, the part (or parts) it is in.
fn damaged(src: &Source, entry: Option<&Entry>) -> IntakeError {
    let Some(set) = &src.set else {
        return IntakeError::Damaged(src.name.clone());
    };
    let (a, b) = match entry {
        Some(e) => (e.first_volume, e.last_volume),
        // Headers: the first part without a proper end, else the first one.
        None => {
            let bad = set.parts.iter().position(|p| {
                !matches!(
                    open_file(p).and_then(|mut r| closing_block(&mut r)),
                    Ok(Some(_))
                )
            });
            let i = u32::try_from(bad.unwrap_or(0)).unwrap_or(0);
            (i, i)
        }
    };
    IntakeError::MissingPart(if a == b {
        volume_name(src, a)
    } else {
        format!("{} – {}", volume_name(src, a), volume_name(src, b))
    })
}

/// Looks for the closing block of one RAR file by walking its block headers:
/// `None` when the file ends without one (cut off), otherwise whether it
/// says that another volume follows.
///
/// Block layout: RARLAB's public RAR 5.0 format note, and the RAR 4 layout
/// as in `rar-reader` (from libarchive, BSD-2). The meaning of flag 1 of the
/// RAR 4 closing block was seen in libarchive's three multi-volume test sets
/// (19 files): set in every volume but the last.
fn closing_block<R: Read + Seek>(r: &mut R) -> io::Result<Option<bool>> {
    let len = r.seek(SeekFrom::End(0))?;
    let mut head = [0u8; 8];
    r.seek(SeekFrom::Start(0))?;
    let n = super::read_up_to(r, &mut head)?;
    let rar5 = head[..n] == *b"Rar!\x1A\x07\x01\x00";
    let mut pos: u64 = if rar5 { 8 } else { 7 };
    while pos < len {
        r.seek(SeekFrom::Start(pos))?;
        let mut b = [0u8; 48];
        let n = super::read_up_to(r, &mut b)?;
        let b = &b[..n];
        let next = if rar5 {
            // CRC-32, then: size, type, flags, [extra size], [data size], …
            let mut at = 4;
            let Some(size) = vint(b, &mut at) else {
                return Ok(None);
            };
            let start = at as u64;
            let (Some(kind), Some(flags)) = (vint(b, &mut at), vint(b, &mut at)) else {
                return Ok(None);
            };
            if flags & 1 != 0 && vint(b, &mut at).is_none() {
                return Ok(None);
            }
            let data = if flags & 2 != 0 {
                vint(b, &mut at)
            } else {
                Some(0)
            };
            if kind == 5 {
                return Ok(Some(vint(b, &mut at).unwrap_or(0) & 1 != 0));
            }
            data.and_then(|d| pos.checked_add(start)?.checked_add(size)?.checked_add(d))
        } else {
            // CRC-16, type, flags, size, then the size of the data if any.
            if b.len() < 7 {
                return Ok(None);
            }
            let le16 = |i: usize| u64::from(u16::from_le_bytes([b[i], b[i + 1]]));
            let le32 = |i: usize| {
                b.get(i..i + 4).map_or(0, |x| {
                    u64::from(u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
                })
            };
            let (kind, flags, size) = (b[2], le16(3), le16(5));
            if kind == 0x7b {
                return Ok(Some(flags & 1 != 0));
            }
            let file = matches!(kind, 0x74 | 0x7a);
            let mut data = if file || flags & 0x8000 != 0 {
                le32(7)
            } else {
                0
            };
            if file && flags & 0x100 != 0 {
                data |= le32(32) << 32;
            }
            pos.checked_add(size).and_then(|p| p.checked_add(data))
        };
        match next {
            Some(p) if p > pos => pos = p,
            _ => return Ok(None),
        }
    }
    Ok(None)
}

/// RAR 5's variable-length number: 7 bits a byte, low first.
fn vint(b: &[u8], at: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let x = *b.get(*at)?;
        *at += 1;
        v |= u64::from(x & 0x7f) << shift;
        if x & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Opens the archive (all volumes) and refuses what can be known to fail.
fn open(src: &Source) -> Result<Archive<Reader>, IntakeError> {
    let mut limits = rar_reader::Limits::default();
    limits.max_memory = MAX_MEMORY;
    // Sizes are checked against the import's own budget.
    limits.max_entry_size = u64::MAX;
    limits.max_total_size = u64::MAX;
    let path_of = |i: u32| match &src.set {
        Some(set) => set.parts.get(i as usize).cloned(),
        None => rar_reader::volume_path(&src.path, i).filter(|p| p.is_file()),
    };
    let archive = Archive::with_volumes(
        open_file(&src.path)?,
        |i| path_of(i).map(|p| open_file(&p)).transpose(),
        limits,
    )
    .map_err(|e| error(src, e, None))?;

    let volumes = u32::try_from(archive.volume_count()).unwrap_or(u32::MAX);
    for i in 0..volumes {
        let end = path_of(i)
            .map(|p| open_file(&p).and_then(|mut r| closing_block(&mut r)))
            .transpose()?
            .flatten();
        match end {
            Some(true) if i + 1 == volumes => {
                return Err(IntakeError::MissingPart(volume_name(src, volumes)));
            }
            Some(_) => {}
            None if src.set.is_some() => {
                return Err(IntakeError::MissingPart(volume_name(src, i)));
            }
            None => return Err(IntakeError::Damaged(src.name.clone())),
        }
    }

    for (i, e) in archive.entries().iter().enumerate() {
        if e.encrypted {
            return Err(IntakeError::Encrypted(src.name.clone()));
        }
        let reparse = matches!(e.host_os, HostOs::Windows | HostOs::MsDos)
            && e.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
        let link = match &e.kind {
            EntryKind::File | EntryKind::Directory => false,
            // The data of another file of this archive, stored once.
            EntryKind::FileCopy { .. } | EntryKind::Hardlink { .. } => false,
            _ => true,
        };
        if reparse || link {
            return Err(ArchiveError::Symlink(e.name.clone()).into());
        }
        if e.name_encoding == rar_reader::NameEncoding::Lossy {
            return Err(unreadable(src, "a file name that cannot be read"));
        }
        if e.file_version.is_some() {
            return Err(unreadable(src, "old versions of files"));
        }
        if archive.format() == Format::Rar4 && e.is_file() && e.method != Method::Store {
            if e.solid {
                return Err(unreadable(src, "a RAR 4 solid archive"));
            }
            if e.unpack_version < 29 {
                return Err(unreadable(src, "an old RAR compression"));
            }
        }
        if !e.is_dir() {
            data_of(&archive, i).ok_or_else(|| damaged(src, None))?;
        }
    }
    Ok(archive)
}

/// The entry that holds the data of entry `i`: itself, or for a file stored
/// as a reference, the earlier entry it names. Only looked up inside the
/// archive, never on disk.
fn data_of(archive: &Archive<Reader>, i: usize) -> Option<usize> {
    let entries = archive.entries();
    let same = |a: &str, b: &str| a.replace('\\', "/") == b.replace('\\', "/");
    let mut at = i;
    loop {
        match &entries.get(at)?.kind {
            EntryKind::File => return Some(at),
            EntryKind::FileCopy { target } | EntryKind::Hardlink { target } => {
                let target = std::str::from_utf8(target).ok()?;
                at = entries[..at].iter().rposition(|e| same(&e.name, target))?;
            }
            _ => return None,
        }
    }
}

/// Total size and number of the files, without unpacking.
pub(super) fn listing_here(src: &Source) -> Result<(u64, usize), IntakeError> {
    let archive = open(src)?;
    let (mut sum, mut n) = (0u64, 0usize);
    for i in 0..archive.entries().len() {
        if let Some(d) = data_of(&archive, i) {
            sum = sum.saturating_add(archive.entries()[d].size);
            n += 1;
        }
    }
    Ok((sum, n))
}

/// Writes one file, reports the bytes and stops on cancel.
struct Out<'a> {
    file: io::BufWriter<fs::File>,
    written: u64,
    base: u64,
    cancel: &'a AtomicBool,
    progress: &'a (dyn Fn(Phase, u64) + Sync),
}

impl Write for Out<'_> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("cancelled"));
        }
        self.file.write_all(b)?;
        self.written += b.len() as u64;
        (self.progress)(Phase::Unpacking, self.base + self.written);
        Ok(b.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Unpacks everything into `dest`, one file or a multi-volume set.
pub(super) fn unpack_here(
    src: &Source,
    dest: &Path,
    budget: &mut Budget,
) -> Result<(), IntakeError> {
    let mut archive = open(src)?;
    // Names first, so that a bad one is found before anything is written.
    let mut targets = Vec::with_capacity(archive.entries().len());
    for e in archive.entries() {
        targets.push(target_for(dest, &e.name)?.0);
    }
    for (i, target) in targets.iter().enumerate() {
        budget.check()?;
        let Some(from) = data_of(&archive, i) else {
            fs::create_dir_all(target)?;
            continue;
        };
        budget.add_entry()?;
        let entry = archive.entries()[from].clone();
        if entry.size > budget.remaining() {
            return Err(
                ArchiveError::TooLarge(format!("{}: {} bytes", entry.name, entry.size)).into(),
            );
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = Out {
            file: io::BufWriter::with_capacity(1 << 20, fs::File::create(target)?),
            written: 0,
            base: budget.written,
            cancel: budget.cancel,
            progress: budget.progress,
        };
        let done = archive
            .extract(from, &mut out)
            .and_then(|_| out.flush().map_err(Error::Output));
        let written = out.written;
        drop(out);
        if let Err(e) = done {
            // Never leave a half-written or unverified file behind.
            let _ = fs::remove_file(target);
            budget.check()?;
            return Err(error(src, e, Some(&entry)));
        }
        budget.total += written;
        budget.written += written;
    }
    Ok(())
}
