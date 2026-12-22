//! GTAForge mod packs (`.gfpack`, M7a): a list of installed mods another
//! player can install the same way.
//!
//! A pack holds **no mod files** (owner, 2026-12-21, A121): per mod only its
//! name, version, archive name, sha256 (the mod id), install answers, car
//! model names and a download link. GTAForge never downloads from the links
//! (A125); the user downloads and drops the archives, and a dropped archive
//! is matched by its sha256.
//!
//! A pack is untrusted input: a zip with one `manifest.json`, size-limited,
//! checked field by field; nothing in it is executed.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::Path;

use crate::answers;
use crate::db::{Db, DbError};
use crate::mod_install::{self, InstallError};

/// The answer key a mod's download link is kept under.
pub const LINK_KEY: &str = "pack:link";
/// File extension of a pack.
pub const EXTENSION: &str = "gfpack";
const KIND: &str = "gtaforge-pack";
const FORMAT: u32 = 1;
const MANIFEST: &str = "manifest.json";
/// The largest manifest read (a list, never mod files).
const MAX_MANIFEST: u64 = 4 << 20;
const MAX_MODS: usize = 5000;
const MAX_TEXT: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pack {
    pub kind: String,
    pub format: u32,
    pub name: String,
    /// `legacy` / `enhanced`.
    pub edition: String,
    pub build: Option<u32>,
    /// Dependency id → installed version (SHVDN, LML, …).
    #[serde(default)]
    pub deps: BTreeMap<String, String>,
    pub mods: Vec<PackMod>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackMod {
    /// sha256 of the archive (the mod id).
    pub id: String,
    /// Archive name as it was dropped.
    pub archive: String,
    /// Name shown to the user.
    pub title: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub link: Option<String>,
    /// Install answers (variants, conflict choices, renames).
    #[serde(default)]
    pub answers: BTreeMap<String, String>,
    /// Switched on in the Garage.
    pub enabled: bool,
    /// Car / ped model names as installed.
    #[serde(default)]
    pub models: Vec<PackModel>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackModel {
    pub name: String,
    /// The mod's own name when GTAForge renamed it.
    #[serde(default)]
    pub original: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error("not a GTAForge mod pack: {0}")]
    Invalid(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("database: {0}")]
    Db(#[from] DbError),
    #[error("install data: {0}")]
    Install(#[from] InstallError),
}

impl PackError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "E_PACK_INVALID",
            Self::Io(_) => "E_IO",
            Self::Db(_) | Self::Install(_) => "E_DB",
        }
    }
}

/// A link GTAForge keeps: `http(s)://…`, no spaces, not too long.
pub fn clean_link(raw: &str) -> Option<String> {
    let s = raw.trim();
    let lower = s.to_ascii_lowercase();
    let ok = (lower.starts_with("https://") || lower.starts_with("http://"))
        && s.len() <= MAX_TEXT
        && s.len() > "https://".len()
        && !s.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then(|| s.to_string())
}

/// The download link Windows noted on a downloaded file
/// (`Zone.Identifier`: `ReferrerUrl`, else `HostUrl`). Not every browser
/// writes it (local check 2026-12-21: rare), so it only fills a gap.
pub fn zone_link(file: &Path) -> Option<String> {
    let mut stream = file.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    let mut text = String::new();
    std::fs::File::open(Path::new(&stream))
        .ok()?
        .take(64 * 1024)
        .read_to_string(&mut text)
        .ok()?;
    zone_link_in(&text)
}

fn zone_link_in(text: &str) -> Option<String> {
    let value = |key: &str| {
        text.lines()
            .filter_map(|l| l.trim().split_once('='))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case(key))
            .and_then(|(_, v)| clean_link(v))
    };
    value("ReferrerUrl").or_else(|| value("HostUrl"))
}

/// Remembers a mod's link (`None` or an unusable text removes it).
pub fn set_link(db: &Db, mod_id: &str, link: Option<&str>) -> Result<Option<String>, DbError> {
    let clean = link.and_then(clean_link);
    answers::save(db, mod_id, LINK_KEY, clean.as_deref())?;
    Ok(clean)
}

/// Keeps a link found on the dropped file when the mod has none yet.
pub fn remember_zone_link(db: &Db, mod_id: &str, file: &Path) -> Result<(), DbError> {
    if answers::load(db, mod_id)?.contains_key(LINK_KEY) {
        return Ok(());
    }
    if let Some(l) = zone_link(file) {
        answers::save(db, mod_id, LINK_KEY, Some(&l))?;
    }
    Ok(())
}

/// The pack entries of installed or disabled mods `ids` (others skipped).
/// `title` and `version` give the shown name and a library's version.
pub fn export_mods(
    db: &Db,
    ids: &[String],
    title: &dyn Fn(&mod_install::InstalledMod) -> (String, Option<String>),
) -> Result<Vec<PackMod>, PackError> {
    let mut all: Vec<(mod_install::InstalledMod, bool)> = mod_install::installed(db)?
        .into_iter()
        .map(|m| (m, true))
        .collect();
    all.extend(
        mod_install::disabled(db)?
            .into_iter()
            .map(|d| (d.snapshot, false)),
    );
    let mut out = Vec::new();
    for id in ids {
        let Some((m, enabled)) = all.iter().find(|(m, _)| &m.id == id) else {
            continue;
        };
        let mut answers = answers::load(db, id)?;
        let link = answers.remove(LINK_KEY);
        let (shown, version) = title(m);
        let models = m
            .parts
            .iter()
            .flat_map(|p| {
                p.models
                    .iter()
                    .zip(p.renamed_from.iter().chain(std::iter::repeat(&None)))
                    .map(|(n, o)| PackModel {
                        name: n.clone(),
                        original: o.clone(),
                    })
            })
            .collect();
        out.push(PackMod {
            id: m.id.clone(),
            archive: m.name.clone(),
            title: shown,
            version,
            link,
            answers,
            enabled: *enabled,
            models,
        });
    }
    Ok(out)
}

/// A new pack around `mods`.
pub fn new_pack(
    name: &str,
    edition: &str,
    build: Option<u32>,
    deps: BTreeMap<String, String>,
    mods: Vec<PackMod>,
) -> Pack {
    Pack {
        kind: KIND.into(),
        format: FORMAT,
        name: name.into(),
        edition: edition.into(),
        build,
        deps,
        mods,
    }
}

/// Writes `pack` to `path` (a zip with `manifest.json`).
pub fn write(path: &Path, pack: &Pack) -> Result<(), PackError> {
    check(pack)?;
    let json = serde_json::to_vec_pretty(pack).map_err(|e| PackError::Invalid(e.to_string()))?;
    let tmp = path.with_extension("gfpack.tmp");
    {
        let file = std::fs::File::create(&tmp)?;
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(MANIFEST, opts)
            .map_err(|e| PackError::Invalid(e.to_string()))?;
        zip.write_all(&json)?;
        zip.finish()
            .map_err(|e| PackError::Invalid(e.to_string()))?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Reads and checks a pack.
pub fn read(path: &Path) -> Result<Pack, PackError> {
    let bad = |m: &str| PackError::Invalid(m.to_string());
    let file = std::fs::File::open(path)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| bad("not a zip"))?;
    let entry = zip.by_name(MANIFEST).map_err(|_| bad("no manifest.json"))?;
    if entry.size() > MAX_MANIFEST {
        return Err(bad("manifest too large"));
    }
    let mut bytes = Vec::new();
    entry.take(MAX_MANIFEST + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_MANIFEST {
        return Err(bad("manifest too large"));
    }
    let pack: Pack = serde_json::from_slice(&bytes).map_err(|e| bad(&e.to_string()))?;
    check(&pack)?;
    Ok(pack)
}

fn check(p: &Pack) -> Result<(), PackError> {
    let bad = |m: &str| Err(PackError::Invalid(m.to_string()));
    if p.kind != KIND {
        return bad("unknown kind");
    }
    if p.format != FORMAT {
        return bad("unknown format version");
    }
    if p.mods.len() > MAX_MODS {
        return bad("too many mods");
    }
    let long = |s: &str| s.len() > MAX_TEXT;
    if long(&p.name) || long(&p.edition) {
        return bad("text too long");
    }
    let mut seen = BTreeSet::new();
    for m in &p.mods {
        let hex = m.id.len() == 64 && m.id.bytes().all(|b| b.is_ascii_hexdigit());
        if !hex || !seen.insert(m.id.to_ascii_lowercase()) {
            return bad("bad or repeated mod id");
        }
        if long(&m.archive) || long(&m.title) || m.version.as_deref().is_some_and(long) {
            return bad("text too long");
        }
        if m.link.as_deref().is_some_and(|l| clean_link(l).is_none()) {
            return bad("bad link");
        }
        if m.answers.len() > 500
            || m.answers
                .iter()
                .any(|(k, v)| long(k) || long(v) || k == LINK_KEY)
        {
            return bad("bad answers");
        }
        if m.models.len() > 2000 || m.models.iter().any(|x| long(&x.name)) {
            return bad("bad models");
        }
    }
    Ok(())
}

/// Stores the pack's answers for its mods, so that the archives the user
/// drops are analysed and installed with the same choices. The link is
/// kept too. Returns how many mods got answers.
pub fn prepare_import(db: &Db, pack: &Pack) -> Result<usize, PackError> {
    let mut n = 0;
    for m in &pack.mods {
        let id = m.id.to_ascii_lowercase();
        for (k, v) in &m.answers {
            answers::save(db, &id, k, Some(v))?;
        }
        if !m.answers.is_empty() {
            n += 1;
        }
        if let Some(l) = &m.link {
            set_link(db, &id, Some(l))?;
        }
    }
    Ok(n)
}

/// Where a pack's mod stands on this PC.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum PackModState {
    /// Already in the Garage (installed or disabled).
    Installed,
    /// Its archive was dropped (same sha256).
    Ready,
    /// Not here yet.
    Waiting,
    /// An archive with the same name but another sha256 was dropped.
    OtherVersion { dropped: String },
}

/// The state of every mod of `pack`: `have` = ids in the Garage,
/// `dropped` = (id, archive name) of the archives in the current batch.
pub fn states(
    pack: &Pack,
    have: &BTreeSet<String>,
    dropped: &[(String, String)],
) -> Vec<(String, PackModState)> {
    pack.mods
        .iter()
        .map(|m| {
            let id = m.id.to_ascii_lowercase();
            let s = if have.contains(&id) {
                PackModState::Installed
            } else if dropped.iter().any(|(d, _)| d.eq_ignore_ascii_case(&id)) {
                PackModState::Ready
            } else if let Some((d, _)) = dropped
                .iter()
                .find(|(_, n)| n.eq_ignore_ascii_case(&m.archive))
            {
                PackModState::OtherVersion { dropped: d.clone() }
            } else {
                PackModState::Waiting
            };
            (id, s)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(c: char) -> String {
        std::iter::repeat_n(c, 64).collect()
    }

    fn pack_mod(c: char, archive: &str) -> PackMod {
        PackMod {
            id: id(c),
            archive: archive.into(),
            title: archive.into(),
            version: None,
            link: Some("https://example.com/mod".into()),
            answers: BTreeMap::from([("variant:x".into(), "a".into())]),
            enabled: true,
            models: vec![PackModel {
                name: "jdcar_2".into(),
                original: Some("jdcar".into()),
            }],
        }
    }

    #[test]
    fn links_are_web_links_only() {
        assert_eq!(clean_link(" https://a.b/c "), Some("https://a.b/c".into()));
        assert_eq!(clean_link("file:///c:/x"), None);
        assert_eq!(clean_link("javascript:alert(1)"), None);
        assert_eq!(clean_link("https://a b"), None);
        assert_eq!(clean_link("https://"), None);
    }

    #[test]
    fn the_zone_note_gives_the_page_before_the_file_host() {
        let t = "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://site.example/mod/1\r\nHostUrl=https://cdn.example/f.zip\r\n";
        assert_eq!(zone_link_in(t), Some("https://site.example/mod/1".into()));
        assert_eq!(
            zone_link_in("ZoneId=3\nHostUrl=https://cdn.example/f.zip"),
            Some("https://cdn.example/f.zip".into())
        );
        assert_eq!(zone_link_in("ZoneId=3\nReferrerUrl=about:internet"), None);
        assert_eq!(zone_link_in("ZoneId=3"), None);
    }

    #[test]
    fn a_pack_is_written_and_read_back_and_bad_ones_are_refused() {
        let d = tempfile::tempdir().expect("tmp");
        let p = d.path().join("x.gfpack");
        let pack = new_pack(
            "Co-op",
            "legacy",
            Some(3889),
            BTreeMap::new(),
            vec![pack_mod('a', "car.zip")],
        );
        write(&p, &pack).expect("write");
        assert_eq!(read(&p).expect("read"), pack);
        // The list is all there is: no mod file ever goes in (A121,
        // release-blockers 26).
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&p).expect("open")).expect("zip");
        assert_eq!(zip.len(), 1);
        assert!(zip.by_name(MANIFEST).is_ok());

        let mut twice = pack.clone();
        twice.mods.push(pack_mod('a', "again.zip"));
        assert!(write(&p, &twice).is_err());
        let mut link = pack.clone();
        link.mods[0].link = Some("file:///c:/windows".into());
        assert!(write(&p, &link).is_err());

        // A zip without the manifest, and a file that is no zip.
        let z = d.path().join("y.gfpack");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&z).expect("f"));
            w.start_file("other.txt", zip::write::SimpleFileOptions::default())
                .expect("s");
            w.write_all(b"x").expect("w");
            w.finish().expect("f");
        }
        assert!(matches!(read(&z), Err(PackError::Invalid(_))));
        std::fs::write(&z, b"not a zip").expect("w");
        assert!(matches!(read(&z), Err(PackError::Invalid(_))));
    }

    #[test]
    fn states_follow_the_sha256_and_flag_another_version() {
        let pack = new_pack(
            "p",
            "legacy",
            None,
            BTreeMap::new(),
            vec![
                pack_mod('a', "a.zip"),
                pack_mod('b', "b.zip"),
                pack_mod('c', "c.zip"),
                pack_mod('d', "d.zip"),
            ],
        );
        let have = BTreeSet::from([id('a')]);
        let dropped = vec![(id('b'), "b.zip".into()), (id('e'), "C.zip".into())];
        let s: Vec<PackModState> = states(&pack, &have, &dropped)
            .into_iter()
            .map(|(_, s)| s)
            .collect();
        assert_eq!(
            s,
            [
                PackModState::Installed,
                PackModState::Ready,
                PackModState::OtherVersion { dropped: id('e') },
                PackModState::Waiting,
            ]
        );
    }

    #[test]
    fn importing_stores_the_answers_and_the_link() {
        let db = Db::open_in_memory().expect("db");
        let pack = new_pack(
            "p",
            "legacy",
            None,
            BTreeMap::new(),
            vec![pack_mod('a', "a.zip")],
        );
        assert_eq!(prepare_import(&db, &pack).expect("import"), 1);
        let a = answers::load(&db, &id('a')).expect("load");
        assert_eq!(a.get("variant:x").map(String::as_str), Some("a"));
        assert_eq!(
            a.get(LINK_KEY).map(String::as_str),
            Some("https://example.com/mod")
        );
    }
}
