//! Compatibility patch, second kind (A145): a script calls ScriptHookVDotNet
//! methods that later SHVDN nightlies moved to another class under the same
//! signature. In the installed copy, the call is pointed at the new place:
//! a `TypeRef` row for the new class is appended and the `MemberRef` row
//! gets the new class (and name). Nothing else changes; the result is read
//! back and compared with the original.
//!
//! Known moves (owner C1 test 2026-12-21, read from ScriptHookVDotNet
//! 3.7.0.211 by reflection, signatures equal):
//! - `SHVDN.NativeMemory.FindPattern(string, string) : byte*` →
//!   `SHVDN.MemScanner.FindPatternNaive(string, string) : byte*`
//! - `SHVDN.NativeMemory.ReadFloat(IntPtr) : float` →
//!   `SHVDN.MemDataMarshal.ReadFloat(IntPtr) : float`
//!
//! The method's signature blob in the script must be exactly the known one,
//! so a different overload is never redirected. Sources: ECMA-335 6th
//! edition, Partition II §22.25 (MemberRef), §22.38 (TypeRef), §23.2.2
//! (signature blobs), §24.2.4 (`#Blob`), §24.2.6 (`#~`).

use crate::dotnet_patch::{
    Refusal, align, damaged, emit, headers, layout, rd16, rd32, same_sections, screen_file, to_u32,
    wr16, wr32,
};
use crate::pe_facts;

const TYPE_REF: usize = 0x01;
const MEMBER_REF: usize = 0x0A;

/// One moved method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Move {
    pub namespace: &'static str,
    pub class: &'static str,
    pub method: &'static str,
    /// The method's signature blob (static, default calling convention).
    pub signature: &'static [u8],
    pub new_class: &'static str,
    pub new_method: &'static str,
}

/// Methods ScriptHookVDotNet's nightly moved.
pub const SHVDN_MOVES: &[Move] = &[
    Move {
        namespace: "SHVDN",
        class: "NativeMemory",
        method: "FindPattern",
        // default, 2 params, byte*, string, string
        signature: &[0x00, 0x02, 0x0F, 0x05, 0x0E, 0x0E],
        new_class: "MemScanner",
        new_method: "FindPatternNaive",
    },
    Move {
        namespace: "SHVDN",
        class: "NativeMemory",
        method: "ReadFloat",
        // default, 1 param, float, IntPtr
        signature: &[0x00, 0x01, 0x0C, 0x18],
        new_class: "MemDataMarshal",
        new_method: "ReadFloat",
    },
];

/// Whether the game's ScriptHookVDotNet core has the new places and not
/// the old `FindPattern` (names in its `#Strings`, nul-delimited).
pub fn game_has_moves(core: &[u8]) -> bool {
    let has = |s: &str| {
        let mut n = vec![0u8];
        n.extend_from_slice(s.as_bytes());
        n.push(0);
        core.windows(n.len()).any(|w| w == n.as_slice())
    };
    has("MemScanner") && has("FindPatternNaive") && has("MemDataMarshal") && !has("FindPattern")
}

struct Meta<'a> {
    d: &'a [u8],
    m: pe_facts::MetaLayout,
    strings: (usize, usize),
    blob: (usize, usize),
}

fn idx(d: &[u8], at: usize, size: usize) -> Result<usize, Refusal> {
    Ok(if size == 4 {
        rd32(d, at)? as usize
    } else {
        usize::from(rd16(d, at)?)
    })
}

fn put(d: &mut [u8], at: usize, size: usize, v: usize) -> Result<(), Refusal> {
    if size == 4 {
        wr32(d, at, to_u32(v)?);
    } else {
        wr16(d, at, u16::try_from(v).map_err(|_| Refusal::HeapLimit)?);
    }
    Ok(())
}

impl<'a> Meta<'a> {
    fn new(d: &'a [u8]) -> Result<Self, Refusal> {
        let m = layout(d)?;
        let find = |n: &str| {
            m.streams
                .iter()
                .find(|s| s.name == n)
                .map(|s| (m.root + s.offset, s.size))
        };
        let strings = find("#Strings").ok_or_else(|| damaged("#Strings"))?;
        let blob = find("#Blob").ok_or_else(|| damaged("#Blob"))?;
        Ok(Self {
            d,
            m,
            strings,
            blob,
        })
    }

    fn str_at(&self, i: usize) -> Result<&'a str, Refusal> {
        let at = self.strings.0 + i;
        let rest = self
            .d
            .get(at..self.strings.0 + self.strings.1)
            .ok_or_else(|| damaged("string"))?;
        let end = rest
            .iter()
            .take(1024)
            .position(|&b| b == 0)
            .ok_or_else(|| damaged("string"))?;
        std::str::from_utf8(&rest[..end]).map_err(|_| damaged("string"))
    }

    fn blob_at(&self, i: usize) -> Result<&'a [u8], Refusal> {
        let at = self.blob.0 + i;
        let b0 = *self.d.get(at).ok_or_else(|| damaged("blob"))?;
        let (len, head) = if b0 & 0x80 == 0 {
            (usize::from(b0), 1)
        } else if b0 & 0xC0 == 0x80 {
            let b1 = *self.d.get(at + 1).ok_or_else(|| damaged("blob"))?;
            ((usize::from(b0 & 0x3F) << 8) | usize::from(b1), 2)
        } else {
            return Err(damaged("blob"));
        };
        self.d
            .get(at + head..at + head + len)
            .ok_or_else(|| damaged("blob"))
    }

    /// (scope, name, namespace) column values of a TypeRef row (0-based).
    fn type_ref(&self, row: usize) -> Result<(usize, usize, usize), Refusal> {
        let m = &self.m;
        let at = m.starts[TYPE_REF] + row * m.row_size[TYPE_REF];
        let rs = m.resolution_scope_size;
        Ok((
            idx(self.d, at, rs)?,
            idx(self.d, at + rs, m.str_size)?,
            idx(self.d, at + rs + m.str_size, m.str_size)?,
        ))
    }

    /// (class, name, signature) column values of a MemberRef row (0-based).
    fn member_ref(&self, row: usize) -> Result<(usize, usize, usize), Refusal> {
        let m = &self.m;
        let at = m.starts[MEMBER_REF] + row * m.row_size[MEMBER_REF];
        let p = m.member_ref_parent_size;
        Ok((
            idx(self.d, at, p)?,
            idx(self.d, at + p, m.str_size)?,
            idx(self.d, at + p + m.str_size, m.blob_size())?,
        ))
    }

    fn rows(&self, t: usize) -> usize {
        if self.m.valid & (1 << t) != 0 {
            self.m.rows[t] as usize
        } else {
            0
        }
    }

    /// The class (namespace, name) a MemberRef's parent names, if a TypeRef.
    fn parent(&self, class: usize) -> Result<Option<(&'a str, &'a str)>, Refusal> {
        if class & 7 != 1 || class >> 3 == 0 {
            return Ok(None);
        }
        let (_, name, ns) = self.type_ref((class >> 3) - 1)?;
        Ok(Some((self.str_at(ns)?, self.str_at(name)?)))
    }

    /// MemberRef rows (0-based) to move, with their move.
    fn found(&self, moves: &[Move]) -> Result<Vec<(usize, Move)>, Refusal> {
        let mut out = Vec::new();
        for r in 0..self.rows(MEMBER_REF).min(200_000) {
            let (class, name, sig) = self.member_ref(r)?;
            let Some((ns, cls)) = self.parent(class)? else {
                continue;
            };
            let name = self.str_at(name)?;
            if let Some(mv) = moves
                .iter()
                .find(|mv| mv.namespace == ns && mv.class == cls && mv.method == name)
                && self.blob_at(sig)? == mv.signature
            {
                out.push((r, *mv));
            }
        }
        Ok(out)
    }
}

/// The moves `data` needs (none when it calls none of them).
pub fn needed(data: &[u8], moves: &[Move]) -> Vec<Move> {
    Meta::new(data)
        .and_then(|m| m.found(moves))
        .map(|v| {
            let mut out: Vec<Move> = Vec::new();
            for (_, mv) in v {
                if !out.contains(&mv) {
                    out.push(mv);
                }
            }
            out
        })
        .unwrap_or_default()
}

/// Patches `data` and checks the result; the original is not changed.
pub fn patch(data: &[u8], moves: &[Move]) -> Result<Vec<u8>, Refusal> {
    let out = rewrite(data, moves)?;
    verify(data, &out, moves)?;
    Ok(out)
}

fn rewrite(data: &[u8], moves: &[Move]) -> Result<Vec<u8>, Refusal> {
    let h = headers(data)?;
    let meta = Meta::new(data)?;
    let m = &meta.m;
    screen_file(data, &h, m)?;
    let found = meta.found(moves)?;
    if found.is_empty() {
        return Err(Refusal::NothingToDo);
    }

    // #Strings: the old heap (without padding) and the new names.
    let old_strings = &data[meta.strings.0..meta.strings.0 + meta.strings.1];
    let used = old_strings
        .iter()
        .rposition(|&b| b != 0)
        .map_or(1, |p| p + 2);
    let mut strings = old_strings[..used.min(old_strings.len())].to_vec();
    if strings.last() != Some(&0) {
        strings.push(0);
    }
    let mut added: Vec<(&str, usize)> = Vec::new();
    let mut add = |s: &'static str, strings: &mut Vec<u8>| -> usize {
        if let Some((_, i)) = added.iter().find(|(x, _)| *x == s) {
            return *i;
        }
        let i = strings.len();
        strings.extend_from_slice(s.as_bytes());
        strings.push(0);
        added.push((s, i));
        i
    };

    // New TypeRef rows, one per new class: the old row's scope and
    // namespace, the new name.
    let tr_rows = meta.rows(TYPE_REF);
    let mut new_types: Vec<(&'static str, usize)> = Vec::new(); // class, 1-based row
    let mut new_rows: Vec<u8> = Vec::new();
    let mut member_changes: Vec<(usize, usize, usize)> = Vec::new(); // row, class, name
    for (r, mv) in &found {
        let (class, _, _) = meta.member_ref(*r)?;
        let old_tr = (class >> 3) - 1;
        let row = match new_types.iter().find(|(c, _)| *c == mv.new_class) {
            Some((_, row)) => *row,
            None => {
                let (scope, _, ns) = meta.type_ref(old_tr)?;
                let name = add(mv.new_class, &mut strings);
                let mut b = vec![0u8; m.row_size[TYPE_REF]];
                put(&mut b, 0, m.resolution_scope_size, scope)?;
                put(&mut b, m.resolution_scope_size, m.str_size, name)?;
                put(&mut b, m.resolution_scope_size + m.str_size, m.str_size, ns)?;
                new_rows.extend_from_slice(&b);
                let row = tr_rows + new_types.len() + 1;
                new_types.push((mv.new_class, row));
                row
            }
        };
        let name = if mv.new_method == mv.method {
            meta.member_ref(*r)?.1
        } else {
            add(mv.new_method, &mut strings)
        };
        member_changes.push((*r, (row << 3) | 1, name));
    }
    strings.resize(align(strings.len(), 4), 0);
    if m.str_size == 2 && strings.len() >= 0x1_0000 {
        return Err(Refusal::HeapLimit);
    }
    // Index sizes must not change: TypeRef stays below the smallest coded
    // index limit it is part of (HasCustomAttribute, 5 tag bits).
    if tr_rows + new_types.len() >= 1 << 11 {
        return Err(Refusal::NoRoom);
    }

    // #~: the new rows at the end of TypeRef, its row count + n, the
    // moved MemberRef rows' class and name.
    let base = m.tables;
    let (ts, tsize) = m
        .streams
        .iter()
        .find(|s| s.name == "#~")
        .map(|s| (m.root + s.offset, s.size))
        .ok_or_else(|| damaged("#~"))?;
    if ts != base {
        return Err(damaged("#~"));
    }
    let mut tables = data
        .get(ts..ts + tsize)
        .ok_or_else(|| damaged("#~"))?
        .to_vec();
    let count_at = m.counts_at - base + 4 * (m.valid & ((1 << TYPE_REF) - 1)).count_ones() as usize;
    wr32(&mut tables, count_at, to_u32(tr_rows + new_types.len())?);
    let insert_at = m.starts[TYPE_REF] + tr_rows * m.row_size[TYPE_REF] - base;
    tables.splice(insert_at..insert_at, new_rows.iter().copied());
    let shift = new_rows.len();
    for (r, class, name) in member_changes {
        let at = m.starts[MEMBER_REF] + r * m.row_size[MEMBER_REF] - base + shift;
        put(&mut tables, at, m.member_ref_parent_size, class)?;
        put(&mut tables, at + m.member_ref_parent_size, m.str_size, name)?;
    }
    emit(data, &h, m, &strings, &tables)
}

/// Reads the patched image back: same assembly, references, literals and
/// imports; every section byte; every stream but `#Strings` (prefix kept)
/// and `#~`; in `#~` the old TypeRef rows unchanged, the new ones naming
/// the new classes in the old scope, every MemberRef the same except the
/// moved ones, which name the new class and method with the same
/// signature; all other table bytes unchanged.
fn verify(old: &[u8], new: &[u8], moves: &[Move]) -> Result<(), Refusal> {
    let fail = |w: &str| Refusal::Verify(w.to_string());
    let a = pe_facts::parse(old).map_err(|e| Refusal::Damaged(e.to_string()))?;
    let b = pe_facts::parse(new).map_err(|e| Refusal::Verify(e.to_string()))?;
    let (da, db) = match (&a.dotnet, &b.dotnet) {
        (Some(x), Some(y)) => (x, y),
        _ => return Err(fail("no metadata")),
    };
    if da.assembly != db.assembly
        || da.paths != db.paths
        || a.imports != b.imports
        || da.references != db.references
    {
        return Err(fail("assembly, references, literals or imports differ"));
    }
    same_sections(old, new)?;
    let o = Meta::new(old)?;
    let n = Meta::new(new).map_err(|e| fail(&e.to_string()))?;
    if o.m.streams.len() != n.m.streams.len() {
        return Err(fail("streams"));
    }
    for (x, y) in o.m.streams.iter().zip(&n.m.streams) {
        if x.name != y.name {
            return Err(fail("stream order"));
        }
        let xb = &old[o.m.root + x.offset..o.m.root + x.offset + x.size];
        let yb = new
            .get(n.m.root + y.offset..n.m.root + y.offset + y.size)
            .ok_or_else(|| fail("stream"))?;
        match x.name.as_str() {
            "#Strings" => {
                let used = xb.iter().rposition(|&b| b != 0).map_or(0, |p| p + 1);
                if yb.get(..used) != Some(&xb[..used]) {
                    return Err(fail("#Strings"));
                }
            }
            "#~" => {}
            _ => {
                if xb != yb {
                    return Err(fail(&x.name));
                }
            }
        }
    }
    // Row counts: only TypeRef grows.
    let added = n
        .rows(TYPE_REF)
        .checked_sub(o.rows(TYPE_REF))
        .ok_or_else(|| fail("TypeRef"))?;
    for t in 0..64 {
        if t != TYPE_REF && o.m.rows[t] != n.m.rows[t] {
            return Err(fail("row counts"));
        }
    }
    if o.m.valid != n.m.valid || o.m.row_size != n.m.row_size {
        return Err(fail("table layout"));
    }
    for r in 0..o.rows(TYPE_REF) {
        if o.type_ref(r)? != n.type_ref(r)? {
            return Err(fail("TypeRef rows"));
        }
    }
    let moved = o.found(moves)?;
    for r in 0..o.rows(MEMBER_REF) {
        let (oc, on, os) = o.member_ref(r)?;
        let (nc, nn, ns) = n.member_ref(r)?;
        if o.blob_at(os)? != n.blob_at(ns)? {
            return Err(fail("signature"));
        }
        match moved.iter().find(|(row, _)| *row == r) {
            None => {
                if (oc, on) != (nc, nn) {
                    return Err(fail("MemberRef rows"));
                }
            }
            Some((_, mv)) => {
                let Some((pns, pcls)) = n.parent(nc)? else {
                    return Err(fail("moved parent"));
                };
                if pns != mv.namespace || pcls != mv.new_class || n.str_at(nn)? != mv.new_method {
                    return Err(fail("moved MemberRef"));
                }
                if (nc >> 3) <= o.rows(TYPE_REF) {
                    return Err(fail("moved to an old TypeRef"));
                }
                let old_scope = o.type_ref((oc >> 3) - 1)?.0;
                if n.type_ref((nc >> 3) - 1)?.0 != old_scope {
                    return Err(fail("moved scope"));
                }
            }
        }
    }
    // Every other table byte: before TypeRef's end and after MemberRef's
    // end, shifted by the added rows.
    let ins = added * o.m.row_size[TYPE_REF];
    let o_end_tr = o.m.starts[TYPE_REF] + o.rows(TYPE_REF) * o.m.row_size[TYPE_REF];
    let n_end_tr = n.m.starts[TYPE_REF] + o.rows(TYPE_REF) * n.m.row_size[TYPE_REF];
    let hdr_o = &old[o.m.tables..o.m.counts_at];
    let hdr_n = &new[n.m.tables..n.m.counts_at];
    if hdr_o != hdr_n {
        return Err(fail("#~ header"));
    }
    let first_o = old
        .get(o.m.starts[0]..o.m.starts[TYPE_REF])
        .ok_or_else(|| fail("#~"))?;
    let first_n = new
        .get(n.m.starts[0]..n.m.starts[TYPE_REF])
        .ok_or_else(|| fail("#~"))?;
    if first_o != first_n {
        return Err(fail("tables before TypeRef"));
    }
    let mid_o = old
        .get(o_end_tr..o.m.starts[MEMBER_REF])
        .ok_or_else(|| fail("#~"))?;
    let mid_n = new
        .get(n_end_tr + ins..n.m.starts[MEMBER_REF])
        .ok_or_else(|| fail("#~"))?;
    if mid_o != mid_n {
        return Err(fail("tables between"));
    }
    let tsize = |mm: &pe_facts::MetaLayout| {
        mm.streams
            .iter()
            .find(|s| s.name == "#~")
            .map_or(0, |s| s.size)
    };
    let o_end_mr = o.m.starts[MEMBER_REF] + o.rows(MEMBER_REF) * o.m.row_size[MEMBER_REF];
    let n_end_mr = n.m.starts[MEMBER_REF] + n.rows(MEMBER_REF) * n.m.row_size[MEMBER_REF];
    let tail_o = old
        .get(o_end_mr..o.m.tables + tsize(&o.m))
        .ok_or_else(|| fail("#~"))?;
    let tail_n = new
        .get(n_end_mr..n_end_mr + tail_o.len())
        .ok_or_else(|| fail("#~"))?;
    if tail_o != tail_n {
        return Err(fail("tables after MemberRef"));
    }
    if !needed(new, moves).is_empty() {
        return Err(fail("a moved call is left"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pe_facts::test_files::{dotnet_section_raw, pe_with_opts};

    /// A script with Module, TypeRef (SHVDN.NativeMemory, GTA.Game),
    /// MemberRef (FindPattern, ReadFloat, a FindPattern of another
    /// signature, Game.Pause), Assembly and AssemblyRef rows.
    fn script() -> Vec<u8> {
        let mut strings = vec![0u8];
        let mut add = |x: &str| {
            let i = strings.len() as u16;
            strings.extend_from_slice(x.as_bytes());
            strings.push(0);
            i
        };
        let module = add("m.dll");
        let shvdn = add("SHVDN");
        let nm = add("NativeMemory");
        let gta = add("GTA");
        let game = add("Game");
        let fp = add("FindPattern");
        let rf = add("ReadFloat");
        let pause = add("Pause");
        let own = add("Shop");
        let core = add("ScriptHookVDotNet");
        let mut blob = vec![0u8];
        let mut sig = |b: &[u8]| {
            let i = blob.len() as u16;
            blob.push(b.len() as u8);
            blob.extend_from_slice(b);
            i
        };
        let s_fp = sig(&[0x00, 0x02, 0x0F, 0x05, 0x0E, 0x0E]);
        let s_rf = sig(&[0x00, 0x01, 0x0C, 0x18]);
        let s_fp3 = sig(&[0x00, 0x03, 0x0F, 0x05, 0x0E, 0x0E, 0x18]);
        let s_pause = sig(&[0x00, 0x01, 0x01, 0x02]);
        let w = |t: &mut Vec<u8>, v: u16| t.extend_from_slice(&v.to_le_bytes());
        let mut t = vec![0u8; 24];
        t[4] = 2;
        let valid: u64 = 1 | (1 << 1) | (1 << 0x0A) | (1 << 0x20) | (1 << 0x23);
        t[8..16].copy_from_slice(&valid.to_le_bytes());
        for n in [1u32, 2, 4, 1, 1] {
            t.extend_from_slice(&n.to_le_bytes());
        }
        // Module: Generation, Name, Mvid, EncId, EncBaseId.
        w(&mut t, 0);
        w(&mut t, module);
        for _ in 0..3 {
            w(&mut t, 0);
        }
        // TypeRef: ResolutionScope = AssemblyRef 1 (tag 2), Name, Namespace.
        for (name, ns) in [(nm, shvdn), (game, gta)] {
            w(&mut t, (1 << 2) | 2);
            w(&mut t, name);
            w(&mut t, ns);
        }
        // MemberRef: Class = TypeRef n (tag 1), Name, Signature.
        for (tr, name, s) in [
            (1u16, fp, s_fp),
            (1, rf, s_rf),
            (1, fp, s_fp3),
            (2, pause, s_pause),
        ] {
            w(&mut t, (tr << 3) | 1);
            w(&mut t, name);
            w(&mut t, s);
        }
        // Assembly.
        t.extend_from_slice(&0x8004u32.to_le_bytes());
        for v in [1u16, 0, 0, 0] {
            w(&mut t, v);
        }
        t.extend_from_slice(&0u32.to_le_bytes());
        w(&mut t, 0);
        w(&mut t, own);
        w(&mut t, 0);
        // AssemblyRef.
        for v in [3u16, 6, 0, 0] {
            w(&mut t, v);
        }
        t.extend_from_slice(&0u32.to_le_bytes());
        w(&mut t, 0);
        w(&mut t, core);
        w(&mut t, 0);
        w(&mut t, 0);
        pe_with_opts(
            &dotnet_section_raw(&t, &strings, &blob),
            0,
            0x1000,
            true,
            0x200,
        )
    }

    #[test]
    fn moved_methods_are_pointed_at_their_new_class() {
        let old = script();
        let names = |d: &[u8]| -> Vec<(String, String, String)> {
            let m = Meta::new(d).expect("meta");
            (0..m.rows(MEMBER_REF))
                .map(|r| {
                    let (c, n, _) = m.member_ref(r).expect("row");
                    let (ns, cls) = m.parent(c).expect("p").expect("typeref");
                    (
                        ns.to_string(),
                        cls.to_string(),
                        m.str_at(n).expect("s").to_string(),
                    )
                })
                .collect()
        };
        assert_eq!(
            needed(&old, SHVDN_MOVES)
                .iter()
                .map(|m| m.method)
                .collect::<Vec<_>>(),
            ["FindPattern", "ReadFloat"]
        );
        let new = patch(&old, SHVDN_MOVES).expect("patched");
        let s = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(
            names(&new),
            [
                s("SHVDN", "MemScanner", "FindPatternNaive"),
                s("SHVDN", "MemDataMarshal", "ReadFloat"),
                // Another signature is left alone.
                s("SHVDN", "NativeMemory", "FindPattern"),
                s("GTA", "Game", "Pause"),
            ]
        );
        assert!(needed(&new, SHVDN_MOVES).is_empty());
        assert_eq!(patch(&new, SHVDN_MOVES), Err(Refusal::NothingToDo));
    }

    #[test]
    fn the_game_must_have_the_new_places_and_not_the_old_one() {
        let core = |names: &[&str]| {
            let mut v = vec![0u8];
            for n in names {
                v.extend_from_slice(n.as_bytes());
                v.push(0);
            }
            v
        };
        assert!(game_has_moves(&core(&[
            "MemScanner",
            "FindPatternNaive",
            "MemDataMarshal"
        ])));
        assert!(!game_has_moves(&core(&[
            "MemScanner",
            "FindPatternNaive",
            "MemDataMarshal",
            "FindPattern"
        ])));
        assert!(!game_has_moves(&core(&["NativeMemory", "FindPattern"])));
    }
}
