//! OIV install packages as GTAForge plans (M6a).
//!
//! An `.oiv` package is a zip with an `assembly.xml` and a `content/`
//! folder. GTAForge never runs it and never edits a game archive. Each step
//! of `assembly.xml` becomes something GTAForge does through LML and the
//! journal, or a clear "not supported" line:
//!
//! - `add …/dlcpacks/<pack>/dlc.rpf` (at the top) → a new DLC pack,
//!   registered with LML `<DlcRpf>` (A39, A81);
//! - `text` inserts and `xml` adds of `dlcpacks:/<pack>/` into
//!   `dlclist.xml` → the same registration, never a `dlclist.xml` edit
//!   (A81);
//! - `add` into `update\update.rpf` → an LML replacement by game path
//!   `update:/…` (A62 for `common/data`; other folders A83);
//! - `add` of a whole archive (`*.rpf`) → its files one by one (A80);
//! - `add` into any other archive → an LML replacement by file name, only
//!   when that name is used once in the package (A85);
//! - `add` at the top that is not a pack → a game-root file (`.bat` files
//!   are never installed nor run);
//! - `delete` → the file is set aside through the journal (backed up,
//!   removed, back with Geri Al); outside the folders GTAForge may change,
//!   it is left alone and listed. A `delete` inside a game archive is
//!   skipped and listed: LML can replace a file, not remove one (A98).
//!
//! Only `assembly.xml` text is read here; the format follows the packages
//! themselves (element names and attributes as they appear). Clean room: no
//! OIV tool's code was used.

use std::collections::{BTreeMap, BTreeSet};

use crate::modtree::{FileKind, ModTree, RpfEncryption};
use crate::xmldom;

/// Largest `assembly.xml` read.
const MAX_ASSEMBLY: u64 = 4 << 20;

/// Where an LML replacement points.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "value")]
pub enum Target {
    /// LML `<GamePath>`, e.g. `update:/common/data/clouds.xml`.
    GamePath(String),
    /// No game path: LML matches the file name.
    ByName(String),
}

impl Target {
    /// The file name the replacement carries.
    pub fn file_name(&self) -> &str {
        match self {
            Target::GamePath(p) | Target::ByName(p) => p.rsplit('/').next().unwrap_or(p),
        }
    }
}

/// One file GTAForge installs through LML.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Replacement {
    /// File in the mod (`ModFile::rel`).
    pub source: String,
    /// Entry inside `source` when `source` is a whole archive (A80).
    pub inner: Option<String>,
    pub target: Target,
    /// Where the package puts it, for the report (`update.rpf/common/…`).
    pub shown: String,
}

/// A new DLC pack of the package.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPack {
    /// Pack folder name as the package names it (`NVE_lights`).
    pub name: String,
    pub source: String,
}

/// A file the package puts in the game folder.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RootFile {
    pub source: String,
    /// Path below the game folder (`NVE.asi`, `NVE/Libraries/x.dll`).
    pub dest: String,
}

/// A package step GTAForge does not do, in words for the report.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skipped {
    /// Note code: `oiv_skip_*`.
    pub code: String,
    pub what: String,
}

/// Everything one `.oiv` package asks for, as GTAForge will do it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    /// Folder of the package in the mod (`…/Part One.oiv`).
    pub dir: String,
    /// `<metadata><name>`, else the folder name.
    pub title: String,
    /// `<package><gameversion>enhanced</gameversion>` (OIV 2.2): the
    /// package is for GTA V Enhanced, not Legacy ("Improved Seminole"
    /// ships one of each, 2026-12-18).
    #[serde(default)]
    pub for_enhanced: bool,
    pub packs: Vec<NewPack>,
    /// Packs the package enables in `dlclist.xml` (A81: registered, never
    /// written).
    pub registered: Vec<String>,
    pub replacements: Vec<Replacement>,
    pub root_files: Vec<RootFile>,
    /// Launchers (`.bat`): never installed, never run.
    pub launchers: Vec<String>,
    /// Paths below the game folder the package deletes.
    pub deletes: Vec<String>,
    pub skipped: Vec<Skipped>,
    /// Replacement movies (`.bik`) that are not Bink 2 (A89): left out
    /// unless the user ticks them in. `installed` says which way it is.
    pub movies: Vec<Movie>,
    /// The mod's own ReShade build next to the package (A92): it replaces
    /// the user's ReShade only when the user ticks it in.
    #[serde(default)]
    pub reshade_build: Option<ReShadeBuild>,
    /// The mod's documents ask for in-game MSAA off (A94): GTAForge turns
    /// it off in `settings.xml` unless the user unticks it.
    #[serde(default)]
    pub msaa_off: Option<MsaaOff>,
    /// ReShade presets the package puts in the game folder (GTA 5 Redux):
    /// the chosen one becomes ReShade's preset (`PresetPath`), put back when
    /// the mod goes (A135).
    #[serde(default)]
    pub reshade_preset: Option<PresetChoice>,
    /// The package replaces the game's shader files (`.fxc`): installed
    /// switched off unless the user ticks them in or the package is known
    /// to work (`known-issues.json`, verdict works). Switched in the Garage.
    #[serde(default)]
    pub shaders: Option<Shaders>,
    /// A95: a file the package puts in the game folder names the game's
    /// `settings.xml`; these are the fields it names. GTAForge keeps a copy
    /// of the file and puts those fields back when the mod goes.
    #[serde(default)]
    pub settings_fields: Option<Vec<String>>,
    /// The mod's optional add-on packages (M6a), on the first main package
    /// only: the user ticks the ones to install.
    #[serde(default)]
    pub addons: Vec<Addon>,
    /// Root data folders allowed by A100: a root `.asi` of the package
    /// names the folder in its own file and the folder holds no code.
    #[serde(default)]
    pub named_folders: Vec<String>,
    /// The layouts of the mod when the package is one of several (M4.5b):
    /// the user's choice is this package; the others are listed here.
    #[serde(default)]
    pub variants: Vec<Variant>,
    /// The answer key (below `answers::VARIANT`) of that choice.
    #[serde(default)]
    pub variant_key: Option<String>,
}

/// One layout of a mod that comes as several main packages (M4.5b).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    pub dir: String,
    pub title: String,
}

/// The answer key (below `answers::VARIANT`) for the layout of the mod
/// whose packages sit next to the package in `dir`.
pub fn variant_key(dir: &str) -> String {
    let folder = dir.rsplit_once('/').map_or("", |(f, _)| f);
    format!("oiv:layout:{folder}")
}

/// An optional add-on package of a mod (`Optional Add-Ons/…/INSTALL - X.oiv`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Addon {
    /// Folder of the package in the mod.
    pub dir: String,
    /// The package's name.
    pub title: String,
    /// Short id for texts (`white_street_lights`).
    pub slug: String,
    /// Its folder below the add-ons folder (`11. White Street Lights`):
    /// add-ons of one group are variants, one at a time.
    pub group: String,
    /// Ticked by the user.
    pub selected: bool,
    /// Add-ons that cannot go with it: same group, or a game file both
    /// change.
    pub conflicts: Vec<String>,
    /// Why GTAForge cannot install it (a note code), if so.
    pub blocked: Option<String>,
}

/// The answer key (below `answers::VARIANT`) for an optional add-on.
pub fn addon_key(dir: &str) -> String {
    format!("oiv:addon:{dir}")
}

/// What an add-on changes, to find add-ons that cannot go together:
/// replaced game files, game-root files and new packs (lower case).
pub fn touches(pkg: &Package) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for r in &pkg.replacements {
        out.insert(match &r.target {
            Target::GamePath(p) => p.to_ascii_lowercase(),
            Target::ByName(n) => format!("name:{}", n.to_ascii_lowercase()),
        });
    }
    for f in &pkg.root_files {
        out.insert(format!("root:{}", f.dest.to_ascii_lowercase()));
    }
    for p in &pkg.packs {
        out.insert(format!("pack:{}", p.name.to_ascii_lowercase()));
    }
    out
}

/// A document of the mod asks for in-game MSAA off (A94).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MsaaOff {
    /// The document, in the mod.
    pub document: String,
    /// GTAForge turns MSAA off (default) or leaves it.
    pub turn_off: bool,
}

/// The answer key (below `answers::VARIANT`) for MSAA off (A94).
pub fn msaa_key(dir: &str) -> String {
    format!("oiv:msaa:{dir}")
}

/// The package's ReShade presets and the one ReShade starts with (A135).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetChoice {
    /// Game-folder names of the presets (`Redux Original.ini`).
    pub options: Vec<String>,
    /// The one ReShade starts with; empty = leave ReShade's own.
    pub chosen: String,
}

/// The answer key (below `answers::VARIANT`) for the preset (A135).
pub fn preset_key(dir: &str) -> String {
    format!("oiv:reshade_preset:{dir}")
}

/// Answer value: leave ReShade's preset as it is.
pub const PRESET_KEEP: &str = "keep";

/// A mod's own ReShade build (NVE's "ReShade NVE", A92).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReShadeBuild {
    /// The file in the mod.
    pub source: String,
    /// The user chose it over their own ReShade.
    pub used: bool,
}

/// The answer key (below `answers::VARIANT`) for the package's ReShade
/// build (A92).
pub fn reshade_build_key(dir: &str) -> String {
    format!("oiv:reshade_build:{dir}")
}

/// A start-up movie the package replaces (A89).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Movie {
    pub shown: String,
    /// The first bytes of the file (`BIKi`, `KB2g`, …).
    pub format: String,
    /// The user ticked it in: it is among the replacements.
    pub installed: bool,
}

/// The package's shader files and whether they go in switched on.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shaders {
    /// Where the package puts them (`update.rpf/common/shaders/…`).
    pub files: Vec<String>,
    pub on: bool,
    /// A file of the mod is in `known-issues.json` as working.
    pub known_works: bool,
}

/// Is this a game shader file (`default.fxc` and the rest)?
pub fn is_shader(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".fxc")
}

/// The answer key (below `answers::VARIANT`) for a package's shaders:
/// `install` / `skip`.
pub fn shaders_key(dir: &str) -> String {
    format!("oiv:shaders:{dir}")
}

/// Fills [`Package::shaders`]: on when the user said so, else on only for
/// a package known to work.
pub fn mark_shaders(pkg: &mut Package, choice: Option<&str>, known_works: bool) {
    let files: Vec<String> = pkg
        .replacements
        .iter()
        .filter(|r| is_shader(r.target.file_name()))
        .map(|r| r.shown.clone())
        .collect();
    pkg.shaders = (!files.is_empty()).then(|| Shaders {
        files,
        on: choice.map_or(known_works, |c| c == "install"),
        known_works,
    });
}

/// The answer key (below `answers::VARIANT`) for a package's movies.
pub fn movies_key(dir: &str) -> String {
    format!("oiv:movies:{dir}")
}

impl Package {
    /// Skipped steps the package cannot work without: edits inside game
    /// files (XML, text other than `dlclist.xml`), unknown steps, writes of
    /// whole game archives outside a pack. A package with one of them is
    /// not installed (Redux-style XML edits stay for the rest of M6).
    pub fn blocking(&self) -> Vec<&Skipped> {
        self.skipped
            .iter()
            .filter(|s| {
                matches!(
                    s.code.as_str(),
                    "oiv_skip_xml"
                        | "oiv_skip_text"
                        | "oiv_skip_step"
                        | "oiv_skip_game_archive"
                        | "oiv_skip_pack_build"
                )
            })
            .collect()
    }

    /// Whether the package changes nothing GTAForge can do.
    pub fn is_empty(&self) -> bool {
        self.packs.is_empty()
            && self.replacements.is_empty()
            && self.root_files.is_empty()
            && self.deletes.is_empty()
    }
}

/// What a package is for, from where it sits in the mod.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The install itself.
    Main,
    /// An add-on the user may add (a folder named `Optional…` or
    /// `Extras…` above it).
    Optional,
    /// The author's uninstaller (its folder or file name starts with
    /// `UNINSTALL`): never used, Geri Al undoes an install.
    Uninstall,
}

/// The role of the package in `dir` (folder names only).
pub fn role(dir: &str) -> Role {
    let parts: Vec<String> = dir.split('/').map(str::to_ascii_lowercase).collect();
    if parts
        .iter()
        .any(|p| p.starts_with("uninstall") || p.contains(" uninstall"))
    {
        return Role::Uninstall;
    }
    if parts[..parts.len().saturating_sub(1)]
        .iter()
        .any(|p| is_addon_folder(p))
    {
        return Role::Optional;
    }
    Role::Main
}

/// A folder that holds a mod's optional add-ons (lower case).
pub fn is_addon_folder(name: &str) -> bool {
    name.contains("optional") || name.starts_with("extra")
}

/// A path inside one of the mod's add-on folders (`EXTRAS/…`,
/// `Optional/…`; lower case).
pub fn in_addon_folder(lower: &str) -> bool {
    let parts: Vec<&str> = lower.split('/').collect();
    parts[..parts.len().saturating_sub(1)]
        .iter()
        .any(|p| is_addon_folder(p))
}

/// Packs the package registers but does not carry, found next to it in the
/// mod (`dlcpacks/<name>/dlc.rpf`, outside packages and add-on folders):
/// the package's own big packs, shipped loose (M4.5b).
fn attach_loose_packs(tree: &ModTree, pkg: &mut Package) {
    let dirs: Vec<String> = tree
        .oiv_dirs()
        .iter()
        .map(|d| format!("{}/", d.to_ascii_lowercase()))
        .collect();
    for name in pkg.registered.clone() {
        if pkg.packs.iter().any(|p| p.name.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let tail = format!("{}/dlc.rpf", name.to_ascii_lowercase());
        let found: Vec<&str> = tree
            .files
            .iter()
            .map(|f| f.rel.as_str())
            .filter(|rel| {
                let l = rel.to_ascii_lowercase();
                (l == tail || l.ends_with(&format!("/{tail}")))
                    && !in_addon_folder(&l)
                    && !dirs.iter().any(|d| l.starts_with(d.as_str()))
            })
            .collect();
        if let [one] = found.as_slice() {
            pkg.packs.push(NewPack {
                name,
                source: (*one).to_string(),
            });
        }
    }
}

/// Whether a game-root file of the package in folder `first` can be
/// installed: SHVDN's `scripts` folder, or a data folder named after one
/// of the package's root `.asi` files (A34), or one such a file names
/// (A100, `Package::named_folders`).
/// May the package put this game-root file in place? ReShade shaders and
/// textures (A91), files in folders [`root_folder_ok`] allows, and root
/// files the policy allows (`.asi`, `.dll`, `.ini`).
pub fn root_file_ok(pkg: &Package, dest: &str) -> bool {
    if crate::handlers::reshade_preset::shader_target(dest).as_deref() == Some(dest) {
        return true;
    }
    match dest.split_once('/') {
        Some((first, _)) => {
            !first.eq_ignore_ascii_case("reshade-shaders") && root_folder_ok(pkg, first)
        }
        None => {
            crate::policy::rel_path(dest)
                .is_ok_and(|r| crate::policy::check_write(&r, false, false).is_ok())
                // A85: `<name>.bin` next to the package's own `<name>.asi`
                // (the journal checks it again when writing).
                || dest
                    .to_ascii_lowercase()
                    .strip_suffix(".bin")
                    .is_some_and(|stem| {
                        pkg.root_files
                            .iter()
                            .any(|f| f.dest.eq_ignore_ascii_case(&format!("{stem}.asi")))
                    })
        }
    }
}

pub fn root_folder_ok(pkg: &Package, first: &str) -> bool {
    if first.eq_ignore_ascii_case("scripts")
        || pkg
            .named_folders
            .iter()
            .any(|n| n.eq_ignore_ascii_case(first))
    {
        return true;
    }
    let lower = first.to_ascii_lowercase();
    crate::policy::data_folder_ok(first)
        && pkg
            .root_files
            .iter()
            .filter(|f| !f.dest.contains('/'))
            .filter_map(|f| {
                f.dest
                    .to_ascii_lowercase()
                    .strip_suffix(".asi")
                    .map(str::to_string)
            })
            .any(|stem| lower.starts_with(&stem))
}

/// Extensions of files that run or hold code: a folder with one of them
/// is never a data folder by A100.
const CODE_EXT: &[&str] = &[
    "asi", "dll", "exe", "com", "bat", "cmd", "ps1", "vbs", "js", "cs", "vb", "lua", "py", "msi",
    "scr", "jar", "sys",
];
/// Largest `.asi` GTAForge reads to look for a folder name (A100).
const MAX_ASI_SCAN: u64 = 64 << 20;

/// A100: may the root folder `first` be installed because one of the
/// package's root `.asi` files names it (`first/` or `first\`, ASCII or
/// UTF-16) and every file of the package in it is data, not code?
fn named_by_asi(tree: &ModTree, pkg: &Package, first: &str) -> bool {
    if !crate::policy::data_folder_ok(first) {
        return false;
    }
    let inside = |f: &&RootFile| {
        f.dest
            .split_once('/')
            .is_some_and(|(d, _)| d.eq_ignore_ascii_case(first))
    };
    let only_data = pkg.root_files.iter().filter(inside).all(|f| {
        let ext = f.dest.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
        ext.is_none_or(|e| !CODE_EXT.contains(&e.as_str()))
    });
    if !only_data {
        return false;
    }
    let needles: Vec<Vec<u8>> = ['/', '\\']
        .iter()
        .flat_map(|sep| {
            let t = format!("{}{sep}", first.to_ascii_lowercase());
            let wide: Vec<u8> = t.bytes().flat_map(|b| [b, 0]).collect();
            [t.into_bytes(), wide]
        })
        .collect();
    pkg.root_files
        .iter()
        .filter(|f| !f.dest.contains('/') && f.dest.to_ascii_lowercase().ends_with(".asi"))
        .any(|f| {
            let path = tree.path(&f.source);
            let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_ASI_SCAN);
            small
                && std::fs::read(&path).is_ok_and(|b| {
                    let low = b.to_ascii_lowercase();
                    needles
                        .iter()
                        .any(|n| low.windows(n.len()).any(|w| w == n.as_slice()))
                })
        })
}

/// Whether GTAForge can install the package in `dir` (M6a).
pub fn installable(tree: &ModTree, dir: &str) -> bool {
    read(tree, dir).is_some_and(|p| !p.is_empty() && p.blocking().is_empty())
}

fn slash(p: &str) -> String {
    p.replace('\\', "/").trim_matches('/').to_string()
}

/// `update/x64/dlcpacks/<name>/dlc.rpf` → `name`.
fn new_pack_name(dest: &str) -> Option<String> {
    let lower = dest.to_ascii_lowercase();
    let rest = lower.strip_prefix("update/x64/dlcpacks/")?;
    let (name, file) = rest.split_once('/')?;
    (file == "dlc.rpf" && !name.is_empty()).then(|| dest[20..20 + name.len()].to_string())
}

/// `<Item>dlcpacks:/NVE/</Item>` → `NVE`; `dlcpacks:\NVE\` too (Thor by
/// JulioNIB writes backslashes).
fn dlclist_pack(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let start = lower.find("dlcpacks:")? + "dlcpacks:".len();
    let rest = text[start..].trim_start_matches(['/', '\\']);
    let name: String = rest
        .chars()
        .take_while(|c| *c != '/' && *c != '\\' && *c != '<' && !c.is_whitespace())
        .collect();
    (!name.is_empty()).then_some(name)
}

/// One `add`, before names are checked across the package.
struct RawAdd {
    source: String,
    chain: Vec<String>,
    dest: String,
}

/// Reads the package in `dir` (`dir/assembly.xml`, files in
/// `dir/content/`). `None` when `assembly.xml` is missing or not an OIV.
pub fn read(tree: &ModTree, dir: &str) -> Option<Package> {
    read_with(tree, dir, false)
}

/// An add-on package: [`read`], without the packs a main package of the
/// mod already carries byte for byte (the same pack installed twice is
/// loaded twice; M4.5b, `Bridges for … East` brings East's bridge pack).
pub fn read_addon(tree: &ModTree, dir: &str) -> Option<Package> {
    let mut pkg = read(tree, dir)?;
    if pkg.packs.is_empty() {
        return Some(pkg);
    }
    let main_packs: Vec<NewPack> = tree
        .oiv_dirs()
        .iter()
        .filter(|d| role(d) == Role::Main)
        .filter_map(|d| read(tree, d))
        .flat_map(|p| p.packs)
        .collect();
    let same = |a: &str, b: &str| {
        let (pa, pb) = (tree.path(a), tree.path(b));
        let size = |p: &std::path::Path| std::fs::metadata(p).map(|m| m.len()).ok();
        size(&pa).is_some()
            && size(&pa) == size(&pb)
            && crate::hash::sha256_file(&pa).ok() == crate::hash::sha256_file(&pb).ok()
    };
    pkg.packs.retain(|p| {
        !main_packs
            .iter()
            .any(|m| m.name.eq_ignore_ascii_case(&p.name) && same(&m.source, &p.source))
    });
    Some(pkg)
}

/// [`read`], with the user's choice on non-Bink-2 movies (A89).
pub fn read_with(tree: &ModTree, dir: &str, install_movies: bool) -> Option<Package> {
    let rel = if dir.is_empty() {
        "assembly.xml".to_string()
    } else {
        format!("{dir}/assembly.xml")
    };
    let text = tree.read_text(&rel, MAX_ASSEMBLY).ok()?;
    let doc = xmldom::parse(text.trim_start_matches('\u{feff}')).ok()?;
    if doc.name != "package" {
        return None;
    }
    let content = doc.child("content")?;
    let base = if dir.is_empty() {
        "content".to_string()
    } else {
        format!("{dir}/content")
    };
    let title = doc
        .text_at("metadata/name")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            let last = dir.rsplit('/').next().unwrap_or(dir);
            last.strip_suffix(".oiv")
                .or_else(|| last.strip_suffix(".OIV"))
                .unwrap_or(last)
                .to_string()
        });
    let for_enhanced = doc
        .text_at("gameversion")
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("enhanced"));
    let mut pkg = Package {
        dir: dir.to_string(),
        title,
        for_enhanced,
        ..Package::default()
    };
    let mut adds = Vec::new();
    walk(content, &[], &base, &mut adds, &mut pkg);
    pkg.registered.sort();
    pkg.registered.dedup();
    // Packs whose insides the package changes (`<archive
    // path="update\x64\dlcpacks\x\dlc.rpf">`).
    let edited: BTreeSet<String> = adds
        .iter()
        .filter_map(|a| a.chain.first().and_then(|c| new_pack_name(c)))
        .map(|n| n.to_ascii_lowercase())
        .collect();
    place(tree, adds, &mut pkg);
    attach_loose_packs(tree, &mut pkg);
    // A pack the package registers and builds itself from loose files is a
    // map pack for the map handler (A39), not a set of replacements.
    for n in edited {
        let registered = pkg.registered.iter().any(|r| r.eq_ignore_ascii_case(&n));
        let present = pkg.packs.iter().any(|p| p.name.eq_ignore_ascii_case(&n));
        if registered && !present {
            pkg.skipped.push(skip("oiv_skip_pack_build", &n));
        }
    }
    // A100: a data folder a root `.asi` of the package names in its own
    // file (`addonRails/`), when the folder holds no code.
    let candidates: BTreeSet<String> = pkg
        .root_files
        .iter()
        .filter_map(|f| f.dest.split_once('/').map(|(first, _)| first.to_string()))
        .filter(|first| !root_folder_ok(&pkg, first))
        .collect();
    for first in candidates {
        if named_by_asi(tree, &pkg, &first) {
            pkg.named_folders.push(first);
        }
    }
    settings_beside(tree, &mut pkg);
    // Root folders GTAForge does not install (A34, A100), listed.
    // Files below `reshade-shaders/` are judged one by one (A91): shaders
    // and textures go in, anything else is listed by name.
    let in_shaders = |dest: &str| dest.to_ascii_lowercase().starts_with("reshade-shaders/");
    let left: BTreeSet<String> = pkg
        .root_files
        .iter()
        .filter(|f| !in_shaders(&f.dest))
        .filter_map(|f| f.dest.split_once('/').map(|(first, _)| first.to_string()))
        .filter(|first| !root_folder_ok(&pkg, first))
        .collect();
    if !left.is_empty() {
        pkg.root_files.retain(|f| {
            in_shaders(&f.dest)
                || f.dest
                    .split_once('/')
                    .is_none_or(|(first, _)| !left.contains(first))
        });
        for f in left {
            pkg.skipped.push(skip("oiv_skip_data_folder", &f));
        }
    }
    // Single files the policy refuses (a licence `.txt` in the game root):
    // listed, never planned, so the install cannot stop on them.
    let refused: Vec<String> = pkg
        .root_files
        .iter()
        .filter(|f| !root_file_ok(&pkg, &f.dest))
        .map(|f| f.dest.clone())
        .collect();
    if !refused.is_empty() {
        pkg.root_files.retain(|f| !refused.contains(&f.dest));
        for f in refused {
            pkg.skipped.push(skip("oiv_skip_root_file", &f));
        }
    }
    // A141: files below a patch mount the package adds (and GTAForge
    // leaves out) would not be read by the game.
    let mounts: Vec<String> = pkg
        .skipped
        .iter()
        .filter(|s| s.code == MOUNT_SKIP)
        .map(|s| s.what.to_ascii_lowercase())
        .collect();
    if !mounts.is_empty() {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut pkg.replacements)
            .into_iter()
            .partition(|r| {
                matches!(&r.target, Target::GamePath(g)
                    if mounts.iter().any(|m| g.to_ascii_lowercase().starts_with(m)))
            });
        pkg.replacements = kept;
        for r in gone {
            pkg.skipped.push(skip("oiv_skip_needs_mount", &r.shown));
        }
    }
    split_movies(tree, &mut pkg, install_movies);
    pkg.registered.sort();
    pkg.registered.dedup();
    pkg.skipped.sort();
    pkg.skipped.dedup();
    Some(pkg)
}

/// A34 (extended, A112): a `.ini` next to the package (in the package's
/// own folder or the archive's top) named like a root `.dll`/`.asi` the
/// package installs (`NIBSHDotNet.ini` for `NIBSHDotNet.dll`) is that
/// file's settings and goes to the game root with it.
fn settings_beside(tree: &ModTree, pkg: &mut Package) {
    let parent = pkg.dir.rsplit_once('/').map_or("", |(p, _)| p);
    let stems: Vec<String> = pkg
        .root_files
        .iter()
        .filter(|f| !f.dest.contains('/'))
        .filter_map(|f| {
            let l = f.dest.to_ascii_lowercase();
            l.strip_suffix(".dll")
                .or_else(|| l.strip_suffix(".asi"))
                .map(str::to_string)
        })
        .collect();
    for f in &tree.files {
        let (dir, name) = f.rel.rsplit_once('/').unwrap_or(("", f.rel.as_str()));
        if !(dir.is_empty() || dir == parent) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        let Some(stem) = lower.strip_suffix(".ini") else {
            continue;
        };
        if stems.iter().any(|s| s == stem)
            && !pkg
                .root_files
                .iter()
                .any(|r| r.dest.eq_ignore_ascii_case(name))
        {
            pkg.root_files.push(RootFile {
                source: f.rel.clone(),
                dest: name.to_string(),
            });
        }
    }
}

fn walk(
    el: &xmldom::Element,
    chain: &[String],
    base: &str,
    adds: &mut Vec<RawAdd>,
    pkg: &mut Package,
) {
    for c in &el.children {
        match c.name.as_str() {
            "archive" => {
                let mut next = chain.to_vec();
                next.push(slash(c.attr("path").unwrap_or_default()));
                walk(c, &next, base, adds, pkg);
            }
            "add" => {
                let Some(src) = c.attr("source") else {
                    pkg.skipped.push(skip("oiv_skip_step", "add"));
                    continue;
                };
                adds.push(RawAdd {
                    source: format!("{base}/{}", slash(src)),
                    chain: chain.to_vec(),
                    dest: slash(c.text.trim()),
                });
            }
            "text" | "xml"
                if slash(c.attr("path").unwrap_or_default())
                    .to_ascii_lowercase()
                    .ends_with("gameconfig.xml") =>
            {
                // GTAForge manages the gameconfig itself (A32): the step is
                // left out, the rest of the package installs.
                pkg.skipped.push(skip(
                    "oiv_skip_gameconfig",
                    &slash(c.attr("path").unwrap_or_default()),
                ));
            }
            "text" => {
                let path = slash(c.attr("path").unwrap_or_default());
                let is_dlclist = path.to_ascii_lowercase().ends_with("dlclist.xml");
                for ins in &c.children {
                    match dlclist_pack(&ins.text) {
                        Some(p) if is_dlclist && ins.name == "insert" => pkg.registered.push(p),
                        // A39: a `dlclist.xml` step is never done, whatever
                        // its form; it never blocks the package.
                        _ if is_dlclist => pkg.skipped.push(skip("oiv_skip_dlclist", &path)),
                        _ => pkg.skipped.push(skip("oiv_skip_text", &path)),
                    }
                }
            }
            "xml" => {
                let path = slash(c.attr("path").unwrap_or_default());
                // `<add><Item>dlcpacks:/x/</Item></add>` into `dlclist.xml`:
                // a registration like a `text` insert (A81).
                let packs: Vec<Option<String>> = c
                    .children
                    .iter()
                    .map(|a| {
                        (a.name == "add")
                            .then(|| {
                                a.child("Item").map_or_else(
                                    || dlclist_pack(&a.text),
                                    |i| dlclist_pack(&i.text),
                                )
                            })
                            .flatten()
                    })
                    .collect();
                if path.to_ascii_lowercase().ends_with("dlclist.xml")
                    && !packs.is_empty()
                    && packs.iter().all(Option::is_some)
                {
                    pkg.registered.extend(packs.into_iter().flatten());
                } else if path.to_ascii_lowercase().ends_with("dlclist.xml") {
                    // A39: never done, never blocks (any other form).
                    pkg.registered.extend(packs.into_iter().flatten());
                    pkg.skipped.push(skip("oiv_skip_dlclist", &path));
                } else if let Some(mounts) = title_update_mounts(c, &path) {
                    // A141: a new patch mount in the encrypted
                    // `extratitleupdatedata.meta` is never written; the
                    // files only that mount would load are left out below.
                    for m in mounts {
                        pkg.skipped.push(skip(MOUNT_SKIP, &m));
                    }
                } else {
                    pkg.skipped.push(skip("oiv_skip_xml", &path));
                }
            }
            "delete" => {
                let p = slash(c.text.trim());
                if p.is_empty() {
                } else if chain.is_empty() {
                    pkg.deletes.push(p);
                } else {
                    // A98: LML cannot remove a file from a game archive.
                    pkg.skipped
                        .push(skip("oiv_skip_delete", &format!("{}/{p}", chain.join("/"))));
                }
            }
            n => pkg.skipped.push(skip("oiv_skip_step", n)),
        }
    }
}

/// A141: a patch mount added to `extratitleupdatedata.meta`, left out.
pub const MOUNT_SKIP: &str = "oiv_skip_mount";

/// The mount paths (`update:/dlc_patch/x/`) of an `<xml>` step that only
/// adds `SExtraTitleUpdateMount` items to `extratitleupdatedata.meta`;
/// `None` for any other step.
fn title_update_mounts(c: &crate::xmldom::Element, path: &str) -> Option<Vec<String>> {
    if !path
        .to_ascii_lowercase()
        .ends_with("extratitleupdatedata.meta")
    {
        return None;
    }
    let mut out = Vec::new();
    for a in &c.children {
        if a.name != "add" {
            return None;
        }
        let items: Vec<&crate::xmldom::Element> = a.children_named("Item").collect();
        if items.is_empty() {
            return None;
        }
        for i in items {
            let p = i.child("path")?.text.trim().to_string();
            if p.is_empty() || !p.contains(":/") {
                return None;
            }
            out.push(if p.ends_with('/') { p } else { format!("{p}/") });
        }
    }
    (!out.is_empty()).then_some(out)
}

fn skip(code: &str, what: &str) -> Skipped {
    Skipped {
        code: code.into(),
        what: what.into(),
    }
}

/// Audio archives of the base game are encrypted (rule 4); their sound
/// files are not installed (A84).
fn is_audio_archive(chain: &[String]) -> bool {
    chain
        .first()
        .is_some_and(|a| a.to_ascii_lowercase().starts_with("x64/audio/"))
}

/// A89: a replacement movie that is not Bink 2 (`KB2`) froze the game
/// before the logo in T1. Such movies are left out unless ticked in.
fn split_movies(tree: &ModTree, pkg: &mut Package, install: bool) {
    let mut kept = Vec::new();
    for r in std::mem::take(&mut pkg.replacements) {
        if !r.target.file_name().to_ascii_lowercase().ends_with(".bik") {
            kept.push(r);
            continue;
        }
        let mut head = [0u8; 4];
        let read = r.inner.is_none()
            && std::fs::File::open(tree.path(&r.source))
                .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head))
                .is_ok();
        let format = if read {
            String::from_utf8_lossy(&head).into_owned()
        } else {
            String::new()
        };
        if format.starts_with("KB2") {
            kept.push(r);
            continue;
        }
        pkg.movies.push(Movie {
            shown: r.shown.clone(),
            format,
            installed: install,
        });
        if install {
            kept.push(r);
        }
    }
    pkg.replacements = kept;
}

/// Turns the `add` steps into packs, root files and replacements.
fn place(tree: &ModTree, adds: Vec<RawAdd>, pkg: &mut Package) {
    // The package's own packs: the ones it adds or registers (not the
    // game's DLC packs it changes, A82).
    let own: BTreeSet<String> = adds
        .iter()
        .filter(|a| a.chain.is_empty())
        .filter_map(|a| new_pack_name(&a.dest))
        .chain(pkg.registered.iter().cloned())
        .map(|n| n.to_ascii_lowercase())
        .collect();
    // (target, source, inner, shown) before the name check.
    let mut planned: Vec<Replacement> = Vec::new();
    for a in adds {
        let shown = if a.chain.is_empty() {
            a.dest.clone()
        } else {
            format!("{}/{}", a.chain.join("/"), a.dest)
        };
        if tree.get(&a.source).is_none() {
            pkg.skipped.push(skip("oiv_skip_missing", &a.source));
            continue;
        }
        let lower = a.dest.to_ascii_lowercase();
        if a.chain.is_empty() {
            if let Some(name) = new_pack_name(&a.dest) {
                pkg.packs.push(NewPack {
                    name,
                    source: a.source,
                });
            } else if lower.ends_with(".bat") || lower.ends_with(".cmd") || lower.ends_with(".exe")
            {
                pkg.launchers.push(a.dest);
            } else if lower.starts_with("update/") || lower.ends_with(".rpf") {
                pkg.skipped.push(skip("oiv_skip_game_archive", &a.dest));
            } else {
                pkg.root_files.push(RootFile {
                    source: a.source,
                    dest: a.dest,
                });
            }
            continue;
        }
        // Files inside one of the package's own packs: LML has no game path
        // for them, and by name they would replace every file of that name
        // in the game (`_manifest.ymf` in every pack: endless loading,
        // M4.5b test 1). Listed, not installed (A102).
        if a.chain
            .first()
            .and_then(|c| new_pack_name(c))
            .is_some_and(|n| own.contains(&n.to_ascii_lowercase()))
        {
            pkg.skipped.push(skip("oiv_skip_pack_edit", &shown));
            continue;
        }
        if is_audio_archive(&a.chain) || lower.contains("audio/") && lower.ends_with(".awc") {
            pkg.skipped.push(skip("oiv_skip_audio", &shown));
            continue;
        }
        // GTAForge manages the game's `gameconfig.xml` itself (A32): a
        // package's copy would replace the raised limits.
        if lower.rsplit('/').next() == Some("gameconfig.xml") {
            pkg.skipped.push(skip("oiv_skip_gameconfig", &shown));
            continue;
        }
        if lower.ends_with(".rpf") {
            whole_archive(tree, &a.source, &shown, &mut planned, pkg);
            continue;
        }
        // `update.rpf` is the game's `update:/` device, `update2.rpf` its
        // `update2:/` device (seen in LML's log on 3889; A83, checked in T2).
        let device = match a.chain.as_slice() {
            [one] if one.eq_ignore_ascii_case("update/update.rpf") => Some("update"),
            [one] if one.eq_ignore_ascii_case("update/update2.rpf") => Some("update2"),
            _ => None,
        };
        let target = if let Some(device) = device {
            Target::GamePath(format!("{device}:/{}", a.dest))
        } else {
            Target::ByName(
                a.dest
                    .rsplit('/')
                    .next()
                    .unwrap_or(&a.dest)
                    .to_ascii_lowercase(),
            )
        };
        planned.push(Replacement {
            source: a.source,
            inner: None,
            target,
            shown,
        });
    }
    // One replacement per target; a name LML would match is used only when
    // the package means one file by it (A85).
    let mut by_target: BTreeMap<Target, Vec<Replacement>> = BTreeMap::new();
    for r in planned {
        by_target.entry(r.target.clone()).or_default().push(r);
    }
    let game_path_names: BTreeSet<String> = by_target
        .keys()
        .filter(|t| matches!(t, Target::GamePath(_)))
        .map(|t| t.file_name().to_ascii_lowercase())
        .collect();
    for (target, list) in by_target {
        let sources: BTreeSet<(&str, Option<&str>)> = list
            .iter()
            .map(|r| (r.source.as_str(), r.inner.as_deref()))
            .collect();
        let first = list[0].clone();
        match &target {
            Target::ByName(name) if sources.len() > 1 => {
                pkg.skipped.push(skip(
                    "oiv_skip_same_name",
                    &format!("{name} ({})", list.len()),
                ));
            }
            Target::ByName(name) if game_path_names.contains(name) => {
                pkg.skipped.push(skip("oiv_skip_same_name", &first.shown));
            }
            Target::GamePath(_) if sources.len() > 1 => {
                pkg.skipped.push(skip("oiv_skip_same_name", &first.shown));
            }
            _ => pkg.replacements.push(first),
        }
    }
}

/// A whole archive the package adds: its files one by one, by name (A80).
fn whole_archive(
    tree: &ModTree,
    source: &str,
    shown: &str,
    planned: &mut Vec<Replacement>,
    pkg: &mut Package,
) {
    let open = tree.get(source).is_some_and(|f| {
        matches!(
            f.kind,
            FileKind::Rpf {
                encryption: RpfEncryption::Open | RpfEncryption::None
            }
        )
    });
    let archive = open
        .then(|| std::fs::File::open(tree.path(source)).ok())
        .flatten()
        .and_then(|f| crate::rpf::Archive::open(f).ok());
    let Some(a) = archive else {
        pkg.skipped.push(skip("oiv_skip_archive", shown));
        return;
    };
    for (_, e) in a.list() {
        if e.kind.is_dir() {
            continue;
        }
        if e.name.to_ascii_lowercase().ends_with(".rpf") {
            pkg.skipped
                .push(skip("oiv_skip_archive", &format!("{shown}/{}", e.path)));
            continue;
        }
        planned.push(Replacement {
            source: source.to_string(),
            inner: Some(e.path.clone()),
            target: Target::ByName(e.name.to_ascii_lowercase()),
            shown: format!("{shown}/{}", e.path),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modtree::ModFile;

    fn tree(files: &[(&str, FileKind)], asm: &str) -> (tempfile::TempDir, ModTree) {
        let t = tempfile::tempdir().expect("tmp");
        let mut list = Vec::new();
        std::fs::create_dir_all(t.path().join("P.oiv")).expect("dir");
        std::fs::write(t.path().join("P.oiv/assembly.xml"), asm).expect("asm");
        list.push(ModFile {
            rel: "P.oiv/assembly.xml".into(),
            size: asm.len() as u64,
            kind: FileKind::Xml {
                root: "package".into(),
            },
        });
        for (rel, kind) in files {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(&p, b"x").expect("file");
            list.push(ModFile {
                rel: (*rel).into(),
                size: 1,
                kind: kind.clone(),
            });
        }
        let tree = ModTree::from_files("id", "mod", t.path(), list);
        (t, tree)
    }

    #[test]
    fn a_package_gameconfig_is_never_installed() {
        let asm = r#"<package><content>
  <archive path="update\update.rpf" type="RPF7">
    <add source="d\gameconfig.xml">common\data\gameconfig.xml</add>
    <add source="d\handling.meta">common\data\handling.meta</add>
  </archive>
</content></package>"#;
        let o = FileKind::Other;
        let files = [
            ("P.oiv/content/d/gameconfig.xml", o.clone()),
            ("P.oiv/content/d/handling.meta", o),
        ];
        let (_t, tree) = tree(&files, asm);
        let p = read(&tree, "P.oiv").expect("package");
        let targets: Vec<&Target> = p.replacements.iter().map(|r| &r.target).collect();
        assert_eq!(
            targets,
            [&Target::GamePath(
                "update:/common/data/handling.meta".into()
            )]
        );
        assert!(p.skipped.iter().any(|s| s.code == "oiv_skip_gameconfig"));
    }

    /// A141 (Updated Spawn Colors): a patch mount added to
    /// `extratitleupdatedata.meta` is left out, with the file only it
    /// would load; the other files below `dlc_patch` install, and the
    /// package is not blocked. Any other edit of that file still blocks.
    #[test]
    fn a_new_patch_mount_is_left_out_with_its_files() {
        let asm = r#"<package><content>
  <archive path="update\update.rpf" type="RPF7">
    <xml path="common\data\extratitleupdatedata.meta"><add xpath="SExtraTitleUpdateData/Mounts"><Item type="SExtraTitleUpdateMount"><deviceName>dlc_new:/</deviceName><path>update:/dlc_patch/new/</path></Item></add></xml>
    <add source="new\carvariations.meta">\dlc_patch\new\common\data\carvariations.meta</add>
    <add source="old\carvariations.meta">\dlc_patch\old\common\data\carvariations.meta</add>
  </archive>
</content></package>"#;
        let o = FileKind::Other;
        let files = [
            ("P.oiv/content/new/carvariations.meta", o.clone()),
            ("P.oiv/content/old/carvariations.meta", o),
        ];
        let (_t, tree) = tree(&files, asm);
        let p = read(&tree, "P.oiv").expect("package");
        let targets: Vec<&Target> = p.replacements.iter().map(|r| &r.target).collect();
        assert_eq!(
            targets,
            [&Target::GamePath(
                "update:/dlc_patch/old/common/data/carvariations.meta".into()
            )]
        );
        assert!(p.blocking().is_empty());
        let codes: Vec<&str> = p.skipped.iter().map(|s| s.code.as_str()).collect();
        assert!(codes.contains(&MOUNT_SKIP) && codes.contains(&"oiv_skip_needs_mount"));

        let other = asm
            .replace("<deviceName>dlc_new:/</deviceName>", "")
            .replace("<path>update:/dlc_patch/new/</path>", "<other>x</other>");
        let (_t2, tree) = super::tests::tree(&files, &other);
        let p = read(&tree, "P.oiv").expect("package");
        assert!(!p.blocking().is_empty(), "another edit of the file blocks");
    }

    /// A34 extended (A112): `NIBSHDotNet.ini` next to the package that
    /// installs `NIBSHDotNet.dll` goes to the game root with it; an `.ini`
    /// named like nothing the package installs does not.
    #[test]
    fn settings_named_like_a_root_dll_go_with_it() {
        let asm = r#"<package><content>
  <add source="NIBSHDotNet.dll">NIBSHDotNet.dll</add>
  <add source="Loader.asi">Loader.asi</add>
</content></package>"#;
        let o = FileKind::Other;
        let files = [
            ("P.oiv/content/NIBSHDotNet.dll", o.clone()),
            ("P.oiv/content/Loader.asi", o.clone()),
            ("NIBSHDotNet.ini", o.clone()),
            ("Other.ini", o.clone()),
            ("deep/Loader.ini", o),
        ];
        let (_t, tree) = tree(&files, asm);
        let p = read(&tree, "P.oiv").expect("package");
        let ini: Vec<(&str, &str)> = p
            .root_files
            .iter()
            .filter(|f| f.dest.ends_with(".ini"))
            .map(|f| (f.source.as_str(), f.dest.as_str()))
            .collect();
        assert_eq!(ini, [("NIBSHDotNet.ini", "NIBSHDotNet.ini")]);
    }

    #[test]
    fn reshade_shaders_of_a_package_are_installed() {
        let asm = r#"<package><content>
  <add source="fx\a.fx">reshade-shaders\Shaders\a.fx</add>
  <add source="fx\b.png">reshade-shaders\Textures\b.png</add>
  <add source="fx\c.dll">reshade-shaders\Shaders\c.dll</add>
  <add source="Look.ini">Look.ini</add>
  <add source="Licence.txt">Licence.txt</add>
</content></package>"#;
        let o = FileKind::Other;
        let files = [
            ("P.oiv/content/fx/a.fx", o.clone()),
            ("P.oiv/content/fx/b.png", o.clone()),
            ("P.oiv/content/fx/c.dll", o.clone()),
            ("P.oiv/content/Look.ini", o.clone()),
            ("P.oiv/content/Licence.txt", o),
        ];
        let (_t, tree) = tree(&files, asm);
        let p = read(&tree, "P.oiv").expect("package");
        let roots: Vec<&str> = p.root_files.iter().map(|f| f.dest.as_str()).collect();
        assert_eq!(
            roots,
            [
                "reshade-shaders/Shaders/a.fx",
                "reshade-shaders/Textures/b.png",
                "Look.ini"
            ]
        );
        let skipped: Vec<(&str, &str)> = p
            .skipped
            .iter()
            .map(|s| (s.code.as_str(), s.what.as_str()))
            .collect();
        assert_eq!(
            skipped,
            [
                ("oiv_skip_root_file", "Licence.txt"),
                ("oiv_skip_root_file", "reshade-shaders/Shaders/c.dll"),
            ]
        );
        assert!(p.root_files.iter().all(|f| root_file_ok(&p, &f.dest)));
    }

    #[test]
    fn a_data_folder_the_asi_names_is_installed_when_it_holds_no_code() {
        let asm = r#"<package><content>
  <add source="Train.asi">Train.asi</add>
  <add source="Rails\a.dat">addonRails/a.dat</add>
  <add source="Rails\b.dat">addonRails/sub/b.dat</add>
  <add source="Junk\c.dat">otherData/c.dat</add>
  <add source="Code\x.dll">codeRails/x.dll</add>
</content></package>"#;
        let o = FileKind::Other;
        let files = [
            ("P.oiv/content/Train.asi", o.clone()),
            ("P.oiv/content/Rails/a.dat", o.clone()),
            ("P.oiv/content/Rails/b.dat", o.clone()),
            ("P.oiv/content/Junk/c.dat", o.clone()),
            ("P.oiv/content/Code/x.dll", o),
        ];
        let skipped = |asi: &[u8]| {
            let (t, tree) = tree(&files, asm);
            std::fs::write(t.path().join("P.oiv/content/Train.asi"), asi).expect("asi");
            let p = read(&tree, "P.oiv").expect("package");
            let roots: Vec<String> = p.root_files.iter().map(|f| f.dest.clone()).collect();
            let skipped: Vec<String> = p
                .skipped
                .iter()
                .filter(|s| s.code == "oiv_skip_data_folder")
                .map(|s| s.what.clone())
                .collect();
            (p.named_folders, roots, skipped)
        };
        // Named as ASCII text, any case: the data folder comes along.
        let (named, roots, left) = skipped(b"MZ..load %s ADDONRAILS/trains.dat..codeRails\\..");
        assert_eq!(named, ["addonRails"]);
        assert!(roots.contains(&"addonRails/sub/b.dat".to_string()));
        // A folder with code in it stays out even when named; one the file
        // does not name stays out too.
        assert_eq!(left, ["codeRails", "otherData"]);
        // Named as UTF-16 text.
        let wide: Vec<u8> = "MZ addonRails\\x".bytes().flat_map(|b| [b, 0]).collect();
        assert_eq!(skipped(&wide).0, ["addonRails"]);
        // Not named: A34 alone, the folder is left out and listed.
        let (named, roots, left) = skipped(b"MZ nothing here");
        assert!(named.is_empty());
        assert_eq!(roots, ["Train.asi"]);
        assert_eq!(left, ["addonRails", "codeRails", "otherData"]);
    }

    #[test]
    fn steps_become_packs_registrations_replacements_and_root_files() {
        let asm = r#"<package><metadata><name>Fake Part One</name></metadata><content>
  <archive path="update\update.rpf" type="RPF7">
    <add source="mod\clouds.xml">\common\data\clouds.xml</add>
    <add source="mod\a.ymt">\x64\data\a.ymt</add>
    <text path="common\data\dlclist.xml"><insert where="Before" line="*x*">&lt;Item&gt;dlcpacks:/fake_one/&lt;/Item&gt;</insert></text>
  </archive>
  <archive path="x64e.rpf" type="RPF7">
    <archive path="\levels\gta5\vehicles.rpf" type="RPF7"><add source="mod\vehshare.ytd">vehshare.ytd</add></archive>
  </archive>
  <archive path="update\x64\dlcpacks\patchday1\dlc.rpf" type="RPF7">
    <archive path="\x64\levels\gta5\vehicles.rpf" type="RPF7"><add source="mod\vehshare.ytd">vehshare.ytd</add></archive>
  </archive>
  <add source="mod\fake_one\dlc.rpf">update\x64\dlcpacks\fake_one\dlc.rpf</add>
  <add source="mod\Fake.asi">Fake.asi</add>
  <add source="mod\Lib\x.dll">Fake\Libraries\x.dll</add>
  <add source="mod\go.bat">Start Fake.bat</add>
  <delete>d3d11.dll</delete>
  <delete>\old-shaders\</delete>
</content></package>"#;
        let o = FileKind::Other;
        let (_t, tree) = tree(
            &[
                ("P.oiv/content/mod/clouds.xml", o.clone()),
                ("P.oiv/content/mod/a.ymt", o.clone()),
                ("P.oiv/content/mod/vehshare.ytd", o.clone()),
                ("P.oiv/content/mod/fake_one/dlc.rpf", o.clone()),
                ("P.oiv/content/mod/Fake.asi", o.clone()),
                ("P.oiv/content/mod/Lib/x.dll", o.clone()),
                ("P.oiv/content/mod/go.bat", o),
            ],
            asm,
        );
        let p = read(&tree, "P.oiv").expect("package");
        assert_eq!(p.title, "Fake Part One");
        assert_eq!(p.packs.len(), 1);
        assert_eq!(p.packs[0].name, "fake_one");
        assert_eq!(p.registered, ["fake_one"]);
        let targets: Vec<&Target> = p.replacements.iter().map(|r| &r.target).collect();
        assert_eq!(
            targets,
            [
                &Target::GamePath("update:/common/data/clouds.xml".into()),
                &Target::GamePath("update:/x64/data/a.ymt".into()),
                // Written to two archives from one source: once, by name.
                &Target::ByName("vehshare.ytd".into()),
            ]
        );
        let roots: Vec<&str> = p.root_files.iter().map(|r| r.dest.as_str()).collect();
        assert_eq!(roots, ["Fake.asi", "Fake/Libraries/x.dll"]);
        assert_eq!(p.launchers, ["Start Fake.bat"]);
        assert_eq!(p.deletes, ["d3d11.dll", "old-shaders"]);
        assert!(p.skipped.is_empty(), "{:?}", p.skipped);
    }

    #[test]
    fn shaders_are_off_unless_ticked_or_known_to_work() {
        let mut p = Package {
            replacements: vec![Replacement {
                source: "s".into(),
                inner: None,
                target: Target::GamePath(
                    "update:/common/shaders/win32_40_final/default.fxc".into(),
                ),
                shown: "update/update.rpf/common/shaders/win32_40_final/default.fxc".into(),
            }],
            ..Package::default()
        };
        mark_shaders(&mut p, None, false);
        assert!(!p.shaders.as_ref().expect("shaders").on);
        mark_shaders(&mut p, None, true);
        assert!(p.shaders.as_ref().expect("shaders").on);
        mark_shaders(&mut p, Some("skip"), true);
        assert!(!p.shaders.as_ref().expect("shaders").on);
        mark_shaders(&mut p, Some("install"), false);
        assert!(p.shaders.as_ref().expect("shaders").on);
        p.replacements.clear();
        mark_shaders(&mut p, None, true);
        assert!(p.shaders.is_none());
    }

    #[test]
    fn update_and_update2_are_separate_devices() {
        let asm = r#"<package><content>
  <archive path="update\update2.rpf" type="RPF7">
    <add source="mod\hq\v.fxc">\common\shaders\win32_40_final\v.fxc</add>
    <add source="mod\lq\v.fxc">\common\shaders\win32_40_lq_final\v.fxc</add>
  </archive>
  <archive path="update\update.rpf" type="RPF7">
    <add source="mod\d.fxc">\common\shaders\win32_40_final\default.fxc</add>
  </archive>
  <archive path="update\update2.rpf" type="RPF7">
    <add source="mod\d2.fxc">\common\shaders\win32_40_final\default.fxc</add>
  </archive>
  <archive path="x64\audio\sfx\WEAPONS_PLAYER.rpf" type="RPF7"><add source="mod\a.awc">a.awc</add></archive>
  <archive path="update\update.rpf" type="RPF7">
    <xml path="common\data\gameconfig.xml"><replace xpath="/x">y</replace></xml>
  </archive>
</content></package>"#;
        let o = FileKind::Other;
        let (_t, tree) = tree(
            &[
                ("P.oiv/content/mod/hq/v.fxc", o.clone()),
                ("P.oiv/content/mod/lq/v.fxc", o.clone()),
                ("P.oiv/content/mod/d.fxc", o.clone()),
                ("P.oiv/content/mod/d2.fxc", o.clone()),
                ("P.oiv/content/mod/a.awc", o),
            ],
            asm,
        );
        let p = read(&tree, "P.oiv").expect("package");
        let targets: Vec<&Target> = p.replacements.iter().map(|r| &r.target).collect();
        // update.rpf and update2.rpf are separate devices, so the same file
        // name in both is no clash.
        assert_eq!(
            targets,
            [
                &Target::GamePath("update2:/common/shaders/win32_40_final/default.fxc".into()),
                &Target::GamePath("update2:/common/shaders/win32_40_final/v.fxc".into()),
                &Target::GamePath("update2:/common/shaders/win32_40_lq_final/v.fxc".into()),
                &Target::GamePath("update:/common/shaders/win32_40_final/default.fxc".into()),
            ]
        );
        let codes: Vec<(&str, &str)> = p
            .skipped
            .iter()
            .map(|s| (s.code.as_str(), s.what.as_str()))
            .collect();
        assert_eq!(
            codes,
            [
                ("oiv_skip_audio", "x64/audio/sfx/WEAPONS_PLAYER.rpf/a.awc"),
                ("oiv_skip_gameconfig", "common/data/gameconfig.xml"),
            ]
        );
    }

    #[test]
    fn roles_come_from_folder_names() {
        assert_eq!(role("files/1. Part One.oiv"), Role::Main);
        assert_eq!(
            role("files/Optional Add-Ons/2. Darker/INSTALL - Darker.oiv"),
            Role::Optional
        );
        assert_eq!(
            role("files/Optional Add-Ons/2. Darker/UNINSTALL - Darker.oiv"),
            Role::Uninstall
        );
        assert_eq!(
            role("files/Fake Uninstaller/UNINSTALL - Fake.oiv"),
            Role::Uninstall
        );
        assert_eq!(role("Optional.oiv"), Role::Main);
    }

    #[test]
    fn a_missing_source_is_listed_not_guessed() {
        let asm = r#"<package><content>
  <add source="mod\gone.asi">Gone.asi</add>
</content></package>"#;
        let (_t, tree) = tree(&[], asm);
        let p = read(&tree, "P.oiv").expect("package");
        assert!(p.is_empty());
        assert_eq!(p.skipped[0].code, "oiv_skip_missing");
    }
}
