//! What the script mods of a batch need, against what the game has (M3
//! 3.3): Script Hook V, ScriptHookVDotNet (at least the version a script
//! was built against, A33), an ASI loader, and shared libraries such as
//! LemonUI. Shown once at the top of the report; a missing or mismatched
//! need is a warning, never a blocker (the user may install it later).

use std::collections::BTreeMap;
use std::path::Path;

use crate::deps::{DepState, DepStatus, Manifest, version_parts};
use crate::engine::{Analysis, PartDetail, PartKind};
use crate::handlers::script::ScriptRuntime;
use crate::pe_facts;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NeedState {
    /// Present and fitting.
    Ok,
    /// Comes with this batch (a library dropped together with the script).
    InBatch,
    Missing,
    /// Present but too old for a script of the batch (SHVDN, a library).
    TooOld,
    /// Present but does not fit the game build (Script Hook V, old SHVDN).
    Incompatible,
    /// Present, fitness not confirmed for this build.
    Unverified,
    /// A script needs a newer SHVDN than any release GTAForge knows.
    NoKnownRelease,
    /// Known not to work together with something else on (A126: LSPDFR
    /// and the JulioNIB mods).
    Conflict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NeedAction {
    /// Open the Dependencies screen for this id.
    Dependencies,
    /// Drop the library's archive together with the script.
    AddArchive,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptNeed {
    /// Dependency id (`scripthookv`, `shvdn`, `asi-loader`) or
    /// `library:<assembly>`.
    pub id: String,
    pub name: String,
    pub state: NeedState,
    /// Lowest version a script of the batch needs (SHVDN, libraries).
    pub needed: Option<String>,
    /// Version found in the game folder or in the batch.
    pub present: Option<String>,
    /// Mods of the batch that need it.
    pub mods: Vec<String>,
    pub action: NeedAction,
}

/// NIBSHDotNet's loader, as an OIV package puts it (lower case, A112).
const NIB_LOADER: &str = "nibshdotnet_loader.asi";

fn v4(v: [u16; 4]) -> String {
    let [a, b, c, d] = v;
    format!("{a}.{b}.{c}.{d}")
}

/// Assembly version of a .NET file in the game folder.
fn assembly_version(game_root: &Path, rel: &str) -> Option<[u16; 4]> {
    let f = pe_facts::read(&game_root.join(rel)).ok()?;
    f.dotnet?.assembly.map(|a| a.version)
}

/// The needs of `mods` (name, analysis) with the game's dependency states.
/// The first value `pick` finds in a line of a game text file.
fn setting(game_root: &Path, rel: &str, pick: impl Fn(&str) -> Option<String>) -> Option<String> {
    let text = std::fs::read_to_string(game_root.join(rel)).ok()?;
    text.lines()
        .filter(|l| !l.trim_start().starts_with(';'))
        .find_map(&pick)
        .filter(|v| !v.is_empty())
}

/// A Windows virtual-key code for F1–F24 (112–135) as its name.
fn vk_name(v: &str) -> Option<String> {
    let n: u32 = v.parse().ok()?;
    (112..=135).contains(&n).then(|| format!("F{}", n - 111))
}

/// The key ELS V2's editor and Map Editor share, if they share one (A133;
/// files missing count as the default F7).
pub fn elsv2_mapeditor_key(game_root: &Path) -> Option<String> {
    let els_key = setting(game_root, "ELSV2/ELSV2.ini", |l| {
        let (k, v) = l.split_once('=')?;
        k.trim()
            .eq_ignore_ascii_case("Editor")
            .then(|| v.trim().to_string())
    })
    .unwrap_or_else(|| "F7".into());
    let me_key = setting(game_root, "scripts/MapEditor.xml", |l| {
        let rest = l.trim().strip_prefix("<ActivationKey>")?;
        Some(rest.split('<').next()?.trim().to_string())
    })
    .unwrap_or_else(|| "F7".into());
    els_key.eq_ignore_ascii_case(&me_key).then_some(els_key)
}

/// The key RAGECOOP's menu and Menyoo's Spooner mode share, if they share
/// one (A145; default F9 for both).
pub fn ragecoop_menyoo_key(game_root: &Path) -> Option<String> {
    let rc_key = setting(
        game_root,
        "scripts/RageCoop/Data/RageCoop.Client.Settings.xml",
        |l| {
            let rest = l.trim().strip_prefix("<MenuKey>")?;
            Some(rest.split('<').next()?.trim().to_string())
        },
    )
    .unwrap_or_else(|| "F9".into());
    let menyoo_key = setting(game_root, "menyooStuff/menyooConfig.ini", |l| {
        let (k, v) = l.split_once('=')?;
        k.trim()
            .eq_ignore_ascii_case("SpoonerModeHotkey")
            .then(|| v.trim().to_string())
    })
    .and_then(|v| vk_name(&v))
    .unwrap_or_else(|| "F9".into());
    rc_key.eq_ignore_ascii_case(&menyoo_key).then_some(rc_key)
}

/// Key clashes between installed mods, for the Garage: (id, key).
pub fn installed_key_conflicts(game_root: &Path) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if game_root.join("ELSV2.asi").is_file()
        && game_root.join("scripts/MapEditor.dll").is_file()
        && let Some(k) = elsv2_mapeditor_key(game_root)
    {
        out.push(("conflict:key-elsv2-mapeditor", k));
    }
    if game_root
        .join("scripts/RageCoop/RageCoop.Client.dll")
        .is_file()
        && game_root.join("Menyoo.asi").is_file()
        && let Some(k) = ragecoop_menyoo_key(game_root)
    {
        out.push(("conflict:key-ragecoop-menyoo", k));
    }
    out
}

pub fn script_needs(
    mods: &[(&str, &Analysis)],
    deps: &[DepStatus],
    manifest: &Manifest,
    build: Option<u32>,
    game_root: &Path,
) -> Vec<ScriptNeed> {
    // Dependency id -> mods; SHVDN minimum; library name -> (min, mods).
    let mut dep_users: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut shvdn_min: Option<[u16; 4]> = None;
    let mut libs: BTreeMap<String, ([u16; 4], Vec<String>)> = BTreeMap::new();
    let mut batch_libs: BTreeMap<String, [u16; 4]> = BTreeMap::new();
    // A112: JulioNIB's `.ndll` scripts need NIBSHDotNet; a package that
    // brings its loader satisfies it for the whole batch.
    let mut nib_users: Vec<String> = Vec::new();
    let mut nib_in_batch = false;
    for (name, a) in mods {
        for c in a.claims.iter().filter(|c| c.blocker.is_none()) {
            let PartDetail::Oiv(p) = &c.detail else {
                continue;
            };
            let dests: Vec<String> = p
                .root_files
                .iter()
                .map(|f| f.dest.to_ascii_lowercase())
                .collect();
            if dests.iter().any(|d| d == NIB_LOADER) {
                nib_in_batch = true;
            } else if dests
                .iter()
                .any(|d| d.starts_with("scripts/") && d.ends_with(".ndll"))
                && !nib_users.contains(&(*name).to_string())
            {
                nib_users.push((*name).to_string());
            }
        }
    }
    for (name, a) in mods {
        for c in &a.claims {
            let PartDetail::Script(d) = &c.detail else {
                continue;
            };
            if c.blocker.is_some() {
                continue;
            }
            for need in &c.needs {
                let e = dep_users.entry(need.as_str()).or_default();
                if !e.contains(&(*name).to_string()) {
                    e.push((*name).to_string());
                }
            }
            if matches!(d.runtime, ScriptRuntime::Shvdn3 | ScriptRuntime::Shvdn2)
                && let Some(v) = &d.shvdn_version
            {
                let v = version_parts(v);
                shvdn_min = Some(shvdn_min.map_or(v, |m| m.max(v)));
            }
            if c.kind == PartKind::ScriptLibrary
                && let Some(a) = &d.assembly
            {
                let e = batch_libs.entry(a.name.to_ascii_lowercase()).or_default();
                *e = (*e).max(a.version);
            }
            for l in &d.libraries {
                let e = libs.entry(l.name.clone()).or_insert(([0; 4], Vec::new()));
                e.0 = e.0.max(l.version);
                if !e.1.contains(&(*name).to_string()) {
                    e.1.push((*name).to_string());
                }
            }
        }
    }

    let mut out = Vec::new();
    for id in ["scripthookv", "asi-loader", "shvdn"] {
        let Some(users) = dep_users.get(id) else {
            continue;
        };
        let Some(status) = deps.iter().find(|d| d.id == id) else {
            continue;
        };
        let mut state = match status.state {
            DepState::Installed | DepState::Outdated => NeedState::Ok,
            DepState::Missing => NeedState::Missing,
            DepState::Incompatible => NeedState::Incompatible,
            DepState::Unverified => NeedState::Unverified,
        };
        let mut needed = None;
        let mut present = status.installed_version.clone();
        if id == "shvdn"
            && let Some(min) = shvdn_min
        {
            needed = Some(v4(min));
            let installed = assembly_version(game_root, "ScriptHookVDotNet3.dll");
            if let Some(v) = installed {
                present = Some(v4(v));
                if v < min && state != NeedState::Incompatible {
                    state = NeedState::TooOld;
                }
            }
            let known = manifest
                .get("shvdn")
                .and_then(|d| d.for_build(build))
                .map(crate::deps::Release::version_parts);
            if known.is_none_or(|k| k < min)
                && matches!(state, NeedState::Missing | NeedState::TooOld)
            {
                state = NeedState::NoKnownRelease;
            }
        }
        out.push(ScriptNeed {
            id: id.into(),
            name: status.name.clone(),
            state,
            needed,
            present,
            mods: users.clone(),
            action: if state == NeedState::Ok {
                NeedAction::None
            } else {
                NeedAction::Dependencies
            },
        });
    }
    let nib_here = nib_in_batch || !nib_users.is_empty();
    if !nib_users.is_empty()
        && let Some(status) = deps.iter().find(|d| d.id == "nibshdotnet")
    {
        let state = if nib_in_batch {
            NeedState::InBatch
        } else {
            match status.state {
                DepState::Installed | DepState::Outdated => NeedState::Ok,
                DepState::Missing => NeedState::Missing,
                DepState::Incompatible => NeedState::Incompatible,
                DepState::Unverified => NeedState::Unverified,
            }
        };
        out.push(ScriptNeed {
            id: "nibshdotnet".into(),
            name: status.name.clone(),
            state,
            needed: None,
            present: status.installed_version.clone(),
            mods: nib_users,
            action: if matches!(state, NeedState::Ok | NeedState::InBatch) {
                NeedAction::None
            } else {
                NeedAction::AddArchive
            },
        });
    }
    // A130: ELS V2 in the game or in the batch runs ELS cars too.
    let batch_brings = |file: &str| {
        mods.iter().any(|(_, a)| {
            a.claims.iter().filter(|c| c.blocker.is_none()).any(|c| {
                matches!(&c.detail, PartDetail::Script(d)
                    if d.files.iter().any(|f| f.target.eq_ignore_ascii_case(file)))
            })
        })
    };
    let dep_on = |id: &str| {
        deps.iter().any(|d| {
            d.id == id
                && matches!(
                    d.state,
                    DepState::Installed | DepState::Outdated | DepState::Unverified
                )
        })
    };
    let elsv2_in_batch = batch_brings("elsv2.asi");
    let elsv2_here = elsv2_in_batch || dep_on("elsv2");
    // A122: plugins and callout packs need RAGE Plugin Hook / LSPDFR; a
    // package of the batch that brings them satisfies that.
    for (id, file) in [
        ("ragepluginhook", "ragepluginhook.exe"),
        ("els", "els.asi"),
        ("lspdfr", "plugins/lspd first response.dll"),
    ] {
        let mut users: Vec<String> = Vec::new();
        let mut in_batch = false;
        for (name, a) in mods {
            for c in a.claims.iter().filter(|c| c.blocker.is_none()) {
                let PartDetail::Script(d) = &c.detail else {
                    continue;
                };
                if d.files.iter().any(|f| f.target.eq_ignore_ascii_case(file)) {
                    in_batch = true;
                }
                if c.needs.iter().any(|n| n == id) && !users.contains(&(*name).to_string()) {
                    users.push((*name).to_string());
                }
            }
        }
        let Some(status) = deps.iter().find(|d| d.id == id) else {
            continue;
        };
        if users.is_empty() {
            continue;
        }
        let els_by_v2 = id == "els"
            && elsv2_here
            && !in_batch
            && !matches!(status.state, DepState::Installed | DepState::Outdated);
        if els_by_v2 {
            out.push(ScriptNeed {
                id: id.into(),
                name: "ELS V2 (Beta)".into(),
                state: if elsv2_in_batch {
                    NeedState::InBatch
                } else {
                    NeedState::Ok
                },
                needed: None,
                present: None,
                mods: users,
                action: NeedAction::None,
            });
            continue;
        }
        let state = if in_batch {
            NeedState::InBatch
        } else {
            match status.state {
                DepState::Installed | DepState::Outdated => NeedState::Ok,
                DepState::Missing => NeedState::Missing,
                DepState::Incompatible => NeedState::Incompatible,
                DepState::Unverified => NeedState::Unverified,
            }
        };
        out.push(ScriptNeed {
            id: id.into(),
            name: status.name.clone(),
            state,
            needed: None,
            present: status.installed_version.clone(),
            mods: users,
            action: if matches!(state, NeedState::Ok | NeedState::InBatch) {
                NeedAction::None
            } else {
                NeedAction::AddArchive
            },
        });
    }
    // A126: LSPDFR and NIBSHDotNet (JulioNIB) on together freeze the game
    // when going on duty. Said when the batch brings either of them.
    let on = |id: &str| {
        deps.iter().any(|d| {
            d.id == id
                && matches!(
                    d.state,
                    DepState::Installed | DepState::Outdated | DepState::Unverified
                )
        })
    };
    let lspdfr_in_batch = mods.iter().any(|(_, a)| {
        a.claims.iter().filter(|c| c.blocker.is_none()).any(|c| {
            matches!(&c.detail, PartDetail::Script(d)
                if d.files.iter().any(|f| f.target.eq_ignore_ascii_case("plugins/lspd first response.dll")))
        })
    });
    if (lspdfr_in_batch || nib_here)
        && (lspdfr_in_batch || on("lspdfr"))
        && (nib_here || on("nibshdotnet"))
    {
        out.push(ScriptNeed {
            id: "conflict:lspdfr-nib".into(),
            name: "LSPDFR".into(),
            state: NeedState::Conflict,
            needed: None,
            present: None,
            mods: Vec::new(),
            action: NeedAction::None,
        });
    }
    // A130: ELS and ELS V2 cannot run together; the old one is turned off
    // in the Garage (not deleted). Said when the batch brings either.
    let els_in_batch = batch_brings("els.asi");
    if (elsv2_in_batch || els_in_batch) && elsv2_here && (els_in_batch || dep_on("els")) {
        out.push(ScriptNeed {
            id: "conflict:els-elsv2".into(),
            name: "ELS V2 (Beta)".into(),
            state: NeedState::Conflict,
            needed: None,
            present: None,
            mods: Vec::new(),
            action: NeedAction::None,
        });
    }
    // A133: ELS V2's editor and Map Editor both open with F7 by default;
    // each reads its key from its own settings file (`ELSV2/ELSV2.ini`
    // `Editor =`, `scripts/MapEditor.xml` `<ActivationKey>`).
    // Said only when the batch brings one of the two (owner, 2026-12-20).
    let mapeditor_in_batch = batch_brings("scripts/mapeditor.dll");
    let mapeditor_here = mapeditor_in_batch || game_root.join("scripts/MapEditor.dll").is_file();
    if (elsv2_in_batch || mapeditor_in_batch)
        && elsv2_here
        && mapeditor_here
        && let Some(els_key) = elsv2_mapeditor_key(game_root)
    {
        out.push(ScriptNeed {
            id: "conflict:key-elsv2-mapeditor".into(),
            name: "ELS V2 (Beta)".into(),
            state: NeedState::Conflict,
            needed: None,
            present: Some(els_key),
            mods: Vec::new(),
            action: NeedAction::None,
        });
    }
    // A145: RAGECOOP-V's menu and Menyoo's Spooner mode both open with F9
    // by default (RAGECOOP `scripts/RageCoop/Data/RageCoop.Client.Settings.xml`
    // `<MenuKey>`; Menyoo `menyooStuff/menyooConfig.ini`
    // `SpoonerModeHotkey`, a Windows key code, 120 = F9; owner C1 test).
    let ragecoop = "scripts/ragecoop/ragecoop.client.dll";
    let ragecoop_here = batch_brings(ragecoop)
        || game_root
            .join("scripts/RageCoop/RageCoop.Client.dll")
            .is_file();
    let menyoo_here = batch_brings("menyoo.asi") || game_root.join("Menyoo.asi").is_file();
    if ragecoop_here
        && menyoo_here
        && (batch_brings(ragecoop) || batch_brings("menyoo.asi"))
        && let Some(rc_key) = ragecoop_menyoo_key(game_root)
    {
        out.push(ScriptNeed {
            id: "conflict:key-ragecoop-menyoo".into(),
            name: "RAGECOOP-V".into(),
            state: NeedState::Conflict,
            needed: None,
            present: Some(rc_key),
            mods: Vec::new(),
            action: NeedAction::None,
        });
    }
    for (lib, (min, users)) in libs {
        let in_batch = batch_libs.get(&lib.to_ascii_lowercase()).copied();
        let in_game = assembly_version(game_root, &format!("scripts/{lib}.dll"));
        let (state, present) = match (in_batch, in_game) {
            (Some(v), _) if v >= min => (NeedState::InBatch, Some(v)),
            (_, Some(v)) if v >= min => (NeedState::Ok, Some(v)),
            (Some(v), _) | (None, Some(v)) => (NeedState::TooOld, Some(v)),
            (None, None) => (NeedState::Missing, None),
        };
        out.push(ScriptNeed {
            id: format!("library:{lib}"),
            name: lib,
            state,
            needed: Some(v4(min)),
            present: present.map(v4),
            mods: users,
            action: if matches!(state, NeedState::Ok | NeedState::InBatch) {
                NeedAction::None
            } else {
                NeedAction::AddArchive
            },
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Handler, analyze};
    use crate::game::{FakeVersionReader, MemGameFs};
    use crate::handlers::script::ScriptHandler;
    use crate::modtree::ModTree;
    use crate::pe_facts::test_files::{dotnet, native};

    const LEMON: (&str, [u16; 4]) = ("LemonUI.SHVDN3", [2, 2, 0, 0]);

    fn put(root: &Path, rel: &str, data: &[u8]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, data).expect("write");
    }

    fn analysis(files: &[(&str, Vec<u8>)]) -> (tempfile::TempDir, Analysis) {
        let t = tempfile::tempdir().expect("tmp");
        for (rel, data) in files {
            put(t.path(), rel, data);
        }
        let tree = ModTree::from_dir("id", "mod", t.path()).expect("tree");
        let h = ScriptHandler::default();
        let a = analyze(&[&h as &dyn Handler], &tree);
        (t, a)
    }

    fn deps_for(game: &Path, files: &[&str]) -> Vec<DepStatus> {
        let mut fs = MemGameFs::new().with_file("GTA5.exe", b"x");
        for f in files {
            fs = fs.with_file(f, b"x");
        }
        let _ = game;
        crate::deps::statuses(
            &Manifest::embedded().expect("manifest"),
            &fs,
            &FakeVersionReader::default(),
            Some(3889),
            &Default::default(),
        )
    }

    fn need<'a>(n: &'a [ScriptNeed], id: &str) -> &'a ScriptNeed {
        n.iter()
            .find(|x| x.id == id)
            .unwrap_or_else(|| panic!("{id}"))
    }

    #[test]
    fn needs_are_checked_against_the_game_and_the_batch() {
        let menu = dotnet(
            ("Menu", [1, 0, 0, 0]),
            &[("ScriptHookVDotNet3", [3, 7, 0, 166]), LEMON],
        );
        let (_m, script) = analysis(&[("scripts/Menu.dll", menu)]);
        let (_l, lib) = analysis(&[(
            "SHVDN3/LemonUI.SHVDN3.dll",
            dotnet(LEMON, &[("ScriptHookVDotNet3", [3, 6, 0, 0])]),
        )]);
        let (_a, asi) = analysis(&[("Trainer.asi", native(&["ScriptHookV.dll"]))]);
        let game = tempfile::tempdir().expect("game");
        let manifest = Manifest::embedded().expect("manifest");

        // Nothing in the game: SHV and SHVDN missing, LemonUI missing.
        let deps = deps_for(game.path(), &[]);
        let n = script_needs(
            &[("Menu", &script), ("Trainer", &asi)],
            &deps,
            &manifest,
            Some(3889),
            game.path(),
        );
        assert_eq!(need(&n, "scripthookv").state, NeedState::Missing);
        assert_eq!(need(&n, "scripthookv").mods, ["Menu", "Trainer"]);
        let shvdn = need(&n, "shvdn");
        assert_eq!(
            (shvdn.state, shvdn.needed.as_deref()),
            (NeedState::Missing, Some("3.7.0.166"))
        );
        assert_eq!(shvdn.action, NeedAction::Dependencies);
        assert_eq!(shvdn.name, "ScriptHookVDotNet (oyun sürümüne uygun)");
        let lemon = need(&n, "library:LemonUI.SHVDN3");
        assert_eq!(
            (lemon.state, lemon.action),
            (NeedState::Missing, NeedAction::AddArchive)
        );

        // LemonUI dropped together with the script.
        let n = script_needs(
            &[("Menu", &script), ("LemonUI", &lib)],
            &deps,
            &manifest,
            Some(3889),
            game.path(),
        );
        assert_eq!(need(&n, "library:LemonUI.SHVDN3").state, NeedState::InBatch);

        // SHVDN in the game, but older than the script needs; an old LemonUI too.
        put(
            game.path(),
            "ScriptHookVDotNet3.dll",
            &dotnet(("ScriptHookVDotNet3", [3, 7, 0, 89]), &[]),
        );
        put(
            game.path(),
            "scripts/LemonUI.SHVDN3.dll",
            &dotnet(("LemonUI.SHVDN3", [2, 1, 0, 0]), &[]),
        );
        let deps = deps_for(
            game.path(),
            &["ScriptHookV.dll", "ScriptHookVDotNet-Loader.asi"],
        );
        let n = script_needs(
            &[("Menu", &script)],
            &deps,
            &manifest,
            Some(3889),
            game.path(),
        );
        let shvdn = need(&n, "shvdn");
        assert_eq!(
            (shvdn.state, shvdn.present.as_deref()),
            (NeedState::TooOld, Some("3.7.0.89"))
        );
        assert_eq!(need(&n, "library:LemonUI.SHVDN3").state, NeedState::TooOld);

        // Up to date.
        put(
            game.path(),
            "ScriptHookVDotNet3.dll",
            &dotnet(("ScriptHookVDotNet3", [3, 7, 0, 206]), &[]),
        );
        put(
            game.path(),
            "scripts/LemonUI.SHVDN3.dll",
            &dotnet(LEMON, &[]),
        );
        let n = script_needs(
            &[("Menu", &script)],
            &deps,
            &manifest,
            Some(3889),
            game.path(),
        );
        assert_eq!(need(&n, "shvdn").state, NeedState::Ok);
        assert_eq!(need(&n, "library:LemonUI.SHVDN3").state, NeedState::Ok);
    }

    #[test]
    fn a_script_newer_than_every_known_shvdn_is_said() {
        let menu = dotnet(
            ("Menu", [1, 0, 0, 0]),
            &[("ScriptHookVDotNet3", [3, 9, 0, 0])],
        );
        let (_m, script) = analysis(&[("scripts/Menu.dll", menu)]);
        let game = tempfile::tempdir().expect("game");
        let manifest = Manifest::embedded().expect("manifest");
        let deps = deps_for(game.path(), &[]);
        let n = script_needs(
            &[("Menu", &script)],
            &deps,
            &manifest,
            Some(3889),
            game.path(),
        );
        assert_eq!(need(&n, "shvdn").state, NeedState::NoKnownRelease);
    }

    /// A126: LSPDFR dropped while JulioNIB's NIBSHDotNet is in the game;
    /// nothing without it.
    #[test]
    fn lspdfr_and_julionib_together_are_said() {
        let t = tempfile::tempdir().expect("tmp");
        put(t.path(), "RAGEPluginHook.exe", b"x");
        put(t.path(), "plugins/LSPD First Response.dll", b"x");
        let tree = ModTree::from_dir("l", "LSPDFR", t.path()).expect("tree");
        let rage = crate::handlers::rage::RageHandler;
        let lspdfr = analyze(&[&rage as &dyn Handler], &tree);
        let game = tempfile::tempdir().expect("game");
        let manifest = Manifest::embedded().expect("manifest");
        let conflict = |mods: &[(&str, &Analysis)], files: &[&str]| {
            script_needs(
                mods,
                &deps_for(game.path(), files),
                &manifest,
                Some(3889),
                game.path(),
            )
            .iter()
            .any(|n| n.state == NeedState::Conflict)
        };
        assert!(conflict(
            &[("LSPDFR", &lspdfr)],
            &["NIBSHDotNet_loader.asi"]
        ));
        assert!(!conflict(&[("LSPDFR", &lspdfr)], &[]));
    }

    /// A130: an ELS car is fine with ELS V2 in place of ELS; ELS V2
    /// dropped next to the old ELS asks to turn the old one off.
    #[test]
    fn els_v2_runs_els_cars_and_meets_the_old_els() {
        let car = tempfile::tempdir().expect("car");
        put(
            car.path(),
            "ELS/sfpd.xml",
            b"<?xml version=\"1.0\"?><vcfroot Description=\"x\"/>",
        );
        let tree = ModTree::from_dir("c", "SFPD", car.path()).expect("tree");
        let rage = crate::handlers::rage::RageHandler;
        let sfpd = analyze(&[&rage as &dyn Handler], &tree);
        let game = tempfile::tempdir().expect("game");
        let manifest = Manifest::embedded().expect("manifest");
        let run = |mods: &[(&str, &Analysis)], files: &[&str]| {
            script_needs(
                mods,
                &deps_for(game.path(), files),
                &manifest,
                Some(3889),
                game.path(),
            )
        };
        let n = run(&[("SFPD", &sfpd)], &["ELSV2.asi"]);
        assert_eq!(need(&n, "els").state, NeedState::Ok);
        assert_eq!(need(&n, "els").name, "ELS V2 (Beta)");
        let n = run(&[("SFPD", &sfpd)], &[]);
        assert_eq!(need(&n, "els").state, NeedState::Missing);

        let (_v, elsv2) = analysis(&[("ELSV2.asi", native(&["ScriptHookV.dll"]))]);
        let conflict = |n: &[ScriptNeed]| n.iter().any(|x| x.id == "conflict:els-elsv2");
        assert!(conflict(&run(&[("ELS V2", &elsv2)], &["ELS.asi"])));
        assert!(!conflict(&run(&[("ELS V2", &elsv2)], &[])));
        assert!(!conflict(&run(
            &[("SFPD", &sfpd)],
            &["ELS.asi", "ELSV2.asi"]
        )));

        // A133: both open with F7 unless a settings file says otherwise.
        let key = |n: &[ScriptNeed]| {
            n.iter()
                .find(|x| x.id == "conflict:key-elsv2-mapeditor")
                .and_then(|x| x.present.clone())
        };
        std::fs::create_dir_all(game.path().join("scripts")).expect("dir");
        std::fs::write(game.path().join("scripts/MapEditor.dll"), b"MZ").expect("me");
        assert_eq!(key(&run(&[("ELS V2", &elsv2)], &[])).as_deref(), Some("F7"));
        // Both in the game, neither in the batch: the Garage's business.
        assert_eq!(key(&run(&[("SFPD", &sfpd)], &["ELSV2.asi"])), None);
        std::fs::create_dir_all(game.path().join("ELSV2")).expect("dir");
        std::fs::write(
            game.path().join("ELSV2/ELSV2.ini"),
            "[Keys]\n; Editor = F7\nEditor = F9\n",
        )
        .expect("ini");
        assert_eq!(key(&run(&[("ELS V2", &elsv2)], &[])), None);

        // A145: RAGECOOP and Menyoo's Spooner mode, F9 (key code 120).
        let (_r, rc) = analysis(&[
            (
                "RageCoop/RageCoop.Client.dll",
                dotnet(
                    ("RageCoop.Client", [1, 5, 4, 7]),
                    &[
                        ("ScriptHookVDotNet3", [3, 6, 0, 0]),
                        ("RageCoop.Core", [0, 1, 0, 0]),
                    ],
                ),
            ),
            (
                "RageCoop/RageCoop.Core.dll",
                dotnet(("RageCoop.Core", [0, 1, 0, 0]), &[]),
            ),
        ]);
        let rkey = |n: &[ScriptNeed]| {
            n.iter()
                .find(|x| x.id == "conflict:key-ragecoop-menyoo")
                .and_then(|x| x.present.clone())
        };
        assert_eq!(rkey(&run(&[("RAGECOOP", &rc)], &[])), None, "no Menyoo");
        std::fs::write(game.path().join("Menyoo.asi"), b"MZ").expect("menyoo");
        std::fs::create_dir_all(game.path().join("menyooStuff")).expect("dir");
        std::fs::write(
            game.path().join("menyooStuff/menyooConfig.ini"),
            "; Defaults: Keyboard=F9\nSpoonerModeHotkey = 120\n",
        )
        .expect("ini");
        assert_eq!(rkey(&run(&[("RAGECOOP", &rc)], &[])).as_deref(), Some("F9"));
        std::fs::create_dir_all(game.path().join("scripts/RageCoop/Data")).expect("dir");
        std::fs::write(
            game.path()
                .join("scripts/RageCoop/Data/RageCoop.Client.Settings.xml"),
            "<Settings>\n  <MenuKey>F10</MenuKey>\n</Settings>\n",
        )
        .expect("xml");
        assert_eq!(rkey(&run(&[("RAGECOOP", &rc)], &[])), None);
    }
}
