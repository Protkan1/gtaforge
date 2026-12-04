//! M2-final run by Claude (owner request 2026-11-30): B3, B4, C1, C2, C3,
//! D1, D2, E3, E4 through the same code the commands use, on a real game
//! folder. Ignored; run only on the test machine with the game closed:
//!
//! ```text
//! GTAFORGE_M2F_GAME=<GAME_DIR> GTAFORGE_M2F_STATE=<scratch app dir>
//! GTAFORGE_M2F_MATERIAL=<WORK_DIR>/m2-final GTAFORGE_M2F_RS4=<RS 4 archive>
//! cargo test -p gtaforge-desktop m2_final_auto -- --ignored --nocapture
//! ```
//!
//! The state folder holds a **copy** of the app's database, backups and
//! gameconfig cache; the app's own data is never written. Every change to the
//! game goes through the journal and is undone at the end, newest first; the
//! game folder must then be byte for byte what it was (checked).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gtaforge_core::game::{InstallSource, PeVersionReader, inspect};
use gtaforge_core::journal::Journal;
use gtaforge_core::mod_install;

use crate::AppState;
use crate::commands::{lock, set_limits_managed};
use crate::mods::{
    analyze_paths, answer, export_target_ok, install_batch, map_file, rollback_last_in,
    uninstall_many,
};

type Snapshot = BTreeMap<String, (u64, String)>;

/// Files GTAForge may touch: `lml/`, `scripts/`, root `.asi`/`.dll`/`.ini`.
fn snapshot(game: &Path) -> Snapshot {
    fn walk(root: &Path, dir: &Path, out: &mut Snapshot) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                let rel = rel_of(root, &p);
                out.insert(format!("{rel}/"), (0, String::new()));
                walk(root, &p, out);
            } else {
                add(root, &p, out);
            }
        }
    }
    fn rel_of(root: &Path, p: &Path) -> String {
        p.strip_prefix(root)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/")
    }
    fn add(root: &Path, p: &Path, out: &mut Snapshot) {
        let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let sha = gtaforge_core::hash::sha256_file(p).unwrap_or_default();
        out.insert(rel_of(root, p), (size, sha));
    }
    let mut out = Snapshot::new();
    walk(game, &game.join("lml"), &mut out);
    walk(game, &game.join("scripts"), &mut out);
    for e in std::fs::read_dir(game).expect("game").flatten() {
        let p = e.path();
        let ext = p
            .extension()
            .map(|x| x.to_string_lossy().to_ascii_lowercase());
        if p.is_file() && matches!(ext.as_deref(), Some("asi" | "dll" | "ini")) {
            add(game, &p, &mut out);
        }
    }
    out
}

fn env(k: &str) -> PathBuf {
    PathBuf::from(std::env::var(k).unwrap_or_else(|_| panic!("{k} not set")))
}

fn tx_ids(state: &AppState) -> Vec<(String, String, String)> {
    let db = lock(&state.db);
    Journal::new(&db, crate::commands::backups(&db, state))
        .transactions()
        .expect("tx")
}

fn installed_titles(state: &AppState) -> Vec<String> {
    mod_install::installed(&lock(&state.db))
        .expect("installed")
        .into_iter()
        .flat_map(|m| m.parts.into_iter().map(|p| p.title))
        .collect()
}

macro_rules! check {
    ($log:expr, $name:expr, $cond:expr, $($fmt:tt)*) => {{
        let ok = $cond;
        let line = format!("{} {}: {}", if ok { "PASS" } else { "FAIL" }, $name, format!($($fmt)*));
        println!("{line}");
        $log.push(line);
        assert!(ok, "{} failed", $name);
    }};
}

#[test]
#[ignore = "owner's machine only: writes to a real game folder (undone at the end)"]
fn m2_final_auto() {
    let game_root = env("GTAFORGE_M2F_GAME");
    let state_dir = env("GTAFORGE_M2F_STATE");
    let material = env("GTAFORGE_M2F_MATERIAL");
    let rs4 = env("GTAFORGE_M2F_RS4");
    let game = inspect(&game_root, &PeVersionReader, InstallSource::Manual).expect("game");
    let state = AppState::for_run(&state_dir, Some(game.clone()));
    let mut log: Vec<String> = Vec::new();

    let before = snapshot(&game_root);
    let txs_before: Vec<String> = tx_ids(&state).into_iter().map(|t| t.0).collect();
    let mods_before = mod_install::installed(&lock(&state.db))
        .expect("list")
        .len();
    println!(
        "start: {} files/folders watched, {mods_before} mods installed",
        before.len()
    );

    // The steps; whatever happens in them, the undo below runs.
    let steps = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let b3 = material
            .join("B3")
            .join("B3 Chiron two variants (gfvar01).zip");
        let c1 = material.join("C1").join("C1 Chiron with extras (gfmisc01)");
        let paths: Vec<String> = [&b3, &rs4, &c1]
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let r = analyze_paths(&state, paths.clone(), &[], &|_| {}).expect("analysis");
        let by_name = |r: &crate::mods::BatchReport, part: &str| {
            r.mods
                .iter()
                .find(|m| m.analysis.mod_name.contains(part))
                .cloned()
                .expect(part)
        };

        // B3: two equal variants -> a question; the answer makes it installable.
        let m3 = by_name(&r, "B3");
        let q = m3
            .analysis
            .claims
            .iter()
            .find_map(|c| c.question.clone())
            .expect("question");
        check!(
            log,
            "B3 question",
            q.code == "choose_variant" && q.options.len() == 2,
            "{} with {} options",
            q.code,
            q.options.len()
        );
        let pick = q
            .options
            .iter()
            .find(|o| o.id.contains("Version A"))
            .expect("A")
            .id
            .clone();
        let r = answer(
            &state,
            m3.analysis.mod_id.clone(),
            q.key.clone(),
            pick.clone(),
        )
        .expect("answer");
        let m3 = by_name(&r, "B3");
        check!(
            log,
            "B3 answered",
            m3.analysis.claims.iter().all(|c| c.question.is_none()),
            "variant {pick} chosen, no question left"
        );

        // B4: the LEGACY copy is chosen, the ENHANCED one is unused.
        let m4 = by_name(&r, "RS 4");
        let claim = &m4.analysis.claims[0];
        let enhanced_ignored = claim
            .ignored
            .iter()
            .any(|i| i.rel.starts_with("Enhanced/") && i.reason.code == "variant_enhanced");
        check!(
            log,
            "B4 legacy",
            claim.files.iter().all(|f| f.starts_with("Legacy/")) && enhanced_ignored,
            "files {:?}, Enhanced ignored",
            claim.files
        );

        // C1: the junk and the .asi are unrecognised, nothing of them installed by default.
        let mc = by_name(&r, "C1");
        check!(
            log,
            "C1 unclaimed",
            mc.analysis.unclaimed.contains(&"notes.bin".to_string())
                && mc
                    .analysis
                    .unclaimed
                    .contains(&"sample_plugin.asi".to_string()),
            "unclaimed {:?}",
            mc.analysis.unclaimed
        );

        // C2: the .asi to the game folder, the junk stays out.
        let r = map_file(
            &state,
            mc.analysis.mod_id.clone(),
            "sample_plugin.asi".into(),
            "root".into(),
        )
        .expect("map");
        check!(log, "C2 mapped", r.mapped == 1, "{} file mapped", r.mapped);
        // D1 (backend part): never into the game folder.
        let refused = export_target_ok(&state, &game_root.join("gtaforge-report.html"));
        let allowed = export_target_ok(&state, &state_dir.join("gtaforge-report.html"));
        check!(
            log,
            "D1 export target",
            refused.is_err() && allowed.is_ok(),
            "game folder refused, other folder allowed"
        );
        let json = serde_json::to_string(&r).expect("json");
        std::fs::write(state_dir.join("report-b3-b4-c1.json"), &json).expect("report");

        let out = install_batch(&state, &[], &|_| {}).expect("install");
        let asi = game_root.join("sample_plugin.asi");
        check!(
            log,
            "C2 install",
            asi.is_file()
                && std::fs::read(&asi).ok() == std::fs::read(c1.join("sample_plugin.asi")).ok()
                && !before.contains_key("sample_plugin.asi")
                && !snapshot(&game_root)
                    .keys()
                    .any(|k| k.ends_with("notes.bin")),
            "packs {:?}; .asi in the game folder, notes.bin nowhere",
            out.packs
        );
        let titles = installed_titles(&state);
        check!(
            log,
            "B3/B4/C1 installed",
            ["gfvar01", "avantcps", "gfmisc01"]
                .iter()
                .all(|t| titles.iter().any(|x| x == t)),
            "three new cars recorded"
        );
        // B3 again: the stored answer is used, no question.
        let again = analyze_paths(&state, vec![paths[0].clone()], &[], &|_| {}).expect("again");
        check!(
            log,
            "B3 not asked again",
            again.mods[0]
                .analysis
                .claims
                .iter()
                .all(|c| c.question.is_none()),
            "second drop has no question"
        );

        // C3: removing the mod removes the .asi too.
        let c1_id = mod_install::installed(&lock(&state.db))
            .expect("list")
            .into_iter()
            .find(|m| m.name.contains("C1"))
            .expect("C1 installed")
            .id;
        uninstall_many(&state, &game_root, &[c1_id], &|_| {}).expect("remove C1");
        check!(
            log,
            "C3 removed",
            !asi.exists() && !installed_titles(&state).iter().any(|t| t == "gfmisc01"),
            ".asi gone with the mod"
        );

        // D2: undo the last install -> only its (remaining) mods go.
        let n = rollback_last_in(&state, &|_| {}).expect("undo last");
        let after_d2 = mod_install::installed(&lock(&state.db))
            .expect("list")
            .len();
        check!(
            log,
            "D2 undo last",
            n == 2 && after_d2 == mods_before,
            "{n} mods removed, {after_d2} left (was {mods_before})"
        );

        // E3: management off -> GTAForge's gameconfig goes, the community one returns.
        let s = set_limits_managed(&state, false).expect("off");
        let community = game_root.join("lml/gameconfig/versions/3889/gameconfig.xml");
        let pinned = game
            .build
            .and_then(gtaforge_core::limits::for_build)
            .map(|l| l.gameconfig_sha256)
            .unwrap_or_default();
        check!(
            log,
            "E3 off",
            !s.managed
                && s.installed.is_none()
                && !game_root.join("lml/gtaforge_gameconfig").exists()
                && gtaforge_core::hash::sha256_file(&community)
                    .is_ok_and(|h| h.eq_ignore_ascii_case(&pinned)),
            "community gameconfig back with the pinned hash"
        );
        // E4: on again -> ours back (cars are installed), community disabled.
        let s = set_limits_managed(&state, true).expect("on");
        check!(
            log,
            "E4 on",
            s.managed
                && s.installed
                    .as_ref()
                    .is_some_and(|i| i.chandlingobject >= 3000)
                && game_root
                    .join("lml/gtaforge_gameconfig/install.xml")
                    .is_file()
                && !game_root.join("lml/gameconfig").exists(),
            "chandlingobject {:?}",
            s.installed.map(|i| i.chandlingobject)
        );
    }));

    // Undo every transaction of this run, newest first.
    let mine: Vec<(String, String, String)> = tx_ids(&state)
        .into_iter()
        .filter(|t| !txs_before.contains(&t.0) && t.2 == "committed" && t.1 != "revert")
        .collect();
    for (id, kind, _) in mine.iter().rev() {
        revert(&state, id).unwrap_or_else(|e| panic!("revert {kind} {id}: {e}"));
    }
    let after = snapshot(&game_root);
    let diff: Vec<&String> = before
        .keys()
        .chain(after.keys())
        .filter(|k| before.get(*k) != after.get(*k))
        .collect();
    check!(
        log,
        "game folder restored",
        diff.is_empty(),
        "{} transactions undone; differences: {:?}",
        mine.len(),
        diff
    );
    std::fs::write(state_dir.join("m2-final-auto.txt"), log.join("\n")).expect("log");
    if let Err(e) = steps {
        std::panic::resume_unwind(e);
    }
}

/// Undoes one transaction with a journal over the state's database.
fn revert(state: &AppState, id: &str) -> Result<String, gtaforge_core::journal::JournalError> {
    let db = lock(&state.db);
    Journal::new(&db, crate::commands::backups(&db, state)).revert(id, false)
}

/// M3 rehearsal (Claude, before the owner's test): the four script archives
/// and Menyoo on a copy of the game that already has a Menyoo installed by
/// hand. `GTAFORGE_M3_GAME=<copy of the game> GTAFORGE_M3_STATE=<empty
/// folder> GTAFORGE_M3_DOWNLOADS=<DOWNLOADS_DIR> cargo test -p
/// gtaforge-desktop m3_scripts_auto -- --ignored --nocapture`
#[test]
#[ignore = "owner's machine only: needs the real archives and a game copy"]
fn m3_scripts_auto() {
    let game_root = env("GTAFORGE_M3_GAME");
    let state_dir = env("GTAFORGE_M3_STATE");
    let dl = env("GTAFORGE_M3_DOWNLOADS");
    let game = inspect(&game_root, &PeVersionReader, InstallSource::Manual).expect("game");
    let state = AppState::for_run(&state_dir, Some(game));
    let mut log: Vec<String> = Vec::new();
    let before = snapshot(&game_root);
    let menyoo_before = std::fs::read(game_root.join("Menyoo.asi")).expect("hand-installed Menyoo");
    let paths: Vec<String> = [
        "0cf657-TrainerV.rar",
        "b5c98a-SimplePoliceMenu [v2.0].rar",
        "65ad47-MPMenu 3.1.1.zip",
        "937e7f-LemonUI.zip",
        "6f8580-MenyooSP.zip",
    ]
    .iter()
    .map(|f| dl.join(f).to_string_lossy().into_owned())
    .collect();
    let r = analyze_paths(&state, paths, &[], &|_| {}).expect("analysis");
    for n in &r.script_needs {
        println!(
            "need {} {:?} needed {:?} present {:?}",
            n.id, n.state, n.needed, n.present
        );
    }
    let menyoo = r
        .mods
        .iter()
        .find(|m| m.analysis.mod_name.contains("Menyoo"))
        .expect("menyoo");
    let q = menyoo.analysis.claims[0]
        .question
        .clone()
        .expect("question");
    check!(
        log,
        "M3 Menyoo asked",
        q.code == "foreign_files",
        "key {}",
        q.key
    );
    let r = answer(&state, menyoo.analysis.mod_id.clone(), q.key, "keep".into()).expect("keep");
    check!(
        log,
        "M3 installable",
        r.installable_scripts == 4,
        "{} script parts",
        r.installable_scripts
    );
    install_batch(&state, &[], &|_| {}).expect("install");
    let want = [
        "TrainerV.asi",
        "trainerv.ini",
        "scripts/SimplePoliceMenu.dll",
        "scripts/SimplePoliceMenu.ini",
        "scripts/MPMenu_Legacy.dll",
        "scripts/MPMenu.ini",
        "scripts/LemonUI.SHVDN3.dll",
    ];
    check!(
        log,
        "M3 files",
        want.iter().all(|f| game_root.join(f).is_file())
            && std::fs::read(game_root.join("Menyoo.asi")).ok().as_deref()
                == Some(&menyoo_before[..]),
        "{want:?} written; the hand-installed Menyoo.asi untouched"
    );
    let ids: BTreeMap<String, String> = mod_install::installed(&lock(&state.db))
        .expect("list")
        .into_iter()
        .map(|m| (m.name, m.id))
        .collect();
    let id = |part: &str| {
        ids.iter()
            .find(|(n, _)| n.contains(part))
            .map(|(_, i)| i.clone())
            .expect(part)
    };
    // M3.5: disable takes the files out, enable brings them back.
    crate::mods::disable_mod(&state, &id("SimplePolice"), &|_| {}).expect("disable");
    let gone = !game_root.join("scripts/SimplePoliceMenu.dll").exists();
    crate::mods::enable_mod(&state, &id("SimplePolice"), &|_| {}).expect("enable");
    check!(
        log,
        "M3.5 disable / enable",
        gone && game_root.join("scripts/SimplePoliceMenu.dll").is_file(),
        "Police Menu out of the game while disabled, back after enable"
    );
    uninstall_many(&state, &game_root, &[id("LemonUI")], &|_| {}).expect("remove lemon");
    check!(
        log,
        "M3 library kept",
        game_root.join("scripts/LemonUI.SHVDN3.dll").is_file(),
        "two scripts still use LemonUI"
    );
    let lemon = id("LemonUI");
    let rest: Vec<String> = ids.values().filter(|i| **i != lemon).cloned().collect();
    uninstall_many(&state, &game_root, &rest, &|_| {}).expect("remove rest");
    let after = snapshot(&game_root);
    let diff: Vec<&String> = before
        .keys()
        .chain(after.keys())
        .filter(|k| before.get(*k) != after.get(*k))
        // GTAForge leaves an empty `scripts` folder (top-level areas stay).
        .filter(|k| k.as_str() != "scripts/")
        .collect();
    check!(log, "M3 removed", diff.is_empty(), "differences: {diff:?}");
    std::fs::write(state_dir.join("m3-auto.txt"), log.join("\n")).expect("log");
}

/// M4 rehearsal (owner request 2026-12-01) with the owner's four real map
/// archives on a small game copy (GTA5.exe, Script Hook V, Menyoo with its
/// `menyooStuff`, the game's DLC pack folder names):
///
/// ```text
/// GTAFORGE_M4_GAME=<game copy> GTAFORGE_M4_STATE=<scratch app dir>
/// GTAFORGE_M4_DOWNLOADS=<WORK_DIR>/m4
/// cargo test -p gtaforge-desktop m4_maps_auto -- --ignored --nocapture
/// ```
#[test]
#[ignore = "owner's machine only: needs the real archives and a game copy"]
fn m4_maps_auto() {
    use gtaforge_core::engine::{PartDetail, PartKind};
    let game_root = env("GTAFORGE_M4_GAME");
    let state_dir = env("GTAFORGE_M4_STATE");
    let dl = env("GTAFORGE_M4_DOWNLOADS");
    let game = inspect(&game_root, &PeVersionReader, InstallSource::Manual).expect("game");
    let state = AppState::for_run(&state_dir, Some(game));
    let mut log: Vec<String> = Vec::new();
    let before = snapshot(&game_root);
    let paths: Vec<String> = [
        "559177-New Families Hood (YMAP & Enterable Script).rar",
        "616d61-Burgershot.rar",
        "d3b7bd-CHALET.rar",
        "ff389f-Interlagos_Release.zip",
    ]
    .iter()
    .map(|f| dl.join(f).to_string_lossy().into_owned())
    .collect();
    let t0 = std::time::Instant::now();
    let r = analyze_paths(&state, paths, &[], &|_| {}).expect("analysis");
    let kinds = |part: &str| -> Vec<PartKind> {
        r.mods
            .iter()
            .find(|m| m.analysis.mod_name.contains(part))
            .expect(part)
            .analysis
            .claims
            .iter()
            .map(|c| c.kind)
            .collect()
    };
    let unclaimed: Vec<&String> = r.mods.iter().flat_map(|m| &m.analysis.unclaimed).collect();
    check!(
        log,
        "M4 analysis",
        kinds("New Families").contains(&PartKind::ScriptDotNet)
            && kinds("New Families").contains(&PartKind::MapAddon)
            && kinds("Burgershot") == [PartKind::MapAddon]
            && kinds("CHALET").contains(&PartKind::MenyooPlacement)
            && kinds("CHALET").contains(&PartKind::MapAddon)
            && kinds("Interlagos") == [PartKind::MapAddon]
            && unclaimed.is_empty(),
        "4 archives in {:.1}s: script + map, map, Menyoo + map, OIV map; unrecognised files: {}",
        t0.elapsed().as_secs_f64(),
        unclaimed.len()
    );
    let loc = |part: &str| {
        r.mods
            .iter()
            .find(|m| m.analysis.mod_name.contains(part))
            .and_then(|m| m.location.clone())
            .map(|l| (l.source, l.at.x.round() as i64, l.at.y.round() as i64))
    };
    let nfh_settings: Vec<(String, Option<String>)> = r
        .mods
        .iter()
        .find(|m| m.analysis.mod_name.contains("New Families"))
        .map(|m| {
            m.settings
                .iter()
                .map(|s| (s.fact.key.clone(), s.current.clone()))
                .collect()
        })
        .unwrap_or_default();
    check!(
        log,
        "M4 location and settings",
        loc("New Families") == Some(("facts", -283, -1635))
            && loc("CHALET") == Some(("menyoo", -636, 5099))
            && loc("Interlagos") == Some(("readme", -5984, 1605))
            && loc("Burgershot") == Some(("facts", -1179, -892))
            && nfh_settings
                == vec![
                    ("EnableDoorBlips".to_string(), Some("false".to_string())),
                    ("EnableDoorMarkers".to_string(), Some("false".to_string())),
                ],
        "New Families Hood {:?} (owner data), Chalet {:?} (Menyoo file), Interlagos {:?} (readme), Burgershot {:?} (owner data); settings {:?}",
        loc("New Families"),
        loc("CHALET"),
        loc("Interlagos"),
        loc("Burgershot"),
        nfh_settings
    );
    let known = r
        .mods
        .iter()
        .find(|m| m.analysis.mod_name.contains("Interlagos"))
        .and_then(|m| m.compat.as_ref())
        .map(|c| (c.label, c.default_install));
    check!(
        log,
        "M4 Interlagos known issue",
        known == Some((gtaforge_core::compat::CompatLabel::KnownIssue, false)),
        "label {known:?} (data/known-issues.json, keyed by its .ymap)"
    );
    let chalet = r
        .mods
        .iter()
        .find(|m| m.analysis.mod_name.contains("CHALET"))
        .expect("chalet");
    let map = chalet
        .analysis
        .claims
        .iter()
        .find(|c| c.kind == PartKind::MapAddon)
        .expect("map");
    let q = map.question.clone().expect("variant question");
    let elvee = q
        .options
        .iter()
        .find(|o| o.id.contains("ELVEE"))
        .expect("ELVEE")
        .id
        .clone();
    check!(
        log,
        "M4 Chalet variants",
        q.code == "choose_variant" && q.options.len() == 2,
        "asks between {:?}; ELVEE chosen for the run",
        q.options.iter().map(|o| o.id.as_str()).collect::<Vec<_>>()
    );
    let r = answer(&state, chalet.analysis.mod_id.clone(), q.key, elvee).expect("answer");
    check!(
        log,
        "M4 installable",
        r.installable_maps == 5 && r.installable_scripts == 1,
        "{} map parts, {} script",
        r.installable_maps,
        r.installable_scripts
    );
    let t1 = std::time::Instant::now();
    install_batch(&state, &[], &|_| {}).expect("install");
    let secs = t1.elapsed().as_secs_f64();
    let lml = game_root.join("lml");
    let want = [
        "lml/gtaforge_newfamilieshood/dlc.rpf",
        "lml/gtaforge_burgershot/dlc.rpf",
        "lml/gtaforge_chalet2/dlc.rpf",
        "lml/gtaforge_interlagos/dlc.rpf",
        "menyooStuff/Spooner/chalet.xml",
        "scripts/NewFamiliesHoodEnterableDoors.dll",
        "scripts/NewFamiliesHoodEnterableDoors/Settings.ini",
    ];
    check!(
        log,
        "M4 files",
        want.iter().all(|f| game_root.join(f).is_file()),
        "{want:?} in {secs:.1}s"
    );
    // Ready packs are installed byte for byte.
    let store_of = |part: &str, pack: &str| -> Vec<u8> {
        let m = r
            .mods
            .iter()
            .find(|m| m.analysis.mod_name.contains(part))
            .expect(part);
        let c = m
            .analysis
            .claims
            .iter()
            .find(|c| c.kind == PartKind::MapAddon)
            .expect("map");
        let (_, store) = mod_install::store_of(&lock(&state.db), &m.analysis.mod_id)
            .expect("db")
            .expect("store");
        let rel = c.files.first().expect("pack").clone();
        let _ = pack;
        std::fs::read(store.join(rel)).expect("stored pack")
    };
    let same = |part: &str, pack: &str| {
        std::fs::read(lml.join(format!("gtaforge_{pack}/dlc.rpf"))).expect("installed")
            == store_of(part, pack)
    };
    check!(
        log,
        "M4 packs as shipped",
        same("New Families", "newfamilieshood") && same("Burgershot", "burgershot"),
        "New Families Hood and Burgershot byte for byte"
    );
    // The Interlagos pack built from the OIV package.
    let mut a = gtaforge_core::rpf::Archive::open(
        std::fs::File::open(lml.join("gtaforge_interlagos/dlc.rpf")).expect("open"),
    )
    .expect("rpf");
    let mut files = BTreeMap::new();
    gtaforge_core::vehicle_pack::read_tree(&mut a, "", &mut files).expect("tree");
    let inner = files
        .keys()
        .filter(|k| k.starts_with("x64/levels/gta5/interlagos.rpf/"))
        .count();
    let interlagos = r
        .mods
        .iter()
        .find(|m| m.analysis.mod_name.contains("Interlagos"))
        .expect("interlagos");
    let (entries, src_ybn) = match &interlagos.analysis.claims[0].detail {
        PartDetail::Map(d) => (
            d.build.len(),
            d.build.iter().filter(|b| b.path.ends_with(".ybn")).count(),
        ),
        _ => (0, 0),
    };
    let built_ybn = files.keys().filter(|k| k.ends_with(".ybn")).count();
    check!(
        log,
        "M4 Interlagos built",
        files.contains_key("setup2.xml")
            && files.contains_key("content.xml")
            && files.contains_key("common/data/interlagos_gtxd.meta")
            && inner + 3 == entries
            && built_ybn == src_ybn
            && src_ybn > 0,
        "{} files in interlagos.rpf + setup2, content, gtxd = {} OIV entries; collision files {} of {}",
        inner,
        entries,
        built_ybn,
        src_ybn
    );
    let ids: BTreeMap<String, String> = mod_install::installed(&lock(&state.db))
        .expect("list")
        .into_iter()
        .map(|m| (m.name, m.id))
        .collect();
    let id = |part: &str| {
        ids.iter()
            .find(|(n, _)| n.contains(part))
            .map(|(_, i)| i.clone())
            .expect(part)
    };
    crate::mods::disable_mod(&state, &id("CHALET"), &|_| {}).expect("disable");
    let gone = !lml.join("gtaforge_chalet2").exists()
        && !game_root.join("menyooStuff/Spooner/chalet.xml").exists();
    crate::mods::enable_mod(&state, &id("CHALET"), &|_| {}).expect("enable");
    check!(
        log,
        "M4 disable / enable",
        gone && lml.join("gtaforge_chalet2/dlc.rpf").is_file()
            && game_root.join("menyooStuff/Spooner/chalet.xml").is_file(),
        "Chalet pack and its Menyoo file out while disabled, back after enable"
    );
    // One click: the suggested value through the journal, and back.
    let ini_path = game_root.join("scripts/NewFamiliesHoodEnterableDoors/Settings.ini");
    let file = "scripts/NewFamiliesHoodEnterableDoors/Settings.ini";
    crate::mods::set_setting(&state, &id("New Families"), file, "EnableDoorMarkers", true)
        .expect("apply");
    let on = std::fs::read_to_string(&ini_path).unwrap_or_default();
    crate::mods::set_setting(
        &state,
        &id("New Families"),
        file,
        "EnableDoorMarkers",
        false,
    )
    .expect("back");
    let off = std::fs::read_to_string(&ini_path).unwrap_or_default();
    check!(
        log,
        "M4 setting by one click",
        on.contains("EnableDoorMarkers=true") && off.contains("EnableDoorMarkers=false"),
        "EnableDoorMarkers=true after apply, false after going back (journal)"
    );
    // The owner's own change to the script's Settings.ini survives a
    // disable / enable (M4 close).
    let ini = game_root.join("scripts/NewFamiliesHoodEnterableDoors/Settings.ini");
    let edited = std::fs::read_to_string(&ini)
        .expect("ini")
        .replace("EnableDoorBlips=false", "EnableDoorBlips=true");
    std::fs::write(&ini, &edited).expect("edit");
    crate::mods::disable_mod(&state, &id("New Families"), &|_| {}).expect("disable");
    let gone = !ini.exists();
    crate::mods::enable_mod(&state, &id("New Families"), &|_| {}).expect("enable");
    let back = std::fs::read_to_string(&ini).unwrap_or_default();
    check!(
        log,
        "M4 own settings kept",
        gone && back.contains("EnableDoorBlips=true") && back.contains("EnableDoorMarkers=false"),
        "Settings.ini out while disabled; after enable the user's EnableDoorBlips=true is back, other keys as shipped"
    );
    let all: Vec<String> = ids.values().cloned().collect();
    uninstall_many(&state, &game_root, &all, &|_| {}).expect("remove all");
    let after = snapshot(&game_root);
    let diff: Vec<&String> = before
        .keys()
        .chain(after.keys())
        .filter(|k| before.get(*k) != after.get(*k))
        .filter(|k| k.as_str() != "scripts/")
        .collect();
    check!(log, "M4 removed", diff.is_empty(), "differences: {diff:?}");
    std::fs::write(state_dir.join("m4-auto.txt"), log.join("\n")).expect("log");
}

/// M4 last owner set (2026-12-01): Working Burger Shot (needs the
/// Burgershot interior, NativeUI, irrKlang), Map Editor and a Map Editor map,
/// on the M4 game copy (same variables as `m4_maps_auto`).
#[test]
#[ignore = "owner's machine only: needs the real archives and a game copy"]
fn m4_editor_auto() {
    use gtaforge_core::engine::{PartDetail, PartKind};
    let game_root = env("GTAFORGE_M4_GAME");
    let state_dir = env("GTAFORGE_M4_STATE");
    let dl = env("GTAFORGE_M4_DOWNLOADS");
    let game = inspect(&game_root, &PeVersionReader, InstallSource::Manual).expect("game");
    let state = AppState::for_run(&state_dir, Some(game));
    let mut log: Vec<String> = Vec::new();
    let before = snapshot(&game_root);
    let paths: Vec<String> = [
        "616d61-Burgershot.rar",
        "b983e5-MapEditor.zip",
        "4aa684-Highway outpost.zip",
        "b33185-WorkingBurgerShot2.0.zip",
        "Release.zip",
    ]
    .iter()
    .map(|f| dl.join(f).to_string_lossy().into_owned())
    .collect();
    let r = analyze_paths(&state, paths, &[], &|_| {}).expect("analysis");
    for n in &r.script_needs {
        println!(
            "need {} {:?} needed {:?} present {:?} mods {:?}",
            n.id, n.state, n.needed, n.present, n.mods
        );
    }
    let m = |part: &str| {
        r.mods
            .iter()
            .find(|m| m.analysis.mod_name.contains(part))
            .expect(part)
    };
    let targets = |part: &str| -> Vec<String> {
        m(part)
            .analysis
            .claims
            .iter()
            .filter_map(|c| match &c.detail {
                PartDetail::Script(sd) => Some(sd.files.iter().map(|f| f.target.clone())),
                _ => None,
            })
            .flatten()
            .collect()
    };
    let wbs = targets("WorkingBurgerShot");
    let editor = targets("MapEditor");
    check!(
        log,
        "M4E folders kept",
        wbs.iter()
            .any(|t| t == "scripts/WorkingBurgerShot/Audio/FFD2/FFD2_THANKS_01.wav")
            && wbs
                .iter()
                .any(|t| t == "scripts/WorkingBurgerShot/Settings.ini")
            && wbs
                .iter()
                .any(|t| t == "scripts/WorkingBurgerShot/Textures/shopui_title_burgershot.png")
            && editor.iter().any(|t| t == "scripts/MapEditor/American.xml")
            && editor
                .iter()
                .any(|t| t == "scripts/MapEditor/crosshair_blue.png"),
        "Working Burger Shot audio, settings and the texture its code draws under scripts/WorkingBurgerShot/, Map Editor languages and crosshairs under scripts/MapEditor/"
    );
    let mapped = |part: &str| m(part).mapped.clone();
    let wbs_mapped = mapped("WorkingBurgerShot");
    let editor_mapped = mapped("MapEditor");
    let to = |map: &BTreeMap<String, String>, name: &str| {
        map.iter()
            .find(|(k, _)| k.ends_with(name))
            .map(|(_, v)| v.clone())
    };
    check!(
        log,
        "M4E author placements",
        to(&wbs_mapped, "ikpMP3.dll").as_deref() == Some("root")
            && to(&wbs_mapped, "ikpFlac.dll").as_deref() == Some("scripts")
            && to(&wbs_mapped, "irrKlang.NET4.dll").as_deref() == Some("scripts")
            && to(&editor_mapped, "ClearScript.dll").as_deref() == Some("scripts")
            && editor.iter().any(|t| t == "scripts/ObjectList.ini"),
        "Working Burger Shot {wbs_mapped:?}; Map Editor {editor_mapped:?}, the lists from the paths in its code"
    );
    let unclaimed: Vec<&String> = r
        .mods
        .iter()
        .flat_map(|m| {
            m.analysis
                .unclaimed
                .iter()
                .filter(|u| !m.mapped.contains_key(*u))
        })
        .collect();
    let outpost = m("Highway outpost");
    let oc = &outpost.analysis.claims[0];
    check!(
        log,
        "M4E Map Editor map",
        oc.kind == PartKind::MapEditorPlacement
            && oc.blocker.is_none()
            && outpost
                .location
                .as_ref()
                .is_some_and(|l| l.source == "mapEditor" && (l.at.x + 1845.5).abs() < 0.1),
        "into scripts/AutoloadMaps, Map Editor in the batch; location {:?}; left unrecognised (no place known): {unclaimed:?}",
        outpost.location
    );
    let label = |part: &str| {
        m(part)
            .compat
            .as_ref()
            .map(|c| (c.label, c.default_install))
    };
    let known = Some((gtaforge_core::compat::CompatLabel::KnownIssue, false));
    check!(
        log,
        "M4E known issues (A42)",
        label("MapEditor") == known && label("WorkingBurgerShot") == known,
        "Map Editor {:?}, Working Burger Shot {:?}: known issue, unticked",
        label("MapEditor"),
        label("WorkingBurgerShot")
    );
    let nativeui = r
        .mods
        .iter()
        .find(|m| m.analysis.mod_name == "Release.zip")
        .expect("Release.zip");
    let older_note = m("MapEditor")
        .analysis
        .claims
        .iter()
        .flat_map(|c| &c.infos)
        .find(|n| n.code == "library_newer_in_batch")
        .map(|n| n.args.clone());
    check!(
        log,
        "M4E NativeUI newest",
        nativeui.display_name.as_deref() == Some("NativeUI")
            && older_note
                .as_ref()
                .is_some_and(|a| a[1] == "1.0.0.0" && a[2] == "1.9.0.0"),
        "Release.zip shown as {:?}; Map Editor's copy: {older_note:?}",
        nativeui.display_name
    );
    install_batch(&state, &[], &|_| {}).expect("install");
    let want = [
        "ikpMP3.dll",
        "scripts/ikpFlac.dll",
        "scripts/irrKlang.NET4.dll",
        "scripts/WorkingBurgerShot.dll",
        "scripts/WorkingBurgerShot/Settings.ini",
        "scripts/WorkingBurgerShot/Audio/FFD2/FFD2_THANKS_01.wav",
        "scripts/WorkingBurgerShot/Textures/shopui_title_burgershot.png",
        "scripts/MapEditor.dll",
        "scripts/ClearScript.dll",
        "scripts/ObjectList.ini",
        "scripts/MapEditor/American.xml",
        "scripts/MapEditor/crosshair.png",
        "scripts/NativeUI.dll",
        "scripts/AutoloadMaps/Highway outpost.xml",
        "lml/gtaforge_burgershot/dlc.rpf",
    ];
    let missing: Vec<&&str> = want
        .iter()
        .filter(|f| !game_root.join(f).is_file())
        .collect();
    let ui = gtaforge_core::mod_install::assembly_version(&game_root.join("scripts/NativeUI.dll"));
    check!(
        log,
        "M4E NativeUI 1.9 installed",
        ui == Some([1, 9, 0, 0]),
        "scripts/NativeUI.dll {ui:?}"
    );
    check!(log, "M4E files", missing.is_empty(), "missing: {missing:?}");
    let ids: Vec<String> = mod_install::installed(&lock(&state.db))
        .expect("list")
        .into_iter()
        .map(|m| m.id)
        .collect();
    uninstall_many(&state, &game_root, &ids, &|_| {}).expect("remove all");
    let after = snapshot(&game_root);
    let diff: Vec<&String> = before
        .keys()
        .chain(after.keys())
        .filter(|k| before.get(*k) != after.get(*k))
        .filter(|k| k.as_str() != "scripts/")
        .collect();
    check!(log, "M4E removed", diff.is_empty(), "differences: {diff:?}");
    std::fs::write(state_dir.join("m4e-auto.txt"), log.join("\n")).expect("log");
}

/// M4.5a technical tests (owner request 2026-12-04): L3–L9 on a small game
/// copy with a store on the same disk, through the same code the commands
/// use. `<work>` holds `big/big.part1..3.rar` (random data plus an add-on
/// map pack) and `bomb/bomb.rar`, `bomb/bomb.zip` (a 3 GiB file of zeros):
///
/// ```text
/// GTAFORGE_M45_GAME=<game copy> GTAFORGE_M45_STATE=<scratch app dir>
/// GTAFORGE_M45_WORK=<WORK_DIR>/m45
/// cargo test -p gtaforge-desktop m45a_auto -- --ignored --nocapture
/// ```
#[test]
#[ignore = "owner's machine only: needs the generated archives and a game copy"]
fn m45a_auto() {
    use gtaforge_core::db::keys;
    use std::sync::Mutex;
    let game_root = env("GTAFORGE_M45_GAME");
    let state_dir = env("GTAFORGE_M45_STATE");
    let work = env("GTAFORGE_M45_WORK");
    let game = inspect(&game_root, &PeVersionReader, InstallSource::Manual).expect("game");
    let state = AppState::for_run(&state_dir, Some(game));
    let mut log: Vec<String> = Vec::new();
    let before = snapshot(&game_root);
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let big = work.join("big");
    let part = |n: u32| big.join(format!("big.part{n}.rar"));

    // L3: any part stands for the set; it is large and needs confirmation.
    let c = crate::mods::precheck(&state, vec![s(&part(2))]);
    let item = &c.items[0];
    check!(
        log,
        "L3 precheck",
        c.items.len() == 1
            && item.parts == 3
            && item.needs_confirm
            && item.path.to_lowercase().ends_with("big.part1.rar")
            && item.code.is_none()
            && c.enough_space
            && c.same_disk_suggestion.is_none(),
        "dropped part 2 -> {} ({} parts), {:.2} GiB unpacked, confirm {}, store {} free {:.0} GiB, same-disk suggestion {:?}",
        item.name,
        item.parts,
        item.unpacked as f64 / f64::from(1 << 30),
        item.needs_confirm,
        c.store_dir,
        c.store_free.unwrap_or(0) as f64 / f64::from(1 << 30),
        c.same_disk_suggestion
    );

    // L4: a set with a part missing (hard links, nothing copied).
    let cut = work.join("cut");
    let _ = std::fs::remove_dir_all(&cut);
    std::fs::create_dir_all(&cut).expect("cut dir");
    for n in [1, 3] {
        std::fs::hard_link(part(n), cut.join(format!("big.part{n}.rar"))).expect("link");
    }
    let c = crate::mods::precheck(&state, vec![s(&cut.join("big.part1.rar"))]);
    let item = &c.items[0];
    check!(
        log,
        "L4 middle part missing",
        item.code.as_deref() == Some("E_INTAKE_MISSING_PART")
            && item
                .message
                .as_deref()
                .unwrap_or("")
                .contains("big.part2.rar"),
        "{:?}: {:?}",
        item.code,
        item.message
    );
    std::fs::remove_file(cut.join("big.part3.rar")).expect("rm");
    std::fs::hard_link(part(2), cut.join("big.part2.rar")).expect("link");
    let r = analyze_paths(
        &state,
        vec![s(&cut.join("big.part1.rar"))],
        &[s(&cut.join("big.part1.rar"))],
        &|_| {},
    )
    .expect("analysis");
    let f = r.failures.first();
    check!(
        log,
        "L4 last part missing",
        r.mods.is_empty() && f.is_some_and(|f| f.code == "E_INTAKE_MISSING_PART"),
        "{:?}",
        f.map(|f| (&f.code, &f.message))
    );
    let _ = std::fs::remove_dir_all(&cut);

    // L8: with the store on another disk the game's disk is offered.
    let other = std::env::temp_dir().join("gtaforge-m45-store");
    lock(&state.db)
        .set_meta(keys::STORE_DIR, &s(&other))
        .expect("meta");
    let c = crate::mods::precheck(&state, vec![s(&part(1))]);
    lock(&state.db).delete_meta(keys::STORE_DIR).expect("meta");
    let game_drive = s(&game_root)[..2].to_uppercase();
    check!(
        log,
        "L8 same-disk suggestion",
        c.same_disk_suggestion
            .as_deref()
            .is_some_and(
                |p| p.to_uppercase().starts_with(&game_drive) && p.ends_with("GTAForge Mods")
            ),
        "store on {} -> suggestion {:?}",
        &s(&other)[..2],
        c.same_disk_suggestion
    );

    // L5: confirmed analysis with byte progress.
    // (ms since start, stage, overall ratio)
    let seen: Mutex<Vec<(u128, &'static str, f64)>> = Mutex::new(Vec::new());
    let t0 = std::time::Instant::now();
    let r = analyze_paths(&state, vec![s(&part(2))], &[s(&part(1))], &|p| {
        if let Some(ratio) = p.ratio {
            lock(&seen).push((t0.elapsed().as_millis(), p.stage, ratio));
        }
    })
    .expect("analysis");
    let secs = t0.elapsed().as_secs_f64();
    let seen = seen.into_inner().expect("seen");
    let rising = seen.windows(2).all(|w| w[0].2 <= w[1].2);
    // Owner re-test 2026-12-04: the bar must move from the start and never
    // stand still for long (it stood for 30 s while the id was read).
    let gap = seen
        .windows(2)
        .map(|w| w[1].0 - w[0].0)
        .max()
        .unwrap_or(u128::MAX);
    let first = seen.first().map_or(u128::MAX, |e| e.0);
    let reading = seen.iter().filter(|e| e.1 == "reading").count();
    let unpacking = seen.iter().filter(|e| e.1 == "unpacking").count();
    let m = r.mods.first();
    check!(
        log,
        "L5 confirmed analysis",
        r.failures.is_empty()
            && r.installable_maps == 1
            && reading >= 3
            && unpacking >= 3
            && rising
            && first < 2000
            && gap < 2000
            && m.is_some_and(|m| m
                .analysis
                .unclaimed
                .iter()
                .any(|u| u.ends_with("filler.bin"))),
        "{:.1}s; {} reading + {} unpacking events, first after {} ms, longest gap {} ms, ratio rising {}, last {:?}; maps {}, unrecognised {:?}",
        secs,
        reading,
        unpacking,
        first,
        gap,
        rising,
        seen.last(),
        r.installable_maps,
        m.map(|m| &m.analysis.unclaimed)
    );

    // L6: install; the pack is a hard link to the store copy.
    let installed: Mutex<Vec<(usize, usize, bool)>> = Mutex::new(Vec::new());
    install_batch(&state, &[], &|p| {
        lock(&installed).push((p.done, p.total, p.bytes))
    })
    .expect("install");
    let installed = installed.into_inner().expect("progress");
    let pack = std::fs::read_dir(game_root.join("lml"))
        .expect("lml")
        .flatten()
        .map(|e| e.path().join("dlc.rpf"))
        .find(|p| p.is_file() && s(p).to_lowercase().contains("libstate"))
        .expect("installed pack");
    let fsutil = |p: &Path| -> Vec<String> {
        let out = std::process::Command::new("fsutil")
            .args(["hardlink", "list"])
            .arg(p)
            .output()
            .expect("fsutil");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect()
    };
    let links = fsutil(&pack);
    let store = crate::commands::store(&lock(&state.db), &state);
    let store_tail = s(&store)[2..].to_lowercase();
    check!(
        log,
        "L6 hard link",
        links.len() == 2
            && links
                .iter()
                .any(|l| l.to_lowercase().starts_with(&store_tail))
            && installed.iter().any(|p| p.2),
        "fsutil lists {} names for the installed pack (one in the store: {}); byte progress events {}",
        links.len(),
        links
            .iter()
            .any(|l| l.to_lowercase().starts_with(&store_tail)),
        installed.iter().filter(|p| p.2).count()
    );

    // L7: a changed store copy stops enable; restored, enable works.
    let id = mod_install::installed(&lock(&state.db))
        .expect("list")
        .into_iter()
        .find(|m| m.name.to_lowercase().contains("big"))
        .map(|m| m.id)
        .expect("mod id");
    crate::mods::disable_mod(&state, &id, &|_| {}).expect("disable");
    let stored = links
        .iter()
        .find(|l| l.to_lowercase().starts_with(&store_tail))
        .map(|l| PathBuf::from(format!("{}{}", &s(&store)[..2], l)))
        .expect("store copy");
    let len = std::fs::metadata(&stored).expect("meta").len();
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&stored)
            .expect("open");
        f.write_all(b"x").expect("append");
    }
    let err = crate::mods::enable_mod(&state, &id, &|_| {}).err();
    let still_out = !pack.exists();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&stored)
        .expect("open")
        .set_len(len)
        .expect("restore");
    let back = crate::mods::enable_mod(&state, &id, &|_| {});
    let relinked = fsutil(&pack).len() == 2;
    check!(
        log,
        "L7 changed store copy",
        err.as_ref().is_some_and(|e| e.code() == "E_STORE_MODIFIED")
            && still_out
            && back.is_ok()
            && relinked,
        "enable after the change: {:?}; pack stayed out {}; after restoring the copy enable {} and linked again {}",
        err.as_ref().map(|e| e.code()),
        still_out,
        if back.is_ok() { "ok" } else { "failed" },
        relinked
    );

    // Remove everything: the game copy is as before.
    let all: Vec<String> = mod_install::installed(&lock(&state.db))
        .expect("list")
        .into_iter()
        .map(|m| m.id)
        .collect();
    uninstall_many(&state, &game_root, &all, &|_| {}).expect("remove all");
    let after = snapshot(&game_root);
    let diff: Vec<&String> = before
        .keys()
        .chain(after.keys())
        .filter(|k| before.get(*k) != after.get(*k))
        .filter(|k| k.as_str() != "scripts/")
        .collect();
    check!(
        log,
        "L6/L7 removed",
        diff.is_empty(),
        "differences: {diff:?}"
    );

    // L9: archives of zeros are refused (ratio), nothing is kept.
    for name in ["bomb.rar", "bomb.zip"] {
        let p = work.join("bomb").join(name);
        let c = crate::mods::precheck(&state, vec![s(&p)]);
        let t0 = std::time::Instant::now();
        let r = analyze_paths(&state, vec![s(&p)], &[s(&p)], &|_| {}).expect("analysis");
        let f = r.failures.first();
        check!(
            log,
            &format!("L9 {name}"),
            r.mods.is_empty() && f.is_some_and(|f| f.code == "E_ARCHIVE_LIMITS"),
            "{:.2} GiB declared (confirm {}); refused in {:.1}s: {:?}",
            c.items[0].unpacked as f64 / f64::from(1 << 30),
            c.items[0].needs_confirm,
            t0.elapsed().as_secs_f64(),
            f.map(|f| (&f.code, &f.message))
        );
    }
    std::fs::write(state_dir.join("m45a-auto.txt"), log.join("\n")).expect("log");
}
