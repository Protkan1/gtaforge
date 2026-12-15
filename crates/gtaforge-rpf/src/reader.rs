//! Reading OPEN (unencrypted) RPF7 archives.
//!
//! The input is untrusted. Every count, size, offset and depth is checked
//! against the archive length and against [`Limits`] before it is used, and
//! nothing here panics on bad bytes.

use std::collections::HashMap;
use std::collections::hash_map::Entry as MapEntry;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::Path;

use flate2::read::DeflateDecoder;

use crate::error::{Error, Result, corrupt};
use crate::format::{
    self, BLOCK_SIZE, ENC_AES, ENC_NG, ENC_NONE, ENC_OPEN, ENTRY_SIZE, HEADER_SIZE, Header, MAGIC,
    RawEntry, SIZE24_MAX,
};
use crate::names;

/// Bounds applied while parsing and reading. The defaults are far above
/// anything a real archive needs and low enough that hostile input cannot
/// make us allocate gigabytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Maximum number of TOC entries, root included.
    pub max_entries: u32,
    /// Maximum name-table length in bytes.
    pub max_names_len: u32,
    /// Maximum directory depth inside one archive.
    pub max_dir_depth: u32,
    /// Maximum depth of archives inside archives (the outermost is 0).
    pub max_nesting: u32,
    /// Maximum size of one entry after decompression.
    pub max_entry_size: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: 1 << 20,
            max_names_len: 64 << 20,
            max_dir_depth: 64,
            max_nesting: 8,
            max_entry_size: 2 << 30,
        }
    }
}

/// Index of an entry in the archive's TOC. The root is `EntryId(0)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntryId(pub u32);

/// A parsed TOC entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The entry's own name (empty for the root).
    pub name: String,
    /// Full path from the root, `/`-separated (empty for the root).
    pub path: String,
    pub kind: EntryKind,
}

/// What an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Directory {
        first: u32,
        count: u32,
    },
    Binary {
        offset_blocks: u32,
        /// Bytes stored in the archive: the deflated size, or `size` when
        /// stored without compression.
        stored_size: u32,
        /// Size after decompression.
        size: u32,
        compressed: bool,
        encrypted: bool,
    },
    Resource {
        offset_blocks: u32,
        /// Size of the resource as stored, RSC7 header included.
        size: u32,
        system_flags: u32,
        graphics_flags: u32,
    },
}

impl EntryKind {
    pub fn is_dir(&self) -> bool {
        matches!(self, Self::Directory { .. })
    }

    /// Size of the bytes [`Archive::read`] returns (0 for directories).
    pub fn size(&self) -> u64 {
        match *self {
            Self::Directory { .. } => 0,
            Self::Binary { size, .. } | Self::Resource { size, .. } => u64::from(size),
        }
    }
}

/// An open archive over any `Read + Seek` source.
#[derive(Debug)]
pub struct Archive<R> {
    src: R,
    /// Where the archive starts inside `src` (non-zero for nested archives
    /// that are read in place).
    base: u64,
    len: u64,
    entries: Vec<Entry>,
    by_path: HashMap<String, u32>,
    limits: Limits,
    nesting: u32,
}

/// `Read + Seek` as one object-safe trait, so nested archives of any depth
/// share one type.
pub trait ReadSeek: Read + Seek {}
impl<T: Read + Seek + ?Sized> ReadSeek for T {}

/// Source of a nested archive: either the parent's stream (stored nested
/// archives are read in place) or an in-memory buffer (compressed ones).
/// It is the same type at every nesting depth, so code can recurse.
pub enum NestedSource<'a> {
    Parent(&'a mut dyn ReadSeek),
    Memory(Cursor<Vec<u8>>),
}

impl std::fmt::Debug for NestedSource<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parent(_) => f.write_str("NestedSource::Parent"),
            Self::Memory(c) => write!(f, "NestedSource::Memory({} bytes)", c.get_ref().len()),
        }
    }
}

impl Read for NestedSource<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Parent(r) => r.read(buf),
            Self::Memory(c) => c.read(buf),
        }
    }
}

impl Seek for NestedSource<'_> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            Self::Parent(r) => r.seek(pos),
            Self::Memory(c) => c.seek(pos),
        }
    }
}

impl Archive<Cursor<Vec<u8>>> {
    /// Opens an archive held in memory.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        Self::open(Cursor::new(bytes))
    }
}

impl<R: Read + Seek> Archive<R> {
    /// Opens an archive with default [`Limits`].
    pub fn open(src: R) -> Result<Self> {
        Self::open_with_limits(src, Limits::default())
    }

    pub fn open_with_limits(mut src: R, limits: Limits) -> Result<Self> {
        let len = src.seek(SeekFrom::End(0))?;
        Self::parse(src, 0, len, limits, 0)
    }

    fn parse(mut src: R, base: u64, len: u64, limits: Limits, nesting: u32) -> Result<Self> {
        if len < HEADER_SIZE as u64 {
            return Err(Error::Truncated("header"));
        }
        let mut hb = [0u8; HEADER_SIZE];
        read_at(&mut src, base, 0, &mut hb, "header")?;
        let header = Header::decode(&hb);
        if header.magic != MAGIC {
            return Err(Error::NotRpf7 {
                magic: header.magic,
            });
        }
        match header.encryption {
            ENC_NONE | ENC_OPEN => {}
            ENC_AES | ENC_NG => {
                return Err(Error::Encrypted {
                    tag: header.encryption,
                });
            }
            tag => return Err(Error::UnknownEncryption { tag }),
        }
        if header.entry_count == 0 {
            return Err(corrupt("no root entry"));
        }
        if header.entry_count > limits.max_entries {
            return Err(Error::LimitExceeded(format!(
                "{} entries",
                header.entry_count
            )));
        }
        if header.names_len > limits.max_names_len {
            return Err(Error::LimitExceeded(format!(
                "name table of {} bytes",
                header.names_len
            )));
        }
        let toc_len = u64::from(header.entry_count) * ENTRY_SIZE as u64;
        let meta_end = HEADER_SIZE as u64 + toc_len + u64::from(header.names_len);
        if meta_end > len {
            return Err(Error::Truncated("entry table or name table"));
        }
        // Both fit in memory: bounded by the limits above.
        let mut meta = vec![0u8; usize::try_from(meta_end - HEADER_SIZE as u64).map_err(too_big)?];
        read_at(&mut src, base, HEADER_SIZE as u64, &mut meta, "entry table")?;
        let (toc, name_table) = meta.split_at(usize::try_from(toc_len).map_err(too_big)?);

        let raw: Vec<RawEntry> = toc
            .as_chunks::<ENTRY_SIZE>()
            .0
            .iter()
            .map(RawEntry::decode)
            .collect();

        let mut entries: Vec<Option<Entry>> = vec![None; raw.len()];
        let mut by_path = HashMap::new();
        let shift = u32::from(header.name_shift);

        let RawEntry::Directory { first, count, .. } = raw[0] else {
            return Err(corrupt("root entry is not a directory"));
        };
        entries[0] = Some(Entry {
            name: String::new(),
            path: String::new(),
            kind: EntryKind::Directory { first, count },
        });
        by_path.insert(String::new(), 0);

        // Breadth-first walk from the root. Each entry may be reached once,
        // which rules out cycles and bounds the work by the entry count.
        let mut queue = std::collections::VecDeque::from([(0u32, 0u32)]);
        while let Some((dir, depth)) = queue.pop_front() {
            let Some(EntryKind::Directory { first, count }) =
                entries[dir as usize].as_ref().map(|e| e.kind)
            else {
                continue;
            };
            let end = u64::from(first) + u64::from(count);
            if end > raw.len() as u64 {
                return Err(corrupt(format!("directory {dir} children out of range")));
            }
            if count > 0 && depth + 1 > limits.max_dir_depth {
                return Err(Error::LimitExceeded("directory depth".into()));
            }
            let parent_path = entries[dir as usize]
                .as_ref()
                .map(|e| e.path.clone())
                .unwrap_or_default();
            for child in first..first.saturating_add(count) {
                let ci = child as usize;
                if child == 0 || entries[ci].is_some() {
                    return Err(corrupt(format!("entry {child} is referenced twice")));
                }
                let r = raw[ci];
                let name_offset = match r {
                    RawEntry::Directory { name_offset, .. } => name_offset,
                    RawEntry::Binary { name_offset, .. }
                    | RawEntry::Resource { name_offset, .. } => u32::from(name_offset),
                };
                let name = read_name(name_table, name_offset, shift)?;
                names::validate(&name).map_err(|e| corrupt(format!("entry {child}: {e}")))?;
                let path = if parent_path.is_empty() {
                    name.clone()
                } else {
                    format!("{parent_path}/{name}")
                };
                let kind =
                    check_kind(&mut src, base, len, meta_end, r, &limits).map_err(|e| match e {
                        Error::Corrupt(m) => corrupt(format!("{path}: {m}")),
                        other => other,
                    })?;
                match by_path.entry(path.to_ascii_lowercase()) {
                    MapEntry::Occupied(_) => return Err(corrupt(format!("duplicate path {path}"))),
                    MapEntry::Vacant(v) => {
                        v.insert(child);
                    }
                }
                if kind.is_dir() {
                    queue.push_back((child, depth + 1));
                }
                entries[ci] = Some(Entry { name, path, kind });
            }
        }

        // Unreachable entries are ignored; they cannot be listed or read.
        let entries = entries
            .into_iter()
            .map(|e| {
                e.unwrap_or(Entry {
                    name: String::new(),
                    path: String::new(),
                    kind: EntryKind::Directory { first: 0, count: 0 },
                })
            })
            .collect();
        Ok(Self {
            src,
            base,
            len,
            entries,
            by_path,
            limits,
            nesting,
        })
    }

    /// Size of the archive in bytes.
    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.entries.len() <= 1
    }

    /// The root entry.
    pub fn root(&self) -> EntryId {
        EntryId(0)
    }

    /// Looks an entry up by path. Separators may be `/` or `\`; the match is
    /// ASCII case-insensitive.
    pub fn find(&self, path: &str) -> Option<EntryId> {
        let key = path
            .split(['/', '\\'])
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("/")
            .to_ascii_lowercase();
        self.by_path.get(&key).copied().map(EntryId)
    }

    pub fn entry(&self, id: EntryId) -> Option<&Entry> {
        self.entries.get(id.0 as usize)
    }

    /// Direct children of a directory, in TOC order.
    pub fn children(&self, id: EntryId) -> Vec<EntryId> {
        match self.entry(id).map(|e| e.kind) {
            Some(EntryKind::Directory { first, count }) => {
                (first..first.saturating_add(count)).map(EntryId).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Every reachable entry except the root, depth-first in path order.
    pub fn list(&self) -> Vec<(EntryId, &Entry)> {
        let mut out = Vec::new();
        let mut stack = vec![self.root()];
        while let Some(dir) = stack.pop() {
            let kids = self.children(dir);
            for &k in kids.iter().rev() {
                if self.entry(k).is_some_and(|e| e.kind.is_dir()) {
                    stack.push(k);
                }
            }
            for k in kids {
                if let Some(e) = self.entry(k) {
                    out.push((k, e));
                }
            }
        }
        out.sort_by(|a, b| {
            a.1.path
                .to_ascii_lowercase()
                .cmp(&b.1.path.to_ascii_lowercase())
        });
        out
    }

    /// Reads a file entry. Binary entries are decompressed; resources are
    /// returned as stored, RSC7 header included, which is the same layout
    /// as a loose `.ytd`/`.yft` file [S4]; a resource of 16 MiB or more
    /// gets the header bytes that hold its size back (A19).
    pub fn read(&mut self, id: EntryId) -> Result<Vec<u8>> {
        let entry = self
            .entry(id)
            .ok_or_else(|| Error::NotFound(format!("#{}", id.0)))?
            .clone();
        match entry.kind {
            EntryKind::Directory { .. } => Err(Error::NotAFile(entry.path)),
            EntryKind::Resource {
                offset_blocks,
                size,
                graphics_flags,
                ..
            } => {
                let mut data = self.read_stored(offset_blocks, size, &entry.path)?;
                // A large resource keeps its size in header bytes (A19).
                if size >= SIZE24_MAX {
                    format::restore_large_header(&mut data, graphics_flags);
                }
                Ok(data)
            }
            EntryKind::Binary {
                encrypted: true, ..
            } => Err(Error::EntryEncrypted(entry.path)),
            EntryKind::Binary {
                offset_blocks,
                stored_size,
                size,
                compressed,
                ..
            } => {
                if u64::from(size) > self.limits.max_entry_size {
                    return Err(Error::LimitExceeded(format!(
                        "{} is {size} bytes",
                        entry.path
                    )));
                }
                let stored = self.read_stored(offset_blocks, stored_size, &entry.path)?;
                if !compressed {
                    return Ok(stored);
                }
                inflate(&stored, size).map_err(|e| match e {
                    Error::Corrupt(m) => corrupt(format!("{}: {m}", entry.path)),
                    other => other,
                })
            }
        }
    }

    /// Reads a file entry by path.
    pub fn read_path(&mut self, path: &str) -> Result<Vec<u8>> {
        let id = self
            .find(path)
            .ok_or_else(|| Error::NotFound(path.to_string()))?;
        self.read(id)
    }

    fn read_stored(&mut self, offset_blocks: u32, size: u32, path: &str) -> Result<Vec<u8>> {
        if u64::from(size) > self.limits.max_entry_size {
            return Err(Error::LimitExceeded(format!("{path} is {size} bytes")));
        }
        // In range: checked against the archive length when parsing.
        let mut buf = vec![0u8; size as usize];
        read_at(
            &mut self.src,
            self.base,
            u64::from(offset_blocks) * BLOCK_SIZE,
            &mut buf,
            "entry data",
        )?;
        Ok(buf)
    }

    /// Opens a binary entry that is itself an RPF7 archive. Stored entries are
    /// read in place; compressed ones are inflated into memory first.
    pub fn open_nested(&mut self, id: EntryId) -> Result<Archive<NestedSource<'_>>> {
        if self.nesting + 1 > self.limits.max_nesting {
            return Err(Error::LimitExceeded("archive nesting depth".into()));
        }
        let entry = self
            .entry(id)
            .ok_or_else(|| Error::NotFound(format!("#{}", id.0)))?
            .clone();
        let EntryKind::Binary {
            offset_blocks,
            size,
            compressed,
            encrypted,
            ..
        } = entry.kind
        else {
            return Err(Error::NotAFile(entry.path));
        };
        if encrypted {
            return Err(Error::EntryEncrypted(entry.path));
        }
        let limits = self.limits;
        let nesting = self.nesting + 1;
        if compressed {
            let bytes = self.read(id)?;
            let len = bytes.len() as u64;
            return Archive::parse(
                NestedSource::Memory(Cursor::new(bytes)),
                0,
                len,
                limits,
                nesting,
            );
        }
        let base = self.base + u64::from(offset_blocks) * BLOCK_SIZE;
        Archive::parse(
            NestedSource::Parent(&mut self.src),
            base,
            u64::from(size),
            limits,
            nesting,
        )
    }

    /// Opens a nested archive by path.
    pub fn open_nested_path(&mut self, path: &str) -> Result<Archive<NestedSource<'_>>> {
        let id = self
            .find(path)
            .ok_or_else(|| Error::NotFound(path.to_string()))?;
        self.open_nested(id)
    }

    /// Extracts every file into `dest`, recreating the directory tree. Nested
    /// archives are written as `.rpf` files, not expanded. Names that are not
    /// valid Windows file names are refused before anything is written.
    ///
    /// `dest` must be a staging folder: game-folder writes go through the
    /// journal in `gtaforge-core`, never through this function.
    pub fn extract_all(&mut self, dest: &Path) -> Result<()> {
        let items: Vec<(EntryId, String, bool)> = self
            .list()
            .into_iter()
            .map(|(id, e)| (id, e.path.clone(), e.kind.is_dir()))
            .collect();
        for (_, path, _) in &items {
            for part in path.split('/') {
                names::validate_for_windows(part)?;
            }
        }
        std::fs::create_dir_all(dest)?;
        for (id, path, is_dir) in items {
            let target = path.split('/').fold(dest.to_path_buf(), |p, s| p.join(s));
            if is_dir {
                std::fs::create_dir_all(&target)?;
            } else {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let data = self.read(id)?;
                std::fs::write(&target, data)?;
            }
        }
        Ok(())
    }
}

/// Checks one file or directory entry against the archive and converts it.
fn check_kind<R: Read + Seek>(
    src: &mut R,
    base: u64,
    len: u64,
    meta_end: u64,
    r: RawEntry,
    limits: &Limits,
) -> Result<EntryKind> {
    let check_range = |offset_blocks: u32, size: u32| -> Result<()> {
        if size == 0 {
            return Ok(());
        }
        let start = u64::from(offset_blocks) * BLOCK_SIZE;
        if start < meta_end {
            return Err(corrupt("data overlaps the entry table"));
        }
        if start + u64::from(size) > len {
            return Err(corrupt("data runs past the end of the archive"));
        }
        Ok(())
    };
    match r {
        RawEntry::Directory { first, count, .. } => Ok(EntryKind::Directory { first, count }),
        RawEntry::Binary {
            compressed_size,
            offset_blocks,
            size,
            encrypted,
            ..
        } => {
            let encrypted = match encrypted {
                0 => false,
                1 => true,
                v => return Err(corrupt(format!("bad encryption flag {v}"))),
            };
            let compressed = compressed_size != 0;
            let stored_size = if compressed { compressed_size } else { size };
            check_range(offset_blocks, stored_size)?;
            if compressed && u64::from(size) > limits.max_entry_size {
                return Err(Error::LimitExceeded(format!("entry of {size} bytes")));
            }
            Ok(EntryKind::Binary {
                offset_blocks,
                stored_size,
                size,
                compressed,
                encrypted,
            })
        }
        RawEntry::Resource {
            size,
            offset_blocks,
            system_flags,
            graphics_flags,
            ..
        } => {
            let size = if size == SIZE24_MAX {
                check_range(offset_blocks, 16)?;
                let mut b = [0u8; 16];
                read_at(
                    src,
                    base,
                    u64::from(offset_blocks) * BLOCK_SIZE,
                    &mut b,
                    "resource header",
                )?;
                format::large_resource_size(&b)
            } else {
                size
            };
            check_range(offset_blocks, size)?;
            Ok(EntryKind::Resource {
                offset_blocks,
                size,
                system_flags,
                graphics_flags,
            })
        }
    }
}

/// Reads a NUL-terminated UTF-8 name at `offset << shift` [S3].
fn read_name(table: &[u8], offset: u32, shift: u32) -> Result<String> {
    let at = u64::from(offset) << shift;
    let at = usize::try_from(at).map_err(too_big)?;
    let rest = table
        .get(at..)
        .filter(|r| !r.is_empty())
        .ok_or_else(|| corrupt("name offset out of range"))?;
    let end = rest
        .iter()
        .position(|&b| b == 0)
        .ok_or_else(|| corrupt("name is not terminated"))?;
    String::from_utf8(rest[..end].to_vec()).map_err(|_| corrupt("name is not valid UTF-8"))
}

/// Inflates raw DEFLATE data (no zlib header) [S3] to exactly `size` bytes.
fn inflate(data: &[u8], size: u32) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity((size as usize).min(64 << 20));
    let mut dec = DeflateDecoder::new(data).take(u64::from(size) + 1);
    dec.read_to_end(&mut out)
        .map_err(|e| corrupt(format!("deflate: {e}")))?;
    if out.len() != size as usize {
        return Err(corrupt(format!(
            "inflated to {} bytes, expected {size}",
            out.len()
        )));
    }
    Ok(out)
}

fn read_at<R: Read + Seek>(
    src: &mut R,
    base: u64,
    offset: u64,
    buf: &mut [u8],
    what: &'static str,
) -> Result<()> {
    src.seek(SeekFrom::Start(base + offset))?;
    src.read_exact(buf).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            Error::Truncated(what)
        } else {
            Error::Io(e)
        }
    })
}

fn too_big<E>(_: E) -> Error {
    Error::LimitExceeded("size does not fit in memory".into())
}
