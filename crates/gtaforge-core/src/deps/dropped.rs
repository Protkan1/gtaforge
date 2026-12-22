//! Dependency downloads dropped on the Install screen (owner, 2026-12-22,
//! release blockers 34, 35, 43): Script Hook V, LML and the LML gameconfig
//! package.
//!
//! The user downloads the official file; GTAForge recognises it by its
//! **content**, never by its name, and installs it through the journal like
//! every other dependency. These files never enter the mod store or a
//! `.gfpack`.
//!
//! - LML: the pinned sha256, or the official layout (`ModLoader/vfs.dll` +
//!   `ModLoader/version.dll`).
//! - Script Hook V: `ScriptHookV.dll` whose PE ProductName is `ScriptHookV`,
//!   in an archive with nothing but the official files.
//! - Gameconfig: an `install.xml` that replaces the game's gameconfig, in an
//!   archive with nothing but XML and notes.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::archive::{self, Limits};
use super::install::{InstallError, Preview, PreviewItem};
use super::manifest::Manifest;
use crate::engine::Note;
use crate::game::FileVersion;
use crate::hash::sha256_file;
use crate::journal::{JournalError, Op, Plan};

pub const LML: &str = "lml";
pub const SHV: &str = "scripthookv";
pub const GAMECONFIG: &str = "gameconfig-lml";
/// Folder the gameconfig package is installed to.
pub const GAMECONFIG_FOLDER: &str = "lml/gameconfig";
/// Order the dependencies are installed in.
const ORDER: [&str; 3] = [LML, SHV, GAMECONFIG];

/// More files than this is no dependency download (LML has 30).
const MAX_FILES: usize = 400;
const MAX_TEXT: u64 = 1 << 20;
const ARGS: &str = "args.txt";
const ASI_LOADER: &str = "dinput8.dll";
const TRAINER: &str = "NativeTrainer.asi";
/// Files of the official Script Hook V download.
const SHV_FILES: &[&str] = &[
    "args.txt",
    "dinput8.dll",
    "nativetrainer.asi",
    "scripthookv.dll",
    "xinput1_4.dll",
];

/// A recognised dependency download, unpacked into the staging folder.
#[derive(Debug, Clone)]
pub struct Found {
    pub dep_id: String,
    pub name: String,
    pub version: String,
    /// sha256 of the dropped archive (empty for a folder).
    pub sha256: String,
    /// The exact release GTAForge knows (pinned hash).
    pub known: bool,
    /// Unpacked files: staging root and (source, game-relative target).
    pub staging: PathBuf,
    pub files: Vec<(String, String)>,
    /// Archive files that are left out on purpose, with the reason code.
    pub left_out: Vec<LeftOut>,
    /// Game build the download is for, when it says so.
    pub for_build: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    pub file: String,
    /// `enhancedOnly`, `optionalTool`, `loaderKept`, `argsKept`.
    pub reason: &'static str,
}

/// What a dropped path is, when it is one of these.
#[derive(Debug, Clone)]
pub enum Dropped {
    Dependency(Box<Found>),
    /// A lone `gameconfig.xml`: LML cannot load it without an `install.xml`.
    BareGameconfig,
}

/// The user's tick boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    /// `args.txt` (turns BattlEye off); on by default.
    #[serde(default = "yes")]
    pub args: bool,
    /// `NativeTrainer.asi`; off by default.
    #[serde(default)]
    pub trainer: bool,
}

fn yes() -> bool {
    true
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            args: true,
            trainer: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DropState {
    New,
    AlreadyInstalled,
    Update,
    /// Another gameconfig mod is in the game; two of them clash.
    OtherPresent,
}

/// A tick box of the report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DropOption {
    /// `args` / `trainer`.
    pub id: &'static str,
    pub file: String,
    pub default_on: bool,
}

/// One recognised download as the report shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DropReport {
    pub dep_id: String,
    pub name: String,
    pub version: String,
    pub known: bool,
    pub state: DropState,
    /// Something is left to install (an installed Script Hook V may still
    /// miss `args.txt`).
    pub can_install: bool,
    pub items: Vec<PreviewItem>,
    pub options: Vec<DropOption>,
    pub left_out: Vec<LeftOut>,
    /// `deps.drop.note.<code>`.
    pub notes: Vec<Note>,
}

/// The names in a zip or folder, `/`-separated; `None` when it is neither,
/// or has more files than any of these downloads.
fn names(path: &Path) -> Option<Vec<String>> {
    if path.is_dir() {
        let mut out = Vec::new();
        let mut todo = vec![(path.to_path_buf(), String::new())];
        while let Some((dir, prefix)) = todo.pop() {
            for e in std::fs::read_dir(dir).ok()?.flatten() {
                // `file_type` does not follow links; they are not walked.
                let t = e.file_type().ok()?;
                let name = format!("{prefix}{}", e.file_name().to_string_lossy());
                if t.is_dir() {
                    todo.push((e.path(), format!("{name}/")));
                } else if t.is_file() {
                    out.push(name);
                }
                if out.len() > MAX_FILES || todo.len() > MAX_FILES {
                    return None;
                }
            }
        }
        out.sort();
        return Some(out);
    }
    if !archive::looks_like_zip(path).ok()? {
        return None;
    }
    let zip = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    if zip.len() > MAX_FILES {
        return None;
    }
    Some(
        zip.file_names()
            .filter_map(|n| Some(n.ok()?.replace('\\', "/")))
            .filter(|n| !n.ends_with('/'))
            .collect(),
    )
}

fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

fn dir_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(d, _)| d)
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

fn has(names: &[String], rel: &str) -> bool {
    names.iter().any(|n| n.eq_ignore_ascii_case(rel))
}

fn ext(rel: &str) -> String {
    file_name(rel)
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn is_note(rel: &str) -> bool {
    matches!(
        ext(rel).as_str(),
        "txt" | "url" | "md" | "html" | "htm" | "pdf"
    )
}

enum Kind {
    Lml { dir: String },
    Shv { dir: String },
    Gameconfig { dir: String },
}

/// Which download the file names look like (the content is checked after).
fn kind_of(names: &[String]) -> Option<Kind> {
    if let Some(vfs) = names.iter().find(|n| {
        let d = dir_of(n);
        file_name(n).eq_ignore_ascii_case("vfs.dll")
            && file_name(d).eq_ignore_ascii_case("ModLoader")
            && has(names, &join(d, "version.dll"))
    }) {
        return Some(Kind::Lml {
            dir: dir_of(vfs).to_string(),
        });
    }
    if let Some(shv) = names
        .iter()
        .find(|n| file_name(n).eq_ignore_ascii_case("ScriptHookV.dll"))
        && names
            .iter()
            .all(|n| is_note(n) || SHV_FILES.contains(&file_name(n).to_ascii_lowercase().as_str()))
        && has(names, &join(dir_of(shv), ASI_LOADER))
    {
        return Some(Kind::Shv {
            dir: dir_of(shv).to_string(),
        });
    }
    let mut manifests = names
        .iter()
        .filter(|n| file_name(n).eq_ignore_ascii_case("install.xml"));
    if let (Some(m), None) = (manifests.next(), manifests.next())
        && names.iter().all(|n| is_note(n) || ext(n) == "xml")
        && names
            .iter()
            .any(|n| file_name(n).eq_ignore_ascii_case("gameconfig.xml"))
    {
        return Some(Kind::Gameconfig {
            dir: dir_of(m).to_string(),
        });
    }
    None
}

/// Only a `gameconfig.xml` (with notes at most), without an `install.xml`.
fn bare_gameconfig(path: &Path, names: Option<&[String]>) -> bool {
    match names {
        Some(names) => {
            names
                .iter()
                .any(|n| file_name(n).eq_ignore_ascii_case("gameconfig.xml"))
                && names
                    .iter()
                    .all(|n| is_note(n) || file_name(n).eq_ignore_ascii_case("gameconfig.xml"))
        }
        // A browser may save a second copy as `gameconfig (1).xml`.
        None => path.file_name().is_some_and(|n| {
            let n = n.to_string_lossy().to_ascii_lowercase();
            n.starts_with("gameconfig") && n.ends_with(".xml")
        }),
    }
}

/// Unpacks (or copies) the download into `staging`.
fn stage(path: &Path, names: &[String], staging: &Path) -> Result<Vec<String>, InstallError> {
    if staging.exists() {
        std::fs::remove_dir_all(staging)?;
    }
    if path.is_file() {
        return Ok(archive::extract_zip(path, staging, Limits::default())?);
    }
    for n in names {
        let rel = crate::policy::rel_path(n).map_err(JournalError::from)?;
        let target = staging.join(rel.as_str());
        if let Some(p) = target.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::copy(path.join(rel.as_str()), target)?;
    }
    Ok(names.to_vec())
}

/// `<Version>3889</Version>` of an LML `install.xml`.
fn xml_version(xml: &str) -> Option<String> {
    let lower = xml.to_ascii_lowercase();
    let s = lower.find("<version>")? + "<version>".len();
    let e = lower[s..].find("</version>")? + s;
    let v = xml.get(s..e)?.trim();
    (!v.is_empty() && v.len() <= 32).then(|| v.to_string())
}

/// Reads a DLL's ProductName and file version.
pub type ProductReader = dyn Fn(&Path) -> Option<(String, FileVersion)>;

/// Recognises a dropped path; `Ok(None)` for everything else (an ordinary
/// mod). A recognised download is unpacked below `staging_root`.
/// `gameconfig_sha`: the pinned community file for the game build.
pub fn recognise(
    path: &Path,
    manifest: &Manifest,
    staging_root: &Path,
    gameconfig_sha: Option<&str>,
    product_of: &ProductReader,
) -> Result<Option<Dropped>, InstallError> {
    let names = names(path);
    if bare_gameconfig(path, names.as_deref()) {
        return Ok(Some(Dropped::BareGameconfig));
    }
    let Some(names) = names else {
        return Ok(None);
    };
    let Some(kind) = kind_of(&names) else {
        return Ok(None);
    };
    let id = match kind {
        Kind::Lml { .. } => LML,
        Kind::Shv { .. } => SHV,
        Kind::Gameconfig { .. } => GAMECONFIG,
    };
    let Some(dep) = manifest.get(id) else {
        return Ok(None);
    };
    let sha256 = if path.is_file() {
        sha256_file(path)?
    } else {
        String::new()
    };
    let staging = staging_root.join(id);
    let all = stage(path, &names, &staging)?;
    let mut found = Found {
        dep_id: id.to_string(),
        name: dep.display_name.clone().unwrap_or_else(|| dep.name.clone()),
        version: String::new(),
        sha256,
        known: false,
        staging: staging.clone(),
        files: Vec::new(),
        left_out: Vec::new(),
        for_build: None,
    };
    let below = |dir: &str, rel: &str| -> Option<String> {
        if dir.is_empty() {
            Some(rel.to_string())
        } else {
            rel.strip_prefix(dir)?.strip_prefix('/').map(str::to_string)
        }
    };
    match kind {
        Kind::Lml { dir } => {
            let release = dep
                .releases
                .iter()
                .find(|r| r.sha256.as_deref() == Some(found.sha256.as_str()));
            found.known = release.is_some();
            // Without the pinned hash the version is not known: its DLLs do
            // not carry LML's own version number.
            found.version = release.map_or_else(|| "?".into(), |r| r.version.clone());
            for f in &all {
                let Some(rel) = below(&dir, f) else {
                    continue;
                };
                let root_file = !rel.contains('/');
                if (root_file && matches!(ext(&rel).as_str(), "dll" | "ini" | "asi"))
                    || rel.to_ascii_lowercase().starts_with("lml/")
                {
                    found.files.push((f.clone(), rel));
                }
            }
            if all
                .iter()
                .any(|f| f.to_ascii_lowercase().contains("modmanager/"))
            {
                found.left_out.push(LeftOut {
                    file: "ModManager".into(),
                    reason: "optionalTool",
                });
            }
        }
        Kind::Shv { dir } => {
            let dll = all
                .iter()
                .find(|f| f.eq_ignore_ascii_case(&join(&dir, "ScriptHookV.dll")));
            let info = dll.and_then(|f| product_of(&staging.join(f)));
            let Some((product, version)) = info else {
                let _ = std::fs::remove_dir_all(&staging);
                return Ok(None);
            };
            if product != "ScriptHookV" {
                let _ = std::fs::remove_dir_all(&staging);
                return Ok(None);
            }
            // "<legacy build>.<rev>.<enhanced build>.<rev>" (A12).
            found.for_build = Some(u32::from(version.major)).filter(|b| *b != 0);
            found.version = version.to_string();
            found.known = true;
            for f in &all {
                let Some(rel) = below(&dir, f) else {
                    continue;
                };
                let lower = rel.to_ascii_lowercase();
                if lower == "xinput1_4.dll" {
                    found.left_out.push(LeftOut {
                        file: rel,
                        reason: "enhancedOnly",
                    });
                } else if SHV_FILES.contains(&lower.as_str()) {
                    found.files.push((f.clone(), rel));
                }
            }
        }
        Kind::Gameconfig { dir } => {
            let manifest_file = staging.join(join(&dir, "install.xml"));
            let xml = if std::fs::metadata(&manifest_file)?.len() <= MAX_TEXT {
                String::from_utf8_lossy(&std::fs::read(&manifest_file)?).into_owned()
            } else {
                String::new()
            };
            if !crate::gameconfig::replaces_gameconfig(&xml) {
                let _ = std::fs::remove_dir_all(&staging);
                return Ok(None);
            }
            found.version = xml_version(&xml).unwrap_or_else(|| "?".into());
            found.for_build = found.version.parse().ok();
            found.known = gameconfig_sha.is_some_and(|pin| {
                all.iter()
                    .filter(|f| file_name(f).eq_ignore_ascii_case("gameconfig.xml"))
                    .any(|f| {
                        sha256_file(&staging.join(f)).is_ok_and(|s| s.eq_ignore_ascii_case(pin))
                    })
            });
            for f in &all {
                if let Some(rel) = below(&dir, f) {
                    found
                        .files
                        .push((f.clone(), format!("{GAMECONFIG_FOLDER}/{rel}")));
                }
            }
        }
    }
    Ok(Some(Dropped::Dependency(Box::new(found))))
}

/// Sorts recognised downloads into install order and keeps one per
/// dependency (the last one dropped).
pub fn in_order(found: Vec<Found>) -> Vec<Found> {
    ORDER
        .iter()
        .filter_map(|id| found.iter().rev().find(|f| f.dep_id == *id).cloned())
        .collect()
}

/// What is in the game now.
#[derive(Debug, Clone, Default)]
pub struct Present {
    /// Files GTAForge put there with this dependency (lower case).
    pub ours: HashSet<String>,
    /// GTAForge's own gameconfig is installed (A32).
    pub managed_gameconfig: bool,
    /// Folders of other LML gameconfig mods.
    pub gameconfigs: Vec<crate::gameconfig::OtherMod>,
}

/// The install steps for the user's choices; empty when nothing is left to
/// do. An ASI loader or `args.txt` of the user is never replaced.
fn steps(
    f: &Found,
    game_root: &Path,
    present: &Present,
    choices: Choices,
) -> (Vec<Op>, Vec<PreviewItem>, Vec<LeftOut>) {
    let mut ops = Vec::new();
    let mut items = Vec::new();
    let mut kept = Vec::new();
    for (source, rel) in &f.files {
        let is = |name: &str| rel.eq_ignore_ascii_case(name);
        if (is(ARGS) && !choices.args) || (is(TRAINER) && !choices.trainer) {
            continue;
        }
        let source = f.staging.join(source);
        let target = game_root.join(rel);
        let exists = target.is_file();
        // GTAForge's own copy is removed first on a reinstall, so all of it
        // is written again.
        if exists && !present.ours.contains(&rel.to_ascii_lowercase()) {
            let same = matches!(
                (sha256_file(&source), sha256_file(&target)),
                (Ok(a), Ok(b)) if a == b
            );
            if same {
                continue;
            }
            if is(ASI_LOADER) || is(ARGS) {
                kept.push(LeftOut {
                    file: rel.clone(),
                    reason: if is(ARGS) { "argsKept" } else { "loaderKept" },
                });
                continue;
            }
        }
        items.push(PreviewItem {
            path: rel.clone(),
            replaces: exists,
        });
        ops.push(Op::Put {
            rel: rel.clone(),
            source,
            expected_replace: exists,
        });
    }
    (ops, items, kept)
}

fn same_file(f: &Found, game_root: &Path, (source, rel): &(String, String)) -> bool {
    matches!(
        (sha256_file(&f.staging.join(source)), sha256_file(&game_root.join(rel))),
        (Ok(a), Ok(b)) if a == b
    )
}

/// How a recognised download stands against the game.
pub fn report(f: &Found, game_root: &Path, build: Option<u32>, present: &Present) -> DropReport {
    let choices = Choices::default();
    let (ops, items, kept) = steps(f, game_root, present, choices);
    let mut notes = Vec::new();
    // The files that make up the dependency, without the optional ones.
    let core: Vec<&(String, String)> = f
        .files
        .iter()
        .filter(|(_, rel)| match f.dep_id.as_str() {
            SHV => rel.eq_ignore_ascii_case("ScriptHookV.dll"),
            LML => !rel.contains('/'),
            _ => true,
        })
        .collect();
    let here = core.iter().filter(|(_, r)| game_root.join(r).is_file());
    let state = if f.dep_id == GAMECONFIG && present.managed_gameconfig {
        notes.push(Note::new("gameconfigManaged", &[]));
        DropState::AlreadyInstalled
    } else if core.iter().all(|c| same_file(f, game_root, c)) {
        DropState::AlreadyInstalled
    } else if f.dep_id == GAMECONFIG
        && let Some(o) = present
            .gameconfigs
            .iter()
            .find(|o| !o.folder.eq_ignore_ascii_case(GAMECONFIG_FOLDER))
    {
        if o.pinned {
            DropState::AlreadyInstalled
        } else {
            notes.push(Note::new("gameconfigOther", &[o.folder.as_str()]));
            DropState::OtherPresent
        }
    } else if here.count() > 0 {
        DropState::Update
    } else {
        DropState::New
    };
    if !f.known {
        notes.push(Note::new("versionUnknown", &[]));
    }
    if let (Some(for_build), Some(b)) = (f.for_build, build)
        && for_build != b
    {
        notes.push(Note::new(
            "buildMismatch",
            &[&for_build.to_string(), &b.to_string()],
        ));
    }
    let can_install = match state {
        DropState::New | DropState::Update => true,
        DropState::OtherPresent => false,
        // Only Script Hook V has parts worth adding later: a missing
        // `args.txt` or loader, or the trainer the user now wants.
        DropState::AlreadyInstalled => {
            f.dep_id == SHV
                && (!ops.is_empty()
                    || !steps(
                        f,
                        game_root,
                        present,
                        Choices {
                            args: true,
                            trainer: true,
                        },
                    )
                    .0
                    .is_empty())
        }
    };
    let option = |name: &str, id: &'static str, default_on: bool| {
        f.files
            .iter()
            .find(|(_, r)| r.eq_ignore_ascii_case(name))
            .filter(|_| f.dep_id == SHV && can_install)
            .filter(|(_, r)| !kept.iter().any(|k| k.file == *r))
            .map(|(_, r)| DropOption {
                id,
                file: r.clone(),
                default_on,
            })
    };
    let options = [
        option(ARGS, "args", true),
        option(TRAINER, "trainer", false),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut left_out = f.left_out.clone();
    left_out.extend(kept);
    DropReport {
        dep_id: f.dep_id.clone(),
        name: f.name.clone(),
        version: super::manifest::display_version(&f.version),
        known: f.known,
        state,
        can_install,
        items: if can_install { items } else { Vec::new() },
        options,
        left_out,
        notes,
    }
}

/// The journal plan for the user's choices.
pub fn plan(
    f: &Found,
    game_root: &Path,
    present: &Present,
    choices: Choices,
) -> Result<(Plan, Preview), InstallError> {
    if f.dep_id == GAMECONFIG
        && (present.managed_gameconfig
            || present
                .gameconfigs
                .iter()
                .any(|o| !o.folder.eq_ignore_ascii_case(GAMECONFIG_FOLDER)))
    {
        return Err(InstallError::OtherGameconfig);
    }
    let (ops, items, _) = steps(f, game_root, present, choices);
    Ok((
        Plan {
            kind: "install-dependency".into(),
            label: format!("{} {}", f.name, f.version),
            ops,
            ..Default::default()
        },
        Preview {
            dep_id: f.dep_id.clone(),
            version: super::manifest::display_version(&f.version),
            sha256: f.sha256.clone(),
            items,
            runs_installer: false,
        },
    ))
}
