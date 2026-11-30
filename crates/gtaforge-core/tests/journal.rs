//! Journal tests on a temporary fake game folder.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use gtaforge_core::db::Db;
use gtaforge_core::journal::{Journal, JournalError, Op, Plan, Stage};

struct Env {
    _tmp: tempfile::TempDir,
    game: PathBuf,
    backups: PathBuf,
    src: PathBuf,
    db: Db,
}

fn env() -> Env {
    let tmp = tempfile::tempdir().expect("tmp");
    let game = tmp.path().join("game");
    let backups = tmp.path().join("backups");
    let src = tmp.path().join("src");
    for d in [&game, &src, &game.join("mods").join("x64")] {
        std::fs::create_dir_all(d).expect("mkdir");
    }
    std::fs::write(game.join("GTA5.exe"), b"original exe").expect("exe");
    std::fs::write(game.join("dinput8.dll"), b"old loader").expect("loader");
    std::fs::write(game.join("mods").join("x64").join("old.rpf"), b"old mod").expect("mod");
    std::fs::write(src.join("loader.dll"), b"new loader").expect("src");
    std::fs::write(src.join("car.rpf"), b"new car").expect("src");
    Env {
        _tmp: tmp,
        game,
        backups,
        src,
        db: Db::open_in_memory().expect("db"),
    }
}

/// Every file and folder under `root` with its content (folders map to None).
fn snapshot(root: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Option<Vec<u8>>>) {
        for e in std::fs::read_dir(dir).expect("read_dir").flatten() {
            let p = e.path();
            let rel = p
                .strip_prefix(root)
                .expect("prefix")
                .to_string_lossy()
                .replace('\\', "/");
            if p.is_dir() {
                out.insert(rel, None);
                walk(root, &p, out);
            } else {
                out.insert(rel, Some(std::fs::read(&p).expect("read")));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn mixed_plan(e: &Env) -> Plan {
    Plan {
        kind: "test".into(),
        label: "mixed".into(),
        ops: vec![
            Op::Put {
                rel: "mods/update/x64/dlcpacks/car/dlc.rpf".into(),
                source: e.src.join("car.rpf"),
                expected_replace: false,
            },
            Op::Put {
                rel: "dinput8.dll".into(),
                source: e.src.join("loader.dll"),
                expected_replace: true,
            },
            Op::Remove {
                rel: "mods/x64/old.rpf".into(),
            },
        ],
        ..Default::default()
    }
}

#[test]
fn apply_then_revert_restores_everything() {
    let e = env();
    let before = snapshot(&e.game);
    let j = Journal::new(&e.db, &e.backups);

    let tx = j.apply(&e.game, &mixed_plan(&e)).expect("apply");
    assert_eq!(
        j.tx_state(&tx).expect("state").as_deref(),
        Some("committed")
    );
    assert_eq!(
        std::fs::read(e.game.join("dinput8.dll")).expect("read"),
        b"new loader"
    );
    assert!(
        e.game
            .join("mods/update/x64/dlcpacks/car/dlc.rpf")
            .is_file()
    );
    assert!(!e.game.join("mods/x64/old.rpf").exists());

    j.revert(&tx, false).expect("revert");
    assert_eq!(
        snapshot(&e.game),
        before,
        "revert must restore the folder exactly"
    );
    assert_eq!(j.tx_state(&tx).expect("state").as_deref(), Some("reverted"));
}

#[test]
fn policy_violation_touches_nothing() {
    let e = env();
    let before = snapshot(&e.game);
    let j = Journal::new(&e.db, &e.backups);
    for op in [
        Op::Put {
            rel: "GTA5.exe".into(),
            source: e.src.join("loader.dll"),
            expected_replace: true,
        },
        Op::Put {
            rel: "update/update.rpf".into(),
            source: e.src.join("car.rpf"),
            expected_replace: true,
        },
        Op::Put {
            rel: "../outside.dll".into(),
            source: e.src.join("loader.dll"),
            expected_replace: false,
        },
        Op::Put {
            rel: "dinput8.dll".into(),
            source: e.src.join("loader.dll"),
            expected_replace: false,
        },
    ] {
        let mut plan = mixed_plan(&e);
        plan.ops.push(op.clone());
        let r = j.apply(&e.game, &plan);
        assert!(matches!(r, Err(JournalError::Policy(_))), "{op:?} → {r:?}");
        assert_eq!(snapshot(&e.game), before, "{op:?}");
    }
}

#[test]
fn fault_at_every_step_and_stage_leaves_game_unchanged() {
    let stages = [
        Stage::AfterBackup,
        Stage::AfterWriteTmp,
        Stage::AfterRename,
        Stage::AfterStep,
    ];
    for step in 0..3 {
        for stage in stages {
            let e = env();
            let before = snapshot(&e.game);
            let j = Journal::new(&e.db, &e.backups);
            let fault = move |i: usize, s: Stage| {
                if i == step && s == stage {
                    Err(io::Error::other("injected"))
                } else {
                    Ok(())
                }
            };
            let r = j.apply_with_faults(&e.game, &mixed_plan(&e), &fault);
            // Remove steps never reach the write stages, so some
            // combinations finish without hitting the fault.
            if let Err(err) = r {
                assert!(matches!(err, JournalError::Io { .. }), "{err:?}");
                assert_eq!(snapshot(&e.game), before, "step {step} {stage:?}");
            }
        }
    }
}

#[test]
fn crash_mid_transaction_is_recovered_on_next_start() {
    for step in 0..3 {
        let e = env();
        let before = snapshot(&e.game);
        let j = Journal::new(&e.db, &e.backups);
        let fault = move |i: usize, s: Stage| {
            if i == step && s == Stage::AfterStep {
                Err(io::Error::other("power cut"))
            } else {
                Ok(())
            }
        };
        let _ = j.apply_then_crash(&e.game, &mixed_plan(&e), &fault);
        assert_ne!(
            snapshot(&e.game),
            before,
            "the crash left changes behind (step {step})"
        );

        let recovered = Journal::new(&e.db, &e.backups).recover().expect("recover");
        assert_eq!(recovered, 1);
        assert_eq!(
            snapshot(&e.game),
            before,
            "recovery must restore (step {step})"
        );
    }
}

#[test]
fn revert_refuses_when_user_changed_the_file() {
    let e = env();
    let j = Journal::new(&e.db, &e.backups);
    let tx = j.apply(&e.game, &mixed_plan(&e)).expect("apply");
    std::fs::write(e.game.join("dinput8.dll"), b"user replaced it").expect("write");
    assert!(matches!(
        j.revert(&tx, false),
        Err(JournalError::Modified(_))
    ));
    j.revert(&tx, true).expect("forced revert");
    assert_eq!(
        std::fs::read(e.game.join("dinput8.dll")).expect("read"),
        b"old loader"
    );
}

#[test]
fn revert_twice_is_refused() {
    let e = env();
    let j = Journal::new(&e.db, &e.backups);
    let tx = j.apply(&e.game, &mixed_plan(&e)).expect("apply");
    j.revert(&tx, false).expect("revert");
    assert!(matches!(j.revert(&tx, false), Err(JournalError::BadTx(_))));
}

#[test]
fn backups_are_content_addressed_and_verified() {
    let e = env();
    let j = Journal::new(&e.db, &e.backups);
    j.apply(&e.game, &mixed_plan(&e)).expect("apply");
    let sha = gtaforge_core::hash::sha256_bytes(b"old loader");
    assert_eq!(
        std::fs::read(e.backups.join(&sha)).expect("backup"),
        b"old loader"
    );
}
