//! Building OPEN (unencrypted) RPF7 archives.
//!
//! Layout written (see `docs/rpf-format.md`, "What our writer produces"):
//! header, TOC, name table padded to 16 bytes [A15], zero padding up to the
//! next 512-byte block, then each file's data starting on a block boundary
//! and padded to one [S2][S3][A15]. Entries are laid out breadth-first: the
//! root is entry 0 and each directory's children form one contiguous run,
//! sorted by lower-cased name [A16]. Output is deterministic.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use flate2::Compression as Level;
use flate2::write::DeflateEncoder;

use crate::error::{Error, Result};
use crate::format;
use crate::format::{
    BLOCK_SIZE, ENC_OPEN, ENTRY_SIZE, HEADER_SIZE, Header, MAGIC, NAMES_LEN_MASK, OFFSET_SENTINEL,
    RSC7_HEADER_SIZE, RSC7_MAGIC, RawEntry, SIZE24_MAX, le32,
};
use crate::names;

/// How binary entries are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Compression {
    /// Store every binary entry as-is. The default [A18].
    #[default]
    None,
    /// Raw DEFLATE [S3], kept only when it makes the entry smaller. Nested
    /// archives and resources are never recompressed.
    Deflate,
}

/// Where a file's bytes come from.
#[derive(Debug, Clone)]
pub enum FileSource {
    Bytes(Vec<u8>),
    /// Read when the archive is written.
    Path(PathBuf),
}

#[derive(Debug, Clone)]
enum Node {
    Dir(Dir),
    File(FileSource),
    Nested(Builder),
}

#[derive(Debug, Clone, Default)]
struct Dir {
    /// Keyed by lower-cased name; the value keeps the original spelling.
    children: BTreeMap<String, (String, Node)>,
}

/// Collects a tree of directories, files and nested archives and writes it as
/// an RPF7 archive with the OPEN encryption tag.
#[derive(Debug, Clone, Default)]
pub struct Builder {
    root: Dir,
    compression: Compression,
}

/// How deep [`Builder::from_dir`] follows a folder tree.
const MAX_WALK_DEPTH: u32 = 64;

impl Builder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_compression(mut self, compression: Compression) -> Self {
        self.compression = compression;
        self
    }

    /// Adds a file from memory. Data that starts with an `RSC7` header is
    /// stored as a resource entry [S3][S4].
    pub fn add_file(&mut self, path: &str, data: Vec<u8>) -> Result<()> {
        self.insert(path, Node::File(FileSource::Bytes(data)))
    }

    /// Adds a file that is read from disk when the archive is written.
    pub fn add_file_from_path(&mut self, path: &str, source: impl Into<PathBuf>) -> Result<()> {
        self.insert(path, Node::File(FileSource::Path(source.into())))
    }

    /// Adds an (empty) directory and any missing parents.
    pub fn add_dir(&mut self, path: &str) -> Result<()> {
        let parts = split(path)?;
        self.dir_mut(&parts).map(|_| ())
    }

    /// Adds a nested archive, written as an uncompressed binary entry [A16].
    pub fn add_nested(&mut self, path: &str, archive: Builder) -> Result<()> {
        self.insert(path, Node::Nested(archive))
    }

    /// Builds from a folder tree. A sub-folder whose name ends in `.rpf`
    /// becomes a nested archive (e.g. `x64/levels/gta5/vehicles.rpf/`), so a
    /// staged add-on pack maps directly onto `dlc.rpf`. Symlinks are refused.
    pub fn from_dir(dir: &Path, compression: Compression) -> Result<Self> {
        let mut b = Self::new().with_compression(compression);
        b.walk(dir, &mut Vec::new(), 0)?;
        Ok(b)
    }

    fn walk(&mut self, dir: &Path, prefix: &mut Vec<String>, depth: u32) -> Result<()> {
        if depth > MAX_WALK_DEPTH {
            return Err(Error::Build(format!(
                "folder tree deeper than {MAX_WALK_DEPTH}"
            )));
        }
        let mut items: Vec<_> = fs::read_dir(dir)?.collect::<std::io::Result<_>>()?;
        items.sort_by_key(|e| e.file_name());
        for item in items {
            let name = item
                .file_name()
                .into_string()
                .map_err(|n| Error::InvalidName(format!("{n:?}: not UTF-8")))?;
            let meta = fs::symlink_metadata(item.path())?;
            prefix.push(name.clone());
            let path = prefix.join("/");
            if meta.file_type().is_symlink() {
                return Err(Error::Build(format!("{path}: symlinks are not followed")));
            } else if meta.is_dir() && name.to_ascii_lowercase().ends_with(".rpf") {
                let mut nested = Self::new().with_compression(self.compression);
                nested.walk(&item.path(), &mut Vec::new(), depth + 1)?;
                self.add_nested(&path, nested)?;
            } else if meta.is_dir() {
                self.add_dir(&path)?;
                self.walk(&item.path(), prefix, depth + 1)?;
            } else {
                self.add_file_from_path(&path, item.path())?;
            }
            prefix.pop();
        }
        Ok(())
    }

    fn insert(&mut self, path: &str, node: Node) -> Result<()> {
        let mut parts = split(path)?;
        let Some(name) = parts.pop() else {
            return Err(Error::InvalidName("empty path".into()));
        };
        let dir = self.dir_mut(&parts)?;
        let key = name.to_ascii_lowercase();
        if dir.children.contains_key(&key) {
            return Err(Error::Build(format!("{path} already exists")));
        }
        dir.children.insert(key, (name, node));
        Ok(())
    }

    fn dir_mut(&mut self, parts: &[String]) -> Result<&mut Dir> {
        let mut dir = &mut self.root;
        for part in parts {
            let key = part.to_ascii_lowercase();
            let (_, node) = dir
                .children
                .entry(key)
                .or_insert_with(|| (part.clone(), Node::Dir(Dir::default())));
            dir = match node {
                Node::Dir(d) => d,
                _ => return Err(Error::Build(format!("{part} is a file, not a directory"))),
            };
        }
        Ok(dir)
    }

    /// Writes the archive at the current position of `w` and returns its
    /// length. `w` is left positioned at the end of the archive.
    pub fn write<W: Write + Seek>(&self, w: &mut W) -> Result<u64> {
        let base = w.stream_position()?;
        self.write_at(w, base)
    }

    /// Writes the archive into a new byte vector.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut c = std::io::Cursor::new(Vec::new());
        self.write(&mut c)?;
        Ok(c.into_inner())
    }

    fn write_at<W: Write + Seek>(&self, w: &mut W, base: u64) -> Result<u64> {
        let flat = self.flatten()?;
        let (names, offsets, shift) = name_table(&flat)?;
        let count =
            u32::try_from(flat.len()).map_err(|_| Error::Build("too many entries".into()))?;
        let meta_len =
            HEADER_SIZE as u64 + u64::from(count) * ENTRY_SIZE as u64 + names.len() as u64;

        // Reserve the header area; it is written last, once sizes are known.
        w.seek(SeekFrom::Start(base))?;
        let mut pos = round_up(meta_len);
        write_zeros(w, pos)?;

        let mut raw = Vec::with_capacity(flat.len());
        for (i, f) in flat.iter().enumerate() {
            let name_offset = offsets[i];
            let short = || {
                u16::try_from(name_offset).map_err(|_| Error::Build("name offset overflow".into()))
            };
            let offset_blocks = || -> Result<u32> {
                let b = pos / BLOCK_SIZE;
                u32::try_from(b)
                    .ok()
                    .filter(|&b| b < OFFSET_SENTINEL)
                    .ok_or_else(|| Error::Build("archive larger than about 4 GB".into()))
            };
            let entry = match f.node {
                FlatNode::Dir { first, count } => RawEntry::Directory {
                    name_offset,
                    first,
                    count,
                },
                FlatNode::Nested(nested) => {
                    let ob = offset_blocks()?;
                    let len = nested.write_at(w, base + pos)?;
                    let size = u32::try_from(len).map_err(|_| {
                        Error::Build(format!("{}: nested archive too large", f.path))
                    })?;
                    pos += len;
                    pos += pad(w, len)?;
                    RawEntry::Binary {
                        name_offset: short()?,
                        compressed_size: 0,
                        offset_blocks: ob,
                        size,
                        encrypted: 0,
                    }
                }
                FlatNode::File(src) => {
                    let data = match src {
                        FileSource::Bytes(b) => std::borrow::Cow::Borrowed(b.as_slice()),
                        FileSource::Path(p) => std::borrow::Cow::Owned(fs::read(p)?),
                    };
                    let ob = offset_blocks()?;
                    let (entry, stored) = self.encode_file(&f.path, &data, short()?, ob)?;
                    w.write_all(&stored)?;
                    pos += stored.len() as u64;
                    pos += pad(w, stored.len() as u64)?;
                    entry
                }
            };
            raw.push(entry);
        }

        w.seek(SeekFrom::Start(base))?;
        let header = Header {
            magic: MAGIC,
            entry_count: count,
            names_len: u32::try_from(names.len()).map_err(|_| Error::Build("name table".into()))?,
            name_shift: shift,
            encryption: ENC_OPEN,
        };
        w.write_all(&header.encode())?;
        for e in &raw {
            w.write_all(&e.encode())?;
        }
        w.write_all(&names)?;
        w.seek(SeekFrom::Start(base + pos))?;
        Ok(pos)
    }

    /// Chooses the entry kind for a file and the bytes to store.
    fn encode_file<'d>(
        &self,
        path: &str,
        data: &'d [u8],
        name_offset: u16,
        offset_blocks: u32,
    ) -> Result<(RawEntry, std::borrow::Cow<'d, [u8]>)> {
        if data.len() >= RSC7_HEADER_SIZE && le32(data, 0) == RSC7_MAGIC {
            // Resources are stored verbatim; the RPF entry repeats the flags
            // from the RSC7 header [S3][S4][S5].
            let size = u32::try_from(data.len())
                .map_err(|_| Error::Build(format!("{path}: larger than 4 GiB")))?;
            let graphics_flags = le32(data, 12);
            if size >= SIZE24_MAX {
                // A19: the size field holds the sentinel and the real size
                // goes into four header bytes, as in real archives.
                if !format::large_header_restorable(data) {
                    return Err(Error::Build(format!(
                        "{path}: resource header of a large resource cannot be stored [A19]"
                    )));
                }
                let mut stored = data.to_vec();
                format::embed_large_size(&mut stored, size);
                let entry = RawEntry::Resource {
                    name_offset,
                    size: SIZE24_MAX,
                    offset_blocks,
                    system_flags: le32(data, 8),
                    graphics_flags,
                };
                return Ok((entry, std::borrow::Cow::Owned(stored)));
            }
            let entry = RawEntry::Resource {
                name_offset,
                size,
                offset_blocks,
                system_flags: le32(data, 8),
                graphics_flags,
            };
            return Ok((entry, std::borrow::Cow::Borrowed(data)));
        }
        let size = u32::try_from(data.len())
            .map_err(|_| Error::Build(format!("{path}: larger than 4 GiB")))?;
        if self.compression == Compression::Deflate && !path.to_ascii_lowercase().ends_with(".rpf")
        {
            let mut enc = DeflateEncoder::new(Vec::new(), Level::default());
            enc.write_all(data)?;
            let packed = enc.finish()?;
            if let Ok(c) = u32::try_from(packed.len())
                && c > 0
                && c < SIZE24_MAX
                && c < size
            {
                let entry = RawEntry::Binary {
                    name_offset,
                    compressed_size: c,
                    offset_blocks,
                    size,
                    encrypted: 0,
                };
                return Ok((entry, std::borrow::Cow::Owned(packed)));
            }
        }
        let entry = RawEntry::Binary {
            name_offset,
            compressed_size: 0,
            offset_blocks,
            size,
            encrypted: 0,
        };
        Ok((entry, std::borrow::Cow::Borrowed(data)))
    }

    /// Lays the tree out breadth-first; see the module docs.
    fn flatten(&self) -> Result<Vec<Flat<'_>>> {
        let mut flat = vec![Flat {
            name: String::new(),
            path: String::new(),
            node: FlatNode::Dir { first: 0, count: 0 },
        }];
        let mut queue = VecDeque::from([(0usize, &self.root, String::new())]);
        while let Some((idx, dir, prefix)) = queue.pop_front() {
            let first =
                u32::try_from(flat.len()).map_err(|_| Error::Build("too many entries".into()))?;
            let count = u32::try_from(dir.children.len())
                .map_err(|_| Error::Build("too many entries".into()))?;
            flat[idx].node = FlatNode::Dir { first, count };
            for (name, node) in dir.children.values() {
                let path = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}/{name}")
                };
                let fnode = match node {
                    Node::Dir(d) => {
                        queue.push_back((flat.len(), d, path.clone()));
                        FlatNode::Dir { first: 0, count: 0 }
                    }
                    Node::File(s) => FlatNode::File(s),
                    Node::Nested(b) => FlatNode::Nested(b),
                };
                flat.push(Flat {
                    name: name.clone(),
                    path,
                    node: fnode,
                });
            }
        }
        Ok(flat)
    }
}

#[derive(Debug)]
struct Flat<'a> {
    name: String,
    path: String,
    node: FlatNode<'a>,
}

#[derive(Debug)]
enum FlatNode<'a> {
    Dir { first: u32, count: u32 },
    File(&'a FileSource),
    Nested(&'a Builder),
}

/// Builds the name table. The root's name is the empty string at offset 0.
/// Each name is NUL-terminated; when offsets would not fit in 16 bits, every
/// name is aligned to `1 << shift` and offsets are stored shifted [S3].
/// The table is padded to 16 bytes [A15].
fn name_table(flat: &[Flat<'_>]) -> Result<(Vec<u8>, Vec<u32>, u8)> {
    'shift: for shift in 0u8..=7 {
        let align = 1usize << shift;
        let mut buf = vec![0u8];
        let mut offsets = vec![0u32];
        for f in &flat[1..] {
            while buf.len() % align != 0 {
                buf.push(0);
            }
            let off = buf.len() >> shift;
            if off > 0xFFFF {
                continue 'shift;
            }
            offsets.push(off as u32);
            buf.extend_from_slice(f.name.as_bytes());
            buf.push(0);
        }
        while buf.len() % 16 != 0 {
            buf.push(0);
        }
        if buf.len() > NAMES_LEN_MASK as usize {
            break;
        }
        return Ok((buf, offsets, shift));
    }
    Err(Error::Build("names do not fit in the name table".into()))
}

fn split(path: &str) -> Result<Vec<String>> {
    let parts: Vec<String> = path
        .split(['/', '\\'])
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    for p in &parts {
        names::validate(p)?;
    }
    Ok(parts)
}

fn round_up(n: u64) -> u64 {
    n.div_ceil(BLOCK_SIZE) * BLOCK_SIZE
}

fn pad<W: Write>(w: &mut W, written: u64) -> Result<u64> {
    let n = round_up(written) - written;
    write_zeros(w, n)?;
    Ok(n)
}

fn write_zeros<W: Write>(w: &mut W, mut n: u64) -> Result<()> {
    const Z: [u8; 512] = [0; 512];
    while n > 0 {
        let k = n.min(Z.len() as u64) as usize;
        w.write_all(&Z[..k])?;
        n -= k as u64;
    }
    Ok(())
}
