//! Where a mod is in the game and which of its settings the user should
//! know about (M4 close, owner 2026-12-01).
//!
//! Location, from sources that need no guessing:
//! 1. `data/mod-facts.json` (owner-approved entries, matched by a file's
//!    sha256, like `data/known-issues.json`);
//! 2. a Menyoo placement file's `ReferenceCoords` (A38);
//! 3. coordinates the author wrote in a readme as `X <n> Y <n> Z <n>`.
//!
//! The binary `.ymap` is not read for it (no documented layout; A41).
//!
//! Settings come only from `data/mod-facts.json`: file, `[section]`, key,
//! the suggested value and what it does. GTAForge reads the current value
//! from the game and changes it through the journal (`SETTING_TX`).

use serde::{Deserialize, Serialize};

use crate::modtree::{FileKind, ModTree};

const FACTS_JSON: &str = include_str!("../../../data/mod-facts.json");

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Coords {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// A place in the game and where GTAForge learnt it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    #[serde(flatten)]
    pub at: Coords,
    /// `facts` (owner data), `menyoo` / `mapEditor` (placement file),
    /// `readme`.
    pub source: &'static str,
}

/// A setting of a mod the user should know about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingFact {
    /// Game-relative settings file (`.ini`).
    pub file: String,
    pub section: String,
    pub key: String,
    pub suggested: String,
    /// What it does: an i18n code (`settingAbout.<code>`).
    pub about: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FactEntry {
    pub sha256: String,
    /// Size of the file (only files of this size are hashed).
    pub size: u64,
    pub name: String,
    /// The author forbids changing the mod's files: GTAForge never offers
    /// the compatibility patch for it (owner rule, 2026-12-02).
    #[serde(default)]
    pub no_patch: bool,
    #[serde(default)]
    pub location: Option<Coords>,
    #[serde(default)]
    pub settings: Vec<SettingFact>,
    /// Files the handlers leave unrecognised and where the author (or the
    /// mod's own code) puts them: mapped for the user (M4 close).
    #[serde(default)]
    pub files: Vec<FilePlacement>,
    pub source: String,
}

/// An unrecognised file of a mod and its place: `root` (game folder) or
/// `scripts` (the manual-mapping targets, A30).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePlacement {
    /// The file name in the mod.
    pub name: String,
    pub to: String,
}

#[derive(Deserialize)]
struct FactsFile {
    entries: Vec<FactEntry>,
}

/// Entries of `data/mod-facts.json` (validated by a test).
pub fn facts() -> Vec<FactEntry> {
    parse_facts(FACTS_JSON).unwrap_or_default()
}

pub fn parse_facts(json: &str) -> Result<Vec<FactEntry>, String> {
    let f: FactsFile = serde_json::from_str(json).map_err(|e| e.to_string())?;
    for e in &f.entries {
        if !crate::hash::is_sha256(&e.sha256) {
            return Err(format!("{}: sha256 is not a sha256", e.name));
        }
        for f in &e.files {
            if f.name.contains('/')
                || f.name.contains('\\')
                || !["root", "scripts"].contains(&f.to.as_str())
            {
                return Err(format!("{}: bad file placement {}", e.name, f.name));
            }
        }
        for s in &e.settings {
            if !crate::kept_settings::is_settings_file(&s.file)
                || !s.file.to_ascii_lowercase().ends_with(".ini")
            {
                return Err(format!(
                    "{}: {} is not an .ini settings file",
                    e.name, s.file
                ));
            }
        }
    }
    Ok(f.entries)
}

/// The sizes of the files the entries name.
pub fn sizes(entries: &[FactEntry]) -> crate::compat::Sizes {
    Some(entries.iter().map(|e| e.size).collect())
}

/// Mappings (`rel` -> `root` / `scripts`) for unrecognised files the entry
/// places.
pub fn auto_mappings(
    entry: &FactEntry,
    unclaimed: &[String],
) -> std::collections::BTreeMap<String, String> {
    let mut out = std::collections::BTreeMap::new();
    for f in &entry.files {
        if let Some(rel) = unclaimed.iter().find(|r| {
            r.rsplit('/')
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case(&f.name))
        }) {
            out.insert(rel.clone(), f.to.clone());
        }
    }
    out
}

/// The entry one of `hashes` matches.
pub fn entry_for<'a>(entries: &'a [FactEntry], hashes: &[String]) -> Option<&'a FactEntry> {
    entries
        .iter()
        .find(|e| hashes.iter().any(|h| h.eq_ignore_ascii_case(&e.sha256)))
}

/// Where the mod is: owner data first, then a Menyoo file, then a readme.
pub fn location(tree: &ModTree, entry: Option<&FactEntry>) -> Option<Location> {
    if let Some(at) = entry.and_then(|e| e.location) {
        return Some(Location {
            at,
            source: "facts",
        });
    }
    for f in &tree.files {
        if matches!(&f.kind, FileKind::Xml { root } if root.eq_ignore_ascii_case("SpoonerPlacements"))
            && let Ok(text) = tree.read_text(&f.rel, 16 << 20)
            && let Some(at) = menyoo_reference(&text)
        {
            return Some(Location {
                at,
                source: "menyoo",
            });
        }
        if matches!(&f.kind, FileKind::Xml { root } if root.eq_ignore_ascii_case("Map"))
            && let Ok(text) = tree.read_text(&f.rel, 16 << 20)
            && let Some(at) = map_editor_point(&text)
        {
            return Some(Location {
                at,
                source: "mapEditor",
            });
        }
    }
    for f in tree
        .files
        .iter()
        .filter(|f| matches!(f.kind, FileKind::Text))
    {
        if let Ok(text) = tree.read_text(&f.rel, 256 << 10)
            && let Some(at) = readme_coords(&text)
        {
            return Some(Location {
                at,
                source: "readme",
            });
        }
    }
    None
}

/// `<ReferenceCoords><X>..</X><Y>..</Y><Z>..</Z></ReferenceCoords>`.
pub fn menyoo_reference(xml: &str) -> Option<Coords> {
    let doc = crate::xmldom::parse(xml.trim_start_matches('\u{feff}')).ok()?;
    let r = doc.child("ReferenceCoords")?;
    let n = |k: &str| r.text_at(k)?.trim().parse::<f64>().ok();
    Some(Coords {
        x: n("X")?,
        y: n("Y")?,
        z: n("Z")?,
    })
}

/// A Map Editor map's teleport or loading point, else its first object.
pub fn map_editor_point(xml: &str) -> Option<Coords> {
    let doc = crate::xmldom::parse(xml.trim_start_matches('\u{feff}')).ok()?;
    let xyz = |e: &crate::xmldom::Element| {
        let n = |k: &str| e.text_at(k)?.trim().parse::<f64>().ok();
        Some(Coords {
            x: n("X")?,
            y: n("Y")?,
            z: n("Z")?,
        })
    };
    if let Some(meta) = doc.child("Metadata") {
        for k in ["TeleportPoint", "LoadingPoint"] {
            if let Some(c) = meta.child(k).and_then(xyz) {
                return Some(c);
            }
        }
    }
    doc.child("Objects")?
        .children_named("MapObject")
        .find_map(|o| o.child("Position").and_then(xyz))
}

/// `X <n> Y <n> Z <n>` (also with `:` or `=`), as authors write a teleport
/// point in a readme.
pub fn readme_coords(text: &str) -> Option<Coords> {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == ',' || c == ':' || c == '=')
        .filter(|w| !w.is_empty())
        .collect();
    for i in 0..words.len().saturating_sub(5) {
        let label = |j: usize, l: &str| words[i + j].eq_ignore_ascii_case(l);
        let num = |j: usize| words[i + j].parse::<f64>().ok();
        if label(0, "X")
            && label(2, "Y")
            && label(4, "Z")
            && let (Some(x), Some(y), Some(z)) = (num(1), num(3), num(5))
            && (-10_000.0..=10_000.0).contains(&x)
            && (-10_000.0..=10_000.0).contains(&y)
            && (-500.0..=3_000.0).contains(&z)
        {
            return Some(Coords { x, y, z });
        }
    }
    None
}

/// The value of `[section] key` in an `.ini` text (case-insensitive names).
pub fn ini_get(text: &str, section: &str, key: &str) -> Option<String> {
    let mut current = String::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(s) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            current = s.trim().to_string();
        } else if current.eq_ignore_ascii_case(section)
            && !t.starts_with(';')
            && !t.starts_with('#')
            && let Some((k, v)) = t.split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            return Some(v.trim().to_string());
        }
    }
    None
}

/// `text` with `[section] key` set to `value`; `None` when the key is not
/// there (GTAForge never adds keys a mod does not have).
pub fn ini_set(text: &str, section: &str, key: &str, value: &str) -> Option<String> {
    let crlf = text.contains("\r\n");
    let mut current = String::new();
    let mut found = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(s) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            current = s.trim().to_string();
        } else if !found
            && current.eq_ignore_ascii_case(section)
            && !t.starts_with(';')
            && !t.starts_with('#')
            && let Some((k, _)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            out.push(format!("{}={value}", k.trim_end()));
            found = true;
            continue;
        }
        out.push(line.to_string());
    }
    if !found {
        return None;
    }
    let nl = if crlf { "\r\n" } else { "\n" };
    let mut s = out.join(nl);
    if text.ends_with('\n') {
        s.push_str(nl);
    }
    Some(s)
}

/// The journal plan that sets `[section] key` of the game's settings file
/// to `value` (`kept_settings::SETTING_TX`; undone like any transaction).
/// The new file is written to `work`.
pub fn setting_plan(
    game_root: &std::path::Path,
    work: &std::path::Path,
    s: &SettingFact,
    value: &str,
) -> Result<crate::journal::Plan, String> {
    let path = game_root.join(&s.file);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", s.file))?;
    let new = ini_set(&text, &s.section, &s.key, value)
        .ok_or_else(|| format!("{}: no [{}] {}", s.file, s.section, s.key))?;
    std::fs::create_dir_all(work).map_err(|e| e.to_string())?;
    let out = work.join(format!("setting-{}.ini", uuid::Uuid::new_v4()));
    std::fs::write(&out, new).map_err(|e| e.to_string())?;
    let first = s.file.split('/').next().unwrap_or_default().to_string();
    let data_folders = if crate::policy::rel_path(&s.file)
        .is_ok_and(|r| crate::policy::check_write(&r, true, true).is_err())
        && crate::policy::data_folder_ok(&first)
    {
        vec![first]
    } else {
        Vec::new()
    };
    Ok(crate::journal::Plan {
        kind: crate::kept_settings::SETTING_TX.into(),
        label: format!("{} [{}] {}={value}", s.file, s.section, s.key),
        ops: vec![crate::journal::Op::Put {
            rel: s.file.clone(),
            source: out,
            expected_replace: true,
        }],
        data_folders,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_facts_are_valid() {
        let f = parse_facts(FACTS_JSON).expect("valid");
        assert!(!f.is_empty());
        let bad = r#"{"entries":[{"sha256":"x","name":"n","source":"s"}]}"#;
        assert!(parse_facts(bad).is_err());
    }

    #[test]
    fn locations_from_menyoo_and_readmes() {
        let x = "<?xml version=\"1.0\"?><SpoonerPlacements><ReferenceCoords><X>-636.242981</X><Y>5099.2124</Y><Z>129.354599</Z></ReferenceCoords></SpoonerPlacements>";
        let c = menyoo_reference(x).expect("coords");
        assert!((c.x + 636.242_981).abs() < 1e-6 && (c.z - 129.354_599).abs() < 1e-6);
        let r = "Use any trainer to teleport to the starting grid:\n       X -5984.0   Y 1604.8   Z 64.5\n";
        assert_eq!(
            readme_coords(r),
            Some(Coords {
                x: -5984.0,
                y: 1604.8,
                z: 64.5
            })
        );
        assert_eq!(
            readme_coords("X: 10, Y: 20, Z: 30"),
            Some(Coords {
                x: 10.0,
                y: 20.0,
                z: 30.0
            })
        );
        assert_eq!(readme_coords("Version X 2 Y and Z"), None);
    }

    #[test]
    fn ini_get_and_set_keep_the_file() {
        let t = "[General]\r\nInteractKey=E\r\n\r\n[Blips]\r\nEnableDoorBlips=false\r\n";
        assert_eq!(
            ini_get(t, "blips", "enabledoorblips").as_deref(),
            Some("false")
        );
        let s = ini_set(t, "Blips", "EnableDoorBlips", "true").expect("set");
        assert_eq!(
            s,
            "[General]\r\nInteractKey=E\r\n\r\n[Blips]\r\nEnableDoorBlips=true\r\n"
        );
        assert!(ini_set(t, "Blips", "Missing", "1").is_none());
    }
}
