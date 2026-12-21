//! Replace mods (M5a): loose model and texture files that take the place of
//! a base-game vehicle, weapon or ped, installed as LML `<FileReplacement>`s
//! (A50).
//!
//! Proof, not guesses (A51): a file is claimed only when its name is the
//! name of a base-game model on the name lists (`crate::vanilla`), or that
//! name with a known suffix:
//! - vehicle `<model>.yft/.ytd`, `<model>_hi.yft`, `<model>+hi.ytd`;
//! - weapon `<model>.ydr/.ytd`, `<model>_hi.ydr`, attachments
//!   `<model>_<part>.ydr/.ytd` (e.g. `w_sb_smgmk2_mag1`);
//! - ped `<model>.yft/.ydd/.ytd/.ymt`, props `<model>_p.ydd/.ytd`.
//!
//! Verified in game (A58, R1/R2): a name-only `<FileReplacement>` replaces
//! the file of that name in whichever archive the game uses.
//!
//! Left alone: vehicle files when the mod also has an add-on car (its
//! `[Replace]` folder is an alternative the vehicle handler leaves out),
//! FiveM / Enhanced folders, ped component files inside a folder named like
//! a ped (`s_m_y_swat_01/jbib_000_u.ydd`: the name alone does not say which
//! ped's file it replaces in the game; note `ped_components_unsupported`).

use std::collections::{BTreeMap, BTreeSet};

use crate::engine::{Choice, Claim, Handler, Ignored, Note, PartDetail, PartKind, Question};
use crate::modtree::{FileKind, ModFile, ModTree};
use crate::vanilla::{is_vanilla_ped, is_vanilla_vehicle, is_vanilla_weapon};

/// What a replace mod replaces.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub enum ReplaceCategory {
    Vehicle,
    Weapon,
    Ped,
    /// A whole data file at a confirmed game path (M5b, A62).
    Data,
    /// The replace steps of an `.oiv` package (M5b, R10).
    Oiv,
    /// The `.awc` files of a sound archive (M5b B1, R7b).
    Sound,
    /// A base map block's collision (`.ybn`), by name (M5d, A77/A79).
    Map,
    /// Game files the mod's own instructions name with their archive
    /// (`.ycd` clip dictionaries, `.gfx` web pages), by name (A136).
    Game,
}

impl ReplaceCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vehicle => "vehicle",
            Self::Weapon => "weapon",
            Self::Ped => "ped",
            Self::Data => "data",
            Self::Oiv => "oiv",
            Self::Sound => "sound",
            Self::Map => "map",
            Self::Game => "game",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "vehicle" => Some(Self::Vehicle),
            "weapon" => Some(Self::Weapon),
            "ped" => Some(Self::Ped),
            "data" => Some(Self::Data),
            "oiv" => Some(Self::Oiv),
            "sound" => Some(Self::Sound),
            "map" => Some(Self::Map),
            "game" => Some(Self::Game),
            _ => None,
        }
    }
}

/// One file of a replace part: where it is in the mod and the game file
/// name it replaces (lower case).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceFile {
    pub rel: String,
    pub target: String,
    /// LML `<GamePath>` when the name alone is not enough (data files).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_path: Option<String>,
    /// Path inside the unencrypted archive `rel` (sound `.awc`, A66).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inner: Option<String>,
}

/// Facts of a replace claim.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceDetail {
    pub category: ReplaceCategory,
    /// Base-game model name, lower case.
    pub model: String,
    pub files: Vec<ReplaceFile>,
    /// The user keeps the installed mod's version of this model where this
    /// one conflicts with it (answer `replace:<model>:winner` = `keep`).
    #[serde(default)]
    pub keep_installed: bool,
}

/// Answer key (after `variant:`) of the conflict choice for `model`.
pub fn winner_key(model: &str) -> String {
    format!("{ANSWER_PREFIX}{model}:winner")
}

impl ReplaceDetail {
    /// Game file names this part replaces.
    pub fn targets(&self) -> BTreeSet<String> {
        self.files.iter().map(|f| f.target.clone()).collect()
    }
}

/// Answer prefix (after `variant:`) for the copy to use when a mod ships
/// one model's files twice: `replace:<model>` = folder.
pub const ANSWER_PREFIX: &str = "replace:";

#[derive(Debug, Default)]
pub struct ReplaceHandler {
    /// `replace:<model>` → chosen folder (from the stored answers).
    pub choices: BTreeMap<String, String>,
}

const EXTS: &[&str] = &["yft", "ytd", "ydr", "ydd", "ymt"];

/// Whole data files whose game path is confirmed in game (A62): file name,
/// XML root element, LML `<GamePath>`.
pub const DATA_FILES: &[(&str, &str, &str)] = &[
    // R4 (A58).
    (
        "handling.meta",
        "CHandlingDataMgr",
        "update:/common/data/handling.meta",
    ),
    // R8 (M5b).
    (
        "weapons.meta",
        "CWeaponInfoBlob",
        "update:/common/data/ai/weapons.meta",
    ),
    // M5d M3 (A77).
    (
        "water.xml",
        "WaterData",
        "update:/common/data/levels/gta5/water.xml",
    ),
];

/// Base-game data file names whose game path is not confirmed yet: noted
/// as "not supported yet" (A62), never installed.
const UNCONFIRMED_DATA: &[&str] = &[
    "vehicles.meta",
    "carcols.meta",
    "carvariations.meta",
    "vehiclelayouts.meta",
    "weaponcomponents.meta",
    "weaponanimations.meta",
    "peds.meta",
    "pedpersonality.ymt",
    "dispatch.meta",
    "explosion.meta",
];

/// Sound files GTAForge cannot install (A66): loose `.awc` files (their
/// archive is not known) and encrypted sound archives (never opened, rule
/// 4). `(loose, encrypted)` file names.
fn sound_leftovers(tree: &ModTree) -> (Vec<String>, Vec<String>) {
    let has_sound = !sound_archives(tree).is_empty();
    // A115: copies of an add-on sound pack's own files (FiveM resource,
    // documentation) are not loose sound files; the sound handler lists
    // them as copies.
    let variants = crate::handlers::vehicle::variant_roots(tree);
    let pack_sounds: Vec<String> = tree
        .files
        .iter()
        .filter(|f| f.name().eq_ignore_ascii_case("dlc.rpf"))
        .filter_map(|f| crate::handlers::map::sound_facts(tree, f))
        .flat_map(|d| d.sounds)
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let (mut loose, mut enc) = (Vec::new(), Vec::new());
    for f in &tree.files {
        let lower = f.rel.to_ascii_lowercase();
        let name = f.name().to_ascii_lowercase();
        let copy = variants
            .iter()
            .any(|(d, _)| !d.is_empty() && f.rel.starts_with(&format!("{d}/")))
            || pack_sounds.iter().any(|s| name.starts_with(s.as_str()));
        if lower.ends_with(".awc") && copy {
            continue;
        }
        if lower.ends_with(".awc") {
            loose.push(f.name().to_string());
        } else if lower.ends_with(".rpf")
            && !f.name().eq_ignore_ascii_case("dlc.rpf")
            && !is_open_rpf(f)
            && (has_sound || lower.contains("audio/sfx/"))
        {
            enc.push(f.name().to_string());
        }
    }
    (loose, enc)
}

fn is_open_rpf(f: &ModFile) -> bool {
    matches!(
        f.kind,
        FileKind::Rpf {
            encryption: crate::modtree::RpfEncryption::Open | crate::modtree::RpfEncryption::None
        }
    )
}

/// Unencrypted sound archives of the mod: `(rel, archive name lower case
/// without .rpf, .awc entry paths)`. LML replaces each `.awc` by
/// `audio:/sfx/<archive>/<file>.awc` (R7b, A66).
fn sound_archives(tree: &ModTree) -> Vec<(String, String, Vec<String>)> {
    let mut out = Vec::new();
    for f in &tree.files {
        let name = f.name().to_ascii_lowercase();
        if !is_open_rpf(f) || name == "dlc.rpf" {
            continue;
        }
        let Some(stem) = name.strip_suffix(".rpf") else {
            continue;
        };
        let Ok(file) = std::fs::File::open(tree.path(&f.rel)) else {
            continue;
        };
        let Ok(a) = crate::rpf::Archive::open(file) else {
            continue;
        };
        let awc: Vec<String> = a
            .list()
            .iter()
            .filter(|(_, e)| !e.kind.is_dir() && e.name.to_ascii_lowercase().ends_with(".awc"))
            .map(|(_, e)| e.path.clone())
            .collect();
        if !awc.is_empty() {
            out.push((f.rel.clone(), stem.to_string(), awc));
        }
    }
    out
}

/// Base-game archives a mod may ship whole, and the entries GTAForge takes
/// out of them to replace one by one, by name (A80). Replacing the whole
/// archive crashed the game (`ERR_GEN_ZLIB_2`, M5d round 1); the same files
/// one by one work. Only `paths.rpf` is verified.
const WHOLE_ARCHIVES: &[(&str, &str)] = &[("paths.rpf", ".ynd")];

/// Unencrypted copies of a base-game archive (`WHOLE_ARCHIVES`): `(rel,
/// archive name, entry paths)`.
fn whole_archives(tree: &ModTree) -> Vec<(String, &'static str, Vec<String>)> {
    let mut out = Vec::new();
    for f in &tree.files {
        let name = f.name().to_ascii_lowercase();
        let Some(&(archive, ext)) = WHOLE_ARCHIVES.iter().find(|(a, _)| *a == name) else {
            continue;
        };
        if !is_open_rpf(f) {
            continue;
        }
        let Ok(file) = std::fs::File::open(tree.path(&f.rel)) else {
            continue;
        };
        let Ok(a) = crate::rpf::Archive::open(file) else {
            continue;
        };
        let entries: Vec<String> = a
            .list()
            .iter()
            .filter(|(_, e)| !e.kind.is_dir() && e.name.to_ascii_lowercase().ends_with(ext))
            .map(|(_, e)| e.path.clone())
            .collect();
        if !entries.is_empty() {
            out.push((f.rel.clone(), archive, entries));
        }
    }
    out
}

/// The LML game path of a confirmed data file name (lower case).
pub fn data_game_path(name: &str) -> Option<&'static str> {
    DATA_FILES
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, _, p)| *p)
}

/// The mod is (or contains) a dlc pack, an add-on car or a FiveM resource:
/// its data files belong to that, never to the base game.
fn is_pack_mod(tree: &ModTree) -> bool {
    tree.files.iter().any(|f| {
        let n = f.name().to_ascii_lowercase();
        matches!(
            n.as_str(),
            "content.xml" | "setup2.xml" | "dlc.rpf" | "__resource.lua" | "fxmanifest.lua"
        ) || (n == "vehicles.meta" && !f.rel.split('/').any(|p| p.eq_ignore_ascii_case("replace")))
    })
}

/// A whole base-game data file at a confirmed path (its name and XML root).
fn match_data(f: &ModFile) -> Option<(ReplaceCategory, String)> {
    let name = f.name().to_ascii_lowercase();
    let FileKind::Xml { root } = &f.kind else {
        return None;
    };
    DATA_FILES
        .iter()
        .any(|(n, r, _)| *n == name && r == root)
        .then_some((ReplaceCategory::Data, name))
}

/// The package name of an `.oiv` folder (`a/My Mod.oiv` -> `my mod`).
/// A dropped `.oiv` file is the whole mod: its folder is `""` and its name
/// the mod's.
fn oiv_name(tree: &ModTree, dir: &str) -> String {
    let last = dir.rsplit('/').next().unwrap_or(dir);
    let last = if last.is_empty() {
        tree.name.as_str()
    } else {
        last
    };
    let lower = last.to_ascii_lowercase();
    lower.strip_suffix(".oiv").unwrap_or(&lower).to_string()
}

/// The package name in an `.oiv`'s `<metadata><name>`, if any.
fn oiv_title(tree: &ModTree, dir: &str) -> Option<String> {
    let text = tree.read_text(&in_dir(dir, "assembly.xml"), 1 << 20).ok()?;
    let doc = crate::xmldom::parse(text.trim_start_matches('\u{feff}')).ok()?;
    let name = doc
        .child("metadata")?
        .child("name")?
        .text
        .trim()
        .to_string();
    (!name.is_empty()).then_some(name)
}

/// `rel` inside `dir` (`""` is the mod's root).
fn in_dir(dir: &str, rel: &str) -> String {
    if dir.is_empty() {
        rel.to_string()
    } else {
        format!("{dir}/{rel}")
    }
}

fn oiv_dirs(tree: &ModTree) -> Vec<String> {
    tree.oiv_dirs()
}

/// Whether this handler installs the `.oiv` package in `dir` (every step a
/// replacement in a base-game archive, M5).
pub(crate) fn replace_package(tree: &ModTree, dir: &str) -> bool {
    oiv_steps(tree, dir).is_ok()
}

fn slash(p: &str) -> String {
    p.replace('\\', "/")
}

/// A base-game archive at the top of an `.oiv` (`x64*.rpf`,
/// `update\update.rpf`).
fn is_game_archive(path: &str) -> bool {
    let p = slash(path).to_ascii_lowercase();
    let p = p.trim_matches('/');
    p == "update/update.rpf" || (p.starts_with("x64") && p.ends_with(".rpf") && !p.contains('/'))
}

fn walk_oiv(
    el: &crate::xmldom::Element,
    base: &str,
    out: &mut Vec<(String, String)>,
) -> Result<(), String> {
    for c in &el.children {
        match c.name.as_str() {
            "archive" => walk_oiv(c, base, out)?,
            "add" => {
                let src = c.attr("source").ok_or("add")?;
                let dest = slash(c.text.trim());
                let name = dest
                    .rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
                if !EXTS.contains(&ext) {
                    return Err(name);
                }
                out.push((
                    format!("{base}/{}", slash(src).trim_start_matches('/')),
                    name,
                ));
            }
            n => return Err(n.to_string()),
        }
    }
    Ok(())
}

/// The replace steps of one `.oiv`: `(source rel, game file name)` for every
/// `<add>` of a resource file into a base-game archive (R10: a name-only
/// `<FileReplacement>` gives the same result). `Err` names the first step
/// that is something else (XML edits, other archives, deletes).
fn oiv_steps(tree: &ModTree, dir: &str) -> Result<Vec<(String, String)>, String> {
    let bad = || "assembly.xml".to_string();
    let text = tree
        .read_text(&in_dir(dir, "assembly.xml"), 1 << 20)
        .map_err(|_| bad())?;
    let doc = crate::xmldom::parse(text.trim_start_matches('\u{feff}')).map_err(|_| bad())?;
    let content = doc.child("content").ok_or_else(bad)?;
    let base = in_dir(dir, "content");
    let mut out = Vec::new();
    for op in &content.children {
        let path = op.attr("path").unwrap_or_default();
        if op.name != "archive" {
            return Err(op.name.clone());
        }
        if !is_game_archive(path) {
            return Err(path.to_string());
        }
        walk_oiv(op, &base, &mut out)?;
    }
    if out.is_empty() {
        return Err(bad());
    }
    Ok(out)
}

/// The kinds of steps of an `.oiv` package, each with the targets it
/// touches (for counting). Kinds are note codes `oiv_kind_*`.
fn oiv_step_kinds(tree: &ModTree, dir: &str, out: &mut BTreeMap<&'static str, BTreeSet<String>>) {
    let Ok(text) = tree.read_text(&in_dir(dir, "assembly.xml"), 1 << 20) else {
        return;
    };
    let Ok(doc) = crate::xmldom::parse(text.trim_start_matches('\u{feff}')) else {
        return;
    };
    let Some(content) = doc.child("content") else {
        return;
    };
    fn walk(
        el: &crate::xmldom::Element,
        archive: &str,
        out: &mut BTreeMap<&'static str, BTreeSet<String>>,
    ) {
        for c in &el.children {
            let mut put = |k: &'static str, v: String| {
                out.entry(k).or_default().insert(v.to_ascii_lowercase());
            };
            match c.name.as_str() {
                "archive" => {
                    let p = slash(c.attr("path").unwrap_or_default());
                    let inside = if archive.is_empty() {
                        p.trim_matches('/').to_string()
                    } else {
                        format!("{archive}/{}", p.trim_matches('/'))
                    };
                    walk(c, &inside, out);
                }
                "text" | "xml" => {
                    let p = slash(c.attr("path").unwrap_or_default());
                    let name = p.rsplit('/').next().unwrap_or_default().to_string();
                    put("oiv_kind_text_edit", name);
                }
                "delete" => put("oiv_kind_delete", slash(c.text.trim())),
                "add" => {
                    let dest = slash(c.text.trim());
                    let name = dest
                        .rsplit('/')
                        .next()
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
                    let full = if archive.is_empty() {
                        dest.clone()
                    } else {
                        format!("{archive}/{dest}")
                    };
                    let lower_archive = archive.to_ascii_lowercase();
                    let kind = match ext {
                        "rpf" if name == "dlc.rpf" => "oiv_kind_new_pack",
                        "rpf" => "oiv_kind_whole_archive",
                        "asi" | "dll" | "bin" => "oiv_kind_code",
                        "bat" | "cmd" | "exe" => "oiv_kind_launcher",
                        _ if lower_archive.contains("dlcpacks/") => "oiv_kind_base_pack",
                        "meta" | "xml" | "dat" | "ymt" | "fxc" | "ypt" | "sps" | "list" | "ipl"
                        | "bik" => "oiv_kind_data",
                        _ => continue,
                    };
                    let key = if kind == "oiv_kind_base_pack" {
                        lower_archive
                    } else {
                        full
                    };
                    put(kind, key);
                }
                _ => {}
            }
        }
    }
    walk(content, "", out);
}

/// Whether an `.oiv` package adds map files (`.ymap` / `.ytyp`), which
/// makes it the map handler's (A39).
fn oiv_adds_map_files(tree: &ModTree, dir: &str) -> bool {
    tree.read_text(&in_dir(dir, "assembly.xml"), 1 << 20)
        .map(|t| {
            let t = t.to_ascii_lowercase();
            t.contains(".ymap<") || t.contains(".ytyp<")
        })
        .unwrap_or(false)
}

/// Up to three names, then "…".
fn short_names(items: &BTreeSet<String>) -> String {
    let mut v: Vec<&str> = items.iter().map(String::as_str).take(3).collect();
    if items.len() > 3 {
        v.push("…");
    }
    v.join(", ")
}

/// The (category, model) a file name replaces, if the name proves it.
/// Pause map / minimap textures: the names LML matched to game files in
/// M5d round 1 (Minimap Expansion Mod, owner test passed). One part,
/// model `minimap`.
const MINIMAP_TEXTURES: &[&str] = &[
    "minimap_0_0",
    "minimap_0_1",
    "minimap_1_0",
    "minimap_1_1",
    "minimap_2_0",
    "minimap_2_1",
    "minimap_lod_128",
    "minimap_sea_0_0",
    "minimap_sea_0_1",
    "minimap_sea_1_0",
    "minimap_sea_1_1",
    "minimap_sea_2_0",
    "minimap_sea_2_1",
];

pub fn match_name(name: &str) -> Option<(ReplaceCategory, String)> {
    let lower = name.to_ascii_lowercase();
    let (stem, ext) = lower.rsplit_once('.')?;
    if !EXTS.contains(&ext) {
        return None;
    }
    if ext == "ytd" && MINIMAP_TEXTURES.contains(&stem) {
        return Some((ReplaceCategory::Map, "minimap".into()));
    }
    let vehicle =
        |m: &str| is_vanilla_vehicle(m).then(|| (ReplaceCategory::Vehicle, m.to_string()));
    let ped = |m: &str| is_vanilla_ped(m).then(|| (ReplaceCategory::Ped, m.to_string()));
    let weapon = |m: &str| is_vanilla_weapon(m).then(|| (ReplaceCategory::Weapon, m.to_string()));
    match ext {
        "yft" | "ytd" => {
            if let Some(m) = vehicle(stem)
                .or_else(|| stem.strip_suffix("_hi").and_then(vehicle))
                .or_else(|| stem.strip_suffix("+hi").and_then(vehicle))
            {
                return Some(m);
            }
        }
        _ => {}
    }
    if matches!(ext, "yft" | "ydd" | "ytd" | "ymt")
        && let Some(m) = ped(stem)
    {
        return Some(m);
    }
    if matches!(ext, "ydd" | "ytd")
        && let Some(m) = stem.strip_suffix("_p").and_then(ped)
    {
        return Some(m);
    }
    if matches!(ext, "ydr" | "ytd") {
        if let Some(m) = weapon(stem).or_else(|| stem.strip_suffix("_hi").and_then(weapon)) {
            return Some(m);
        }
        // Attachments: the longest weapon name followed by `_<part>`.
        let mut cut = stem.len();
        while let Some(i) = stem[..cut].rfind('_') {
            if let Some(m) = weapon(&stem[..i]) {
                return Some(m);
            }
            cut = i;
        }
    }
    None
}

/// A loose `.ybn` named after a base map block: a collision replacement by
/// name (verified, A77). Its model is the file's stem.
fn match_map_collision(name: &str) -> Option<(ReplaceCategory, String)> {
    let lower = name.to_ascii_lowercase();
    let (stem, ext) = lower.rsplit_once('.')?;
    (ext == "ybn" && crate::map_names::is_game_map_name(&lower))
        .then(|| (ReplaceCategory::Map, stem.to_string()))
}

fn is_resource(f: &ModFile) -> bool {
    matches!(f.kind, FileKind::Resource { .. })
}

fn under(rel: &str, dir: &str) -> bool {
    dir.is_empty()
        || rel.len() > dir.len() && rel.starts_with(dir) && rel.as_bytes()[dir.len()] == b'/'
}

/// The mod also has an add-on car (its `Replace` folder is the other
/// variant, left out by the vehicle handler).
fn has_addon_car(tree: &ModTree, excluded: &[(String, &'static str)]) -> bool {
    tree.files.iter().any(|f| {
        let n = f.name().to_ascii_lowercase();
        (n == "vehicles.meta" || n == "dlc.rpf")
            && !excluded
                .iter()
                .any(|(d, code)| *code != "variant_replace" && under(&f.rel, d))
            && !f.rel.split('/').any(|p| p.eq_ignore_ascii_case("replace"))
    })
}

/// Folders named like a base-game ped that hold files not named after it
/// (ped component files).
/// Story characters' streamed-ped folders and the words that name them.
const PLAYERS: [(&str, &[&str]); 3] = [
    ("player_zero", &["player_zero", "michael"]),
    ("player_one", &["player_one", "franklin"]),
    ("player_two", &["player_two", "trevor"]),
];

/// A ped component file name: `head_000_r.ydd`, `head_diff_000_a_bla.ytd`.
fn is_ped_part(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let Some((stem, ext)) = n.rsplit_once('.') else {
        return false;
    };
    if ext != "ydd" && ext != "ytd" {
        return false;
    }
    let mut parts = stem.split('_');
    let comp = parts.next().unwrap_or_default();
    let mut next = parts.next().unwrap_or_default();
    if next == "diff" || next == "normal" || next == "spec" {
        next = parts.next().unwrap_or_default();
    }
    [
        "head", "berd", "hair", "uppr", "lowr", "hand", "feet", "teef", "accs", "task", "decl",
        "jbib", "p_head", "p_eyes", "p_ears",
    ]
    .contains(&comp)
        && next.len() == 3
        && next.bytes().all(|b| b.is_ascii_digit())
        || n.starts_with("p_") && is_ped_part(&n[2..])
}

/// Loose component files of a story character (A144): `head_diff_000_a_bla.ytd`
/// for Franklin. LML replaces them by name; whether a ped of another
/// character shares the name is not known (the game's archives are
/// encrypted), so the report says it. Only textures, one per folder, are
/// installed: a folder is one look and the user picks one. A mod that
/// brings models or several parts (Ryder over Franklin: heads, clothes,
/// hats with names every ped uses) is refused.
fn player_parts(tree: &ModTree, choices: &BTreeMap<String, String>) -> Vec<Claim> {
    let parts: Vec<&ModFile> = tree
        .files
        .iter()
        .filter(|f| matches!(f.kind, FileKind::Resource { .. }) && is_ped_part(f.name()))
        .collect();
    if parts.is_empty() {
        return Vec::new();
    }
    let mut words = tree.name.to_ascii_lowercase();
    for f in &tree.files {
        words.push('\n');
        words.push_str(&f.rel.to_ascii_lowercase());
        if f.kind == FileKind::Text
            && let Ok(t) = tree.read_text(&f.rel, 64 * 1024)
        {
            words.push_str(&t.to_ascii_lowercase());
        }
    }
    let Some((player, _)) = PLAYERS
        .iter()
        .find(|(_, ws)| ws.iter().any(|w| words.contains(w)))
    else {
        return Vec::new();
    };
    let mut by_dir: BTreeMap<String, Vec<&ModFile>> = BTreeMap::new();
    for f in &parts {
        by_dir.entry(f.dir().to_string()).or_default().push(f);
    }
    let textures_only = parts.iter().all(|f| f.ext() == "ytd");
    let one_each = by_dir.values().all(|v| v.len() == 1);
    let rels: Vec<String> = parts.iter().map(|f| f.rel.clone()).collect();
    let names: BTreeSet<String> = parts
        .iter()
        .map(|f| f.name().to_ascii_lowercase())
        .collect();
    let list = names.iter().cloned().collect::<Vec<_>>().join(", ");
    let model = (*player).to_string();
    let base = |files, question, blocker, ignored| Claim {
        handler: "replace".into(),
        kind: PartKind::Replace,
        title: list.clone(),
        files: rels.clone(),
        ignored,
        score: 70,
        evidence: vec![Note::new("replace_player_named", &[player])],
        warnings: vec![Note::new("replace_player_shared_name", &[])],
        infos: vec![],
        needs: vec!["lml".into()],
        question,
        blocker,
        detail: PartDetail::Replace(Box::new(ReplaceDetail {
            category: ReplaceCategory::Ped,
            keep_installed: false,
            model: model.clone(),
            files,
        })),
    };
    if !textures_only || !one_each {
        return vec![base(
            Vec::new(),
            None,
            Some(Note::new("replace_player_parts_refused", &[])),
            Vec::new(),
        )];
    }
    let key = format!("{ANSWER_PREFIX}player:{player}");
    let picked: Vec<&str> = if by_dir.len() == 1 {
        by_dir.keys().map(String::as_str).collect()
    } else {
        choices
            .get(&key)
            .filter(|d| by_dir.contains_key(d.as_str()))
            .map(String::as_str)
            .into_iter()
            .collect()
    };
    let question = (picked.is_empty()).then(|| Question {
        key: format!("{}{key}", crate::answers::VARIANT),
        code: "replace_player_choose_look".into(),
        options: by_dir
            .keys()
            .map(|d| {
                let last = d.rsplit('/').next().unwrap_or(d);
                let label = last
                    .trim_start_matches(|c: char| {
                        c.is_ascii_digit() || c == ' ' || c == '-' || c == '_'
                    })
                    .trim();
                Choice {
                    id: d.clone(),
                    label: Note::new(
                        "replace_player_look",
                        &[if label.is_empty() { last } else { label }],
                    ),
                }
            })
            .collect(),
        suggested: None,
    });
    let files: Vec<ReplaceFile> = picked
        .iter()
        .filter_map(|d| by_dir.get(*d))
        .flatten()
        .map(|f| ReplaceFile {
            rel: f.rel.clone(),
            target: format!("{player}^{}", f.name().to_ascii_lowercase()),
            game_path: None,
            inner: None,
        })
        .collect();
    let ignored: Vec<Ignored> = if picked.is_empty() {
        Vec::new()
    } else {
        by_dir
            .iter()
            .filter(|(d, _)| !picked.contains(&d.as_str()))
            .flat_map(|(_, v)| v.iter())
            .map(|f| Ignored {
                rel: f.rel.clone(),
                reason: Note::new("variant_other_copy", &[]),
            })
            .collect()
    };
    let mut c = base(files, question, None, ignored);
    if !picked.is_empty() {
        c.files = picked
            .iter()
            .filter_map(|d| by_dir.get(*d))
            .flatten()
            .map(|f| f.rel.clone())
            .collect();
    }
    vec![c]
}

fn ped_component_dirs(tree: &ModTree) -> BTreeSet<String> {
    tree.files
        .iter()
        .filter(|f| match_name(f.name()).is_none())
        .filter(|f| {
            let ext = f.ext();
            EXTS.contains(&ext.as_str())
        })
        .filter_map(|f| {
            let dir = f.dir();
            let last = dir.rsplit('/').next().unwrap_or(dir);
            is_vanilla_ped(last).then(|| last.to_ascii_lowercase())
        })
        .collect()
}

impl Handler for ReplaceHandler {
    fn id(&self) -> &'static str {
        "replace"
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        let excluded: Vec<(String, &'static str)> = crate::handlers::vehicle::variant_roots(tree)
            .into_iter()
            .filter(|(_, code)| *code != "variant_replace")
            .collect();
        let addon = has_addon_car(tree, &excluded);
        let pack = is_pack_mod(tree);
        let oivs = oiv_dirs(tree);
        // (category, model) → target → candidate files.
        let mut groups: BTreeMap<(ReplaceCategory, String), BTreeMap<String, Vec<&ModFile>>> =
            BTreeMap::new();
        for f in &tree.files {
            if excluded.iter().any(|(d, _)| under(&f.rel, d))
                || oivs.iter().any(|d| under(&f.rel, d))
            {
                continue;
            }
            let found = if is_resource(f) {
                match_name(f.name()).or_else(|| match_map_collision(f.name()))
            } else if pack {
                None
            } else {
                match_data(f)
            };
            let Some((cat, model)) = found else {
                continue;
            };
            if cat == ReplaceCategory::Vehicle && addon {
                continue;
            }
            groups
                .entry((cat, model))
                .or_default()
                .entry(f.name().to_ascii_lowercase())
                .or_default()
                .push(f);
        }
        let mut claims = Vec::new();
        for ((cat, model), targets) in groups {
            // Folders and how many of the model's files each one has.
            let mut per_dir: BTreeMap<&str, usize> = BTreeMap::new();
            for files in targets.values() {
                for f in files {
                    *per_dir.entry(f.dir()).or_default() += 1;
                }
            }
            let answer = self.choices.get(&format!("{ANSWER_PREFIX}{model}"));
            let mut files = Vec::new();
            let mut ignored = Vec::new();
            let mut question = None;
            for (target, cands) in &targets {
                let pick: Option<&ModFile> = if cands.len() == 1 {
                    Some(cands[0])
                } else if let Some(dir) = answer
                    && let Some(f) = cands.iter().find(|f| f.dir() == dir.as_str())
                {
                    Some(f)
                } else {
                    let best = cands.iter().map(|f| per_dir[f.dir()]).max().unwrap_or(0);
                    let top: Vec<&&ModFile> =
                        cands.iter().filter(|f| per_dir[f.dir()] == best).collect();
                    if top.len() == 1 {
                        Some(*top[0])
                    } else {
                        let mut dirs: Vec<&str> = cands.iter().map(|f| f.dir()).collect();
                        dirs.sort_unstable();
                        dirs.dedup();
                        question = Some(Question {
                            key: format!("{}{ANSWER_PREFIX}{model}", crate::answers::VARIANT),
                            code: "choose_replace_copy".into(),
                            options: dirs
                                .iter()
                                .map(|d| Choice {
                                    id: (*d).to_string(),
                                    label: Note::new(
                                        "variant_folder",
                                        &[if d.is_empty() { "/" } else { d }],
                                    ),
                                })
                                .collect(),
                            suggested: None,
                        });
                        None
                    }
                };
                for f in cands {
                    if pick.is_some_and(|p| p.rel == f.rel) {
                        files.push(ReplaceFile {
                            rel: f.rel.clone(),
                            target: target.clone(),
                            game_path: (cat == ReplaceCategory::Data)
                                .then(|| data_game_path(target).map(str::to_string))
                                .flatten(),
                            inner: None,
                        });
                    } else {
                        ignored.push(Ignored {
                            rel: f.rel.clone(),
                            reason: Note::new("variant_other_copy", &[f.dir()]),
                        });
                    }
                }
            }
            if question.is_some() {
                // Nothing is installed until the user picks the copy.
                files.clear();
                ignored.clear();
            }
            let all_rels: Vec<String> = if question.is_some() {
                targets
                    .values()
                    .flat_map(|c| c.iter().map(|f| f.rel.clone()))
                    .collect()
            } else {
                files.iter().map(|f| f.rel.clone()).collect()
            };
            claims.push(Claim {
                handler: self.id().into(),
                kind: PartKind::Replace,
                title: model.clone(),
                files: all_rels,
                ignored,
                score: 90,
                evidence: vec![if cat == ReplaceCategory::Data {
                    Note::new(
                        "replace_data",
                        &[&model, data_game_path(&model).unwrap_or_default()],
                    )
                } else if cat == ReplaceCategory::Map && model == "minimap" {
                    Note::new("replace_minimap", &[&files.len().to_string()])
                } else if cat == ReplaceCategory::Map {
                    Note::new("replace_map", &[&model])
                } else {
                    Note::new("replace_name", &[cat.as_str(), &model])
                }],
                warnings: match cat {
                    // A whole data file may be made for another game build (A53, A63).
                    ReplaceCategory::Data => vec![Note::new("data_file_build", &[&model])],
                    // Online-map variant: maybe no effect in story mode (A78).
                    ReplaceCategory::Map if crate::map_names::is_online_variant(&model) => {
                        vec![Note::new("map_online_variant", &[&model])]
                    }
                    _ => vec![],
                },
                infos: vec![],
                needs: vec!["lml".into()],
                question,
                blocker: None,
                detail: PartDetail::Replace(Box::new(ReplaceDetail {
                    category: cat,
                    keep_installed: self
                        .choices
                        .get(&winner_key(&model))
                        .is_some_and(|v| v == "keep"),
                    model,
                    files,
                })),
            });
        }
        for dir in &oivs {
            let Ok(steps) = oiv_steps(tree, dir) else {
                continue;
            };
            // The file each step adds (OpenIV matches names without case).
            let mut by_target: BTreeMap<String, String> = BTreeMap::new();
            let mut missing = false;
            for (rel, target) in steps {
                match tree.files.iter().find(|f| f.rel.eq_ignore_ascii_case(&rel)) {
                    Some(f) => {
                        by_target.insert(target, f.rel.clone());
                    }
                    None => missing = true,
                }
            }
            if missing {
                continue;
            }
            let model = oiv_name(tree, dir);
            let files: Vec<ReplaceFile> = by_target
                .into_iter()
                .map(|(target, rel)| ReplaceFile {
                    rel,
                    target,
                    game_path: None,
                    inner: None,
                })
                .collect();
            claims.push(Claim {
                handler: self.id().into(),
                kind: PartKind::Replace,
                title: oiv_title(tree, dir).unwrap_or_else(|| model.clone()),
                files: files
                    .iter()
                    .map(|f| f.rel.clone())
                    .chain(std::iter::once(in_dir(dir, "assembly.xml")))
                    .collect(),
                ignored: vec![],
                score: 90,
                evidence: vec![Note::new(
                    "oiv_replace_steps",
                    &[&model, &files.len().to_string()],
                )],
                warnings: vec![],
                infos: vec![],
                needs: vec!["lml".into()],
                question: None,
                blocker: None,
                detail: PartDetail::Replace(Box::new(ReplaceDetail {
                    category: ReplaceCategory::Oiv,
                    keep_installed: self
                        .choices
                        .get(&winner_key(&model))
                        .is_some_and(|v| v == "keep"),
                    model,
                    files,
                })),
            });
        }
        for (rel, archive, entries) in whole_archives(tree) {
            let model = archive.trim_end_matches(".rpf").to_string();
            let files: Vec<ReplaceFile> = entries
                .iter()
                .map(|inner| ReplaceFile {
                    rel: rel.clone(),
                    target: inner
                        .rsplit('/')
                        .next()
                        .unwrap_or(inner)
                        .to_ascii_lowercase(),
                    game_path: None,
                    inner: Some(inner.clone()),
                })
                .collect();
            claims.push(Claim {
                handler: self.id().into(),
                kind: PartKind::Replace,
                title: archive.to_string(),
                files: vec![rel.clone()],
                ignored: vec![],
                score: 90,
                evidence: vec![Note::new(
                    "replace_archive_files",
                    &[archive, &files.len().to_string()],
                )],
                warnings: vec![],
                infos: vec![Note::new("replace_whole_archive", &[archive])],
                needs: vec!["lml".into()],
                question: None,
                blocker: None,
                detail: PartDetail::Replace(Box::new(ReplaceDetail {
                    category: ReplaceCategory::Map,
                    keep_installed: self
                        .choices
                        .get(&winner_key(&model))
                        .is_some_and(|v| v == "keep"),
                    model,
                    files,
                })),
            });
        }
        for (rel, stem, awc) in sound_archives(tree) {
            let model = stem.clone();
            let files: Vec<ReplaceFile> = awc
                .iter()
                .map(|inner| {
                    let file = inner
                        .rsplit('/')
                        .next()
                        .unwrap_or(inner)
                        .to_ascii_lowercase();
                    ReplaceFile {
                        rel: rel.clone(),
                        target: format!("{stem}/{file}"),
                        game_path: Some(format!("audio:/sfx/{stem}/{file}")),
                        inner: Some(inner.clone()),
                    }
                })
                .collect();
            claims.push(Claim {
                handler: self.id().into(),
                kind: PartKind::Replace,
                title: format!("{stem}.rpf"),
                files: vec![rel.clone()],
                ignored: vec![],
                score: 90,
                evidence: vec![Note::new(
                    "replace_sound",
                    &[&format!("{stem}.rpf"), &files.len().to_string()],
                )],
                warnings: vec![],
                infos: vec![],
                needs: vec!["lml".into()],
                question: None,
                blocker: None,
                detail: PartDetail::Replace(Box::new(ReplaceDetail {
                    category: ReplaceCategory::Sound,
                    keep_installed: self
                        .choices
                        .get(&winner_key(&model))
                        .is_some_and(|v| v == "keep"),
                    model,
                    files,
                })),
            });
        }
        claims.extend(named_game_files(tree, &self.choices));
        if claims.is_empty() {
            claims.extend(player_parts(tree, &self.choices));
        }
        claims
    }

    fn notes(&self, tree: &ModTree) -> Vec<Note> {
        // An OIV install package GTAForge cannot install explains the whole
        // mod; notes about single files inside it (its sounds, ped parts)
        // would only be noise (NVE, 2026-12-12).
        let oiv = oiv_package_notes(tree);
        if !oiv.is_empty() {
            return oiv;
        }
        // Files inside `.oiv` packages belong to the package (M6a): only
        // the files around them get these notes.
        let outside;
        let tree = if tree.oiv_dirs().is_empty() {
            tree
        } else {
            let dirs: Vec<String> = tree
                .oiv_dirs()
                .iter()
                .map(|d| format!("{}/", d.to_ascii_lowercase()))
                .collect();
            let files = tree
                .files
                .iter()
                .filter(|f| {
                    let lower = f.rel.to_ascii_lowercase();
                    !dirs
                        .iter()
                        .any(|d| d == "/" || lower.starts_with(d.as_str()))
                })
                .cloned()
                .collect();
            outside = ModTree::from_files(&tree.id, &tree.name, &tree.root, files);
            &outside
        };
        let mut out: Vec<Note> = ped_component_dirs(tree)
            .iter()
            .map(|p| Note::new("ped_components_unsupported", &[p]))
            .collect();
        if !is_pack_mod(tree) {
            let names: BTreeSet<String> = tree
                .files
                .iter()
                .map(|f| f.name().to_ascii_lowercase())
                .filter(|n| UNCONFIRMED_DATA.contains(&n.as_str()))
                .collect();
            out.extend(
                names
                    .iter()
                    .map(|n| Note::new("data_file_unsupported", &[n])),
            );
        }
        let (loose, enc) = sound_leftovers(tree);
        if !loose.is_empty() {
            out.push(Note::new("sound_unsupported", &[&loose.join(", ")]));
        }
        if !enc.is_empty() {
            out.push(Note::new("sound_encrypted", &[&enc.join(", ")]));
        }
        out
    }
}

/// `.oiv` packages GTAForge cannot install: one note for all of them and
/// one line per kind of step they need, in plain words (owner, M5 close
/// 2026-12-12: NVE has dozens of packages; one line per package did not
/// say why). Empty when every package is installable.
/// A136: loose game files the mod's own instructions name, with the game
/// archive they go into (Faster Player Movement: "clip_move….rpf" and
/// `move_p_m_zero.ycd`; MEZKUI Surf: "scaleform_web.rpf" and
/// `www_mezkui_com.gfx` / `.ytd`). Each goes in by name (LML), like the
/// other replace files. The same names in more than one folder are
/// alternatives: the user picks a folder. Folders named "backup" /
/// "original" hold the game's own files and are left out.
/// The game's web directory page (Eyefind), A142.
const EYEFIND: &str = "www_eyefind_info";

fn named_game_files(tree: &ModTree, choices: &BTreeMap<String, String>) -> Vec<Claim> {
    let docs: String = tree
        .files
        .iter()
        .filter(|f| f.kind == FileKind::Text && !f.rel.to_ascii_lowercase().contains("__macosx"))
        .filter_map(|f| tree.read_text(&f.rel, 256 * 1024).ok())
        .collect::<Vec<_>>()
        .join("\n")
        .to_ascii_lowercase();
    if !docs.contains(".rpf") {
        return Vec::new();
    }
    let backup = |rel: &str| {
        rel.to_ascii_lowercase()
            .split('/')
            .any(|d| d.contains("backup") || d == "original" || d == "originals" || d == "__macosx")
    };
    let stem = |n: &str| {
        n.rsplit_once('.')
            .map_or(n, |(s, _)| s)
            .to_ascii_lowercase()
    };
    let gfx_stems: BTreeSet<String> = tree
        .files
        .iter()
        .filter(|f| f.ext() == "gfx")
        .map(|f| stem(f.name()))
        .collect();
    let mut named: Vec<&ModFile> = tree
        .files
        .iter()
        .filter(|f| {
            let ext = f.ext();
            (ext == "ycd" || ext == "gfx" || (ext == "ytd" && gfx_stems.contains(&stem(f.name()))))
                && docs.contains(&stem(f.name()))
        })
        .collect();
    let mut left_out: Vec<Ignored> = named
        .iter()
        .filter(|f| backup(&f.rel))
        .map(|f| Ignored {
            rel: f.rel.clone(),
            reason: Note::new("replace_backup_copy", &[]),
        })
        .collect();
    // A142 (rule 10, owner test 2026-12-20): a mod that replaces the
    // in-game web directory (`www_eyefind_info`) to link its own site
    // brings that site as a page the game does not have. LML registers it
    // but the game shows a blank page: a new name is never added. The
    // site's files are left out and the report says the site won't open.
    let mut new_pages: Vec<String> = Vec::new();
    if gfx_stems.contains(EYEFIND) {
        named.retain(|f| {
            let s = stem(f.name());
            let new = s.starts_with("www_") && s != EYEFIND && !backup(&f.rel);
            if new {
                left_out.push(Ignored {
                    rel: f.rel.clone(),
                    reason: Note::new("replace_new_web_page", &[]),
                });
                if !new_pages.contains(&s) {
                    new_pages.push(s);
                }
            }
            !new
        });
    }
    // Folder → its files; folders with the same set of names are
    // alternatives.
    let mut by_dir: BTreeMap<String, Vec<&ModFile>> = BTreeMap::new();
    for f in named.iter().filter(|f| !backup(&f.rel)) {
        let dir = f.rel.rsplit_once('/').map_or("", |(d, _)| d).to_string();
        by_dir.entry(dir).or_default().push(f);
    }
    if by_dir.is_empty() {
        return Vec::new();
    }
    let names_of = |v: &Vec<&ModFile>| -> BTreeSet<String> {
        v.iter().map(|f| f.name().to_ascii_lowercase()).collect()
    };
    let all_names: BTreeSet<String> = by_dir.values().flat_map(names_of).collect();
    let overlap = by_dir.len() > 1
        && by_dir
            .values()
            .map(names_of)
            .map(|s| s.len())
            .sum::<usize>()
            > all_names.len();
    let model = all_names.iter().next().map(|n| stem(n)).unwrap_or_default();
    let key = format!("{ANSWER_PREFIX}game:{model}");
    let (chosen, question) = if overlap {
        match choices
            .get(&key)
            .filter(|v| by_dir.contains_key(v.as_str()))
        {
            Some(d) => (vec![d.clone()], None),
            None => (
                Vec::new(),
                Some(Question {
                    key: format!("{}{key}", crate::answers::VARIANT),
                    code: "replace_choose_set".into(),
                    options: by_dir
                        .keys()
                        .map(|d| Choice {
                            id: d.clone(),
                            label: Note::new("replace_set", &[d]),
                        })
                        .collect(),
                    suggested: None,
                }),
            ),
        }
    } else {
        (by_dir.keys().cloned().collect(), None)
    };
    let mut ignored = left_out;
    for (d, fs) in &by_dir {
        if overlap && !chosen.contains(d) && question.is_none() {
            ignored.extend(fs.iter().map(|f| Ignored {
                rel: f.rel.clone(),
                reason: Note::new("variant_other_copy", &[]),
            }));
        }
    }
    let picked: Vec<&ModFile> = chosen
        .iter()
        .filter_map(|d| by_dir.get(d))
        .flatten()
        .copied()
        .collect();
    let files: Vec<ReplaceFile> = picked
        .iter()
        .map(|f| ReplaceFile {
            rel: f.rel.clone(),
            target: f.name().to_ascii_lowercase(),
            game_path: None,
            inner: None,
        })
        .collect();
    let claimed: Vec<String> = if question.is_some() {
        by_dir.values().flatten().map(|f| f.rel.clone()).collect()
    } else {
        picked.iter().map(|f| f.rel.clone()).collect()
    };
    let list: Vec<&str> = all_names.iter().map(String::as_str).collect();
    // A138 (rule 10, owner 2026-12-20): an animation (`.ycd`) replaced by
    // name stalled the game's streaming (Faster Player Movement: 307 KB
    // `move_action@generic@core.ycd` → 22 KB). Never installed for now.
    let ycd = named.iter().any(|f| f.ext() == "ycd");
    let (question, blocker, claimed) = if ycd {
        (
            None,
            Some(Note::new("replace_animation_refused", &[])),
            by_dir.values().flatten().map(|f| f.rel.clone()).collect(),
        )
    } else {
        (question, None, claimed)
    };
    vec![Claim {
        handler: "replace".into(),
        kind: PartKind::Replace,
        title: list.join(", "),
        files: claimed,
        ignored,
        score: 80,
        evidence: vec![Note::new("replace_named_by_docs", &[&list.join(", ")])],
        warnings: {
            let mut w = vec![Note::new("replace_game_file_untested", &[])];
            if !new_pages.is_empty() {
                let sites: Vec<String> = new_pages
                    .iter()
                    .map(|s| s.trim_start_matches("www_").replace('_', "."))
                    .collect();
                w.push(Note::new("replace_new_web_page", &[&sites.join(", ")]));
            }
            w
        },
        infos: vec![],
        needs: vec!["lml".into()],
        question,
        blocker,
        detail: PartDetail::Replace(Box::new(ReplaceDetail {
            category: ReplaceCategory::Game,
            keep_installed: choices
                .get(&winner_key(&model))
                .is_some_and(|v| v == "keep"),
            model,
            files,
        })),
    }]
}

fn oiv_package_notes(tree: &ModTree) -> Vec<Note> {
    let mut out = Vec::new();
    {
        let mut packages = 0usize;
        let mut kinds: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
        for dir in oiv_dirs(tree) {
            // Map packages (a dlc pack with map files, A39) are the map
            // handler's; other packages that start inside a dlc pack are not
            // (NVE's add-ons: they were left out of every note).
            // Add-ons and uninstallers follow their main package; packages
            // the OIV handler installs need no note (M6a).
            if crate::oiv::role(&dir) != crate::oiv::Role::Main
                || crate::oiv::installable(tree, &dir)
            {
                continue;
            }
            if let Err(step) = oiv_steps(tree, &dir)
                && !(slash(&step).to_ascii_lowercase().contains("dlcpacks/")
                    && oiv_adds_map_files(tree, &dir))
            {
                packages += 1;
                oiv_step_kinds(tree, &dir, &mut kinds);
            }
        }
        if packages > 0 {
            out.push(Note::new(
                crate::engine::OIV_PACKAGE_UNSUPPORTED,
                &[&packages.to_string()],
            ));
            for (kind, items) in &kinds {
                let arg = if *kind == "oiv_kind_text_edit" {
                    short_names(items)
                } else {
                    items.len().to_string()
                };
                out.push(Note::new(kind, &[&arg]));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn res(rel: &str) -> ModFile {
        ModFile {
            rel: rel.into(),
            size: 10,
            kind: FileKind::Resource { version: 162 },
        }
    }

    fn tree(files: Vec<ModFile>) -> ModTree {
        ModTree::from_files("id", "mod", std::path::Path::new("."), files)
    }

    fn handler() -> ReplaceHandler {
        ReplaceHandler {
            choices: BTreeMap::new(),
        }
    }

    fn detail(c: &Claim) -> &ReplaceDetail {
        match &c.detail {
            PartDetail::Replace(d) => d,
            _ => panic!("not a replace claim"),
        }
    }

    #[test]
    fn a_story_characters_face_textures_are_one_look_to_pick() {
        let files = ["1 teddy", "2 full teddy", "4 bonus"]
            .iter()
            .zip(["a", "b", "d"])
            .map(|(d, l)| res(&format!("v2/{d}/head_diff_000_{l}_bla.ytd")))
            .collect();
        let t = ModTree::from_files(
            "id",
            "Franklin new hair v2.zip",
            std::path::Path::new("."),
            files,
        );
        let c = handler().detect(&t);
        assert_eq!(c.len(), 1);
        let q = c[0].question.as_ref().expect("asks which look");
        assert_eq!(q.code, "replace_player_choose_look");
        let labels: Vec<&str> = q.options.iter().map(|o| o.label.args[0].as_str()).collect();
        assert_eq!(labels, ["teddy", "full teddy", "bonus"]);
        assert_eq!(c[0].warnings[0].code, "replace_player_shared_name");
        assert!(detail(&c[0]).files.is_empty());
        let mut h = handler();
        h.choices.insert(
            format!("{ANSWER_PREFIX}player:player_one"),
            "v2/2 full teddy".into(),
        );
        let c = h.detect(&t);
        assert!(c[0].question.is_none() && c[0].blocker.is_none());
        let d = detail(&c[0]);
        assert_eq!(d.model, "player_one");
        assert_eq!(d.files.len(), 1);
        assert_eq!(d.files[0].target, "player_one^head_diff_000_b_bla.ytd");
        assert_eq!(c[0].ignored.len(), 2);
    }

    #[test]
    fn a_characters_models_and_clothes_by_common_names_are_refused() {
        let t = ModTree::from_files(
            "id",
            "ryder replaces franklin.rar",
            std::path::Path::new("."),
            vec![
                res("x64v/head_000_r.ydd"),
                res("x64v/uppr_011_u.ydd"),
                res("hat/p_head_016.ydd"),
            ],
        );
        let c = handler().detect(&t);
        assert_eq!(c.len(), 1);
        assert_eq!(
            c[0].blocker.as_ref().expect("refused").code,
            "replace_player_parts_refused"
        );
        assert_eq!(c[0].files.len(), 3);
        // Without a story character named nothing is claimed.
        assert!(
            handler()
                .detect(&tree(vec![res("x64v/head_000_r.ydd")]))
                .is_empty()
        );
    }

    #[test]
    fn minimap_textures_are_one_map_part() {
        assert_eq!(
            match_name("Minimap_Sea_2_1.ytd"),
            Some((ReplaceCategory::Map, "minimap".into()))
        );
        assert_eq!(match_name("minimap_9_9.ytd"), None, "only verified names");
        let t = tree(vec![
            res("Mod/minimap_0_0.ytd"),
            res("Mod/minimap_lod_128.ytd"),
        ]);
        let claims = handler().detect(&t);
        assert_eq!(claims.len(), 1, "{claims:?}");
        assert_eq!(detail(&claims[0]).files.len(), 2);
    }

    #[test]
    fn names_are_matched_with_their_suffixes_only() {
        use ReplaceCategory::*;
        let m = |n: &str| match_name(n);
        assert_eq!(m("pony2.yft"), Some((Vehicle, "pony2".into())));
        assert_eq!(m("Pony2_hi.yft"), Some((Vehicle, "pony2".into())));
        assert_eq!(m("pony2+hi.ytd"), Some((Vehicle, "pony2".into())));
        assert_eq!(m("w_sb_smgmk2.ydr"), Some((Weapon, "w_sb_smgmk2".into())));
        assert_eq!(
            m("w_sb_smgmk2_hi.ydr"),
            Some((Weapon, "w_sb_smgmk2".into()))
        );
        assert_eq!(
            m("w_sb_smgmk2_mag1.ytd"),
            Some((Weapon, "w_sb_smgmk2".into()))
        );
        assert_eq!(m("s_m_y_swat_01.ymt"), Some((Ped, "s_m_y_swat_01".into())));
        assert_eq!(
            m("s_m_y_swat_01_p.ydd"),
            Some((Ped, "s_m_y_swat_01".into()))
        );
        assert_eq!(m("my_car.yft"), None);
        assert_eq!(m("pony2.meta"), None);
        assert_eq!(m("jbib_000_u.ydd"), None);
        assert_eq!(m("w_sb_smgmk2_mag1.yft"), None, "weapons are .ydr");
    }

    #[test]
    fn one_claim_per_model_with_the_target_names() {
        let t = tree(vec![
            res("Pony/vehicule/pony2.yft"),
            res("Pony/vehicule/pony2_hi.yft"),
            res("Pony/vehicule/pony2.ytd"),
            res("MPX/w_sb_smgmk2.ydr"),
            res("MPX/w_sb_smgmk2_mag1.ytd"),
        ]);
        let claims = handler().detect(&t);
        assert_eq!(claims.len(), 2);
        let pony = claims.iter().find(|c| c.title == "pony2").expect("pony2");
        assert_eq!(pony.kind, PartKind::Replace);
        assert_eq!(detail(pony).category, ReplaceCategory::Vehicle);
        assert_eq!(
            detail(pony).targets().into_iter().collect::<Vec<_>>(),
            ["pony2.yft", "pony2.ytd", "pony2_hi.yft"]
        );
        assert!(pony.question.is_none() && pony.score >= crate::engine::CONFIDENT);
        let mpx = claims
            .iter()
            .find(|c| c.title == "w_sb_smgmk2")
            .expect("mpx");
        assert_eq!(detail(mpx).files.len(), 2);
    }

    #[test]
    fn the_folder_with_more_of_the_models_files_wins_and_a_tie_asks() {
        // The real Pony2 mod: `vehicule/` has 3 files, `screenshots/` 2 copies.
        let t = tree(vec![
            res("p/vehicule/pony2.yft"),
            res("p/vehicule/pony2_hi.yft"),
            res("p/vehicule/pony2.ytd"),
            res("p/screenshots/pony2_hi.yft"),
            res("p/screenshots/pony2.ytd"),
        ]);
        let c = &handler().detect(&t)[0];
        assert!(c.question.is_none());
        assert!(
            detail(c)
                .files
                .iter()
                .all(|f| f.rel.starts_with("p/vehicule/"))
        );
        assert_eq!(c.ignored.len(), 2);
        assert_eq!(c.ignored[0].reason.code, "variant_other_copy");

        let tie = tree(vec![res("a/pony2.yft"), res("b/pony2.yft")]);
        let c = &handler().detect(&tie)[0];
        let q = c.question.as_ref().expect("question");
        assert_eq!(q.key, "variant:replace:pony2");
        assert_eq!(q.options.len(), 2);
        assert!(detail(c).files.is_empty(), "nothing until answered");
        let answered = ReplaceHandler {
            choices: [("replace:pony2".to_string(), "b".to_string())].into(),
        };
        let c = &answered.detect(&tie)[0];
        assert!(c.question.is_none());
        assert_eq!(detail(c).files[0].rel, "b/pony2.yft");
    }

    #[test]
    fn add_on_cars_fivem_folders_non_resources_and_ped_components_are_left_out() {
        // An [Add-On | Replace] car: the add-on wins, the Replace folder stays out.
        let t = tree(vec![
            res("Add-On/stream/pony2.yft"),
            ModFile {
                rel: "Add-On/data/vehicles.meta".into(),
                size: 1,
                kind: FileKind::Xml {
                    root: "CVehicleModelInfo__InitDataList".into(),
                },
            },
            res("Replace/pony2.yft"),
            res("FiveM/stream/w_sb_smgmk2.ydr"),
            ModFile {
                rel: "fake/w_pi_pistol.ydr".into(),
                size: 1,
                kind: FileKind::Other,
            },
        ]);
        assert!(handler().detect(&t).is_empty());
        let peds = tree(vec![res("s_m_y_swat_01/jbib_000_u.ydd")]);
        assert!(handler().detect(&peds).is_empty());
        assert_eq!(
            handler().notes(&peds),
            [Note::new("ped_components_unsupported", &["s_m_y_swat_01"])]
        );
    }

    fn disk_tree(files: &[(&str, &[u8])]) -> (tempfile::TempDir, ModTree) {
        let t = tempfile::tempdir().expect("tmp");
        for (rel, data) in files {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
            std::fs::write(p, data).expect("write");
        }
        let tree = ModTree::from_dir("id", "mod", t.path()).expect("tree");
        (t, tree)
    }

    const RSC: &[u8] = b"RSC7\xa2\0\0\0\0\0\0\0\0\0\0\0model";

    #[test]
    fn whole_data_files_at_confirmed_paths_are_claimed_with_a_build_warning() {
        let (_t, tree) = disk_tree(&[
            (
                "Realistic/weapons.meta",
                b"<?xml version=\"1.0\"?>\n<CWeaponInfoBlob></CWeaponInfoBlob>",
            ),
            (
                "NVD/handling.meta",
                b"<CHandlingDataMgr></CHandlingDataMgr>",
            ),
            ("NVD/carcols.meta", b"<CVehicleModelInfoVarGlobal/>"),
            // Same name, other root: not the game's file.
            ("x/sub/weapons.meta", b"<SomethingElse/>"),
        ]);
        let h = handler();
        let claims = h.detect(&tree);
        assert_eq!(claims.len(), 2, "{claims:?}");
        let w = claims
            .iter()
            .find(|c| c.title == "weapons.meta")
            .expect("weapons");
        let d = detail(w);
        assert_eq!(d.category, ReplaceCategory::Data);
        assert_eq!(d.files[0].rel, "Realistic/weapons.meta");
        assert_eq!(
            d.files[0].game_path.as_deref(),
            Some("update:/common/data/ai/weapons.meta")
        );
        assert_eq!(w.warnings[0].code, "data_file_build");
        let hd = claims
            .iter()
            .find(|c| c.title == "handling.meta")
            .expect("handling");
        assert_eq!(
            detail(hd).files[0].game_path.as_deref(),
            Some("update:/common/data/handling.meta")
        );
        assert_eq!(
            h.notes(&tree),
            [Note::new("data_file_unsupported", &["carcols.meta"])]
        );
    }

    #[test]
    fn data_files_of_add_on_packs_are_not_base_game_files() {
        let (_t, tree) = disk_tree(&[
            ("car/data/handling.meta", b"<CHandlingDataMgr/>"),
            (
                "car/data/vehicles.meta",
                b"<CVehicleModelInfo__InitDataList/>",
            ),
            ("car/data/carcols.meta", b"<CVehicleModelInfoVarGlobal/>"),
            ("gun/content.xml", b"<CDataFileMgr__ContentsOfDataFileXml/>"),
            ("gun/weapons.meta", b"<CWeaponInfoBlob/>"),
        ]);
        assert!(handler().detect(&tree).is_empty());
        assert!(handler().notes(&tree).is_empty());
    }

    #[test]
    fn oiv_replace_steps_become_name_only_replacements() {
        let asm = br#"<?xml version="1.0"?>
<package version="2.0" target="Five"><metadata><name>Red</name></metadata>
  <content>
    <archive path="x64e.rpf" createIfNotExist="False" type="RPF7">
      <archive path="levels\gta5\vehicles.rpf" createIfNotExist="False" type="RPF7">
        <add source="rpf\x64e.rpf\Pony2.yft">\pony2.yft</add>
        <add source="rpf\x64e.rpf\pony2.ytd">\pony2.ytd</add>
      </archive>
    </archive>
  </content>
</package>"#;
        let (_t, tree) = disk_tree(&[
            ("Red.oiv/assembly.xml", asm),
            ("Red.oiv/content/rpf/x64e.rpf/pony2.yft", RSC),
            ("Red.oiv/content/rpf/x64e.rpf/pony2.ytd", RSC),
        ]);
        let claims = handler().detect(&tree);
        assert_eq!(claims.len(), 1, "one claim, not a second one by name");
        let d = detail(&claims[0]);
        assert_eq!(d.category, ReplaceCategory::Oiv);
        assert_eq!(d.model, "red");
        assert_eq!(claims[0].title, "Red", "the package name from <metadata>");
        assert_eq!(
            d.targets().into_iter().collect::<Vec<_>>(),
            ["pony2.yft", "pony2.ytd"]
        );
        assert!(d.files.iter().all(|f| f.game_path.is_none()));
        assert_eq!(claims[0].evidence[0].code, "oiv_replace_steps");
        assert!(
            claims[0]
                .files
                .contains(&"Red.oiv/assembly.xml".to_string())
        );

        // A dropped `.oiv` file: unpacked at the mod's root.
        let t = tempfile::tempdir().expect("tmp");
        for (rel, data) in [
            ("assembly.xml", &asm[..]),
            ("content/rpf/x64e.rpf/pony2.yft", RSC),
            ("content/rpf/x64e.rpf/pony2.ytd", RSC),
        ] {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
            std::fs::write(p, data).expect("write");
        }
        let tree = ModTree::from_dir("id", "Red Pony.oiv", t.path()).expect("tree");
        let claims = handler().detect(&tree);
        assert_eq!(claims.len(), 1);
        assert_eq!(detail(&claims[0]).model, "red pony");
        assert_eq!(
            detail(&claims[0]).files[0].rel,
            "content/rpf/x64e.rpf/pony2.yft"
        );
    }

    #[test]
    fn oiv_with_other_steps_is_refused_with_a_note() {
        let asm = br#"<package><content>
    <archive path="update\update.rpf" type="RPF7">
      <xml path="common\data\handling.meta"><replace xpath="/x">y</replace></xml>
    </archive>
  </content></package>"#;
        let (_t, tree) = disk_tree(&[("Tune.oiv/assembly.xml", asm)]);
        assert!(handler().detect(&tree).is_empty());
        assert_eq!(
            handler().notes(&tree),
            [
                Note::new("oiv_package_unsupported", &["1"]),
                Note::new("oiv_kind_text_edit", &["handling.meta"]),
            ]
        );
        // A map package (dlc pack, A39) is the map handler's: no note here.
        let map = br#"<package><content>
    <archive path="update\x64\dlcpacks\mymap\dlc.rpf" type="RPF7"><add source="a.ymap">a.ymap</add></archive>
  </content></package>"#;
        let (_t, tree) = disk_tree(&[("Map.oiv/assembly.xml", map)]);
        assert!(handler().notes(&tree).is_empty());
        // A package that writes textures into a dlc pack is not a map
        // package: it is explained, not left out.
        let decals = br#"<package><content>
    <archive path="update\x64\dlcpacks\somepack\dlc.rpf" type="RPF7"><archive path="x64\data.rpf" type="RPF7"><add source="d.ytd">d.ytd</add></archive></archive>
  </content></package>"#;
        let (_t, tree) = disk_tree(&[("Decals.oiv/assembly.xml", decals)]);
        assert_eq!(
            handler().notes(&tree),
            [
                Note::new("oiv_package_unsupported", &["1"]),
                Note::new("oiv_kind_base_pack", &["1"]),
            ]
        );
    }

    /// M5 close (owner, 2026-12-12): a large OIV install package (NVE-like,
    /// made-up names) gets one note for all packages and one line per kind
    /// of step it needs, counted.
    #[test]
    fn an_oiv_install_package_is_explained_by_kind_of_step() {
        let one = br#"<package><content>
    <archive path="update\update.rpf" type="RPF7">
      <text path="common\data\visualsettings.dat"><insert where="Before" line="*x*">a</insert></text>
      <add source="mod\a.rpf">x64\levels\gta5\_citye\a_metadata.rpf</add>
      <add source="mod\clouds.rpf">x64\levels\gta5\cloudhats\v_clouds.rpf</add>
      <add source="mod\timecycle.xml">common\data\timecycle\w_clear.xml</add>
      <add source="mod\new\dlc.rpf">update\x64\dlcpacks\fake_one\dlc.rpf</add>
      <archive path="update\x64\dlcpacks\mpheist\dlc.rpf" type="RPF7">
        <add source="mod\p.ytd">x64\data\p.ytd</add>
      </archive>
    </archive>
    <add source="mod\Fake.asi">Fake.asi</add>
    <add source="mod\fake_dlss.dll">fake_dlss.dll</add>
    <add source="mod\launch.bat">Start Fake.bat</add>
    <delete>d3d11.dll</delete>
    <delete>dxgi.dll</delete>
  </content></package>"#;
        let two = br#"<package><content>
    <archive path="update\update.rpf" type="RPF7">
      <add source="mod\dlc.rpf">update\x64\dlcpacks\fake_two\dlc.rpf</add>
    </archive>
  </content></package>"#;
        let (_t, tree) = disk_tree(&[
            ("1. Part One.oiv/assembly.xml", one),
            ("2. Part Two.oiv/assembly.xml", two),
        ]);
        assert!(handler().detect(&tree).is_empty());
        let notes = handler().notes(&tree);
        let got: Vec<(&str, &str)> = notes
            .iter()
            .map(|n| (n.code.as_str(), n.args.first().map_or("", String::as_str)))
            .collect();
        assert_eq!(
            got,
            [
                ("oiv_package_unsupported", "2"),
                ("oiv_kind_base_pack", "1"),
                ("oiv_kind_code", "2"),
                ("oiv_kind_data", "1"),
                ("oiv_kind_delete", "2"),
                ("oiv_kind_launcher", "1"),
                ("oiv_kind_new_pack", "2"),
                ("oiv_kind_text_edit", "visualsettings.dat"),
                ("oiv_kind_whole_archive", "2"),
            ]
        );
    }

    #[test]
    fn loose_addon_ped_models_are_left_to_the_ped_handler() {
        let t = tree(
            [
                "MaiS.ydd", "MaiS.yft", "MaiS.ytd", "MaiS.ymt", "Mai.ydd", "Mai.yft", "Mai.ytd",
                "Mai.ymt", "Half.ytd",
            ]
            .iter()
            .map(|n| res(&format!("Mai Shiranui V/{n}")))
            .collect(),
        );
        // A105: the ped handler builds their pack; no "not supported" note.
        let notes = handler().notes(&t);
        assert!(!notes.iter().any(|n| n.code == "ped_addon_unsupported"));
        assert!(handler().detect(&t).is_empty());
    }

    #[test]
    fn sound_mods_get_a_clear_not_supported_note() {
        let (_t, tree) = disk_tree(&[
            ("Mods/x64/audio/sfx/WEAPONS_PLAYER.rpf", b"encrypted"),
            ("loose/weapons.awc", b"awc"),
            ("readme.txt", b"hi"),
        ]);
        assert!(handler().detect(&tree).is_empty());
        assert_eq!(
            handler().notes(&tree),
            [
                Note::new("sound_unsupported", &["weapons.awc"]),
                Note::new("sound_encrypted", &["WEAPONS_PLAYER.rpf"]),
            ]
        );
    }

    #[test]
    fn awc_files_of_an_unencrypted_sound_archive_are_claimed_one_by_one() {
        let mut b = crate::rpf::Builder::new();
        b.add_file("weapons.awc", b"awc w".to_vec()).expect("add");
        b.add_file("Explosions.awc", b"awc e".to_vec())
            .expect("add");
        b.add_file("README.txt", b"hi".to_vec()).expect("add");
        let mut rpf = std::io::Cursor::new(Vec::new());
        b.write(&mut rpf).expect("write");
        let mut ng = b"7FPR".to_vec();
        ng.extend_from_slice(&[1, 0, 0, 0, 16, 0, 0, 0]);
        ng.extend_from_slice(&crate::rpf::format::ENC_NG.to_le_bytes());
        let (_t, tree) = disk_tree(&[("RESIDENT.rpf", rpf.get_ref()), ("WEAPONS_PLAYER.rpf", &ng)]);
        let claims = handler().detect(&tree);
        assert_eq!(claims.len(), 1, "{claims:?}");
        let d = detail(&claims[0]);
        assert_eq!(d.category, ReplaceCategory::Sound);
        assert_eq!(d.model, "resident");
        let paths: Vec<_> = d
            .files
            .iter()
            .map(|f| f.game_path.clone().unwrap_or_default())
            .collect();
        assert_eq!(
            paths,
            [
                "audio:/sfx/resident/explosions.awc",
                "audio:/sfx/resident/weapons.awc"
            ]
        );
        assert_eq!(d.files[1].target, "resident/weapons.awc");
        assert_eq!(d.files[1].inner.as_deref(), Some("weapons.awc"));
        assert_eq!(
            handler().notes(&tree),
            [Note::new("sound_encrypted", &["WEAPONS_PLAYER.rpf"])]
        );
    }

    /// A136: the owner's gap round samples (Faster Player Movement,
    /// MEZKUI Surf): game files the readme names, a set to pick, backups
    /// left out.
    #[test]
    fn game_files_the_readme_names_go_by_name() {
        let (_t, t) = disk_tree(&[
            (
                "README.txt",
                b"Go to mods\\x64c.rpf\\anim\\ingame\\clip_move_.rpf and replace move_p_m_zero.ycd and move_action@generic@core",
            ),
            ("FAST/move_p_m_zero.ycd", b"RSC7"),
            ("FAST/move_action@generic@core.ycd", b"RSC7"),
            ("VARIATION/RUN/move_p_m_zero.ycd", b"RSC7"),
            ("VARIATION/RUN/move_action@generic@core.ycd", b"RSC7"),
            ("BACKUP/move_p_m_zero.ycd", b"RSC7"),
            ("other.ycd", b"RSC7"),
        ]);
        // A138: animations are refused (rule 10), whole, without asking.
        let c = &handler().detect(&t)[0];
        assert!(c.question.is_none());
        assert_eq!(
            c.blocker.as_ref().map(|n| n.code.as_str()),
            Some("replace_animation_refused")
        );
        assert_eq!(c.files.len(), 4);
        assert!(
            c.ignored
                .iter()
                .any(|i| i.rel == "BACKUP/move_p_m_zero.ycd")
        );
        assert!(
            !c.files.iter().any(|f| f == "other.ycd"),
            "not named by the readme"
        );

        let (_t2, web) = disk_tree(&[
            (
                "INSTALL.txt",
                b"Open update.rpf/x64/patch/data/cdimages/scaleform_web.rpf and import www_site_com.gfx, www_site_com.ytd",
            ),
            ("install/website/www_site_com.gfx", b"CFX"),
            ("install/website/www_site_com.ytd", b"RSC7"),
        ]);
        let c = &handler().detect(&web)[0];
        assert!(c.question.is_none());
        assert_eq!(detail(c).files.len(), 2);
        assert_eq!(detail(c).category, ReplaceCategory::Game);

        // A142: the directory page goes in; the mod's own new site does not.
        let (_t3, surf) = disk_tree(&[
            (
                "INSTALL.txt",
                b"Open update.rpf/x64/patch/data/cdimages/scaleform_web.rpf and replace www_eyefind_info.gfx, www_eyefind_info.ytd, import www_surf_com.gfx, www_surf_com.ytd",
            ),
            ("web/www_eyefind_info.gfx", b"CFX"),
            ("web/www_eyefind_info.ytd", b"RSC7"),
            ("web/www_surf_com.gfx", b"CFX"),
            ("web/www_surf_com.ytd", b"RSC7"),
        ]);
        let c = &handler().detect(&surf)[0];
        let targets: Vec<&str> = detail(c).files.iter().map(|f| f.target.as_str()).collect();
        assert_eq!(targets, ["www_eyefind_info.gfx", "www_eyefind_info.ytd"]);
        assert!(
            c.warnings
                .iter()
                .any(|n| n.code == "replace_new_web_page" && n.args[0] == "surf.com")
        );
        assert_eq!(
            c.ignored
                .iter()
                .filter(|i| i.reason.code == "replace_new_web_page")
                .count(),
            2
        );
    }
}
