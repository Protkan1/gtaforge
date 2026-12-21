//! Facts about a PE file (`.asi`, `.dll`) for the script handler (M3 3.1):
//! the DLLs a native file imports and, for a .NET assembly, its own name and
//! version and the assemblies it references (with versions).
//!
//! Read-only parsing of untrusted bytes; nothing is loaded or run. Sources
//! (public specifications only):
//! - Microsoft "PE Format" (headers, section table, import directory,
//!   CLR runtime header = data directory 14).
//! - ECMA-335, 6th edition, Partition II §24 (metadata root, streams,
//!   `#~` table stream, heap index sizes, coded indexes, §24.2.4 `#US`
//!   heap), §23.2 (compressed blob lengths) and §22 (table layouts up to
//!   `AssemblyRef`, 0x23).

use std::path::Path;

/// Larger files are not read (the biggest known script, a trainer, is 27 MB).
pub const MAX_PE_SIZE: u64 = 128 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum PeError {
    #[error("not a PE file")]
    NotPe,
    #[error("PE file too large ({0} bytes)")]
    TooLarge(u64),
    #[error("damaged PE file: {0}")]
    Damaged(&'static str),
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
}

/// A referenced (or the own) assembly with its four-part version.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssemblyName {
    pub name: String,
    pub version: [u16; 4],
}

impl AssemblyName {
    pub fn version_string(&self) -> String {
        let [a, b, c, d] = self.version;
        format!("{a}.{b}.{c}.{d}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DotNetFacts {
    /// The assembly's own name and version (`Assembly` table), if any.
    pub assembly: Option<AssemblyName>,
    /// `AssemblyRef` rows.
    pub references: Vec<AssemblyName>,
    /// String literals of the code (`#US` heap) that look like relative file
    /// paths (`scripts/MyMod/logo.png`), backslashes turned into `/`, in
    /// heap order, without duplicates. Used to place data files where the
    /// script opens them.
    #[serde(default)]
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeFacts {
    /// PE32+ (64-bit).
    pub pe64: bool,
    /// Imported DLL names, lower case, in file order.
    pub imports: Vec<String>,
    /// Present for .NET assemblies.
    pub dotnet: Option<DotNetFacts>,
}

impl PeFacts {
    /// Imports `name` (case-insensitive, e.g. `ScriptHookV.dll`).
    pub fn imports_dll(&self, name: &str) -> bool {
        self.imports.iter().any(|i| i.eq_ignore_ascii_case(name))
    }

    /// The referenced assembly called `name` (case-insensitive).
    pub fn reference(&self, name: &str) -> Option<&AssemblyName> {
        self.dotnet
            .as_ref()?
            .references
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(name))
    }
}

/// Reads the facts of the PE file at `path`.
pub fn read(path: &Path) -> Result<PeFacts, PeError> {
    let size = std::fs::metadata(path)?.len();
    if size > MAX_PE_SIZE {
        return Err(PeError::TooLarge(size));
    }
    parse(&std::fs::read(path)?)
}

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn u8(&self, at: usize) -> Result<u8, PeError> {
        self.0.get(at).copied().ok_or(PeError::Damaged("short"))
    }
    fn u16(&self, at: usize) -> Result<u16, PeError> {
        let b = self
            .0
            .get(at..at.checked_add(2).ok_or(PeError::Damaged("offset"))?)
            .ok_or(PeError::Damaged("short"))?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&self, at: usize) -> Result<u32, PeError> {
        let b = self
            .0
            .get(at..at.checked_add(4).ok_or(PeError::Damaged("offset"))?)
            .ok_or(PeError::Damaged("short"))?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&self, at: usize) -> Result<u64, PeError> {
        Ok(u64::from(self.u32(at)?) | (u64::from(self.u32(at + 4)?) << 32))
    }
    /// Null-terminated string at `at` (at most `max` bytes).
    fn cstr(&self, at: usize, max: usize) -> Result<String, PeError> {
        let rest = self.0.get(at..).ok_or(PeError::Damaged("string"))?;
        let end = rest
            .iter()
            .take(max)
            .position(|&b| b == 0)
            .ok_or(PeError::Damaged("string"))?;
        Ok(String::from_utf8_lossy(&rest[..end]).into_owned())
    }
}

struct Section {
    va: u32,
    vsize: u32,
    raw: u32,
    raw_size: u32,
}

struct Image<'a> {
    b: Bytes<'a>,
    sections: Vec<Section>,
    dirs: usize,
    dir_count: u32,
}

impl Image<'_> {
    fn offset(&self, rva: u32) -> Result<usize, PeError> {
        for s in &self.sections {
            let len = s.vsize.max(s.raw_size);
            if rva >= s.va && rva - s.va < len {
                let off = u64::from(s.raw) + u64::from(rva - s.va);
                if off < u64::from(s.raw) + u64::from(s.raw_size) && (off as usize) < self.b.0.len()
                {
                    return Ok(off as usize);
                }
            }
        }
        Err(PeError::Damaged("rva outside the sections"))
    }

    fn dir(&self, index: u32) -> Result<(u32, u32), PeError> {
        if index >= self.dir_count {
            return Ok((0, 0));
        }
        let at = self.dirs + index as usize * 8;
        Ok((self.b.u32(at)?, self.b.u32(at + 4)?))
    }
}

/// Parses PE bytes.
pub fn parse(data: &[u8]) -> Result<PeFacts, PeError> {
    let (img, pe64) = image(data)?;
    Ok(PeFacts {
        pe64,
        imports: imports(&img)?,
        dotnet: dotnet(&img)?,
    })
}

/// Headers and section table of a PE image; `true` for PE32+.
fn image(data: &[u8]) -> Result<(Image<'_>, bool), PeError> {
    let b = Bytes(data);
    if data.get(..2) != Some(b"MZ".as_slice()) {
        return Err(PeError::NotPe);
    }
    let pe = b.u32(0x3C).map_err(|_| PeError::NotPe)? as usize;
    if data.get(pe..pe + 4) != Some(b"PE\0\0".as_slice()) {
        return Err(PeError::NotPe);
    }
    let coff = pe + 4;
    let nsections = b.u16(coff + 2)? as usize;
    let opt_size = b.u16(coff + 16)? as usize;
    let opt = coff + 20;
    let (pe64, dirs, count_at) = match b.u16(opt)? {
        0x10B => (false, opt + 96, opt + 92),
        0x20B => (true, opt + 112, opt + 108),
        _ => return Err(PeError::NotPe),
    };
    let dir_count = b.u32(count_at)?.min(16);
    let table = opt + opt_size;
    let mut sections = Vec::with_capacity(nsections.min(96));
    for i in 0..nsections.min(96) {
        let s = table + i * 40;
        sections.push(Section {
            vsize: b.u32(s + 8)?,
            va: b.u32(s + 12)?,
            raw_size: b.u32(s + 16)?,
            raw: b.u32(s + 20)?,
        });
    }
    Ok((
        Image {
            b,
            sections,
            dirs,
            dir_count,
        },
        pe64,
    ))
}

/// Import directory (data directory 1): 20-byte descriptors, the name RVA at
/// offset 12, ended by an all-zero descriptor.
fn imports(img: &Image<'_>) -> Result<Vec<String>, PeError> {
    let (rva, _) = img.dir(1)?;
    if rva == 0 {
        return Ok(Vec::new());
    }
    let mut at = img.offset(rva)?;
    let mut out = Vec::new();
    for _ in 0..4096 {
        let name = img.b.u32(at + 12)?;
        let thunk = img.b.u32(at + 16)?;
        if name == 0 && thunk == 0 {
            break;
        }
        if name != 0 {
            out.push(img.b.cstr(img.offset(name)?, 260)?.to_ascii_lowercase());
        }
        at += 20;
    }
    Ok(out)
}

// Metadata table numbers used below (ECMA-335 II.22).
const MODULE: usize = 0x00;
const TYPE_REF: usize = 0x01;
const TYPE_DEF: usize = 0x02;
const FIELD: usize = 0x04;
const METHOD_DEF: usize = 0x06;
const PARAM: usize = 0x08;
const INTERFACE_IMPL: usize = 0x09;
const MEMBER_REF: usize = 0x0A;
const DECL_SECURITY: usize = 0x0E;
const STAND_ALONE_SIG: usize = 0x11;
const EVENT: usize = 0x14;
const PROPERTY: usize = 0x17;
const MODULE_REF: usize = 0x1A;
const TYPE_SPEC: usize = 0x1B;
const ASSEMBLY: usize = 0x20;
const ASSEMBLY_REF: usize = 0x23;
const FILE: usize = 0x26;
const EXPORTED_TYPE: usize = 0x27;
const MANIFEST_RESOURCE: usize = 0x28;
const GENERIC_PARAM: usize = 0x2A;
const METHOD_SPEC: usize = 0x2B;
const GENERIC_PARAM_CONSTRAINT: usize = 0x2C;

/// One column of a metadata table.
#[derive(Clone, Copy)]
enum Col {
    U8x2,
    U16,
    U32,
    Str,
    Guid,
    Blob,
    Table(usize),
    Coded(u32, &'static [usize]),
}

const TYPE_DEF_OR_REF: Col = Col::Coded(2, &[TYPE_DEF, TYPE_REF, TYPE_SPEC]);
const HAS_CONSTANT: Col = Col::Coded(2, &[FIELD, PARAM, PROPERTY]);
const HAS_CUSTOM_ATTRIBUTE: Col = Col::Coded(
    5,
    &[
        METHOD_DEF,
        FIELD,
        TYPE_REF,
        TYPE_DEF,
        PARAM,
        INTERFACE_IMPL,
        MEMBER_REF,
        MODULE,
        DECL_SECURITY,
        PROPERTY,
        EVENT,
        STAND_ALONE_SIG,
        MODULE_REF,
        TYPE_SPEC,
        ASSEMBLY,
        ASSEMBLY_REF,
        FILE,
        EXPORTED_TYPE,
        MANIFEST_RESOURCE,
        GENERIC_PARAM,
        GENERIC_PARAM_CONSTRAINT,
        METHOD_SPEC,
    ],
);
const HAS_FIELD_MARSHAL: Col = Col::Coded(1, &[FIELD, PARAM]);
const HAS_DECL_SECURITY: Col = Col::Coded(2, &[TYPE_DEF, METHOD_DEF, ASSEMBLY]);
const MEMBER_REF_PARENT: Col =
    Col::Coded(3, &[TYPE_DEF, TYPE_REF, MODULE_REF, METHOD_DEF, TYPE_SPEC]);
const HAS_SEMANTICS: Col = Col::Coded(1, &[EVENT, PROPERTY]);
const METHOD_DEF_OR_REF: Col = Col::Coded(1, &[METHOD_DEF, MEMBER_REF]);
const MEMBER_FORWARDED: Col = Col::Coded(1, &[FIELD, METHOD_DEF]);
const CUSTOM_ATTRIBUTE_TYPE: Col = Col::Coded(3, &[METHOD_DEF, MEMBER_REF]);
const RESOLUTION_SCOPE: Col = Col::Coded(2, &[MODULE, MODULE_REF, ASSEMBLY_REF, TYPE_REF]);

/// Layouts of tables 0x00..=0x23 (ECMA-335 II.22; the `*Ptr` tables only
/// appear in uncompressed `#-` streams).
fn layout(table: usize) -> &'static [Col] {
    use Col::*;
    match table {
        0x00 => &[U16, Str, Guid, Guid, Guid],
        0x01 => &[RESOLUTION_SCOPE, Str, Str],
        0x02 => &[
            U32,
            Str,
            Str,
            TYPE_DEF_OR_REF,
            Table(FIELD),
            Table(METHOD_DEF),
        ],
        0x03 => &[Table(FIELD)],
        0x04 => &[U16, Str, Blob],
        0x05 => &[Table(METHOD_DEF)],
        0x06 => &[U32, U16, U16, Str, Blob, Table(PARAM)],
        0x07 => &[Table(PARAM)],
        0x08 => &[U16, U16, Str],
        0x09 => &[Table(TYPE_DEF), TYPE_DEF_OR_REF],
        0x0A => &[MEMBER_REF_PARENT, Str, Blob],
        0x0B => &[U8x2, HAS_CONSTANT, Blob],
        0x0C => &[HAS_CUSTOM_ATTRIBUTE, CUSTOM_ATTRIBUTE_TYPE, Blob],
        0x0D => &[HAS_FIELD_MARSHAL, Blob],
        0x0E => &[U16, HAS_DECL_SECURITY, Blob],
        0x0F => &[U16, U32, Table(TYPE_DEF)],
        0x10 => &[U32, Table(FIELD)],
        0x11 => &[Blob],
        0x12 => &[Table(TYPE_DEF), Table(EVENT)],
        0x13 => &[Table(EVENT)],
        0x14 => &[U16, Str, TYPE_DEF_OR_REF],
        0x15 => &[Table(TYPE_DEF), Table(PROPERTY)],
        0x16 => &[Table(PROPERTY)],
        0x17 => &[U16, Str, Blob],
        0x18 => &[U16, Table(METHOD_DEF), HAS_SEMANTICS],
        0x19 => &[Table(TYPE_DEF), METHOD_DEF_OR_REF, METHOD_DEF_OR_REF],
        0x1A => &[Str],
        0x1B => &[Blob],
        0x1C => &[U16, MEMBER_FORWARDED, Str, Table(MODULE_REF)],
        0x1D => &[U32, Table(FIELD)],
        0x1E => &[U32, U32],
        0x1F => &[U32],
        0x20 => &[U32, U16, U16, U16, U16, U32, Blob, Str, Str],
        0x21 => &[U32],
        0x22 => &[U32, U32, U32],
        0x23 => &[U16, U16, U16, U16, U32, Blob, Str, Str, Blob],
        _ => &[],
    }
}

/// One metadata stream: name, offset from the metadata root, size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stream {
    pub name: String,
    pub offset: usize,
    pub size: usize,
}

/// Where the parts of a .NET image's metadata are (file offsets), for
/// reading facts and for the compatibility patch (`dotnet_patch`).
#[derive(Debug, Clone)]
pub(crate) struct MetaLayout {
    /// The CLI header (data directory 14).
    pub cli: usize,
    /// The metadata root (`BSJB`).
    pub root: usize,
    /// Bytes of the root header before the stream headers (signature to
    /// stream count).
    pub header_len: usize,
    pub streams: Vec<Stream>,
    /// `#~` (true) or uncompressed `#-` tables.
    pub compressed: bool,
    pub tables: usize,
    pub strings: usize,
    pub user: Option<(usize, usize)>,
    pub str_size: usize,
    /// First `Assembly` row, if any.
    pub assembly: Option<usize>,
    pub assembly_name_col: usize,
    /// First `AssemblyRef` row, row size, row count, Name column offset.
    pub assembly_ref: usize,
    pub assembly_ref_row: usize,
    pub assembly_ref_rows: usize,
    pub assembly_ref_name_col: usize,
    /// Present tables, row counts and where the row counts start.
    pub valid: u64,
    pub rows: [u32; 64],
    pub counts_at: usize,
    /// Start and row size of tables 0x00..0x24.
    pub starts: [usize; 0x24],
    pub row_size: [usize; 0x24],
    /// Sizes of the ResolutionScope and MemberRefParent coded indexes.
    pub resolution_scope_size: usize,
    pub member_ref_parent_size: usize,
    pub blob_index_size: usize,
}

impl MetaLayout {
    pub fn blob_size(&self) -> usize {
        self.blob_index_size
    }
}

/// CLR runtime header (data directory 14) → metadata root → streams →
/// table positions up to `AssemblyRef`. `None` for a native image.
fn meta_layout(img: &Image<'_>) -> Result<Option<MetaLayout>, PeError> {
    let (cor, _) = img.dir(14)?;
    if cor == 0 {
        return Ok(None);
    }
    let b = &img.b;
    let cli = img.offset(cor)?;
    let meta_rva = b.u32(cli + 8)?;
    let root = img.offset(meta_rva)?;
    if b.u32(root)? != 0x424A_5342 {
        return Err(PeError::Damaged("metadata signature"));
    }
    let vlen = b.u32(root + 12)? as usize;
    if vlen > 256 {
        return Err(PeError::Damaged("metadata version"));
    }
    let header_len = 16 + vlen + 4;
    let mut at = root + 16 + vlen + 2;
    let nstreams = b.u16(at)?;
    at += 2;
    let mut streams = Vec::new();
    let (mut tables, mut strings, mut user, mut compressed) = (None, None, None, true);
    for _ in 0..nstreams.min(16) {
        let off = b.u32(at)? as usize;
        let size = b.u32(at + 4)? as usize;
        let name = b.cstr(at + 8, 32)?;
        at += 8 + (name.len() + 4) / 4 * 4;
        let start = root.checked_add(off).ok_or(PeError::Damaged("stream"))?;
        match name.as_str() {
            "#~" => tables = Some(start),
            "#-" => {
                tables = Some(start);
                compressed = false;
            }
            "#Strings" => strings = Some(start),
            "#US" => user = Some((start, size)),
            _ => {}
        }
        streams.push(Stream {
            name,
            offset: off,
            size,
        });
    }
    let (Some(t), Some(strings)) = (tables, strings) else {
        return Err(PeError::Damaged("metadata streams"));
    };
    let heap = b.u8(t + 6)?;
    let valid = b.u64(t + 8)?;
    let mut rows = [0u32; 64];
    let counts_at = t + 24;
    let mut at = counts_at;
    for (i, r) in rows.iter_mut().enumerate() {
        if valid & (1 << i) != 0 {
            *r = b.u32(at)?;
            at += 4;
        }
    }
    // An extra 4-byte field follows the row counts when bit 0x40 is set.
    if heap & 0x40 != 0 {
        at += 4;
    }
    let str_size = if heap & 1 != 0 { 4 } else { 2 };
    let guid_size = if heap & 2 != 0 { 4 } else { 2 };
    let blob_size = if heap & 4 != 0 { 4 } else { 2 };
    let size = |c: Col| -> usize {
        match c {
            Col::U8x2 | Col::U16 => 2,
            Col::U32 => 4,
            Col::Str => str_size,
            Col::Guid => guid_size,
            Col::Blob => blob_size,
            Col::Table(n) => {
                if rows[n] < 1 << 16 {
                    2
                } else {
                    4
                }
            }
            Col::Coded(bits, ts) => {
                let max = ts.iter().map(|&n| rows[n]).max().unwrap_or(0);
                if max < 1 << (16 - bits) { 2 } else { 4 }
            }
        }
    };
    // Tables follow each other in number order; skip to the ones we need.
    let mut start = [0usize; 0x24];
    let mut row_size = [0usize; 0x24];
    let mut pos = at;
    for (n, s) in start.iter_mut().enumerate() {
        *s = pos;
        let cols = layout(n);
        row_size[n] = cols.iter().map(|&c| size(c)).sum();
        if valid & (1 << n) == 0 {
            continue;
        }
        if cols.is_empty() {
            return Err(PeError::Damaged("unknown metadata table"));
        }
        let row: usize = row_size[n];
        pos = pos
            .checked_add(row * rows[n] as usize)
            .ok_or(PeError::Damaged("table size"))?;
    }
    // Column offset inside a row.
    let col_at =
        |table: usize, col: usize| -> usize { layout(table)[..col].iter().map(|&c| size(c)).sum() };
    let has = |t: usize| valid & (1 << t) != 0;
    Ok(Some(MetaLayout {
        cli,
        root,
        header_len,
        streams,
        compressed,
        tables: t,
        strings,
        user,
        str_size,
        assembly: (has(ASSEMBLY) && rows[ASSEMBLY] > 0).then_some(start[ASSEMBLY]),
        assembly_name_col: col_at(ASSEMBLY, 7),
        assembly_ref: start[ASSEMBLY_REF],
        assembly_ref_row: layout(ASSEMBLY_REF).iter().map(|&c| size(c)).sum(),
        assembly_ref_rows: if has(ASSEMBLY_REF) {
            rows[ASSEMBLY_REF] as usize
        } else {
            0
        },
        assembly_ref_name_col: col_at(ASSEMBLY_REF, 6),
        valid,
        rows,
        counts_at,
        starts: start,
        row_size,
        resolution_scope_size: size(RESOLUTION_SCOPE),
        member_ref_parent_size: size(MEMBER_REF_PARENT),
        blob_index_size: blob_size,
    }))
}

/// The layout of a .NET image's metadata (`None` for a native image).
pub(crate) fn layout_of(data: &[u8]) -> Result<Option<MetaLayout>, PeError> {
    let (img, _) = image(data)?;
    meta_layout(&img)
}

/// `Assembly` and `AssemblyRef` rows and code string literals.
fn dotnet(img: &Image<'_>) -> Result<Option<DotNetFacts>, PeError> {
    let Some(m) = meta_layout(img)? else {
        return Ok(None);
    };
    let b = &img.b;
    let read_str = |at: usize| -> Result<String, PeError> {
        let idx = if m.str_size == 4 {
            b.u32(at)? as usize
        } else {
            usize::from(b.u16(at)?)
        };
        b.cstr(m.strings + idx, 1024)
    };
    let version = |at: usize| -> Result<[u16; 4], PeError> {
        Ok([b.u16(at)?, b.u16(at + 2)?, b.u16(at + 4)?, b.u16(at + 6)?])
    };
    let assembly = match m.assembly {
        Some(r) => Some(AssemblyName {
            version: version(r + 4)?,
            name: read_str(r + m.assembly_name_col)?,
        }),
        None => None,
    };
    let mut references = Vec::new();
    for i in 0..m.assembly_ref_rows.min(4096) {
        let r = m.assembly_ref + i * m.assembly_ref_row;
        references.push(AssemblyName {
            version: version(r)?,
            name: read_str(r + m.assembly_ref_name_col)?,
        });
    }
    let paths = match m.user {
        Some((start, len)) => user_paths(b, start, len),
        None => Vec::new(),
    };
    Ok(Some(DotNetFacts {
        assembly,
        references,
        paths,
    }))
}

/// At most this many paths are kept (a trainer has thousands of strings).
const MAX_PATHS: usize = 512;

/// The `#US` heap: blobs of UTF-16LE text, each led by a compressed length
/// (II.23.2) and ended by one flag byte. A damaged heap ends the walk; the
/// paths read so far are kept.
fn user_paths(b: &Bytes<'_>, start: usize, len: usize) -> Vec<String> {
    let Some(heap) = b.0.get(start..start.saturating_add(len)) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    let mut at = 1; // index 0 is the empty blob
    while at < heap.len() && out.len() < MAX_PATHS {
        let first = heap[at];
        let (size, head) = if first & 0x80 == 0 {
            (usize::from(first), 1)
        } else if first & 0xC0 == 0x80 {
            let Some(&lo) = heap.get(at + 1) else { break };
            ((usize::from(first & 0x3F) << 8) | usize::from(lo), 2)
        } else if first & 0xE0 == 0xC0 {
            let Some(r) = heap.get(at + 1..at + 4) else {
                break;
            };
            (
                (usize::from(first & 0x1F) << 24)
                    | (usize::from(r[0]) << 16)
                    | (usize::from(r[1]) << 8)
                    | usize::from(r[2]),
                4,
            )
        } else {
            break;
        };
        let Some(blob) = heap.get(at + head..at + head + size) else {
            break;
        };
        at += head + size;
        if !(3..=1 + 2 * 400).contains(&size) {
            continue;
        }
        let units: Vec<u16> = blob[..size - 1]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let Ok(text) = String::from_utf16(&units) else {
            continue;
        };
        if let Some(p) = as_path(&text)
            && !out.iter().any(|o| o.eq_ignore_ascii_case(&p))
        {
            out.push(p);
        }
    }
    out
}

/// A string literal that names a relative file: has a folder and a short
/// file extension, no spaces at the ends, no drive, no `..`, printable.
fn as_path(text: &str) -> Option<String> {
    let s = text.replace('\\', "/");
    let s = s.strip_prefix("./").unwrap_or(&s);
    if s.starts_with('/')
        || s.contains(':')
        || s.trim() != s
        || !s.contains('/')
        || s.chars()
            .any(|c| c.is_control() || matches!(c, '*' | '?' | '"' | '<' | '>' | '|' | '{' | '}'))
    {
        return None;
    }
    if s.split('/').any(|p| p.is_empty() || p == "." || p == "..") {
        return None;
    }
    let name = s.rsplit('/').next()?;
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty()
        || ext.is_empty()
        || ext.len() > 5
        || !ext.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return None;
    }
    Some(s.to_string())
}

/// Synthetic PE files for tests (never real mods): a native file with
/// chosen imports, a .NET assembly with chosen references.
#[cfg(test)]
pub(crate) mod test_files {
    use super::{ASSEMBLY, ASSEMBLY_REF, MODULE};

    /// A minimal PE32+ with one section at RVA 0x1000 / file 0x200.
    pub(crate) fn pe_with(section: &[u8], import_rva: u32, cor_rva: u32) -> Vec<u8> {
        pe_with_opts(section, import_rva, cor_rva, true, 0x200)
    }

    /// As [`pe_with`]: PE32 or PE32+, and the `SizeOfHeaders` to declare
    /// (the section's data stays at file offset 0x200).
    pub(crate) fn pe_with_opts(
        section: &[u8],
        import_rva: u32,
        cor_rva: u32,
        pe64: bool,
        size_of_headers: u32,
    ) -> Vec<u8> {
        let mut f = vec![0u8; 0x200];
        f[..2].copy_from_slice(b"MZ");
        f[0x3C..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        f[0x40..0x44].copy_from_slice(b"PE\0\0");
        let coff = 0x44;
        let opt_size: u16 = if pe64 { 240 } else { 224 };
        f[coff..coff + 2].copy_from_slice(&(if pe64 { 0x8664u16 } else { 0x14Cu16 }).to_le_bytes());
        f[coff + 2..coff + 4].copy_from_slice(&1u16.to_le_bytes());
        f[coff + 16..coff + 18].copy_from_slice(&opt_size.to_le_bytes());
        let opt = coff + 20;
        f[opt..opt + 2].copy_from_slice(&(if pe64 { 0x20Bu16 } else { 0x10Bu16 }).to_le_bytes());
        f[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes());
        f[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes());
        let len = section.len() as u32;
        let image = 0x1000 + len.div_ceil(0x1000) * 0x1000;
        f[opt + 56..opt + 60].copy_from_slice(&image.to_le_bytes());
        f[opt + 60..opt + 64].copy_from_slice(&size_of_headers.to_le_bytes());
        let (count_at, dirs) = if pe64 {
            (opt + 108, opt + 112)
        } else {
            (opt + 92, opt + 96)
        };
        f[count_at..count_at + 4].copy_from_slice(&16u32.to_le_bytes());
        f[dirs + 8..dirs + 12].copy_from_slice(&import_rva.to_le_bytes());
        f[dirs + 14 * 8..dirs + 14 * 8 + 4].copy_from_slice(&cor_rva.to_le_bytes());
        let sec = opt + usize::from(opt_size);
        f[sec..sec + 5].copy_from_slice(b".data");
        f[sec + 8..sec + 12].copy_from_slice(&len.to_le_bytes());
        f[sec + 12..sec + 16].copy_from_slice(&0x1000u32.to_le_bytes());
        f[sec + 16..sec + 20].copy_from_slice(&len.to_le_bytes());
        f[sec + 20..sec + 24].copy_from_slice(&0x200u32.to_le_bytes());
        f.extend_from_slice(section);
        f
    }

    /// A native PE importing `dlls` (import descriptors, then the names).
    pub(crate) fn native(dlls: &[&str]) -> Vec<u8> {
        let mut s = vec![0u8; 20 * (dlls.len() + 1)];
        for (i, d) in dlls.iter().enumerate() {
            let at = s.len() as u32;
            s.extend_from_slice(d.as_bytes());
            s.push(0);
            s[i * 20 + 12..i * 20 + 16].copy_from_slice(&(0x1000 + at).to_le_bytes());
            s[i * 20 + 16..i * 20 + 20].copy_from_slice(&1u32.to_le_bytes());
        }
        pe_with(&s, 0x1000, 0)
    }

    /// A .NET assembly called `own` that references `refs`.
    pub(crate) fn dotnet(own: (&str, [u16; 4]), refs: &[(&str, [u16; 4])]) -> Vec<u8> {
        dotnet_with_literals(own, refs, &[])
    }

    /// As [`dotnet`], with string literals in the `#US` heap.
    pub(crate) fn dotnet_with_literals(
        own: (&str, [u16; 4]),
        refs: &[(&str, [u16; 4])],
        literals: &[&str],
    ) -> Vec<u8> {
        pe_with(&dotnet_section(own, refs, literals), 0, 0x1000)
    }

    /// The section of [`dotnet_with_literals`]: CLI header at its start
    /// (RVA 0x1000), then the metadata.
    pub(crate) fn dotnet_section(
        own: (&str, [u16; 4]),
        refs: &[(&str, [u16; 4])],
        literals: &[&str],
    ) -> Vec<u8> {
        let mut user = vec![0u8];
        for l in literals {
            let units: Vec<u16> = l.encode_utf16().collect();
            let size = units.len() * 2 + 1;
            if size < 0x80 {
                user.push(size as u8);
            } else {
                user.push(0x80 | (size >> 8) as u8);
                user.push(size as u8);
            }
            for u in units {
                user.extend_from_slice(&u.to_le_bytes());
            }
            user.push(0);
        }
        while !user.len().is_multiple_of(4) {
            user.push(0);
        }
        let mut strings = vec![0u8];
        let mut add = |s: &str| {
            let i = strings.len() as u16;
            strings.extend_from_slice(s.as_bytes());
            strings.push(0);
            i
        };
        let m = add("module.dll");
        let own_name = add(own.0);
        let ref_names: Vec<u16> = refs.iter().map(|r| add(r.0)).collect();
        while !strings.len().is_multiple_of(4) {
            strings.push(0);
        }
        let mut t = vec![0u8; 24];
        t[4] = 2;
        let valid: u64 = (1 << MODULE) | (1 << ASSEMBLY) | (1 << ASSEMBLY_REF);
        t[8..16].copy_from_slice(&valid.to_le_bytes());
        for n in [1u32, 1, refs.len() as u32] {
            t.extend_from_slice(&n.to_le_bytes());
        }
        t.extend_from_slice(&[0, 0]);
        t.extend_from_slice(&m.to_le_bytes());
        t.extend_from_slice(&[1, 0, 0, 0, 0, 0]);
        t.extend_from_slice(&0x8004u32.to_le_bytes());
        for v in own.1 {
            t.extend_from_slice(&v.to_le_bytes());
        }
        t.extend_from_slice(&0u32.to_le_bytes());
        t.extend_from_slice(&[0, 0]);
        t.extend_from_slice(&own_name.to_le_bytes());
        t.extend_from_slice(&[0, 0]);
        for (name, r) in ref_names.iter().zip(refs) {
            for x in r.1 {
                t.extend_from_slice(&x.to_le_bytes());
            }
            t.extend_from_slice(&0u32.to_le_bytes());
            t.extend_from_slice(&[0, 0]);
            t.extend_from_slice(&name.to_le_bytes());
            t.extend_from_slice(&[0, 0, 0, 0]);
        }
        while !t.len().is_multiple_of(4) {
            t.push(0);
        }
        let mut root = Vec::new();
        root.extend_from_slice(&0x424A_5342u32.to_le_bytes());
        root.extend_from_slice(&[1, 0, 1, 0, 0, 0, 0, 0]);
        root.extend_from_slice(&12u32.to_le_bytes());
        root.extend_from_slice(b"v4.0.30319  ");
        root.extend_from_slice(&[0, 0, 3, 0]);
        let headers = 8 + 4 + 8 + 12 + 8 + 4;
        let t_off = (root.len() + headers) as u32;
        let s_off = t_off + t.len() as u32;
        let u_off = s_off + strings.len() as u32;
        root.extend_from_slice(&t_off.to_le_bytes());
        root.extend_from_slice(&(t.len() as u32).to_le_bytes());
        root.extend_from_slice(b"#~  ");
        root.extend_from_slice(&s_off.to_le_bytes());
        root.extend_from_slice(&(strings.len() as u32).to_le_bytes());
        root.extend_from_slice(b"#Strings    ");
        root.extend_from_slice(&u_off.to_le_bytes());
        root.extend_from_slice(&(user.len() as u32).to_le_bytes());
        root.extend_from_slice(b"#US ");
        root.extend_from_slice(&t);
        root.extend_from_slice(&strings);
        root.extend_from_slice(&user);
        let mut s = vec![0u8; 72];
        s[0..4].copy_from_slice(&72u32.to_le_bytes());
        s[8..12].copy_from_slice(&(0x1000u32 + 72).to_le_bytes());
        s[12..16].copy_from_slice(&(root.len() as u32).to_le_bytes());
        // Flags: IL only.
        s[16..20].copy_from_slice(&1u32.to_le_bytes());
        s.extend_from_slice(&root);
        s
    }

    /// A CLI section from a ready `#~` stream, `#Strings` and `#Blob`
    /// (member patch tests).
    pub(crate) fn dotnet_section_raw(t: &[u8], strings: &[u8], blob: &[u8]) -> Vec<u8> {
        let pad = |v: &[u8]| {
            let mut v = v.to_vec();
            while !v.len().is_multiple_of(4) {
                v.push(0);
            }
            v
        };
        let (t, strings, blob, user) = (pad(t), pad(strings), pad(blob), vec![0u8; 4]);
        let mut root = Vec::new();
        root.extend_from_slice(&0x424A_5342u32.to_le_bytes());
        root.extend_from_slice(&[1, 0, 1, 0, 0, 0, 0, 0]);
        root.extend_from_slice(&12u32.to_le_bytes());
        root.extend_from_slice(b"v4.0.30319  ");
        root.extend_from_slice(&[0, 0, 4, 0]);
        let headers = 8 + 4 + 8 + 12 + 8 + 4 + 8 + 8;
        let t_off = (root.len() + headers) as u32;
        let s_off = t_off + t.len() as u32;
        let u_off = s_off + strings.len() as u32;
        let b_off = u_off + user.len() as u32;
        for (off, data, name) in [
            (t_off, &t, &b"#~\0\0"[..]),
            (s_off, &strings, &b"#Strings\0\0\0\0"[..]),
            (u_off, &user, &b"#US\0"[..]),
            (b_off, &blob, &b"#Blob\0\0\0"[..]),
        ] {
            root.extend_from_slice(&off.to_le_bytes());
            root.extend_from_slice(&(data.len() as u32).to_le_bytes());
            root.extend_from_slice(name);
        }
        root.extend_from_slice(&t);
        root.extend_from_slice(&strings);
        root.extend_from_slice(&user);
        root.extend_from_slice(&blob);
        let mut s = vec![0u8; 72];
        s[0..4].copy_from_slice(&72u32.to_le_bytes());
        s[8..12].copy_from_slice(&(0x1000u32 + 72).to_le_bytes());
        s[12..16].copy_from_slice(&(root.len() as u32).to_le_bytes());
        s[16..20].copy_from_slice(&1u32.to_le_bytes());
        s.extend_from_slice(&root);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::test_files::{dotnet, dotnet_with_literals, native, pe_with};
    use super::*;

    #[test]
    fn native_imports_are_listed() {
        let f = parse(&native(&["KERNEL32.dll", "ScriptHookV.dll"])).expect("parse");
        assert!(f.pe64);
        assert_eq!(f.imports, ["kernel32.dll", "scripthookv.dll"]);
        assert!(f.imports_dll("ScriptHookV.dll"));
        assert!(f.dotnet.is_none());
    }

    #[test]
    fn dotnet_references_are_read() {
        let f = parse(&dotnet(
            ("TestScript", [1, 2, 3, 4]),
            &[
                ("ScriptHookVDotNet3", [3, 7, 0, 166]),
                ("LemonUI.SHVDN3", [2, 2, 0, 0]),
            ],
        ))
        .expect("parse");
        let d = f.dotnet.clone().expect("dotnet");
        assert_eq!(
            d.assembly,
            Some(AssemblyName {
                name: "TestScript".into(),
                version: [1, 2, 3, 4]
            })
        );
        assert_eq!(
            f.reference("scripthookvdotnet3")
                .map(AssemblyName::version_string),
            Some("3.7.0.166".to_string())
        );
        assert_eq!(
            f.reference("LemonUI.SHVDN3").map(|r| r.version),
            Some([2, 2, 0, 0])
        );
        assert!(f.imports.is_empty());
    }

    #[test]
    fn junk_is_refused() {
        assert!(matches!(parse(b"hello"), Err(PeError::NotPe)));
        let mut f = pe_with(&[0u8; 16], 0x1000, 0);
        f.truncate(0x150);
        assert!(parse(&f).is_err());
        // An RVA outside every section.
        assert!(parse(&pe_with(&[0u8; 16], 0x9000, 0)).is_err());
    }

    #[test]
    fn file_paths_in_string_literals_are_read() {
        let long = format!("scripts/Big/{}.png", "x".repeat(80));
        let f = parse(&dotnet_with_literals(
            ("Shop", [2, 0, 0, 0]),
            &[("ScriptHookVDotNet", [2, 9, 0, 0])],
            &[
                "scripts/Shop/Textures/logo.png",
                r"scripts\Shop\Audio\hi_01.wav",
                r"SCRIPT\MARKET_CASH_REGISTER",
                "Press ~INPUT_CONTEXT~ to order.",
                "../../evil.dll",
                r"C:\Windows\x.dll",
                "scripts/shop/textures/LOGO.png",
                &long,
            ],
        ))
        .expect("parse");
        let d = f.dotnet.expect("dotnet");
        assert_eq!(
            d.paths,
            [
                "scripts/Shop/Textures/logo.png".to_string(),
                "scripts/Shop/Audio/hi_01.wav".to_string(),
                long
            ]
        );
        // Assemblies without literals have none.
        let plain = parse(&dotnet(("A", [1, 0, 0, 0]), &[])).expect("parse");
        assert!(plain.dotnet.expect("dotnet").paths.is_empty());
    }
}
