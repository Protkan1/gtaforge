//! Script mods (M3 3.2): `.asi` plugins, Script Hook V scripts,
//! ScriptHookVDotNet (SHVDN) scripts and their shared libraries.
//!
//! Proof comes from the files themselves (`crate::pe_facts`), never from
//! names alone:
//! - a native `.asi` that imports `ScriptHookV.dll` is a Script Hook V
//!   script; any other `.asi` is an ASI plugin (loaded by an ASI loader);
//! - a .NET assembly that references `ScriptHookVDotNet3` (or `…2`,
//!   `ScriptHookVDotNet`) is an SHVDN script; one that other scripts of the
//!   mod reference, or a known UI library (LemonUI, NativeUI), is a shared
//!   library with a claim of its own (counted per user at install, 3.4);
//! - a `.cs` / `.vb` file that uses the `GTA` namespace is an SHVDN source
//!   script (compiled by SHVDN at run time; lower score, API unknown).
//!
//! Targets: `.asi` and its own config (same name, `.ini`/`.xml`/`.json`/
//! `.cfg`) → game folder; SHVDN files → `scripts\`, keeping the path below a
//! `scripts` folder of the mod. Copies for GTA V Enhanced and assemblies
//! for other platforms (no SHVDN reference: RAGE Plugin Hook, FiveM, alt:V,
//! …) are ignored with the reason. Debug symbols (`.pdb`) and a library's
//! API documentation (`.xml` of the same name) are not installed. LUA
//! scripts are not supported (owner, M3): a note says so, the files stay
//! unrecognised so the user can still map them by hand.

use std::collections::{BTreeMap, BTreeSet};

use crate::engine::{Choice, Claim, Handler, Ignored, Note, PartDetail, PartKind, Question};
use crate::modtree::{FileKind, ModFile, ModTree};
use crate::pe_facts::{self, AssemblyName, PeFacts};

/// The runtime a script needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScriptRuntime {
    /// Script Hook V (native `.asi` importing `ScriptHookV.dll`).
    ScriptHookV,
    /// Any ASI loader (an `.asi` that does not use Script Hook V).
    AsiLoader,
    /// ScriptHookVDotNet v3 API.
    Shvdn3,
    /// ScriptHookVDotNet v2 API (deprecated by SHVDN, still loaded).
    Shvdn2,
    /// SHVDN source script: the API version is not known before it runs.
    ShvdnSource,
    /// RAGE Plugin Hook, LSPDFR and their plugins (M6.5, A120).
    RagePluginHook,
}

/// One file of a script part and where it goes (game-relative).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptFile {
    pub rel: String,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptDetail {
    pub runtime: ScriptRuntime,
    /// The SHVDN version the assembly was built against (its minimum).
    pub shvdn_version: Option<String>,
    /// The assembly's own name and version (.NET only).
    pub assembly: Option<AssemblyName>,
    /// Shared libraries this script needs (referenced UI libraries and
    /// the libraries of the same mod), by assembly name.
    pub libraries: Vec<AssemblyName>,
    /// Native DLLs the `.asi` imports (for the report: what it uses).
    pub imports: Vec<String>,
    pub files: Vec<ScriptFile>,
    /// A34: the `.asi`'s own data folder in the game folder (e.g.
    /// `menyooStuff`), written and removed with it.
    #[serde(default)]
    pub data_folders: Vec<String>,
    /// Legacy SHVDN v2 DLLs of this part and their compatibility patch
    /// (A42); filled by `script_check::annotate`.
    #[serde(default)]
    pub compat_patch: Vec<crate::compat_patch::CompatPatch>,
}

/// Script Hook V and SHVDN assembly names.
const SHVDN3: &str = "ScriptHookVDotNet3";
const SHVDN2: &[&str] = &["ScriptHookVDotNet2", "ScriptHookVDotNet"];
/// UI libraries scripts share; always a library part.
const KNOWN_LIBRARIES: &[&str] = &["LemonUI.SHVDN3", "LemonUI.SHVDN2", "NativeUI"];
/// irrKlang's .NET assembly: an audio library scripts share (After Hours
/// SP, Working Burger Shot). Its native plugins (`ikp*.dll`) go with it
/// (owner, A104).
pub const IRRKLANG: &str = "irrKlang.NET4";

/// Where a file of irrKlang goes, by its name: the assembly and its
/// plugins in `scripts\`, except `ikpMP3.dll` in the game folder (A104).
/// `None` for any other file.
pub fn irrklang_target(rel: &str) -> Option<String> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let l = name.to_ascii_lowercase();
    if l == "ikpmp3.dll" {
        Some(name.to_string())
    } else if l == format!("{}.dll", IRRKLANG.to_ascii_lowercase())
        || (l.starts_with("ikp") && l.ends_with(".dll"))
    {
        Some(format!("scripts/{name}"))
    } else {
        None
    }
}

/// Config next to a script, same file name.
const CONFIG_EXTS: &[&str] = &["ini", "xml", "json", "cfg"];

#[derive(Debug, Default)]
pub struct ScriptHandler {
    /// The user's variant answers (`variant:script:<target>` → folder).
    pub choices: BTreeMap<String, String>,
}

/// One recognised main file before grouping.
struct Found {
    rel: String,
    kind: PartKind,
    runtime: ScriptRuntime,
    facts: Option<PeFacts>,
    score: u8,
    evidence: Vec<Note>,
    infos: Vec<Note>,
}

fn dir_of(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(d, _)| d)
}

fn stem_of(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.rsplit_once('.')
        .map_or(name, |(s, _)| s)
        .to_ascii_lowercase()
}

fn ext_of(rel: &str) -> String {
    rel.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// A folder of the path says the files are for GTA V Enhanced.
fn enhanced_folder(rel: &str) -> Option<String> {
    let segs: Vec<&str> = rel.split('/').collect();
    segs[..segs.len().saturating_sub(1)]
        .iter()
        .find(|s| s.to_ascii_lowercase().contains("enhanced"))
        .map(|s| (*s).to_string())
}

/// Where an SHVDN file goes: below `scripts/`, keeping the path under the
/// mod's own `scripts` folder, else just the file name.
fn scripts_target(rel: &str) -> String {
    let segs: Vec<&str> = rel.split('/').collect();
    match segs[..segs.len() - 1]
        .iter()
        .rposition(|s| s.eq_ignore_ascii_case("scripts"))
    {
        Some(i) => format!("scripts/{}", segs[i + 1..].join("/")),
        None => format!("scripts/{}", segs[segs.len() - 1]),
    }
}

fn root_target(rel: &str) -> String {
    rel.rsplit('/').next().unwrap_or(rel).to_string()
}

fn references_shvdn(f: &PeFacts) -> Option<(ScriptRuntime, String)> {
    if let Some(r) = f.reference(SHVDN3) {
        return Some((ScriptRuntime::Shvdn3, r.version_string()));
    }
    SHVDN2.iter().find_map(|n| {
        f.reference(n)
            .map(|r| (ScriptRuntime::Shvdn2, r.version_string()))
    })
}

impl ScriptHandler {
    fn found(&self, tree: &ModTree, ignored: &mut Vec<Ignored>) -> Vec<Found> {
        let mut out = Vec::new();
        for f in &tree.files {
            let ext = ext_of(&f.rel);
            let is_main = matches!(ext.as_str(), "asi" | "dll" | "cs" | "vb");
            if !is_main {
                continue;
            }
            if let Some(dir) = enhanced_folder(&f.rel) {
                ignored.push(Ignored {
                    rel: f.rel.clone(),
                    reason: Note::new("variant_enhanced", &[&dir]),
                });
                continue;
            }
            match ext.as_str() {
                "asi" => {
                    let Ok(facts) = pe_facts::read(&tree.path(&f.rel)) else {
                        continue;
                    };
                    if facts.dotnet.is_some() {
                        continue;
                    }
                    let shv = facts.imports_dll("ScriptHookV.dll");
                    out.push(Found {
                        rel: f.rel.clone(),
                        kind: PartKind::ScriptAsi,
                        runtime: if shv {
                            ScriptRuntime::ScriptHookV
                        } else {
                            ScriptRuntime::AsiLoader
                        },
                        score: if shv { 95 } else { 85 },
                        evidence: vec![if shv {
                            Note::new("imports_shv", &[f.name()])
                        } else {
                            Note::new("asi_plugin", &[f.name()])
                        }],
                        infos: Vec::new(),
                        facts: Some(facts),
                    });
                }
                "dll" => {
                    let Ok(facts) = pe_facts::read(&tree.path(&f.rel)) else {
                        continue;
                    };
                    let Some(net) = &facts.dotnet else {
                        continue;
                    };
                    let own = net.assembly.as_ref().map(|a| a.name.clone());
                    if own
                        .as_deref()
                        .is_some_and(|o| o.eq_ignore_ascii_case(IRRKLANG))
                    {
                        out.push(Found {
                            rel: f.rel.clone(),
                            kind: PartKind::ScriptLibrary,
                            runtime: ScriptRuntime::Shvdn3,
                            score: 90,
                            evidence: vec![Note::new("audio_library", &[f.name()])],
                            infos: Vec::new(),
                            facts: Some(facts),
                        });
                        continue;
                    }
                    let Some((runtime, version)) = references_shvdn(&facts) else {
                        // Built for another platform (RAGE Plugin Hook, FiveM, …).
                        if own
                            .as_deref()
                            .is_some_and(|o| o.to_ascii_lowercase().starts_with("lemonui."))
                        {
                            ignored.push(Ignored {
                                rel: f.rel.clone(),
                                reason: Note::new("other_platform", &[f.name()]),
                            });
                        }
                        continue;
                    };
                    let library = own
                        .as_deref()
                        .is_some_and(|o| KNOWN_LIBRARIES.iter().any(|k| k.eq_ignore_ascii_case(o)));
                    out.push(Found {
                        rel: f.rel.clone(),
                        kind: if library {
                            PartKind::ScriptLibrary
                        } else {
                            PartKind::ScriptDotNet
                        },
                        runtime,
                        score: 95,
                        evidence: vec![Note::new("references_shvdn", &[f.name(), &version])],
                        infos: Vec::new(),
                        facts: Some(facts),
                    });
                }
                _ => {
                    // SHVDN source script.
                    if f.kind != FileKind::Text {
                        continue;
                    }
                    let text = tree.read_text(&f.rel, 256 * 1024).unwrap_or_default();
                    let uses_gta = text.lines().any(|l| {
                        let l = l.trim();
                        l.starts_with("using GTA") || l.starts_with("Imports GTA")
                    });
                    if !uses_gta {
                        continue;
                    }
                    out.push(Found {
                        rel: f.rel.clone(),
                        kind: PartKind::ScriptDotNet,
                        runtime: ScriptRuntime::ShvdnSource,
                        // A class that derives from SHVDN's `Script` is a
                        // script SHVDN compiles itself; otherwise unsure.
                        score: if derives_script(&text) { 80 } else { 60 },
                        evidence: vec![Note::new("source_uses_gta", &[f.name()])],
                        infos: vec![Note::new("source_api_unknown", &[f.name()])],
                        facts: None,
                    });
                }
            }
        }
        // A DLL that another script of the mod references is a library.
        let referenced: BTreeSet<String> = out
            .iter()
            .filter_map(|x| x.facts.as_ref()?.dotnet.as_ref())
            .flat_map(|d| d.references.iter().map(|r| r.name.to_ascii_lowercase()))
            .collect();
        for x in &mut out {
            if x.kind == PartKind::ScriptDotNet
                && x.facts
                    .as_ref()
                    .and_then(|f| f.dotnet.as_ref()?.assembly.as_ref())
                    .is_some_and(|a| referenced.contains(&a.name.to_ascii_lowercase()))
            {
                x.kind = PartKind::ScriptLibrary;
            }
        }
        out
    }
}

impl Handler for ScriptHandler {
    fn id(&self) -> &'static str {
        "script"
    }

    fn notes(&self, tree: &ModTree) -> Vec<Note> {
        // FiveM resources (`__resource.lua`, `fxmanifest.lua`, their folder)
        // are a variant for servers: ignored, not "unsupported LUA".
        let fivem = crate::handlers::vehicle::variant_roots(tree);
        let lua: Vec<&str> = tree
            .files
            .iter()
            .filter(|f| ext_of(&f.rel) == "lua")
            .filter(|f| {
                !fivem
                    .iter()
                    .any(|(d, _)| d.is_empty() || f.rel.starts_with(&format!("{d}/")))
            })
            .map(|f| f.rel.as_str())
            .collect();
        if lua.is_empty() {
            return Vec::new();
        }
        vec![Note::new("lua_unsupported", &[&lua.join(", ")])]
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        let mut ignored = Vec::new();
        let found = self.found(tree, &mut ignored);
        if found.is_empty() {
            return enhanced_only(tree, ignored);
        }
        let mains: BTreeSet<&str> = found.iter().map(|x| x.rel.as_str()).collect();
        // Libraries of this mod, by assembly name.
        let mod_libs: Vec<AssemblyName> = found
            .iter()
            .filter(|x| x.kind == PartKind::ScriptLibrary)
            .filter_map(|x| x.facts.as_ref()?.dotnet.as_ref()?.assembly.clone())
            .collect();

        let mut claims = Vec::new();
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for x in &found {
            let dir = dir_of(&x.rel);
            let stem = stem_of(&x.rel);
            let native = x.kind == PartKind::ScriptAsi;
            let irrklang = x
                .facts
                .as_ref()
                .and_then(|f| f.dotnet.as_ref()?.assembly.as_ref())
                .is_some_and(|a| a.name.eq_ignore_ascii_case(IRRKLANG));
            let target_of = |rel: &str| {
                if irrklang && let Some(t) = irrklang_target(rel) {
                    t
                } else if native {
                    root_target(rel)
                } else {
                    scripts_target(rel)
                }
            };
            let mut files = vec![ScriptFile {
                rel: x.rel.clone(),
                target: target_of(&x.rel),
            }];
            // irrKlang's plugins, wherever the archive has them.
            if irrklang {
                for f in &tree.files {
                    let l = f.name().to_ascii_lowercase();
                    if l.starts_with("ikp")
                        && l.ends_with(".dll")
                        && !files.iter().any(|g| g.rel == f.rel)
                    {
                        files.push(ScriptFile {
                            rel: f.rel.clone(),
                            target: target_of(&f.rel),
                        });
                    }
                }
            }
            let mut part_ignored = Vec::new();
            // The only script of its folder also takes the folder's config
            // files with other names (`MPMenu.ini` next to `MPMenu_Legacy.dll`).
            let alone = found.iter().filter(|y| dir_of(&y.rel) == dir).count() == 1;
            for f in tree.files.iter().filter(|f| dir_of(&f.rel) == dir) {
                if mains.contains(f.rel.as_str()) {
                    continue;
                }
                let same = stem_of(&f.rel) == stem;
                let ext = ext_of(&f.rel);
                if !same
                    && !(alone
                        && CONFIG_EXTS.contains(&ext.as_str())
                        && x.kind != PartKind::ScriptLibrary)
                {
                    continue;
                }
                if ext == "pdb" {
                    part_ignored.push(Ignored {
                        rel: f.rel.clone(),
                        reason: Note::new("debug_symbols", &[f.name()]),
                    });
                } else if ext == "xml" && x.kind == PartKind::ScriptLibrary {
                    part_ignored.push(Ignored {
                        rel: f.rel.clone(),
                        reason: Note::new("developer_docs", &[f.name()]),
                    });
                } else if CONFIG_EXTS.contains(&ext.as_str()) {
                    files.push(ScriptFile {
                        rel: f.rel.clone(),
                        target: target_of(&f.rel),
                    });
                }
            }
            // A34: a data folder next to an `.asi` of this archive whose name
            // starts with the `.asi`'s name (`Menyoo.asi` → `menyooStuff/`)
            // goes to the game folder with it, whole.
            let mut data_folders = Vec::new();
            if native {
                let prefix = if dir.is_empty() {
                    String::new()
                } else {
                    format!("{dir}/")
                };
                let mut names: BTreeSet<String> = BTreeSet::new();
                for f in &tree.files {
                    let Some(rest) = f.rel.strip_prefix(&prefix) else {
                        continue;
                    };
                    let Some((name, _)) = rest.split_once('/') else {
                        continue;
                    };
                    if name.to_ascii_lowercase().starts_with(&stem)
                        && crate::policy::data_folder_ok(name)
                    {
                        names.insert(name.to_string());
                    }
                }
                for name in names {
                    let start = format!("{prefix}{name}/");
                    for f in tree.files.iter().filter(|f| f.rel.starts_with(&start)) {
                        files.push(ScriptFile {
                            rel: f.rel.clone(),
                            target: format!("{name}/{}", &f.rel[start.len()..]),
                        });
                    }
                    data_folders.push(name);
                }
                // A native DLL the `.asi` imports, next to it in the archive
                // (ELS.asi → AdvancedHookV.dll, A123), goes with it.
                let imports = x
                    .facts
                    .as_ref()
                    .map(|f| f.imports.clone())
                    .unwrap_or_default();
                for f in tree.files.iter().filter(|f| dir_of(&f.rel) == dir) {
                    if ext_of(&f.rel) == "dll"
                        && !mains.contains(f.rel.as_str())
                        && imports.iter().any(|i| i.eq_ignore_ascii_case(f.name()))
                        && !files.iter().any(|g| g.rel == f.rel)
                    {
                        files.push(ScriptFile {
                            rel: f.rel.clone(),
                            target: target_of(&f.rel),
                        });
                    }
                }
            }
            // Data folder next to an SHVDN script inside a `scripts` folder
            // (`scripts/MyMod/…`), when the folder has the script's name.
            // File paths written in the script's code (`#US` literals).
            let code_paths: Vec<String> = if x.runtime == ScriptRuntime::ShvdnSource {
                source_paths(&tree.read_text(&x.rel, 256 * 1024).unwrap_or_default())
            } else {
                x.facts
                    .as_ref()
                    .and_then(|f| f.dotnet.as_ref())
                    .map(|d| d.paths.clone())
                    .unwrap_or_default()
            };
            if !native {
                let sub = if dir.is_empty() {
                    stem.clone()
                } else {
                    format!("{dir}/{stem}")
                };
                for f in tree.files.iter().filter(|f| {
                    f.rel
                        .to_ascii_lowercase()
                        .starts_with(&format!("{}/", sub.to_ascii_lowercase()))
                }) {
                    // An image there is a screenshot unless the code
                    // names it (Working Burger Shot draws
                    // `Textures/shopui_title_burgershot.png`).
                    if !mains.contains(f.rel.as_str())
                        && (!is_note(f) || code_names(&code_paths, f.name()).is_some())
                    {
                        // Keep the folder: `MyMod/Audio/a.wav` next to
                        // `MyMod.dll` goes to `scripts/MyMod/Audio/a.wav`,
                        // where the script looks for it (M4 owner test).
                        let script_dir = scripts_target(&x.rel)
                            .rsplit_once('/')
                            .map_or_else(|| "scripts".to_string(), |(d, _)| d.to_string());
                        let below = if dir.is_empty() {
                            f.rel.clone()
                        } else {
                            f.rel[dir.len() + 1..].to_string()
                        };
                        files.push(ScriptFile {
                            rel: f.rel.clone(),
                            target: format!("{script_dir}/{below}"),
                        });
                    }
                }
            }
            // A folder next to the script that its code reads from under
            // another name (GTAO Diamond Casino: `GTAO_DiamondCasino.dll`
            // opens `scripts/DiamondCasino/Main.ini`; `HKHModHelperNew.dll`
            // draws `scripts/HKHModHelper/textures/…`): the folder goes
            // whole, pictures too, since the code reads from it (owner
            // test 2026-12-20: a texture left out stopped the game).
            if !native {
                let script_dir = scripts_target(&x.rel)
                    .rsplit_once('/')
                    .map_or_else(|| "scripts".to_string(), |(d, _)| d.to_string());
                let prefix = if dir.is_empty() {
                    String::new()
                } else {
                    format!("{}/", dir.to_ascii_lowercase())
                };
                let mut folders: BTreeSet<String> = BTreeSet::new();
                for f in &tree.files {
                    let l = f.rel.to_ascii_lowercase();
                    if let Some(rest) = l.strip_prefix(&prefix)
                        && let Some((folder, _)) = rest.split_once('/')
                        && !folder.eq_ignore_ascii_case(&stem)
                    {
                        folders.insert(folder.to_string());
                    }
                }
                let wanted = format!("{}/", script_dir.to_ascii_lowercase());
                // A source script may build the path from parts
                // (WebWheelV: `Path.Combine(dir, "scripts", "WebWheelVIcons")`):
                // the folder's name as a whole string literal counts too.
                let source = if x.runtime == ScriptRuntime::ShvdnSource {
                    tree.read_text(&x.rel, 256 * 1024)
                        .unwrap_or_default()
                        .to_ascii_lowercase()
                } else {
                    String::new()
                };
                for folder in folders {
                    let named = code_paths.iter().any(|p| {
                        let p = p.to_ascii_lowercase().replace("//", "/");
                        p.starts_with(&format!("{wanted}{folder}/"))
                    }) || source.contains(&format!("\"{folder}\""));
                    if !named {
                        continue;
                    }
                    let start = format!("{prefix}{folder}/");
                    for f in tree.files.iter().filter(|f| {
                        f.rel.to_ascii_lowercase().starts_with(&start)
                            && !mains.contains(f.rel.as_str())
                            && !taken.contains(&f.rel)
                    }) {
                        if !files.iter().any(|g| g.rel == f.rel) {
                            files.push(ScriptFile {
                                rel: f.rel.clone(),
                                target: format!("{script_dir}/{}", &f.rel[prefix.len()..]),
                            });
                        }
                    }
                }
            }
            // A file the code opens under `scripts/` that is elsewhere in the
            // archive (or loose at its root) goes where the code looks for
            // it, when exactly one file of the archive has that name.
            for p in &code_paths {
                if !p.to_ascii_lowercase().starts_with("scripts/")
                    || crate::policy::rel_path(p).is_err()
                    || files.iter().any(|f| f.target.eq_ignore_ascii_case(p))
                {
                    continue;
                }
                let name = p.rsplit('/').next().unwrap_or(p);
                let found: Vec<&ModFile> = tree
                    .files
                    .iter()
                    .filter(|f| {
                        f.name().eq_ignore_ascii_case(name)
                            && !mains.contains(f.rel.as_str())
                            && !taken.contains(&f.rel)
                    })
                    .collect();
                if let [f] = found[..]
                    && !files.iter().any(|g| g.rel == f.rel)
                {
                    files.push(ScriptFile {
                        rel: f.rel.clone(),
                        target: p.clone(),
                    });
                }
            }
            // The rest of a folder the code reads from goes with it: sounds
            // and pictures next to a named one (Gojo's `gojomusic/Bl.wav`,
            // which the readme says to copy with the folder).
            let from_code: Vec<(String, String)> = files
                .iter()
                .filter(|f| code_paths.iter().any(|p| p.eq_ignore_ascii_case(&f.target)))
                .filter_map(|f| {
                    let (src, _) = f.rel.rsplit_once('/')?;
                    let (dst, _) = f.target.rsplit_once('/')?;
                    Some((src.to_string(), dst.to_string()))
                })
                .collect();
            for (src, dst) in from_code {
                for f in tree.files.iter().filter(|f| {
                    f.rel
                        .rsplit_once('/')
                        .is_some_and(|(d, _)| d.eq_ignore_ascii_case(&src))
                        && MEDIA_EXTS.contains(&f.ext().as_str())
                        && !mains.contains(f.rel.as_str())
                        && !taken.contains(&f.rel)
                }) {
                    if !files.iter().any(|g| g.rel == f.rel) {
                        files.push(ScriptFile {
                            rel: f.rel.clone(),
                            target: format!("{dst}/{}", f.name()),
                        });
                    }
                }
            }
            // A137: a data folder shipped under another name than the one
            // the code opens (GTA Online Offline Mod: the archive has
            // `GTA Online Offline Assets/`, the code reads `scripts\GTA
            // Offline-Online Mod Assets\…`). When at least two files the
            // code names by full path agree on one folder for another, the
            // rest of that folder goes there too, keeping its layout.
            let mut roots: BTreeMap<(String, String), usize> = BTreeMap::new();
            for f in files
                .iter()
                .filter(|f| code_paths.iter().any(|p| p.eq_ignore_ascii_case(&f.target)))
            {
                let src: Vec<&str> = f.rel.split('/').collect();
                let dst: Vec<&str> = f.target.split('/').collect();
                let mut k = 1;
                while k < src.len()
                    && k < dst.len()
                    && src[src.len() - 1 - k].eq_ignore_ascii_case(dst[dst.len() - 1 - k])
                {
                    k += 1;
                }
                if k < src.len() && k < dst.len() {
                    let s_root = src[..src.len() - k].join("/");
                    let d_root = dst[..dst.len() - k].join("/");
                    *roots.entry((s_root, d_root)).or_default() += 1;
                }
            }
            for ((s_root, d_root), n) in roots {
                let one_target = |r: &str| {
                    r.eq_ignore_ascii_case(&s_root)
                        || !d_root.to_ascii_lowercase().starts_with("scripts/")
                };
                if n < 2 || one_target(&d_root) {
                    continue;
                }
                let prefix = format!("{}/", s_root.to_ascii_lowercase());
                for f in tree.files.iter().filter(|f| {
                    f.rel.to_ascii_lowercase().starts_with(&prefix)
                        && !mains.contains(f.rel.as_str())
                        && !taken.contains(&f.rel)
                }) {
                    if !files.iter().any(|g| g.rel == f.rel) {
                        files.push(ScriptFile {
                            rel: f.rel.clone(),
                            target: format!("{d_root}/{}", &f.rel[prefix.len()..]),
                        });
                    }
                }
            }
            let facts = x.facts.clone().unwrap_or_default();
            let assembly = facts.dotnet.as_ref().and_then(|d| d.assembly.clone());
            let libraries: Vec<AssemblyName> = facts
                .dotnet
                .as_ref()
                .map(|d| {
                    d.references
                        .iter()
                        .filter(|r| {
                            KNOWN_LIBRARIES
                                .iter()
                                .any(|k| k.eq_ignore_ascii_case(&r.name))
                                || mod_libs
                                    .iter()
                                    .any(|l| l.name.eq_ignore_ascii_case(&r.name))
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            let shvdn_version = references_shvdn(&facts).map(|(_, v)| v);
            let needs: Vec<String> = match x.runtime {
                ScriptRuntime::ScriptHookV => vec!["scripthookv".into()],
                ScriptRuntime::AsiLoader => vec!["asi-loader".into()],
                _ => vec!["scripthookv".into(), "shvdn".into()],
            };
            let mut infos = x.infos.clone();
            if x.runtime == ScriptRuntime::Shvdn2 {
                infos.push(Note::new("shvdn2_api", &[&root_target(&x.rel)]));
            }
            for l in &libraries {
                if !mod_libs
                    .iter()
                    .any(|m| m.name.eq_ignore_ascii_case(&l.name))
                {
                    infos.push(Note::new("library_needed", &[&l.name, &l.version_string()]));
                }
            }
            for f in &files {
                taken.insert(f.rel.clone());
            }
            claims.push(Claim {
                handler: self.id().into(),
                kind: x.kind,
                title: root_target(&x.rel),
                files: files.iter().map(|f| f.rel.clone()).collect(),
                ignored: part_ignored,
                score: x.score,
                evidence: x.evidence.clone(),
                warnings: Vec::new(),
                infos,
                needs,
                answered: None,
                question: None,
                blocker: None,
                detail: PartDetail::Script(Box::new(ScriptDetail {
                    runtime: x.runtime,
                    shvdn_version,
                    assembly,
                    libraries,
                    imports: facts.imports.clone(),
                    files,
                    data_folders,
                    compat_patch: Vec::new(),
                })),
            });
        }
        let claims = ragecoop(tree, claims, &mut taken);
        let mut claims = self.variants(claims);
        ignored.extend(folder_ignores(tree, &ignored, &taken));
        if let Some(first) = claims.first_mut() {
            first.ignored.extend(ignored);
        }
        claims
    }
}

/// RAGECOOP-V's client (M7c). Its own installer copies the whole
/// `RageCoop` folder to `scripts/RageCoop/` (strings in
/// `RageCoop.Client.Installer.exe` 1.5: "Scripts", "RageCoop",
/// "CopyFilesRecursively"); the client needs the DLLs next to it, so the
/// folder goes whole, without the installer and the developer files.
/// The community "RageCoop+" (client 1.0.x) installer downloads its real
/// files over plain http from another server at install time; GTAForge
/// cannot check them, so it is refused with a plain reason.
fn ragecoop(tree: &ModTree, claims: Vec<Claim>, taken: &mut BTreeSet<String>) -> Vec<Claim> {
    let client = claims.iter().position(|c| {
        c.files.first().is_some_and(|f| {
            f.rsplit('/')
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case("RageCoop.Client.dll"))
        })
    });
    let Some(i) = client else {
        return claims;
    };
    let main = claims[i].files[0].clone();
    let dir = dir_of(&main).to_string();
    let version = match &claims[i].detail {
        PartDetail::Script(d) => d.assembly.as_ref().map(|a| a.version),
        _ => None,
    };
    let official = version.is_some_and(|v| (v[0], v[1]) >= (1, 5));
    let mut claims = claims;
    if !official {
        for c in &mut claims {
            if c.files
                .iter()
                .any(|f| f.to_ascii_lowercase().contains("ragecoop"))
            {
                c.blocker = Some(Note::new("ragecoop_plus_refused", &[]));
                c.question = None;
            }
        }
        return claims;
    }
    let prefix = if dir.is_empty() {
        String::new()
    } else {
        format!("{dir}/")
    };
    let skip = |name: &str| {
        let n = name.to_ascii_lowercase();
        n.starts_with("ragecoop.client.installer") || n.ends_with(".xml") || n.ends_with(".pdb")
    };
    let files: Vec<ScriptFile> = tree
        .files
        .iter()
        .filter_map(|f| {
            let rest = f.rel.strip_prefix(&prefix)?;
            (!skip(f.name())).then(|| ScriptFile {
                rel: f.rel.clone(),
                target: format!("scripts/RageCoop/{rest}"),
            })
        })
        .collect();
    // The library part of the same folder joins the client.
    claims.retain(|c| {
        c.files.first() == Some(&main)
            || !c
                .files
                .iter()
                .all(|f| f.starts_with(&prefix) && dir_of(f) == dir)
    });
    let Some(c) = claims.iter_mut().find(|c| c.files.first() == Some(&main)) else {
        return claims;
    };
    for f in &files {
        taken.insert(f.rel.clone());
    }
    // Left out on purpose, said so (not "unrecognised", owner C1 test).
    for f in tree
        .files
        .iter()
        .filter(|f| f.rel.starts_with(&prefix) && skip(f.name()))
    {
        let n = f.name().to_ascii_lowercase();
        let code = if n.starts_with("ragecoop.client.installer") {
            "own_installer"
        } else if n.ends_with(".pdb") {
            "debug_symbols"
        } else {
            "developer_docs"
        };
        taken.insert(f.rel.clone());
        c.ignored.push(Ignored {
            rel: f.rel.clone(),
            reason: Note::new(code, &[f.name()]),
        });
    }
    c.title = "RAGECOOP-V".into();
    c.files = files.iter().map(|f| f.rel.clone()).collect();
    c.infos.push(Note::new("ragecoop_server_guide", &[]));
    if let PartDetail::Script(d) = &mut c.detail {
        // A library that ships in the folder (RageCoop.Core) is not a need:
        // owner test 2026-12-21 showed "RageCoop.Core 0.1.0.0 gerekli".
        let shipped: Vec<String> = files
            .iter()
            .map(|f| stem_of(&f.rel).to_ascii_lowercase())
            .collect();
        d.libraries
            .retain(|l| !shipped.contains(&l.name.to_ascii_lowercase()));
        d.files = files;
    }
    claims
}

/// A mod whose scripts exist only for GTA V Enhanced: one part that
/// cannot be installed on Legacy, saying so (M3 3.3).
fn enhanced_only(tree: &ModTree, ignored: Vec<Ignored>) -> Vec<Claim> {
    let mains: Vec<&Ignored> = ignored
        .iter()
        .filter(|i| {
            i.reason.code == "variant_enhanced" && matches!(ext_of(&i.rel).as_str(), "asi" | "dll")
        })
        .collect();
    let Some(first) = mains.first() else {
        return Vec::new();
    };
    let title = root_target(&first.rel);
    let mut all = ignored.clone();
    all.extend(folder_ignores(tree, &ignored, &BTreeSet::new()));
    vec![Claim {
        handler: "script".into(),
        kind: if ext_of(&first.rel) == "asi" {
            PartKind::ScriptAsi
        } else {
            PartKind::ScriptDotNet
        },
        title: title.clone(),
        files: Vec::new(),
        ignored: all,
        score: 90,
        evidence: Vec::new(),
        warnings: Vec::new(),
        infos: Vec::new(),
        needs: Vec::new(),
        answered: None,
        question: None,
        blocker: Some(Note::new("enhanced_only", &[&title])),
        detail: PartDetail::None,
    }]
}

/// The key that opens a script's menu, from its installed `.ini` files
/// (M3, Garage details): a setting named like "OpenMenu" / "MenuKey" /
/// "Open_Menu" / "ToggleMenu" whose value is a key name (`F7`, `Keys.F5`,
/// a letter, `NumPad5`, …). `None` when nothing clear is found.
pub fn menu_key(game_root: &std::path::Path, files: &[String]) -> Option<String> {
    const NAMES: &[&str] = &[
        "openmenu",
        "open_menu",
        "menukey",
        "menu_key",
        "openkey",
        "togglemenu",
        "menuopenkey",
    ];
    for f in files
        .iter()
        .filter(|f| f.to_ascii_lowercase().ends_with(".ini"))
    {
        let Ok(text) = std::fs::read_to_string(game_root.join(f)) else {
            continue;
        };
        for line in text.lines() {
            let line = line.split([';', '#']).next().unwrap_or_default();
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            if !NAMES.contains(&k.trim().to_ascii_lowercase().as_str()) {
                continue;
            }
            let v = v.trim().trim_start_matches("Keys.").trim();
            if is_key_name(v) {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn is_key_name(v: &str) -> bool {
    let u = v.to_ascii_uppercase();
    let fkey = u
        .strip_prefix('F')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n));
    let letter = u.len() == 1 && u.chars().all(|c| c.is_ascii_alphanumeric());
    let named = [
        "INSERT", "DELETE", "HOME", "END", "PAGEUP", "PAGEDOWN", "TAB",
    ]
    .contains(&u.as_str())
        || (u.starts_with("NUMPAD") && u[6..].parse::<u8>().is_ok_and(|n| n <= 9));
    fkey || letter || named
}

/// Files that go with what was left out: everything in a folder for GTA V
/// Enhanced or for another platform (next to an ignored assembly), and
/// developer packages (`.nupkg`, a "for developers" folder).
fn folder_ignores(tree: &ModTree, ignored: &[Ignored], taken: &BTreeSet<String>) -> Vec<Ignored> {
    let platform_dirs: BTreeSet<String> = ignored
        .iter()
        .filter(|i| i.reason.code == "other_platform")
        .map(|i| format!("{}/", dir_of(&i.rel)))
        .filter(|d| d != "/")
        .collect();
    let already: BTreeSet<&str> = ignored.iter().map(|i| i.rel.as_str()).collect();
    let mut out = Vec::new();
    for f in &tree.files {
        if taken.contains(&f.rel) || already.contains(f.rel.as_str()) || is_note(f) {
            continue;
        }
        let lower = f.rel.to_ascii_lowercase();
        let reason = if let Some(dir) = enhanced_folder(&f.rel) {
            Note::new("variant_enhanced", &[&dir])
        } else if platform_dirs
            .iter()
            .any(|d| lower.starts_with(&d.to_ascii_lowercase()))
        {
            Note::new("other_platform", &[f.name()])
        } else if ext_of(&f.rel) == "nupkg"
            || f.rel
                .split('/')
                .any(|s| s.to_ascii_lowercase().contains("developer"))
        {
            Note::new("developer_package", &[f.name()])
        } else {
            continue;
        };
        out.push(Ignored {
            rel: f.rel.clone(),
            reason,
        });
    }
    out
}

/// The code path (from [`pe_facts::DotNetFacts::paths`]) whose file name is
/// `name`, if any.
fn code_names<'a>(paths: &'a [String], name: &str) -> Option<&'a String> {
    paths.iter().find(|p| {
        p.rsplit('/')
            .next()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    })
}

fn is_note(f: &ModFile) -> bool {
    f.kind == FileKind::Image
        || crate::modtree::is_document(f.name())
        || (f.kind == FileKind::Text && crate::modtree::is_readme(f.name()))
}

impl ScriptHandler {
    /// Two parts that would install the same main file (e.g. "v2" and "v3"
    /// folders of one script) are variants: the user picks one, the answer
    /// is kept per target; the other copy's files are listed as unused.
    fn variants(&self, claims: Vec<Claim>) -> Vec<Claim> {
        let target = |c: &Claim| match &c.detail {
            PartDetail::Script(d) => d.files.first().map(|f| f.target.to_ascii_lowercase()),
            _ => None,
        };
        let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, c) in claims.iter().enumerate() {
            if let Some(t) = target(c) {
                groups.entry(t).or_default().push(i);
            }
        }
        let dirs: Vec<String> = claims
            .iter()
            .map(|c| {
                c.files
                    .first()
                    .map(|f| dir_of(f).to_string())
                    .unwrap_or_default()
            })
            .collect();
        let dir = |i: usize| dirs[i].clone();
        let mut claims: Vec<Option<Claim>> = claims.into_iter().map(Some).collect();
        for (t, idx) in groups.into_iter().filter(|(_, v)| v.len() > 1) {
            let key = format!("{}script:{t}", crate::answers::VARIANT);
            let options: Vec<Choice> = idx
                .iter()
                .map(|&i| Choice {
                    id: dir(i),
                    label: Note::new("variant_folder", &[&dir(i)]),
                })
                .collect();
            let chosen = self
                .choices
                .get(&key)
                .and_then(|c| idx.iter().copied().find(|&i| dir(i) == *c));
            match chosen {
                Some(keep) => {
                    let kept_dir = dir(keep);
                    let mut extra = Vec::new();
                    for &i in idx.iter().filter(|&&i| i != keep) {
                        let d = dir(i);
                        if let Some(c) = claims[i].take() {
                            extra.extend(c.files.into_iter().map(|rel| Ignored {
                                rel,
                                reason: Note::new("variant_alternative", &[&d]),
                            }));
                            extra.extend(c.ignored);
                        }
                    }
                    if let Some(c) = claims[keep].as_mut() {
                        c.evidence.push(Note::new("variant_chosen", &[&kept_dir]));
                        c.ignored.extend(extra);
                    }
                }
                None => {
                    for &i in &idx {
                        if let Some(c) = claims[i].as_mut() {
                            c.question = Some(Question {
                                key: key.clone(),
                                code: "choose_variant".into(),
                                options: options.clone(),
                                suggested: None,
                            });
                        }
                    }
                }
            }
        }
        claims.into_iter().flatten().collect()
    }
}

/// Sounds and pictures a script reads from its folder.
const MEDIA_EXTS: [&str; 7] = ["wav", "mp3", "ogg", "flac", "png", "jpg", "jpeg"];

/// Does C# / VB source declare a class deriving from SHVDN's `Script`?
fn derives_script(text: &str) -> bool {
    text.lines().any(|l| {
        let l = l.trim();
        (l.contains("class ") && (l.contains(": Script") || l.contains(":Script")))
            || l.starts_with("Inherits Script")
    })
}

/// File paths under `scripts/` written as string literals in script source
/// (`new SoundPlayer("./scripts/gojomusic/RR.wav")`), like the `#US`
/// literals of a compiled script.
fn source_paths(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for lit in text.split('"').skip(1).step_by(2) {
        let p = lit.replace("\\\\", "/").replace('\\', "/");
        let p = p.trim_start_matches("./");
        if p.to_ascii_lowercase().starts_with("scripts/")
            && p.rsplit('/').next().is_some_and(|n| n.contains('.'))
            && !out.iter().any(|o: &String| o.eq_ignore_ascii_case(p))
        {
            out.push(p.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::analyze;
    use crate::pe_facts::test_files::{dotnet, dotnet_with_literals, native};

    const V3: (&str, [u16; 4]) = ("ScriptHookVDotNet3", [3, 6, 0, 0]);
    const LEMON: (&str, [u16; 4]) = ("LemonUI.SHVDN3", [2, 2, 0, 0]);

    fn tree(files: &[(&str, Vec<u8>)]) -> (tempfile::TempDir, ModTree) {
        let t = tempfile::tempdir().expect("tmp");
        for (rel, data) in files {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
            std::fs::write(p, data).expect("write");
        }
        let tree = ModTree::from_dir("id", "mod", t.path()).expect("tree");
        (t, tree)
    }

    fn run(tree: &ModTree, answers: &[(&str, &str)]) -> crate::engine::Analysis {
        let h = ScriptHandler {
            choices: answers
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
        };
        analyze(&[&h as &dyn Handler], tree)
    }

    fn detail(c: &Claim) -> &ScriptDetail {
        match &c.detail {
            PartDetail::Script(d) => d,
            _ => panic!("script detail"),
        }
    }

    fn targets(c: &Claim) -> Vec<String> {
        detail(c).files.iter().map(|f| f.target.clone()).collect()
    }

    /// ELS 1.05's layout (A123): the DLL the `.asi` imports goes with it;
    /// another DLL next to it does not.
    #[test]
    fn an_imported_dll_next_to_the_asi_goes_with_it() {
        let (_t, t) = tree(&[
            (
                "GTA V/ELS.asi",
                native(&["KERNEL32.dll", "ScriptHookV.dll", "AdvancedHookV.dll"]),
            ),
            ("GTA V/AdvancedHookV.dll", native(&["KERNEL32.dll"])),
            ("GTA V/ELS.ini", b"[a]".to_vec()),
            ("GTA V/ELS/pack_default/POLICE.xml", b"<a/>".to_vec()),
            ("GTA V/Other.dll", native(&["KERNEL32.dll"])),
        ]);
        let a = run(&t, &[]);
        let els = a.claims.iter().find(|c| c.title == "ELS.asi").expect("els");
        let t = targets(els);
        assert!(t.iter().any(|x| x == "AdvancedHookV.dll"), "{t:?}");
        assert!(
            t.iter().any(|x| x == "ELS/pack_default/POLICE.xml"),
            "{t:?}"
        );
        assert!(!t.iter().any(|x| x == "Other.dll"), "{t:?}");
    }

    #[test]
    fn asi_scripts_and_plugins_go_to_the_game_folder() {
        let (_t, t) = tree(&[
            (
                "Trainer/Trainer.asi",
                native(&["KERNEL32.dll", "ScriptHookV.dll"]),
            ),
            ("Trainer/trainer.ini", b"[keys]".to_vec()),
            ("Plugin/Fix.asi", native(&["KERNEL32.dll"])),
            ("readme.txt", b"hi".to_vec()),
        ]);
        let a = run(&t, &[]);
        assert!(a.unclaimed.is_empty(), "{:?}", a.unclaimed);
        let shv = a
            .claims
            .iter()
            .find(|c| c.title == "Trainer.asi")
            .expect("shv");
        assert_eq!((shv.kind, shv.score), (PartKind::ScriptAsi, 95));
        assert_eq!(detail(shv).runtime, ScriptRuntime::ScriptHookV);
        assert_eq!(targets(shv), ["Trainer.asi", "trainer.ini"]);
        assert_eq!(shv.needs, ["scripthookv"]);
        let plugin = a
            .claims
            .iter()
            .find(|c| c.title == "Fix.asi")
            .expect("plugin");
        assert_eq!(detail(plugin).runtime, ScriptRuntime::AsiLoader);
        assert_eq!(plugin.needs, ["asi-loader"]);
    }

    #[test]
    fn an_asi_brings_its_data_folder() {
        let (_t, t) = tree(&[
            ("Menyoo.asi", native(&["ScriptHookV.dll"])),
            ("menyooStuff/PedList.xml", b"<x/>".to_vec()),
            ("menyooStuff/Language/French.json", b"{}".to_vec()),
            ("menyooStuff/Readme.txt", b"notes".to_vec()),
            ("OtherFolder/x.xml", b"<x/>".to_vec()),
        ]);
        let a = run(&t, &[]);
        let c = &a.claims[0];
        let d = detail(c);
        assert_eq!(d.data_folders, ["menyooStuff"]);
        assert_eq!(
            targets(c),
            [
                "Menyoo.asi",
                "menyooStuff/Language/French.json",
                "menyooStuff/PedList.xml",
                "menyooStuff/Readme.txt"
            ]
        );
        assert_eq!(
            a.unclaimed,
            ["OtherFolder/x.xml"],
            "only a folder named like the .asi"
        );
    }

    #[test]
    fn shvdn_scripts_keep_their_scripts_folder_and_find_their_library() {
        let (_t, t) = tree(&[
            (
                "Mod/scripts/Police.dll",
                dotnet(("Police", [2, 0, 0, 0]), &[V3, LEMON]),
            ),
            ("Mod/scripts/Police.ini", b"[Options]".to_vec()),
            ("Mod/scripts/Police.pdb", b"pdb".to_vec()),
            ("Mod/scripts/Police/vehicles.xml", b"<v/>".to_vec()),
            ("Lib/LemonUI.SHVDN3.dll", dotnet(LEMON, &[V3])),
            ("Lib/LemonUI.SHVDN3.xml", b"<doc/>".to_vec()),
        ]);
        let a = run(&t, &[]);
        assert!(a.unclaimed.is_empty(), "{:?}", a.unclaimed);
        let script = a
            .claims
            .iter()
            .find(|c| c.title == "Police.dll")
            .expect("script");
        assert_eq!(script.kind, PartKind::ScriptDotNet);
        assert_eq!(
            targets(script),
            [
                "scripts/Police.dll",
                "scripts/Police.ini",
                "scripts/Police/vehicles.xml"
            ]
        );
        let d = detail(script);
        assert_eq!(
            (d.runtime, d.shvdn_version.as_deref()),
            (ScriptRuntime::Shvdn3, Some("3.6.0.0"))
        );
        assert_eq!(d.libraries[0].name, "LemonUI.SHVDN3");
        assert!(
            !script.infos.iter().any(|n| n.code == "library_needed"),
            "the library comes with the mod"
        );
        assert!(
            script
                .ignored
                .iter()
                .any(|i| i.reason.code == "debug_symbols")
        );
        let lib = a
            .claims
            .iter()
            .find(|c| c.kind == PartKind::ScriptLibrary)
            .expect("lib");
        assert_eq!(targets(lib), ["scripts/LemonUI.SHVDN3.dll"]);
        assert!(
            lib.ignored
                .iter()
                .any(|i| i.reason.code == "developer_docs")
        );
    }

    /// M4 owner test (Working Burger Shot, Map Editor): the script's folder
    /// next to it at the archive root keeps its path below `scripts/`.
    #[test]
    fn a_data_folder_next_to_a_root_script_keeps_its_path() {
        let (_t, t) = tree(&[
            ("Shop.dll", dotnet(("Shop", [2, 0, 0, 0]), &[V3])),
            ("Shop/Settings.ini", b"[General]".to_vec()),
            ("Shop/Audio/FFD2/hi.wav", b"RIFF".to_vec()),
        ]);
        let a = run(&t, &[]);
        assert_eq!(
            targets(&a.claims[0]),
            [
                "scripts/Shop.dll",
                "scripts/Shop/Audio/FFD2/hi.wav",
                "scripts/Shop/Settings.ini"
            ]
        );
    }

    /// M4 owner test, compat patch step 0: Working Burger Shot crashed in
    /// `DrawTexture` because its `Textures/*.png` was taken for a screenshot.
    /// Paths written in the code decide where data files go.
    #[test]
    fn files_named_in_the_code_are_installed_where_the_code_opens_them() {
        let code = dotnet_with_literals(
            ("Shop", [2, 0, 0, 0]),
            &[V3],
            &[
                "scripts/Shop/Textures/title.png",
                "scripts\\Shop\\Audio\\hi_01.wav",
                "scripts/Shop/Fonts/menu.ttf",
                "scripts/elsewhere.png",
            ],
        );
        let (_t, t) = tree(&[
            ("Shop.dll", code),
            ("Shop/Textures/title.png", b"\x89PNG\r\n".to_vec()),
            ("Shop/Audio/hi_01.wav", b"RIFF".to_vec()),
            ("Shop/preview.png", b"\x89PNG\r\n".to_vec()),
            ("Extras/menu.ttf", b"font".to_vec()),
            ("screenshot.png", b"\x89PNG\r\n".to_vec()),
        ]);
        let a = run(&t, &[]);
        assert_eq!(
            targets(&a.claims[0]),
            [
                "scripts/Shop.dll",
                "scripts/Shop/Audio/hi_01.wav",
                "scripts/Shop/Textures/title.png",
                "scripts/Shop/Fonts/menu.ttf",
            ],
            "an unnamed image stays a screenshot; a named one is data"
        );
        let all: Vec<&str> = a.claims[0].files.iter().map(String::as_str).collect();
        assert!(!all.contains(&"Shop/preview.png"));
        assert!(
            !all.contains(&"screenshot.png"),
            "no file of that name was asked for"
        );
    }

    /// Owner test 2026-12-20 (GTAO Diamond Casino): a folder the code
    /// reads from under another name than the script's goes whole, its
    /// pictures too; a folder the code never names stays out.
    #[test]
    fn a_folder_the_code_reads_goes_whole() {
        let code = dotnet_with_literals(
            ("CasinoNew", [1, 0, 0, 0]),
            &[V3],
            &["scripts/Helper/AllVehicles.ini"],
        );
        let (_t, t) = tree(&[
            ("scripts/CasinoNew.dll", code),
            ("scripts/Helper/AllVehicles.ini", b"[a]".to_vec()),
            (
                "scripts/Helper/textures/PCBHack/bg.png",
                b"\x89PNG\r\n".to_vec(),
            ),
            ("scripts/Helper/font/36.png", b"\x89PNG\r\n".to_vec()),
            ("scripts/Other/x.ini", b"[x]".to_vec()),
        ]);
        let a = run(&t, &[]);
        let mut got = targets(&a.claims[0]);
        got.sort();
        assert_eq!(
            got,
            [
                "scripts/CasinoNew.dll",
                "scripts/Helper/AllVehicles.ini",
                "scripts/Helper/font/36.png",
                "scripts/Helper/textures/PCBHack/bg.png",
            ]
        );
    }

    /// Gap round sample WebWheelV 1.2: the code joins `"scripts"` and
    /// `"WebWheelVIcons"`; the folder goes whole, sounds too.
    #[test]
    fn a_folder_a_source_script_names_goes_whole() {
        let code = b"using GTA;\npublic class W : Script {\n  const string IconFolderName = \"WebWheelVIcons\";\n  string D = Path.Combine(Directory.GetCurrentDirectory(), \"scripts\", IconFolderName);\n}";
        let (_t, t) = tree(&[
            ("WebWheelV.cs", code.to_vec()),
            ("WebWheelVIcons/alarm.png", b"\x89PNG\r\n".to_vec()),
            ("WebWheelVIcons/tick.wav", b"RIFF".to_vec()),
            ("Other/x.png", b"\x89PNG\r\n".to_vec()),
        ]);
        let a = run(&t, &[]);
        let mut got = targets(&a.claims[0]);
        got.sort();
        assert_eq!(
            got,
            [
                "scripts/WebWheelV.cs",
                "scripts/WebWheelVIcons/alarm.png",
                "scripts/WebWheelVIcons/tick.wav",
            ]
        );
    }

    /// A137 (GTA Online Offline Mod): the data folder shipped under
    /// another name goes where the code reads it, whole.
    #[test]
    fn a_renamed_data_folder_follows_the_code() {
        let code = dotnet_with_literals(
            ("Offline", [1, 0, 0, 0]),
            &[V3],
            &[
                "scripts\\Offline Assets\\Inventory\\Inv.xml",
                "scripts\\Offline Assets\\Weapons\\Loadout.xml",
                "scripts\\Offline Assets\\Save Data\\",
            ],
        );
        let (_t, t) = tree(&[
            ("Mod/Offline.dll", code),
            ("Mod/Other Name Assets/Inventory/Inv.xml", b"<a/>".to_vec()),
            (
                "Mod/Other Name Assets/Weapons/Loadout.xml",
                b"<a/>".to_vec(),
            ),
            ("Mod/Other Name Assets/Save Data/Save.xml", b"<a/>".to_vec()),
            ("Mod/Other Name Assets/Missions/call.wav", b"RIFF".to_vec()),
        ]);
        let a = run(&t, &[]);
        let mut got = targets(&a.claims[0]);
        got.sort();
        assert_eq!(
            got,
            [
                "scripts/Offline Assets/Inventory/Inv.xml",
                "scripts/Offline Assets/Missions/call.wav",
                "scripts/Offline Assets/Save Data/Save.xml",
                "scripts/Offline Assets/Weapons/Loadout.xml",
                "scripts/Offline.dll",
            ]
        );
        assert!(a.unclaimed.is_empty(), "{:?}", a.unclaimed);
    }

    #[test]
    fn a_missing_library_is_named() {
        let (_t, t) = tree(&[("Menu.dll", dotnet(("Menu", [1, 0, 0, 0]), &[V3, LEMON]))]);
        let a = run(&t, &[]);
        let c = &a.claims[0];
        assert_eq!(targets(c), ["scripts/Menu.dll"]);
        assert!(
            c.infos
                .iter()
                .any(|n| n.code == "library_needed" && n.args == ["LemonUI.SHVDN3", "2.2.0.0"])
        );
    }

    #[test]
    fn enhanced_copies_other_platforms_and_developer_files_are_left_out() {
        let map = |v: [u16; 4]| dotnet(("Map", [1, 0, 0, 0]), &[("ScriptHookVDotNet3", v)]);
        let (_t, t) = tree(&[
            ("Legacy/Map.dll", map([3, 7, 0, 166])),
            ("Legacy/Map.ini", b"[Hotkeys]".to_vec()),
            ("Enhanced/Map.dll", map([3, 9, 0, 0])),
            ("Enhanced/Map.ini", b"[Hotkeys]".to_vec()),
            (
                "RPH/LemonUI.RagePluginHook.dll",
                dotnet(
                    ("LemonUI.RagePluginHook", [2, 2, 0, 0]),
                    &[("RagePluginHook", [1, 0, 0, 0])],
                ),
            ),
            ("RPH/LemonUI.RagePluginHook.xml", b"<doc/>".to_vec()),
            ("FOR DEVELOPERS/LemonUI.2.2.0.nupkg", b"PK".to_vec()),
        ]);
        let a = run(&t, &[]);
        assert!(a.unclaimed.is_empty(), "{:?}", a.unclaimed);
        assert_eq!(a.claims.len(), 1);
        let c = &a.claims[0];
        assert_eq!(targets(c), ["scripts/Map.dll", "scripts/Map.ini"]);
        assert_eq!(detail(c).shvdn_version.as_deref(), Some("3.7.0.166"));
        let reasons: BTreeMap<&str, &str> = c
            .ignored
            .iter()
            .map(|i| (i.rel.as_str(), i.reason.code.as_str()))
            .collect();
        assert_eq!(reasons["Enhanced/Map.dll"], "variant_enhanced");
        assert_eq!(reasons["Enhanced/Map.ini"], "variant_enhanced");
        assert_eq!(reasons["RPH/LemonUI.RagePluginHook.dll"], "other_platform");
        assert_eq!(reasons["RPH/LemonUI.RagePluginHook.xml"], "other_platform");
        assert_eq!(
            reasons["FOR DEVELOPERS/LemonUI.2.2.0.nupkg"],
            "developer_package"
        );
    }

    #[test]
    fn a_script_only_for_enhanced_is_a_blocker() {
        let map = dotnet(
            ("Map", [1, 0, 0, 0]),
            &[("ScriptHookVDotNet3", [3, 9, 0, 0])],
        );
        let (_t, t) = tree(&[
            ("Enhanced/Map.dll", map),
            ("Enhanced/Map.ini", b"x".to_vec()),
        ]);
        let a = run(&t, &[]);
        assert_eq!(a.claims.len(), 1);
        assert_eq!(
            a.claims[0].blocker.as_ref().map(|b| b.code.as_str()),
            Some("enhanced_only")
        );
        assert!(a.unclaimed.is_empty());
    }

    #[test]
    fn two_copies_of_one_script_are_a_question_until_answered() {
        let v2 = dotnet(
            ("Tool", [1, 0, 0, 0]),
            &[("ScriptHookVDotNet2", [2, 10, 0, 0])],
        );
        let v3 = dotnet(("Tool", [1, 0, 0, 0]), &[V3]);
        let (_t, t) = tree(&[("SHVDN v2/Tool.dll", v2), ("SHVDN v3/Tool.dll", v3)]);
        let a = run(&t, &[]);
        assert_eq!(a.claims.len(), 2);
        let q = a.claims[0].question.clone().expect("question");
        assert_eq!(q.code, "choose_variant");
        assert_eq!(q.key, "variant:script:scripts/tool.dll");
        let a = run(&t, &[("variant:script:scripts/tool.dll", "SHVDN v3")]);
        assert_eq!(a.claims.len(), 1);
        let c = &a.claims[0];
        assert!(c.question.is_none());
        assert_eq!(detail(c).runtime, ScriptRuntime::Shvdn3);
        assert!(
            c.ignored
                .iter()
                .any(|i| i.rel == "SHVDN v2/Tool.dll" && i.reason.code == "variant_alternative")
        );
        assert!(a.unclaimed.is_empty());
    }

    #[test]
    fn source_scripts_and_lua() {
        let (_t, t) = tree(&[
            (
                "scripts/Hello.cs",
                b"using System;\nusing GTA;\nclass Hello : Script {}".to_vec(),
            ),
            ("Other/thing.cs", b"class NotForGta {}".to_vec()),
            ("lua/addins/fly.lua", b"function tick() end".to_vec()),
        ]);
        let a = run(&t, &[]);
        let c = &a.claims[0];
        assert_eq!(
            (c.score, detail(c).runtime),
            (80, ScriptRuntime::ShvdnSource)
        );
        assert_eq!(targets(c), ["scripts/Hello.cs"]);
        assert!(a.unclaimed.contains(&"Other/thing.cs".to_string()));
        assert!(
            a.unclaimed.contains(&"lua/addins/fly.lua".to_string()),
            "still mappable"
        );
        assert_eq!(a.infos[0].code, "lua_unsupported");
    }

    #[test]
    fn a_source_script_brings_the_sounds_its_code_names() {
        let code = b"using GTA;\nusing System.Media;\npublic class Class1 : Script {\n  void A() { new SoundPlayer(\"./scripts/gojomusic/RR.wav\").Play(); }\n  // new SoundPlayer(\"./scripts/gojomusic/MU.wav\").Play();\n}";
        let (_t, t) = tree(&[
            ("Gojo mod/Class1.cs", code.to_vec()),
            ("Gojo mod/gojomusic/RR.wav", b"RIFF".to_vec()),
            ("Gojo mod/gojomusic/MU.wav", b"RIFF".to_vec()),
            ("Gojo mod/gojomusic/XX.wav", b"RIFF".to_vec()),
            ("Gojo mod/README.txt", b"put it in scripts".to_vec()),
        ]);
        let a = run(&t, &[]);
        let c = &a.claims[0];
        assert!(c.score >= crate::engine::CONFIDENT);
        assert_eq!(
            targets(c)[..3],
            [
                "scripts/Class1.cs",
                "scripts/gojomusic/MU.wav",
                "scripts/gojomusic/RR.wav"
            ]
        );
        // The rest of the folder goes with them (the readme copies it whole).
        assert!(targets(c).contains(&"scripts/gojomusic/XX.wav".to_string()));
        assert!(a.unclaimed.is_empty());
    }

    #[test]
    fn the_menu_key_is_read_from_the_ini() {
        let t = tempfile::tempdir().expect("tmp");
        std::fs::create_dir_all(t.path().join("scripts")).expect("dir");
        std::fs::write(
            t.path().join("scripts/Police.ini"),
            "[Options]\r\n\r\nOpenMenu = F7\r\n",
        )
        .expect("w");
        std::fs::write(
            t.path().join("scripts/MPMenu.ini"),
            "[Hotkeys]\nOpenMenu=F5\n; ToggleMPMaps=None\n[Options]\nOpen_Menu=F5\n",
        )
        .expect("w");
        std::fs::write(
            t.path().join("x.ini"),
            "[a]\nOpenMenu=None\nMenuKey=Keys.F9\n",
        )
        .expect("w");
        std::fs::write(t.path().join("y.ini"), "[a]\nVolume=7\n").expect("w");
        let key = |f: &str| menu_key(t.path(), &[f.to_string(), "Script.dll".into()]);
        assert_eq!(key("scripts/Police.ini").as_deref(), Some("F7"));
        assert_eq!(key("scripts/MPMenu.ini").as_deref(), Some("F5"));
        assert_eq!(key("x.ini").as_deref(), Some("F9"));
        assert_eq!(key("y.ini"), None);
        assert_eq!(key("missing.ini"), None);
    }

    /// M7c: RAGECOOP-V's client folder goes whole to `scripts/RageCoop/`,
    /// without its installer and developer files.
    #[test]
    fn the_ragecoop_client_folder_goes_whole() {
        let lib = |name: &str, ver: [u16; 4]| dotnet((name, ver), &[]);
        let client = |ver: [u16; 4]| {
            dotnet(
                ("RageCoop.Client", ver),
                &[V3, ("RageCoop.Core", [0, 1, 0, 0])],
            )
        };
        let (_t, tr) = tree(&[
            ("RageCoop/RageCoop.Client.dll", client([1, 5, 4, 7])),
            (
                "RageCoop/RageCoop.Core.dll",
                lib("RageCoop.Core", [0, 1, 0, 0]),
            ),
            (
                "RageCoop/System.Buffers.dll",
                lib("System.Buffers", [4, 0, 3, 0]),
            ),
            ("RageCoop/RageCoop.Client.Installer.exe", b"MZ".to_vec()),
            ("RageCoop/NAudio.xml", b"<doc/>".to_vec()),
        ]);
        let a = run(&tr, &[]);
        let c: Vec<_> = a.claims.iter().filter(|c| c.handler == "script").collect();
        assert_eq!(
            c.len(),
            1,
            "{:?}",
            c.iter().map(|c| &c.title).collect::<Vec<_>>()
        );
        assert_eq!(c[0].title, "RAGECOOP-V");
        assert!(c[0].blocker.is_none());
        let mut t = targets(c[0]);
        t.sort();
        assert_eq!(
            t,
            [
                "scripts/RageCoop/RageCoop.Client.dll",
                "scripts/RageCoop/RageCoop.Core.dll",
                "scripts/RageCoop/System.Buffers.dll"
            ]
        );
        assert!(c[0].infos.iter().any(|n| n.code == "ragecoop_server_guide"));
        assert!(
            detail(c[0])
                .libraries
                .iter()
                .all(|l| l.name != "RageCoop.Core")
        );

        // RageCoop+ (client 1.0.x) is refused.
        let (_t, tr) = tree(&[
            ("Client/RageCoop.Client.dll", client([1, 0, 8, 8])),
            (
                "Client/RageCoop.Core.dll",
                lib("RageCoop.Core", [0, 1, 0, 0]),
            ),
        ]);
        let a = run(&tr, &[]);
        assert!(
            a.claims.iter().filter(|c| c.handler == "script").all(|c| c
                .blocker
                .as_ref()
                .map(|b| b.code.as_str())
                == Some("ragecoop_plus_refused"))
        );
    }

    #[test]
    fn targets_keep_the_path_below_scripts() {
        assert_eq!(
            scripts_target("SimplePoliceMenu [v2.0]/scripts/SimplePoliceMenu.dll"),
            "scripts/SimplePoliceMenu.dll"
        );
        assert_eq!(
            scripts_target("Mod/scripts/MyMod/data/a.xml"),
            "scripts/MyMod/data/a.xml"
        );
        assert_eq!(
            scripts_target("Legacy/MPMenu_Legacy.dll"),
            "scripts/MPMenu_Legacy.dll"
        );
        assert_eq!(root_target("Trainer/TrainerV.asi"), "TrainerV.asi");
        assert_eq!(
            enhanced_folder("Enhanced/MPMenu.ini").as_deref(),
            Some("Enhanced")
        );
        assert_eq!(enhanced_folder("Legacy/MPMenu.ini"), None);
    }
}
