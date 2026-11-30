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
    Journal::new(&db, state.paths.backups())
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
        let r = analyze_paths(&state, paths.clone(), &|_| {}).expect("analysis");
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
        let again = analyze_paths(&state, vec![paths[0].clone()], &|_| {}).expect("again");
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
    Journal::new(&db, state.paths.backups()).revert(id, false)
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
    let r = analyze_paths(&state, paths, &|_| {}).expect("analysis");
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
