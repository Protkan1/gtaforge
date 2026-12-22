//! Multi-part archives (A45): which files form one set, which one is the
//! first, and a reader that sees a byte-split set as one file.
//!
//! Naming schemes (case-insensitive):
//! - `name.part1.rar`, `name.part01.rar`, … (RAR, new naming);
//! - `name.rar`, `name.r00`, `name.r01`, … (RAR, old naming; after `r99`
//!   come `s00`, `t00`, …);
//! - `name.7z.001`, `name.zip.001`, … (7-Zip's byte split).
//!
//! Parts are only looked for next to the dropped file. The list of a set
//! stops at the first missing number; a set cut short is noticed when the
//! archive is read ([`Set::next_missing`] names the file to ask for).

use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// How the parts of a set are named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scheme {
    /// `base.partN.rar`; `width` digits (from the first part's name).
    RarPart { base: String, width: usize },
    /// `base.rar`, `base.r00`, `base.r01`, …
    RarOld { base: String },
    /// `base.001`, `base.002`, … where `base` ends in `.7z` or `.zip`.
    Split { base: String, width: usize },
}

/// One multi-part set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub scheme: Scheme,
    /// Existing parts in order, the first part first.
    pub parts: Vec<PathBuf>,
}

impl Set {
    pub fn first(&self) -> &Path {
        &self.parts[0]
    }

    /// RAR sets are read volume by volume (`intake::rar`); byte-split sets are read with [`PartsReader`].
    pub fn is_rar(&self) -> bool {
        !matches!(self.scheme, Scheme::Split { .. })
    }

    /// The name of the part after the last one found.
    pub fn next_missing(&self) -> String {
        self.part_name(self.parts.len())
    }

    /// The file name of part `i` (0-based), whether it exists or not.
    pub fn part_name(&self, i: usize) -> String {
        part_name(&self.scheme, i)
    }

    /// Total size of all parts.
    pub fn packed(&self) -> u64 {
        self.parts
            .iter()
            .filter_map(|p| fs::metadata(p).ok())
            .map(|m| m.len())
            .sum()
    }
}

/// The file name of part `i` (0-based).
fn part_name(scheme: &Scheme, i: usize) -> String {
    match scheme {
        Scheme::RarPart { base, width } => format!("{base}.part{:0width$}.rar", i + 1),
        Scheme::RarOld { base } if i == 0 => format!("{base}.rar"),
        Scheme::RarOld { base } => {
            let n = i - 1;
            // r00..r99, s00..s99, …, z99.
            let letter = char::from(b'r' + u8::try_from(n / 100).unwrap_or(u8::MAX - b'r'));
            format!("{base}.{letter}{:02}", n % 100)
        }
        Scheme::Split { base, width } => format!("{base}.{:0width$}", i + 1),
    }
}

/// Splits `s` into (stem, digits) when it ends in ASCII digits.
fn trailing_digits(s: &str) -> Option<(&str, &str)> {
    let cut = s.trim_end_matches(|c: char| c.is_ascii_digit());
    (cut.len() < s.len()).then(|| (cut, &s[cut.len()..]))
}

/// The scheme and 0-based index of `name`, `None` for a single file.
/// `exists(name)` says whether a sibling file exists (to tell a lone
/// `name.rar` from the first part of an old-style set).
fn classify(name: &str, exists: &dyn Fn(&str) -> bool) -> Option<(Scheme, usize)> {
    let lower = name.to_ascii_lowercase();
    if let Some(stem) = lower.strip_suffix(".rar") {
        let base_len = stem.len();
        if let Some((pre, digits)) = trailing_digits(stem)
            && let Some(base) = pre.strip_suffix(".part")
            && !digits.is_empty()
        {
            let n: usize = digits.parse().ok()?;
            let base = name[..base.len()].to_string();
            return (n >= 1).then_some((
                Scheme::RarPart {
                    base,
                    width: digits.len(),
                },
                n - 1,
            ));
        }
        let base = name[..base_len].to_string();
        return exists(&format!("{base}.r00")).then_some((Scheme::RarOld { base }, 0));
    }
    let (stem, ext) = lower.rsplit_once('.')?;
    // `.r00` … `.z99`
    if ext.len() == 3
        && let [l, d1, d2] = ext.as_bytes()
        && (b'r'..=b'z').contains(l)
        && d1.is_ascii_digit()
        && d2.is_ascii_digit()
    {
        let base = name[..stem.len()].to_string();
        let n = usize::from(l - b'r') * 100 + usize::from(d1 - b'0') * 10 + usize::from(d2 - b'0');
        return exists(&format!("{base}.rar")).then_some((Scheme::RarOld { base }, n + 1));
    }
    if ext.len() >= 3 && ext.bytes().all(|b| b.is_ascii_digit()) {
        let n: usize = ext.parse().ok()?;
        if n >= 1 && (stem.ends_with(".7z") || stem.ends_with(".zip")) {
            let base = name[..stem.len()].to_string();
            return Some((
                Scheme::Split {
                    base,
                    width: ext.len(),
                },
                n - 1,
            ));
        }
    }
    None
}

/// The set `path` belongs to (any part may be given), `None` for a file
/// that is not part of a set.
pub fn set_of(path: &Path) -> Option<Set> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name()?.to_str()?;
    let exists = |n: &str| dir.join(n).is_file();
    let (scheme, _) = classify(name, &exists)?;
    let mut parts = Vec::new();
    loop {
        let p = dir.join(part_name(&scheme, parts.len()));
        if !p.is_file() {
            break;
        }
        parts.push(p);
        if parts.len() > 10_000 {
            break;
        }
    }
    // The first part itself must exist; otherwise this is not a set we can
    // open, and the caller reports the dropped file as it is.
    if parts.is_empty() {
        return None;
    }
    Some(Set { scheme, parts })
}

/// The first part to use for a dropped file, and whether it is a set.
pub fn first_part(path: &Path) -> PathBuf {
    set_of(path).map_or_else(|| path.to_path_buf(), |s| s.first().to_path_buf())
}

/// The name the first part of `path`'s set must have, also when that file
/// is missing. `None` when the name does not look like a part.
pub fn first_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    classify(name, &|_| true).map(|(scheme, _)| part_name(&scheme, 0))
}

/// The files of a byte-split set read as one stream.
#[derive(Debug)]
pub struct PartsReader {
    files: Vec<(fs::File, u64)>,
    total: u64,
    pos: u64,
}

impl PartsReader {
    pub fn open(parts: &[PathBuf]) -> io::Result<Self> {
        let mut files = Vec::with_capacity(parts.len());
        let mut total = 0;
        for p in parts {
            let f = fs::File::open(p)?;
            let len = f.metadata()?.len();
            total += len;
            files.push((f, len));
        }
        Ok(Self {
            files,
            total,
            pos: 0,
        })
    }

    pub fn len(&self) -> u64 {
        self.total
    }

    pub fn is_empty(&self) -> bool {
        self.total == 0
    }
}

impl Read for PartsReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut start = 0u64;
        for (f, len) in &mut self.files {
            if self.pos < start + *len {
                let off = self.pos - start;
                f.seek(SeekFrom::Start(off))?;
                let want = usize::try_from((*len - off).min(buf.len() as u64)).unwrap_or(buf.len());
                let n = f.read(&mut buf[..want])?;
                self.pos += n as u64;
                return Ok(n);
            }
            start += *len;
        }
        Ok(0)
    }
}

impl Seek for PartsReader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let new = match to {
            SeekFrom::Start(n) => i128::from(n),
            SeekFrom::End(d) => i128::from(self.total) + i128::from(d),
            SeekFrom::Current(d) => i128::from(self.pos) + i128::from(d),
        };
        if new < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "seek before start",
            ));
        }
        self.pos = u64::try_from(new).unwrap_or(u64::MAX);
        Ok(self.pos)
    }
}

/// For a byte-split 7z set: the length the archive needs (from its start
/// header), so a missing last part is noticed before reading.
pub fn sevenz_needed_len(r: &mut impl Read) -> io::Result<Option<u64>> {
    let mut h = [0u8; 32];
    if r.read_exact(&mut h).is_err() || h[..6] != [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C] {
        return Ok(None);
    }
    let off = u64::from_le_bytes(h[12..20].try_into().unwrap_or_default());
    let size = u64::from_le_bytes(h[20..28].try_into().unwrap_or_default());
    Ok(off.checked_add(size).and_then(|v| v.checked_add(32)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(dir: &Path, names: &[&str]) {
        for n in names {
            fs::write(dir.join(n), n.as_bytes()).expect("w");
        }
    }

    #[test]
    fn names_of_every_scheme() {
        let rp = Scheme::RarPart {
            base: "Map".into(),
            width: 2,
        };
        assert_eq!(part_name(&rp, 0), "Map.part01.rar");
        assert_eq!(part_name(&rp, 11), "Map.part12.rar");
        let ro = Scheme::RarOld { base: "Map".into() };
        assert_eq!(part_name(&ro, 0), "Map.rar");
        assert_eq!(part_name(&ro, 1), "Map.r00");
        assert_eq!(part_name(&ro, 101), "Map.s00");
        let sp = Scheme::Split {
            base: "Map.7z".into(),
            width: 3,
        };
        assert_eq!(part_name(&sp, 0), "Map.7z.001");
    }

    #[test]
    fn any_part_leads_to_the_whole_set() {
        let t = tempfile::tempdir().expect("t");
        let d = t.path();
        touch(
            d,
            &[
                "City.part1.rar",
                "City.part2.rar",
                "City.part3.rar",
                "Old.rar",
                "Old.r00",
                "Old.r01",
                "Big.7z.001",
                "Big.7z.002",
                "Pack.zip.001",
                "Lone.rar",
                "notes.001",
            ],
        );
        let s = set_of(&d.join("City.part2.rar")).expect("set");
        assert_eq!(s.parts.len(), 3);
        assert_eq!(s.first(), d.join("City.part1.rar"));
        assert!(s.is_rar());
        assert_eq!(s.next_missing(), "City.part4.rar");
        let o = set_of(&d.join("Old.r01")).expect("old");
        assert_eq!(
            o.parts,
            vec![d.join("Old.rar"), d.join("Old.r00"), d.join("Old.r01")]
        );
        assert_eq!(
            set_of(&d.join("Old.rar")).expect("old first").parts.len(),
            3
        );
        let b = set_of(&d.join("Big.7z.002")).expect("7z");
        assert_eq!(b.first(), d.join("Big.7z.001"));
        assert!(!b.is_rar());
        assert_eq!(set_of(&d.join("Pack.zip.001")).expect("zip").parts.len(), 1);
        assert!(set_of(&d.join("Lone.rar")).is_none(), "a single RAR");
        assert!(set_of(&d.join("notes.001")).is_none(), "not 7z / zip");
        assert_eq!(first_part(&d.join("Lone.rar")), d.join("Lone.rar"));
        assert_eq!(
            first_part(&d.join("City.part3.rar")),
            d.join("City.part1.rar")
        );
    }

    #[test]
    fn a_gap_ends_the_list_and_a_missing_first_part_is_no_set() {
        let t = tempfile::tempdir().expect("t");
        let d = t.path();
        touch(d, &["A.part1.rar", "A.part3.rar", "B.part2.rar"]);
        let a = set_of(&d.join("A.part3.rar")).expect("a");
        assert_eq!(a.parts.len(), 1);
        assert_eq!(a.next_missing(), "A.part2.rar");
        assert!(set_of(&d.join("B.part2.rar")).is_none());
    }

    #[test]
    fn the_reader_joins_parts_and_seeks_across_them() {
        let t = tempfile::tempdir().expect("t");
        let d = t.path();
        let data: Vec<u8> = (0..=255u8).cycle().take(10_000).collect();
        let mut parts = Vec::new();
        for (i, chunk) in data.chunks(3_000).enumerate() {
            let p = d.join(format!("x.zip.{:03}", i + 1));
            fs::write(&p, chunk).expect("w");
            parts.push(p);
        }
        let mut r = PartsReader::open(&parts).expect("open");
        assert_eq!(r.len(), 10_000);
        let mut all = Vec::new();
        r.read_to_end(&mut all).expect("read");
        assert_eq!(all, data);
        r.seek(SeekFrom::Start(2_990)).expect("seek");
        let mut b = [0u8; 20];
        r.read_exact(&mut b).expect("across a border");
        assert_eq!(&b[..], &data[2_990..3_010]);
        r.seek(SeekFrom::End(-5)).expect("end");
        let mut tail = Vec::new();
        r.read_to_end(&mut tail).expect("tail");
        assert_eq!(tail, &data[9_995..]);
    }
}
