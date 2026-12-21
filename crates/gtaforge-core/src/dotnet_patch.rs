//! Compatibility patch for legacy ScriptHookVDotNet v2 scripts (A42,
//! `docs/plans/compat-patch.md`, owner approval 2026-12-03).
//!
//! In an IL-only .NET DLL, the `AssemblyRef` named `ScriptHookVDotNet`
//! (major version 2 or lower) is renamed to `ScriptHookVDotNet2`, so the
//! SHVDN 3.7 nightly resolves it to its v2 API instead of its core. A
//! version below 2.9 becomes 2.8.0.0, as SHVDN itself treats the legacy
//! name (under the v2 name it takes the version as it is, and major 0 fails;
//! owner test, step 0).
//!
//! The new metadata goes into a new read-only section at the end of the
//! image; IL bodies, resources and every other RVA stay where they are.
//! When the section table has no room, the headers grow by one file
//! alignment and the sections' file offsets move with them. The result is
//! read back and compared with the original before it is used.
//!
//! Bytes in memory, safe Rust. Sources (public specifications only):
//! - ECMA-335 6th edition, Partition II §24.2 (metadata root, stream
//!   headers, `#Strings`), §22.5 (`AssemblyRef`), §25.3.3 (CLI header:
//!   flags `ILONLY` 0x1 and `STRONGNAMESIGNED` 0x8, strong name signature).
//! - Microsoft "PE Format" (section table, data directories 4 certificate
//!   table, 6 debug, 14 CLR runtime header; `SizeOfImage`,
//!   `SizeOfHeaders`, `SizeOfInitializedData`, alignment, checksum).

use crate::pe_facts::{self, AssemblyName, PeFacts};

/// The legacy assembly name the patch replaces.
pub const LEGACY: &str = "ScriptHookVDotNet";
/// The v2 API assembly name it becomes.
pub const V2: &str = "ScriptHookVDotNet2";
/// Version written for references below 2.9.0.0.
pub const V2_FALLBACK: [u16; 4] = [2, 8, 0, 0];
const FIRST_PROPER_VERSION: [u16; 4] = [2, 9, 0, 0];
const SECTION_NAME: &[u8; 8] = b".gfmd\0\0\0";
/// Initialized data, readable.
const SECTION_FLAGS: u32 = 0x4000_0040;

/// Why a DLL is not patched.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("not a .NET assembly")]
    NotDotNet,
    #[error("no legacy ScriptHookVDotNet reference")]
    NothingToDo,
    #[error("Authenticode-signed")]
    Signed,
    #[error("strong-name signed")]
    StrongName,
    #[error("not IL-only (mixed native code)")]
    Mixed,
    #[error("uncompressed metadata tables")]
    Uncompressed,
    #[error("the string heap would outgrow its index size")]
    HeapLimit,
    #[error("data after the last section")]
    TrailingData,
    #[error("no room for another section header")]
    NoRoom,
    #[error("cannot read the file: {0}")]
    Damaged(String),
    #[error("check after patching failed: {0}")]
    Verify(String),
}

impl Refusal {
    /// i18n code (`compatPatch.refused.<code>`).
    pub fn code(&self) -> &'static str {
        match self {
            Refusal::NotDotNet => "notDotNet",
            Refusal::NothingToDo => "nothingToDo",
            Refusal::Signed => "signed",
            Refusal::StrongName => "strongName",
            Refusal::Mixed => "mixed",
            Refusal::Uncompressed => "uncompressed",
            Refusal::HeapLimit => "heapLimit",
            Refusal::TrailingData => "trailingData",
            Refusal::NoRoom => "noRoom",
            Refusal::Damaged(_) => "damaged",
            Refusal::Verify(_) => "verify",
        }
    }
}

fn is_target(r: &AssemblyName) -> bool {
    r.name.eq_ignore_ascii_case(LEGACY) && r.version[0] <= 2
}

/// The version of the reference the patch is for, if `facts` has one.
pub fn legacy_reference(facts: &PeFacts) -> Option<[u16; 4]> {
    facts
        .dotnet
        .as_ref()?
        .references
        .iter()
        .find(|r| is_target(r))
        .map(|r| r.version)
}

fn new_version(v: [u16; 4]) -> [u16; 4] {
    if v < FIRST_PROPER_VERSION {
        V2_FALLBACK
    } else {
        v
    }
}

/// Patches `data` and checks the result; the original is not changed.
pub fn patch(data: &[u8]) -> Result<Vec<u8>, Refusal> {
    let out = rewrite(data)?;
    verify(data, &out)?;
    Ok(out)
}

/// Whether [`patch`] would work, without keeping the result.
pub fn check(data: &[u8]) -> Result<(), Refusal> {
    patch(data).map(|_| ())
}

pub(crate) fn damaged(what: &str) -> Refusal {
    Refusal::Damaged(what.to_string())
}

pub(crate) fn rd16(d: &[u8], at: usize) -> Result<u16, Refusal> {
    d.get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| damaged("short file"))
}

pub(crate) fn rd32(d: &[u8], at: usize) -> Result<u32, Refusal> {
    d.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| damaged("short file"))
}

pub(crate) fn wr16(d: &mut [u8], at: usize, v: u16) {
    d[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

pub(crate) fn wr32(d: &mut [u8], at: usize, v: u32) {
    d[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

pub(crate) fn align(v: usize, a: usize) -> usize {
    if a == 0 { v } else { v.div_ceil(a) * a }
}

pub(crate) fn to_u32(v: usize) -> Result<u32, Refusal> {
    u32::try_from(v).map_err(|_| damaged("size"))
}

/// The PE headers the rewrite needs (file offsets and values).
#[derive(Debug, Clone)]
pub(crate) struct Headers {
    pe: usize,
    opt: usize,
    sections_at: usize,
    nsections: usize,
    dirs: usize,
    ndirs: usize,
    section_align: usize,
    file_align: usize,
    size_of_headers: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Section {
    /// File offset of the section header.
    header: usize,
    va: usize,
    vsize: usize,
    raw: usize,
    raw_size: usize,
}

pub(crate) fn headers(d: &[u8]) -> Result<Headers, Refusal> {
    let pe = rd32(d, 0x3C)? as usize;
    if d.get(pe..pe + 4) != Some(b"PE\0\0".as_slice()) {
        return Err(Refusal::NotDotNet);
    }
    let coff = pe + 4;
    let opt = coff + 20;
    let (dirs, count_at) = match rd16(d, opt)? {
        0x10B => (opt + 96, opt + 92),
        0x20B => (opt + 112, opt + 108),
        _ => return Err(Refusal::NotDotNet),
    };
    Ok(Headers {
        pe,
        opt,
        sections_at: opt + rd16(d, coff + 16)? as usize,
        nsections: rd16(d, coff + 2)? as usize,
        dirs,
        ndirs: (rd32(d, count_at)? as usize).min(16),
        section_align: rd32(d, opt + 32)? as usize,
        file_align: rd32(d, opt + 36)? as usize,
        size_of_headers: rd32(d, opt + 60)? as usize,
    })
}

fn sections(d: &[u8], h: &Headers) -> Result<Vec<Section>, Refusal> {
    (0..h.nsections.min(96))
        .map(|i| {
            let at = h.sections_at + 40 * i;
            Ok(Section {
                header: at,
                vsize: rd32(d, at + 8)? as usize,
                va: rd32(d, at + 12)? as usize,
                raw_size: rd32(d, at + 16)? as usize,
                raw: rd32(d, at + 20)? as usize,
            })
        })
        .collect()
}

fn dir(d: &[u8], h: &Headers, i: usize) -> Result<(u32, u32), Refusal> {
    if i >= h.ndirs {
        return Ok((0, 0));
    }
    Ok((rd32(d, h.dirs + 8 * i)?, rd32(d, h.dirs + 8 * i + 4)?))
}

fn offset(secs: &[Section], rva: usize) -> Result<usize, Refusal> {
    secs.iter()
        .find(|s| rva >= s.va && rva < s.va + s.vsize.max(s.raw_size) && rva - s.va < s.raw_size)
        .map(|s| s.raw + (rva - s.va))
        .ok_or_else(|| damaged("rva outside the sections"))
}

/// The positions of the `AssemblyRef` rows to change (file offsets of the
/// row starts).
fn targets(d: &[u8], m: &pe_facts::MetaLayout) -> Result<Vec<usize>, Refusal> {
    let mut out = Vec::new();
    for i in 0..m.assembly_ref_rows.min(4096) {
        let r = m.assembly_ref + i * m.assembly_ref_row;
        let at = r + m.assembly_ref_name_col;
        let idx = if m.str_size == 4 {
            rd32(d, at)? as usize
        } else {
            usize::from(rd16(d, at)?)
        };
        let name_at = m.strings + idx;
        let rest = d.get(name_at..).ok_or_else(|| damaged("string"))?;
        let end = rest
            .iter()
            .take(1024)
            .position(|&b| b == 0)
            .ok_or_else(|| damaged("string"))?;
        let name = String::from_utf8_lossy(&rest[..end]);
        let version = [
            rd16(d, r)?,
            rd16(d, r + 2)?,
            rd16(d, r + 4)?,
            rd16(d, r + 6)?,
        ];
        if is_target(&AssemblyName {
            name: name.into_owned(),
            version,
        }) {
            out.push(r);
        }
    }
    Ok(out)
}

pub(crate) fn layout(d: &[u8]) -> Result<pe_facts::MetaLayout, Refusal> {
    pe_facts::layout_of(d)
        .map_err(|e| Refusal::Damaged(e.to_string()))?
        .ok_or(Refusal::NotDotNet)
}

/// Signed, mixed-mode or unusual files are never patched.
pub(crate) fn screen_file(d: &[u8], h: &Headers, m: &pe_facts::MetaLayout) -> Result<(), Refusal> {
    if dir(d, h, 4)?.1 != 0 {
        return Err(Refusal::Signed);
    }
    let flags = rd32(d, m.cli + 16)?;
    if flags & 0x1 == 0 {
        return Err(Refusal::Mixed);
    }
    if flags & 0x8 != 0 || rd32(d, m.cli + 36)? != 0 {
        return Err(Refusal::StrongName);
    }
    if !m.compressed {
        return Err(Refusal::Uncompressed);
    }
    Ok(())
}

/// Refusals that do not depend on the rewrite itself, and the rows to
/// rename.
fn screen(d: &[u8], h: &Headers, m: &pe_facts::MetaLayout) -> Result<Vec<usize>, Refusal> {
    screen_file(d, h, m)?;
    let t = targets(d, m)?;
    if t.is_empty() {
        return Err(Refusal::NothingToDo);
    }
    Ok(t)
}

fn rewrite(data: &[u8]) -> Result<Vec<u8>, Refusal> {
    let h = headers(data)?;
    let m = layout(data)?;
    let rows = screen(data, &h, &m)?;

    // New #Strings: the old heap without its zero padding, the new name,
    // padded to 4.
    let stream = |name: &str| m.streams.iter().find(|s| s.name == name);
    let strings_s = stream("#Strings").ok_or_else(|| damaged("#Strings"))?;
    let tables_s = stream("#~").ok_or_else(|| damaged("#~"))?;
    let old_strings = data
        .get(m.root + strings_s.offset..m.root + strings_s.offset + strings_s.size)
        .ok_or_else(|| damaged("#Strings"))?;
    let used = old_strings
        .iter()
        .rposition(|&b| b != 0)
        .map_or(1, |p| p + 2);
    let mut strings = old_strings[..used.min(old_strings.len())].to_vec();
    if strings.last() != Some(&0) {
        strings.push(0);
    }
    let new_at = strings.len();
    strings.extend_from_slice(V2.as_bytes());
    strings.push(0);
    strings.resize(align(strings.len(), 4), 0);
    if m.str_size == 2 && strings.len() >= 0x1_0000 {
        return Err(Refusal::HeapLimit);
    }

    // New #~: the renamed rows point at the new name (and get 2.8.0.0 when
    // older than 2.9).
    let mut tables = data
        .get(m.root + tables_s.offset..m.root + tables_s.offset + tables_s.size)
        .ok_or_else(|| damaged("#~"))?
        .to_vec();
    for &r in &rows {
        let rel = r - m.tables;
        let at = rel + m.assembly_ref_name_col;
        if m.str_size == 4 {
            wr32(&mut tables, at, to_u32(new_at)?);
        } else {
            wr16(
                &mut tables,
                at,
                u16::try_from(new_at).map_err(|_| Refusal::HeapLimit)?,
            );
        }
        let v = [
            rd16(&tables, rel)?,
            rd16(&tables, rel + 2)?,
            rd16(&tables, rel + 4)?,
            rd16(&tables, rel + 6)?,
        ];
        for (k, x) in new_version(v).iter().enumerate() {
            wr16(&mut tables, rel + 2 * k, *x);
        }
    }

    emit(data, &h, &m, &strings, &tables)
}

/// Writes a copy of `data` whose metadata has the new `#Strings` and `#~`
/// streams (every other stream as it was), in a new section at the end.
pub(crate) fn emit(
    data: &[u8],
    h: &Headers,
    m: &pe_facts::MetaLayout,
    strings: &[u8],
    tables: &[u8],
) -> Result<Vec<u8>, Refusal> {
    let h = h.clone();
    // The new metadata block: same header, same stream order.
    let root = data
        .get(m.root..m.root + m.header_len)
        .ok_or_else(|| damaged("metadata root"))?;
    let mut hdr_len = 0;
    for s in &m.streams {
        hdr_len += 8 + align(s.name.len() + 1, 4);
    }
    let mut md = root.to_vec();
    let mut body: Vec<u8> = Vec::new();
    let first = m.header_len + hdr_len;
    for s in &m.streams {
        let bytes: Vec<u8> = match s.name.as_str() {
            "#Strings" => strings.to_vec(),
            "#~" => tables.to_vec(),
            _ => data
                .get(m.root + s.offset..m.root + s.offset + s.size)
                .ok_or_else(|| damaged("stream"))?
                .to_vec(),
        };
        md.extend_from_slice(&to_u32(first + body.len())?.to_le_bytes());
        md.extend_from_slice(&to_u32(bytes.len())?.to_le_bytes());
        md.extend_from_slice(s.name.as_bytes());
        md.resize(md.len() + align(s.name.len() + 1, 4) - s.name.len(), 0);
        body.extend_from_slice(&bytes);
        body.resize(align(body.len(), 4), 0);
    }
    md.extend_from_slice(&body);

    // Room for one more section header.
    let mut d = data.to_vec();
    let secs = sections(&d, &h)?;
    let need = h.sections_at + 40 * (h.nsections + 1);
    let first_raw = secs
        .iter()
        .filter(|s| s.raw_size > 0)
        .map(|s| s.raw)
        .min()
        .unwrap_or(d.len());
    let mut size_of_headers = h.size_of_headers;
    if need > size_of_headers || need > first_raw {
        let min_va = secs.iter().map(|s| s.va).min().unwrap_or(0);
        let mut grow = h.file_align.max(1);
        while size_of_headers + grow < need {
            grow += h.file_align.max(1);
        }
        if size_of_headers + grow > min_va || size_of_headers > first_raw {
            return Err(Refusal::NoRoom);
        }
        let (dbg_rva, dbg_size) = dir(&d, &h, 6)?;
        let dbg = if dbg_size > 0 {
            Some(offset(&secs, dbg_rva as usize)?)
        } else {
            None
        };
        d.splice(
            size_of_headers..size_of_headers,
            std::iter::repeat_n(0u8, grow),
        );
        wr32(&mut d, h.opt + 60, to_u32(size_of_headers + grow)?);
        for s in &secs {
            if s.raw != 0 {
                wr32(&mut d, s.header + 20, to_u32(s.raw + grow)?);
            }
        }
        if let Some(at) = dbg {
            let at = at + grow;
            for k in 0..(dbg_size as usize / 28) {
                let e = at + 28 * k;
                let ptr = rd32(&d, e + 24)? as usize;
                if ptr != 0 {
                    wr32(&mut d, e + 24, to_u32(ptr + grow)?);
                }
            }
        }
        size_of_headers += grow;
    }

    // The new section at the end of the image.
    let secs = sections(&d, &h)?;
    let end = secs
        .iter()
        .filter(|s| s.raw_size > 0)
        .map(|s| s.raw + s.raw_size)
        .max()
        .unwrap_or(size_of_headers);
    if end != d.len() {
        return Err(Refusal::TrailingData);
    }
    let last_va = secs
        .iter()
        .map(|s| s.va + s.vsize.max(s.raw_size))
        .max()
        .unwrap_or(0);
    let va = align(last_va, h.section_align);
    let raw = align(d.len(), h.file_align);
    let raw_size = align(md.len(), h.file_align);
    d.resize(raw, 0);
    d.extend_from_slice(&md);
    d.resize(raw + raw_size, 0);
    let at = h.sections_at + 40 * h.nsections;
    d[at..at + 8].copy_from_slice(SECTION_NAME);
    wr32(&mut d, at + 8, to_u32(md.len())?);
    wr32(&mut d, at + 12, to_u32(va)?);
    wr32(&mut d, at + 16, to_u32(raw_size)?);
    wr32(&mut d, at + 20, to_u32(raw)?);
    d[at + 24..at + 36].fill(0);
    wr32(&mut d, at + 36, SECTION_FLAGS);
    wr16(
        &mut d,
        h.pe + 6,
        u16::try_from(h.nsections + 1).map_err(|_| Refusal::NoRoom)?,
    );
    wr32(
        &mut d,
        h.opt + 56,
        to_u32(align(va + md.len(), h.section_align))?,
    );
    let init = rd32(&d, h.opt + 8)?;
    wr32(&mut d, h.opt + 8, init.saturating_add(to_u32(raw_size)?));
    // The CLI header's MetaData directory points at the new block.
    let secs = sections(&d, &h)?;
    let (cor, _) = dir(&d, &h, 14)?;
    let cli = offset(&secs, cor as usize)?;
    wr32(&mut d, cli + 8, to_u32(va)?);
    wr32(&mut d, cli + 12, to_u32(md.len())?);
    // A checksum is kept valid when the original had one.
    if rd32(data, h.opt + 64)? != 0 {
        let sum = checksum(&d, h.opt + 64);
        wr32(&mut d, h.opt + 64, sum);
    }
    Ok(d)
}

/// PE image checksum: 16-bit one's-complement-style sum of the file (the
/// checksum field counted as zero), folded, plus the file length.
fn checksum(d: &[u8], field: usize) -> u32 {
    let mut sum: u64 = 0;
    for (i, c) in d.chunks(2).enumerate() {
        let at = i * 2;
        if at == field || at == field + 2 {
            continue;
        }
        let w = u64::from(c[0]) | (u64::from(*c.get(1).unwrap_or(&0)) << 8);
        sum += w;
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    sum = (sum & 0xFFFF) + (sum >> 16);
    (sum as u32).wrapping_add(d.len() as u32)
}

/// Reads the patched image back and compares it with the original: the
/// same assembly, the same references except the renamed one, the same
/// string literals, every original section byte for byte (except the CLI
/// header's MetaData directory), the same metadata except the renamed rows
/// and the appended name.
fn verify(old: &[u8], new: &[u8]) -> Result<(), Refusal> {
    let fail = |w: &str| Refusal::Verify(w.to_string());
    let a = pe_facts::parse(old).map_err(|e| Refusal::Damaged(e.to_string()))?;
    let b = pe_facts::parse(new).map_err(|e| Refusal::Verify(e.to_string()))?;
    let (da, db) = match (&a.dotnet, &b.dotnet) {
        (Some(x), Some(y)) => (x, y),
        _ => return Err(fail("no metadata")),
    };
    if da.assembly != db.assembly || da.paths != db.paths || a.imports != b.imports {
        return Err(fail("assembly, literals or imports differ"));
    }
    if da.references.len() != db.references.len() {
        return Err(fail("reference count"));
    }
    for (x, y) in da.references.iter().zip(&db.references) {
        let want = if is_target(x) {
            AssemblyName {
                name: V2.to_string(),
                version: new_version(x.version),
            }
        } else {
            x.clone()
        };
        if *y != want {
            return Err(fail("references"));
        }
    }
    if legacy_reference(&b).is_some() {
        return Err(fail("legacy reference left"));
    }
    same_sections(old, new)?;
    let mo = layout(old)?;
    let mn = layout(new)?;
    // Metadata streams.
    if mo.streams.len() != mn.streams.len() {
        return Err(fail("streams"));
    }
    let rows = targets(old, &mo)?;
    let changed: Vec<std::ops::Range<usize>> = rows
        .iter()
        .flat_map(|&r| {
            let rel = r - mo.tables;
            [
                rel..rel + 8,
                rel + mo.assembly_ref_name_col..rel + mo.assembly_ref_name_col + mo.str_size,
            ]
        })
        .collect();
    for (x, y) in mo.streams.iter().zip(&mn.streams) {
        if x.name != y.name {
            return Err(fail("stream order"));
        }
        let xb = &old[mo.root + x.offset..mo.root + x.offset + x.size];
        let yb = new
            .get(mn.root + y.offset..mn.root + y.offset + y.size)
            .ok_or_else(|| fail("stream"))?;
        match x.name.as_str() {
            "#Strings" => {
                let used = xb.iter().rposition(|&b| b != 0).map_or(0, |p| p + 1);
                if yb.get(..used) != Some(&xb[..used]) {
                    return Err(fail("#Strings"));
                }
            }
            "#~" => {
                if xb.len() != yb.len()
                    || xb
                        .iter()
                        .zip(yb)
                        .enumerate()
                        .any(|(k, (p, q))| p != q && !changed.iter().any(|r| r.contains(&k)))
                {
                    return Err(fail("#~"));
                }
            }
            _ => {
                if xb != yb {
                    return Err(fail(&x.name));
                }
            }
        }
    }
    Ok(())
}

/// Every original section byte for byte at its (possibly moved) offset,
/// except the CLI header's MetaData directory; one section more.
pub(crate) fn same_sections(old: &[u8], new: &[u8]) -> Result<(), Refusal> {
    let fail = |w: &str| Refusal::Verify(w.to_string());
    // Sections: same data at the (possibly moved) offsets.
    let (ho, hn) = (headers(old)?, headers(new)?);
    let (so, sn) = (sections(old, &ho)?, sections(new, &hn)?);
    if sn.len() != so.len() + 1 {
        return Err(fail("section count"));
    }
    let shift = hn.size_of_headers - ho.size_of_headers;
    let mo = layout(old)?;
    let mn = layout(new)?;
    if mn.cli != mo.cli + shift {
        return Err(fail("CLI header moved"));
    }
    let cli_dir = (mo.cli + 8)..(mo.cli + 16);
    for (x, y) in so.iter().zip(&sn) {
        if (x.va, x.vsize, x.raw_size) != (y.va, y.vsize, y.raw_size)
            || (x.raw != 0 && y.raw != x.raw + shift)
        {
            return Err(fail("section header"));
        }
        if x.raw_size == 0 {
            continue;
        }
        let ob = old
            .get(x.raw..x.raw + x.raw_size)
            .ok_or_else(|| fail("old section"))?;
        let nb = new
            .get(y.raw..y.raw + y.raw_size)
            .ok_or_else(|| fail("new section"))?;
        for (k, (p, q)) in ob.iter().zip(nb).enumerate() {
            if p != q && !cli_dir.contains(&(x.raw + k)) {
                // The debug directory's file pointers move with the data.
                if !debug_pointer(old, &ho, &so, x.raw + k)? {
                    return Err(fail("section data"));
                }
            }
        }
    }
    Ok(())
}

/// Whether the file offset `at` of the original is inside a debug
/// directory entry's `PointerToRawData` (moved when the headers grow).
fn debug_pointer(d: &[u8], h: &Headers, secs: &[Section], at: usize) -> Result<bool, Refusal> {
    let (rva, size) = dir(d, h, 6)?;
    if size == 0 {
        return Ok(false);
    }
    let start = offset(secs, rva as usize)?;
    Ok((0..size as usize / 28).any(|k| {
        let p = start + 28 * k + 24;
        (p..p + 4).contains(&at)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pe_facts::test_files::{dotnet_section, pe_with_opts};

    const LEMON: (&str, [u16; 4]) = ("LemonUI.SHVDN2", [1, 0, 0, 0]);

    fn dll(refs: &[(&str, [u16; 4])], pe64: bool, headers: u32) -> Vec<u8> {
        pe_with_opts(
            &dotnet_section(("Shop", [2, 0, 0, 0]), refs, &["scripts/Shop/a.png"]),
            0,
            0x1000,
            pe64,
            headers,
        )
    }

    fn refs(d: &[u8]) -> Vec<(String, [u16; 4])> {
        pe_facts::parse(d)
            .expect("parse")
            .dotnet
            .expect("dotnet")
            .references
            .into_iter()
            .map(|r| (r.name, r.version))
            .collect()
    }

    #[test]
    fn the_legacy_reference_is_renamed_and_an_unversioned_one_gets_2_8() {
        for pe64 in [true, false] {
            let old = dll(&[(LEGACY, [0, 0, 0, 0]), LEMON], pe64, 0x200);
            let new = patch(&old).expect("patched");
            assert_eq!(
                refs(&new),
                [
                    (V2.to_string(), [2, 8, 0, 0]),
                    (LEMON.0.to_string(), LEMON.1)
                ],
                "pe64 {pe64}"
            );
            let f = pe_facts::parse(&new).expect("parse");
            assert_eq!(f.dotnet.expect("d").paths, ["scripts/Shop/a.png"]);
            // Once patched, there is nothing left to do.
            assert_eq!(patch(&new), Err(Refusal::NothingToDo));
            // The original section is untouched except the MetaData dir.
            assert_eq!(new[0x200 + 16..0x200 + 72], old[0x200 + 16..0x200 + 72]);
            assert_eq!(new[0x200..0x208], old[0x200..0x208]);
        }
    }

    #[test]
    fn a_versioned_legacy_reference_keeps_its_version() {
        let new = patch(&dll(&[(LEGACY, [2, 9, 0, 0])], true, 0x200)).expect("patched");
        assert_eq!(refs(&new), [(V2.to_string(), [2, 9, 0, 0])]);
    }

    #[test]
    fn headers_grow_when_the_section_table_is_full() {
        // Declared headers end right after the one section header.
        let old = dll(&[(LEGACY, [2, 9, 0, 0])], false, 0x180);
        let new = patch(&old).expect("patched");
        let h = headers(&new).expect("h");
        assert_eq!(h.size_of_headers, 0x380);
        let s = sections(&new, &h).expect("s");
        assert_eq!((s.len(), s[0].raw), (2, 0x400));
        assert_eq!(&new[s[1].header..s[1].header + 5], b".gfmd");
        assert_eq!(refs(&new)[0].0, V2);
    }

    #[test]
    fn the_debug_directory_moves_with_the_data() {
        // A debug entry at the end of the section, pointing into it.
        let mut sec = dotnet_section(("Shop", [2, 0, 0, 0]), &[(LEGACY, [2, 9, 0, 0])], &[]);
        let entry = sec.len();
        sec.extend_from_slice(&[0u8; 28]);
        let data_rva = 0x1000 + entry as u32;
        sec[entry + 16..entry + 20].copy_from_slice(&4u32.to_le_bytes());
        sec[entry + 20..entry + 24].copy_from_slice(&data_rva.to_le_bytes());
        sec[entry + 24..entry + 28].copy_from_slice(&(0x200 + entry as u32).to_le_bytes());
        let mut old = pe_with_opts(&sec, 0, 0x1000, true, 0x180);
        let h = headers(&old).expect("h");
        wr32(&mut old, h.dirs + 6 * 8, data_rva);
        wr32(&mut old, h.dirs + 6 * 8 + 4, 28);
        let new = patch(&old).expect("patched");
        let at = 0x400 + entry + 24;
        assert_eq!(rd32(&new, at).expect("ptr") as usize, 0x400 + entry);
    }

    #[test]
    fn signed_mixed_and_unrelated_dlls_are_refused() {
        let base = dll(&[(LEGACY, [0, 0, 0, 0])], true, 0x200);
        let h = headers(&base).expect("h");
        let cli = 0x200;
        let mut strong = base.clone();
        wr32(&mut strong, cli + 16, 1 | 8);
        assert_eq!(patch(&strong), Err(Refusal::StrongName));
        let mut sig = base.clone();
        wr32(&mut sig, cli + 36, 128);
        assert_eq!(patch(&sig), Err(Refusal::StrongName));
        let mut signed = base.clone();
        wr32(&mut signed, h.dirs + 4 * 8 + 4, 0x800);
        assert_eq!(patch(&signed), Err(Refusal::Signed));
        let mut mixed = base.clone();
        wr32(&mut mixed, cli + 16, 0);
        assert_eq!(patch(&mixed), Err(Refusal::Mixed));
        let mut trailing = base;
        trailing.extend_from_slice(b"overlay");
        assert_eq!(patch(&trailing), Err(Refusal::TrailingData));
        assert_eq!(
            patch(&dll(&[("ScriptHookVDotNet3", [3, 7, 0, 0])], true, 0x200)),
            Err(Refusal::NothingToDo)
        );
        assert_eq!(
            patch(&dll(&[(LEGACY, [3, 0, 0, 0])], true, 0x200)),
            Err(Refusal::NothingToDo),
            "a v3 core reference is not a v2 script"
        );
        assert_eq!(
            patch(&crate::pe_facts::test_files::native(&["ScriptHookV.dll"])),
            Err(Refusal::NotDotNet)
        );
        assert!(matches!(patch(b"junk"), Err(Refusal::Damaged(_))));
    }

    #[test]
    fn a_string_heap_near_its_index_limit_is_refused() {
        // 72 filler names of 909 bytes: the heap ends near 64 KiB, so the
        // new name would need 4-byte string indices.
        let long = "x".repeat(909);
        let mut refs = vec![(LEGACY, [2, 9, 0, 0])];
        refs.extend(std::iter::repeat_n((long.as_str(), [1, 0, 0, 0]), 72));
        let old = pe_with_opts(
            &dotnet_section(("Shop", [1, 0, 0, 0]), &refs, &[]),
            0,
            0x1000,
            true,
            0x200,
        );
        assert_eq!(patch(&old), Err(Refusal::HeapLimit));
    }

    #[test]
    fn a_checksum_is_recomputed_when_present() {
        let mut old = dll(&[(LEGACY, [2, 9, 0, 0])], true, 0x200);
        let h = headers(&old).expect("h");
        wr32(&mut old, h.opt + 64, 0x1234);
        let new = patch(&old).expect("patched");
        let stored = rd32(&new, h.opt + 64).expect("sum");
        assert_eq!(stored, checksum(&new, h.opt + 64));
        assert_ne!(stored, 0);
    }

    /// The owner's two DLLs (not in the repo): the result must equal the
    /// step-0 copies that were tested in game, byte for byte.
    /// `GTAFORGE_PATCH_SAMPLES=<folder with orig/ and the two expected sha256
    /// files> cargo test -p gtaforge-core --lib dotnet_patch -- --ignored`
    #[test]
    #[ignore = "needs the owner's DLLs via GTAFORGE_PATCH_SAMPLES"]
    fn the_owner_dlls_patch_like_the_tested_copies() {
        let dir = std::path::PathBuf::from(
            std::env::var("GTAFORGE_PATCH_SAMPLES").expect("GTAFORGE_PATCH_SAMPLES"),
        );
        for (name, expected) in [
            ("MapEditor.dll", "MapEditor.dll.sha256"),
            ("WorkingBurgerShot.dll", "WorkingBurgerShot.dll.sha256"),
        ] {
            let old = std::fs::read(dir.join("orig").join(name)).expect("orig");
            let new = patch(&old).expect("patched");
            let want = std::fs::read_to_string(dir.join(expected)).expect("sha");
            assert_eq!(
                crate::hash::sha256_bytes(&new),
                want.trim(),
                "{name}: same bytes as the copy tested in game"
            );
        }
    }
}
