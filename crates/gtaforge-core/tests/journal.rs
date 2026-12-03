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

// --- M4.5a: hard links from the store (A47), byte progress (A49) ---

fn put(rel: &str, source: PathBuf) -> Op {
    Op::Put {
        rel: rel.into(),
        source,
        expected_replace: false,
    }
}

fn plan_of(ops: Vec<Op>) -> Plan {
    Plan {
        kind: "test".into(),
        label: "links".into(),
        ops,
        data_folders: Vec::new(),
    }
}

#[test]
fn large_store_files_are_linked_small_and_settings_files_copied() {
    let e = env();
    let store = e.src.join("store");
    let big = store.join("m1/files/pack/dlc.rpf");
    let ini = store.join("m1/files/big.ini");
    let small = store.join("m1/files/small.rpf");
    std::fs::create_dir_all(big.parent().expect("p")).expect("mkdir");
    let size = usize::try_from(gtaforge_core::journal::LINK_MIN).expect("size") + 10;
    std::fs::write(&big, vec![5u8; size]).expect("w");
    std::fs::write(&ini, vec![b'a'; size]).expect("w");
    std::fs::write(&small, b"small").expect("w");
    let plan = plan_of(vec![
        put("lml/pack/dlc.rpf", big.clone()),
        put("lml/pack/big.ini", ini.clone()),
        put("lml/pack/small.rpf", small.clone()),
    ]);
    assert_eq!(
        gtaforge_core::journal::bytes_to_write(&plan, Some(&store)),
        size as u64 + 5,
        "the linked file needs no space"
    );
    let seen = std::cell::RefCell::new(Vec::new());
    let j = Journal::new(&e.db, &e.backups).with_links(&store);
    let tx = j
        .apply_with_bytes(&e.game, &plan, &|d, t| seen.borrow_mut().push((d, t)))
        .expect("apply");
    let seen = seen.into_inner();
    let total = 2 * size as u64 + 5;
    assert!(seen.iter().all(|&(_, t)| t == total));
    assert_eq!(seen.last().map(|s| s.0), Some(total));
    // A link: writing through the game's name changes the store copy.
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(e.game.join("lml/pack/dlc.rpf"))
        .expect("open");
    std::io::Write::write_all(&mut f, b"edited").expect("append");
    drop(f);
    assert_eq!(std::fs::metadata(&big).expect("m").len(), size as u64 + 6);
    // Copies: the store copies are untouched by edits in the game.
    std::fs::write(e.game.join("lml/pack/big.ini"), b"user edit").expect("w");
    assert_eq!(std::fs::metadata(&ini).expect("m").len(), size as u64);
    // Using the linked source again is refused: its content changed.
    j.revert(&tx, true).expect("revert");
    let again = j.apply(
        &e.game,
        &plan_of(vec![put("lml/pack/dlc.rpf", big.clone())]),
    );
    assert!(
        matches!(&again, Err(JournalError::StoreModified(p)) if p.ends_with("dlc.rpf")),
        "{again:?}"
    );
    assert_eq!(
        again.err().map(|e| e.code().to_string()).as_deref(),
        Some("E_STORE_MODIFIED")
    );
    assert!(
        !e.game.join("lml/pack/dlc.rpf").exists(),
        "nothing installed"
    );
}

#[test]
fn without_links_everything_is_copied_and_verified() {
    let e = env();
    let src = e.src.join("store/m/files/x.rpf");
    std::fs::create_dir_all(src.parent().expect("p")).expect("mkdir");
    let size = usize::try_from(gtaforge_core::journal::LINK_MIN).expect("size");
    std::fs::write(&src, vec![9u8; size]).expect("w");
    let j = Journal::new(&e.db, &e.backups);
    j.apply(&e.game, &plan_of(vec![put("lml/p/x.rpf", src.clone())]))
        .expect("apply");
    std::fs::write(e.game.join("lml/p/x.rpf"), b"changed").expect("w");
    assert_eq!(
        std::fs::metadata(&src).expect("m").len(),
        size as u64,
        "a copy"
    );
}

#[test]
fn nothing_is_written_while_the_store_moves() {
    use gtaforge_core::backup_location::{self as bl, Which};
    let e = env();
    let paths = gtaforge_core::paths::AppPaths::new(e.src.join("appdata"));
    std::fs::create_dir_all(paths.mod_store().join("m")).expect("mkdir");
    std::fs::write(paths.mod_store().join("m/f"), b"x").expect("w");
    let target = e.src.join("D");
    std::fs::create_dir_all(&target).expect("mkdir");
    let plan = bl::plan_move_of(
        Which::Store,
        &e.db,
        &paths,
        &target,
        Some(&e.game),
        &gtaforge_core::doctor::SystemProbes,
    )
    .expect("plan");
    let _rec = bl::begin(&e.db, &plan).expect("begin");
    let r = Journal::new(&e.db, &e.backups).apply(&e.game, &mixed_plan(&e));
    assert!(matches!(r, Err(JournalError::StoreMoving)), "{r:?}");
}

#[test]
fn a_fault_during_a_linked_install_leaves_game_and_store_unchanged() {
    for stage in [
        Stage::AfterBackup,
        Stage::AfterWriteTmp,
        Stage::AfterRename,
        Stage::AfterStep,
    ] {
        let e = env();
        let store = e.src.join("store");
        let big = store.join("m/files/dlc.rpf");
        std::fs::create_dir_all(big.parent().expect("p")).expect("mkdir");
        let size = usize::try_from(gtaforge_core::journal::LINK_MIN).expect("size");
        std::fs::write(&big, vec![3u8; size]).expect("w");
        let before = snapshot(&e.game);
        let plan = plan_of(vec![
            put("lml/pack/dlc.rpf", big.clone()),
            put("lml/pack/readme.txt", e.src.join("car.rpf")),
        ]);
        for step in 0..2 {
            let fault = move |i: usize, s: Stage| {
                if i == step && s == stage {
                    Err(io::Error::other("injected"))
                } else {
                    Ok(())
                }
            };
            let r = Journal::new(&e.db, &e.backups)
                .with_links(&store)
                .apply_with_faults(&e.game, &plan, &fault);
            assert!(r.is_err(), "{stage:?} {step}");
            assert_eq!(snapshot(&e.game), before, "{stage:?} {step}");
            assert_eq!(
                std::fs::read(&big).expect("r"),
                vec![3u8; size],
                "store intact"
            );
        }
    }
}
