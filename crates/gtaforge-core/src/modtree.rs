//! `ModTree`: the files of one imported mod, each with a kind sniffed from
//! its content (never only from its extension).
//!
//! Handlers decide what a mod is from these kinds and from file names. Only
//! facts that can be read reliably are recorded here: the RPF7 magic and
//! encryption tag (`docs/rpf-format.md`), the RSC7 magic and version word,
//! the first XML element name, and the PE / .NET markers (PE/COFF layout,
//! Microsoft's public specification). Nothing is executed.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::intake::Imported;
use crate::rpf::format::{ENC_AES, ENC_NG, ENC_NONE, ENC_OPEN, MAGIC as RPF7_MAGIC, RSC7_MAGIC};

/// How an RPF archive is encrypted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RpfEncryption {
    None,
    Open,
    Aes,
    Ng,
    Unknown,
}

/// What a file is, as far as its bytes tell.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum FileKind {
    /// RPF7 archive.
    Rpf {
        encryption: RpfEncryption,
    },
    /// RSC7 resource (`.yft`, `.ytd`, `.ydr`, `.ymap`, …); `version` is the
    /// header's version word.
    Resource {
        version: u32,
    },
    /// XML document; `root` is the first element name (e.g. `CVehicleModelInfo__InitDataList`).
    Xml {
        root: String,
    },
    /// Windows PE image (`.asi`, `.dll`, `.exe`); `dotnet` = has a CLR header.
    Pe {
        dotnet: bool,
    },
    /// Human-readable text (`readme.txt`, `install.txt`, `.ini`, `.lua`, `.cs`, …).
    Text,
    Image,
    Other,
}

/// One file of a mod.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModFile {
    /// Path relative to the mod root, `/`-separated.
    pub rel: String,
    pub size: u64,
    pub kind: FileKind,
}

impl ModFile {
    /// File name (last path component).
    pub fn name(&self) -> &str {
        self.rel.rsplit('/').next().unwrap_or(&self.rel)
    }

    /// Lower-case extension without the dot ("" if none).
    pub fn ext(&self) -> String {
        self.name()
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default()
    }

    /// Parent folder (`""` for files at the root).
    pub fn dir(&self) -> &str {
        self.rel.rsplit_once('/').map_or("", |(d, _)| d)
    }
}

/// All files of one imported mod.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModTree {
    pub id: String,
    pub name: String,
    #[serde(skip)]
    pub root: PathBuf,
    /// Sorted by `rel`.
    pub files: Vec<ModFile>,
}

impl ModTree {
    /// Sniffs every file of an import.
    pub fn from_import(imp: &Imported) -> io::Result<Self> {
        let mut files = Vec::with_capacity(imp.files.len());
        for f in &imp.files {
            let kind = sniff(&imp.root.join(&f.rel), &f.rel, f.size)?;
            files.push(ModFile {
                rel: f.rel.clone(),
                size: f.size,
                kind,
            });
        }
        Ok(Self {
            id: imp.id.clone(),
            name: imp.source_name.clone(),
            root: imp.root.clone(),
            files,
        })
    }

    /// Re-reads a stored mod folder (e.g. an installed mod in the mod store).
    pub fn from_dir(id: &str, name: &str, root: &Path) -> io::Result<Self> {
        fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, u64)>) -> io::Result<()> {
            for item in fs::read_dir(dir)? {
                let item = item?;
                let p = item.path();
                if item.file_type()?.is_dir() {
                    walk(root, &p, out)?;
                } else {
                    let rel = p
                        .strip_prefix(root)
                        .unwrap_or(&p)
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.push((rel, item.metadata()?.len()));
                }
            }
            Ok(())
        }
        let mut list = Vec::new();
        walk(root, root, &mut list)?;
        let mut files = Vec::with_capacity(list.len());
        for (rel, size) in list {
            let kind = sniff(&root.join(&rel), &rel, size)?;
            files.push(ModFile { rel, size, kind });
        }
        Ok(Self::from_files(id, name, root, files))
    }

    /// Builds a tree from already known files (tests, handlers' sub-trees).
    pub fn from_files(id: &str, name: &str, root: &Path, files: Vec<ModFile>) -> Self {
        let mut files = files;
        files.sort_by(|a, b| a.rel.cmp(&b.rel));
        Self {
            id: id.into(),
            name: name.into(),
            root: root.to_path_buf(),
            files,
        }
    }

    pub fn get(&self, rel: &str) -> Option<&ModFile> {
        self.files
            .binary_search_by(|f| f.rel.as_str().cmp(rel))
            .ok()
            .map(|i| &self.files[i])
    }

    /// Absolute path of a file in the staging folder.
    pub fn path(&self, rel: &str) -> PathBuf {
        rel.split('/').fold(self.root.clone(), |p, s| p.join(s))
    }

    /// Reads a small text file (at most `max` bytes), lossy UTF-8, BOM removed.
    pub fn read_text(&self, rel: &str, max: u64) -> io::Result<String> {
        let mut buf = Vec::new();
        fs::File::open(self.path(rel))?
            .take(max)
            .read_to_end(&mut buf)?;
        let s = String::from_utf8(buf).unwrap_or_else(|e| windows_1252(e.as_bytes()));
        Ok(s.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(s))
    }

    /// The author's notes: text files named like a readme, and any `.txt`,
    /// `.md` or `.nfo` file (these are never installed).
    /// Folders of `.oiv` packages: `.../x.oiv/assembly.xml`, or a dropped
    /// `.oiv` file (its `assembly.xml` at the root, root element `package`;
    /// folder `""`).
    pub fn oiv_dirs(&self) -> Vec<String> {
        let mut dirs: Vec<String> = self
            .files
            .iter()
            .filter(|f| {
                f.name().eq_ignore_ascii_case("assembly.xml")
                    && (f.dir().to_ascii_lowercase().ends_with(".oiv")
                        || matches!(&f.kind, FileKind::Xml { root } if root == "package"))
            })
            .map(|f| f.dir().to_string())
            .collect();
        dirs.sort();
        dirs.dedup();
        dirs
    }

    pub fn readmes(&self) -> Vec<&ModFile> {
        self.files
            .iter()
            .filter(|f| {
                f.kind == FileKind::Text
                    && (is_readme(f.name()) || NOTE_EXTS.contains(&f.ext().as_str()))
            })
            .collect()
    }
}

/// Text in the Windows-1252 code page (notes of older mods; WHATWG
/// encoding table); bytes it leaves undefined become U+FFFD.
pub fn windows_1252(b: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{FFFD}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{FFFD}',
        '\u{017D}', '\u{FFFD}', '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{FFFD}', '\u{017E}', '\u{0178}',
    ];
    b.iter()
        .map(|&c| match c {
            0x80..=0x9F => HIGH[usize::from(c - 0x80)],
            _ => char::from(c),
        })
        .collect()
}

/// `readme*`, `install*`, `instructions*`, `changelog*` text files.
pub fn is_readme(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let stem = n.rsplit_once('.').map_or(n.as_str(), |(s, _)| s);
    [
        "readme",
        "read me",
        "install",
        "instructions",
        "changelog",
        "notes",
    ]
    .iter()
    .any(|p| {
        stem.starts_with(p) || stem.contains(&format!("_{p}")) || stem.contains(&format!(" {p}"))
    }) && (n.ends_with(".txt") || n.ends_with(".md") || !n.contains('.'))
}

/// Documents for people (`readme.docx`, a PDF manual): shown, never installed.
pub fn is_document(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [".docx", ".doc", ".pdf", ".rtf", ".odt", ".html", ".htm"]
        .iter()
        .any(|e| n.ends_with(e))
}

/// Extensions that are always notes, never mod content.
const NOTE_EXTS: &[&str] = &["txt", "md", "nfo"];
const TEXT_EXTS: &[&str] = &[
    "txt", "md", "ini", "cfg", "lua", "cs", "vb", "json", "log", "nfo",
];
const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "dds", "webp"];

/// Sniffs one file. Reads at most a few KiB, except for PE files, whose
/// headers are read in place.
pub fn sniff(path: &Path, rel: &str, size: u64) -> io::Result<FileKind> {
    let mut f = fs::File::open(path)?;
    let mut head = vec![0u8; 4096];
    let mut n = 0;
    while n < head.len() {
        match f.read(&mut head[n..])? {
            0 => break,
            k => n += k,
        }
    }
    head.truncate(n);
    let le32 = |at: usize| {
        head.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if le32(0) == Some(RPF7_MAGIC) {
        let encryption = match le32(12) {
            Some(ENC_NONE) => RpfEncryption::None,
            Some(ENC_OPEN) => RpfEncryption::Open,
            Some(ENC_AES) => RpfEncryption::Aes,
            Some(ENC_NG) => RpfEncryption::Ng,
            _ => RpfEncryption::Unknown,
        };
        return Ok(FileKind::Rpf { encryption });
    }
    if le32(0) == Some(RSC7_MAGIC) {
        return Ok(FileKind::Resource {
            version: le32(4).unwrap_or(0),
        });
    }
    if head.starts_with(b"MZ") {
        return Ok(pe_kind(path, size)?.unwrap_or(FileKind::Other));
    }
    if let Some(root) = xml_root(&head) {
        return Ok(FileKind::Xml { root });
    }
    // A long comment before the root element (a real handling.meta has a
    // few KB of notes): look further, up to 64 KiB.
    let starts_xml = head
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(&head)
        .trim_ascii_start()
        .starts_with(b"<");
    if starts_xml && n == 4096 {
        let mut more = Vec::new();
        f.take(60 * 1024).read_to_end(&mut more)?;
        head.extend_from_slice(&more);
        if let Some(root) = xml_root(&head) {
            return Ok(FileKind::Xml { root });
        }
    }
    let ext = rel
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    if IMAGE_EXTS.contains(&ext.as_str()) {
        return Ok(FileKind::Image);
    }
    // An empty notes file (seen in a real mod) is still a note.
    if head.is_empty() && NOTE_EXTS.contains(&ext.as_str()) {
        return Ok(FileKind::Text);
    }
    // Notes in a Windows code page (Mai Shiranui's ReadMe: 0x95 bullets) are
    // notes too; other text types must be UTF-8.
    let utf8 = std::str::from_utf8(&head).is_ok()
        || NOTE_EXTS.contains(&ext.as_str())
        || is_readme(rel.rsplit('/').next().unwrap_or(rel));
    let looks_text = !head.is_empty() && !head.contains(&0) && utf8;
    if looks_text
        && (TEXT_EXTS.contains(&ext.as_str()) || is_readme(rel.rsplit('/').next().unwrap_or(rel)))
    {
        return Ok(FileKind::Text);
    }
    Ok(FileKind::Other)
}

/// First element name of an XML document (after BOM, `<?xml …?>`, comments).
pub(crate) fn xml_root(head: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(head).ok().or_else(|| {
        // A truncated multi-byte character at the end of the window.
        let cut = head.len().saturating_sub(3);
        (cut..head.len())
            .rev()
            .find_map(|i| std::str::from_utf8(&head[..i]).ok())
    })?;
    let mut s = s.strip_prefix('\u{feff}').unwrap_or(s).trim_start();
    if !s.starts_with('<') {
        return None;
    }
    loop {
        if let Some(rest) = s.strip_prefix("<?") {
            s = rest.split_once("?>")?.1.trim_start();
        } else if let Some(rest) = s.strip_prefix("<!--") {
            s = rest.split_once("-->")?.1.trim_start();
        } else if let Some(rest) = s.strip_prefix("<!") {
            s = rest.split_once('>')?.1.trim_start();
        } else {
            let rest = s.strip_prefix('<')?;
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '-' | '.'))
                .collect();
            return (!name.is_empty()).then_some(name);
        }
    }
}

/// PE/COFF: `e_lfanew` at 0x3C, `PE\0\0`, optional header magic 0x10B
/// (PE32) or 0x20B (PE32+); the CLR runtime header is data directory 14.
/// Source: Microsoft "PE Format" documentation.
fn pe_kind(path: &Path, size: u64) -> io::Result<Option<FileKind>> {
    const MAX_HEADER: u64 = 64 * 1024;
    let mut buf = Vec::new();
    fs::File::open(path)?
        .take(MAX_HEADER.min(size))
        .read_to_end(&mut buf)?;
    let u16_at = |at: usize| {
        buf.get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let u32_at = |at: usize| {
        buf.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let Some(pe) = u32_at(0x3C).map(|v| v as usize) else {
        return Ok(None);
    };
    if buf.get(pe..pe + 4) != Some(b"PE\0\0".as_slice()) {
        return Ok(None);
    }
    let opt = pe + 24;
    let dirs = match u16_at(opt) {
        Some(0x10B) => opt + 96,
        Some(0x20B) => opt + 112,
        _ => return Ok(None),
    };
    let count = match u16_at(opt) {
        Some(0x10B) => u32_at(opt + 92),
        _ => u32_at(opt + 108),
    }
    .unwrap_or(0);
    let clr = if count > 14 {
        u32_at(dirs + 14 * 8).unwrap_or(0)
    } else {
        0
    };
    Ok(Some(FileKind::Pe { dotnet: clr != 0 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind_of(name: &str, data: &[u8]) -> FileKind {
        let t = tempfile::tempdir().expect("tmp");
        let p = t.path().join(name);
        fs::write(&p, data).expect("write");
        sniff(&p, name, data.len() as u64).expect("sniff")
    }

    /// Minimal PE image: DOS header, `PE\0\0`, COFF header, optional header
    /// with 16 data directories; `clr` sets directory 14.
    fn pe(pe32_plus: bool, clr: bool) -> Vec<u8> {
        let mut v = vec![0u8; 0x200];
        v[0..2].copy_from_slice(b"MZ");
        v[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        v[0x80..0x84].copy_from_slice(b"PE\0\0");
        let opt = 0x80 + 24;
        let (magic, count_at, dirs) = if pe32_plus {
            (0x20Bu16, opt + 108, opt + 112)
        } else {
            (0x10B, opt + 92, opt + 96)
        };
        v[opt..opt + 2].copy_from_slice(&magic.to_le_bytes());
        v[count_at..count_at + 4].copy_from_slice(&16u32.to_le_bytes());
        if clr {
            v[dirs + 112..dirs + 116].copy_from_slice(&0x2008u32.to_le_bytes());
        }
        v
    }

    #[test]
    fn rpf_encryption_is_read_from_the_header() {
        let mut h = b"7FPR".to_vec();
        h.extend_from_slice(&[1, 0, 0, 0, 16, 0, 0, 0]);
        let mut open = h.clone();
        open.extend_from_slice(b"OPEN");
        assert_eq!(
            kind_of("dlc.rpf", &open),
            FileKind::Rpf {
                encryption: RpfEncryption::Open
            }
        );
        let mut ng = h.clone();
        ng.extend_from_slice(&ENC_NG.to_le_bytes());
        assert_eq!(
            kind_of("x.bin", &ng),
            FileKind::Rpf {
                encryption: RpfEncryption::Ng
            }
        );
    }

    #[test]
    fn xml_after_a_long_comment_is_still_xml() {
        let mut x = "\u{feff}<?xml version=\"1.0\"?>\n<!-- ".to_string();
        x.push_str(&"notes \u{8003}".repeat(1000));
        x.push_str(" -->\n<CHandlingDataMgr></CHandlingDataMgr>");
        assert!(x.len() > 4096);
        assert_eq!(
            kind_of("handling.meta", x.as_bytes()),
            FileKind::Xml {
                root: "CHandlingDataMgr".into()
            }
        );
    }

    #[test]
    fn resources_xml_pe_text_and_images() {
        let mut rsc = b"RSC7".to_vec();
        rsc.extend_from_slice(&162u32.to_le_bytes());
        assert_eq!(
            kind_of("car.yft", &rsc),
            FileKind::Resource { version: 162 }
        );
        assert_eq!(
            kind_of(
                "vehicles.meta",
                "\u{feff}<?xml version=\"1.0\"?>\n<!-- c -->\n<CVehicleModelInfo__InitDataList>"
                    .as_bytes()
            ),
            FileKind::Xml {
                root: "CVehicleModelInfo__InitDataList".into()
            }
        );
        assert_eq!(
            kind_of("a.asi", &pe(true, false)),
            FileKind::Pe { dotnet: false }
        );
        assert_eq!(
            kind_of("Script.dll", &pe(false, true)),
            FileKind::Pe { dotnet: true }
        );
        assert_eq!(kind_of("fake.dll", b"MZ but nothing else"), FileKind::Other);
        assert_eq!(
            kind_of("readme.txt", b"Put the folder in lml"),
            FileKind::Text
        );
        assert_eq!(kind_of("README", b"plain"), FileKind::Text);
        assert_eq!(kind_of("ReadMe.txt", b"\x95 Added Kimono"), FileKind::Text);
        assert_eq!(windows_1252(b"\x95 caf\xe9"), "\u{2022} caf\u{e9}");
        assert_eq!(kind_of("settings.ini", b"\x95 bullet"), FileKind::Other);
        assert_eq!(kind_of("shot.png", b"\x89PNG\r\n"), FileKind::Image);
        assert_eq!(kind_of("data.bin", &[0, 1, 2, 3]), FileKind::Other);
    }

    #[test]
    fn readme_names() {
        for n in [
            "readme.txt",
            "README.md",
            "install_instructions.txt",
            "Car - Readme.txt",
            "installation.txt",
        ] {
            assert!(is_readme(n), "{n}");
        }
        for n in ["vehicles.meta", "install.xml", "carcols.meta"] {
            assert!(!is_readme(n), "{n}");
        }
    }

    #[test]
    fn helpers_on_files() {
        let f = ModFile {
            rel: "Add-On/car/dlc.rpf".into(),
            size: 1,
            kind: FileKind::Other,
        };
        assert_eq!(
            (f.name(), f.ext().as_str(), f.dir()),
            ("dlc.rpf", "rpf", "Add-On/car")
        );
    }
}
