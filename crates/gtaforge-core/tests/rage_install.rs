//! M6.5 (A120–A122): RAGE Plugin Hook + LSPDFR and a callout pack,
//! installed into a fake game folder through the journal and removed again.

use std::path::{Path, PathBuf};

use gtaforge_core::db::Db;
use gtaforge_core::engine::{self, Handler, PartKind};
use gtaforge_core::handlers::rage::RageHandler;
use gtaforge_core::intake::{IntakeLimits, import};
use gtaforge_core::journal::{Journal, JournalError, Stage};
use gtaforge_core::mod_install::{self, BatchMod};
use gtaforge_core::modtree::ModTree;
use gtaforge_core::{answers, script_check};

fn put(root: &Path, rel: &str, data: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    std::fs::write(p, data).expect("write");
}

struct Env {
    _t: tempfile::TempDir,
    game: PathBuf,
    store: PathBuf,
    work: PathBuf,
    backups: PathBuf,
    downloads: PathBuf,
    db: Db,
}

fn env() -> Env {
    let t = tempfile::tempdir().expect("tmp");
    let root = t.path().to_path_buf();
    let game = root.join("game");
    put(&game, "GTA5.exe", b"MZ");
    Env {
        game,
        store: root.join("store"),
        work: root.join("work"),
        backups: root.join("backups"),
        downloads: root.join("downloads"),
        db: Db::open_in_memory().expect("db"),
        _t: t,
    }
}

fn analyse(e: &Env, folder: &str) -> BatchMod {
    let imp = import(&e.downloads.join(folder), &e.store, IntakeLimits::default()).expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let analysis = engine::analyze(&[&RageHandler as &dyn Handler], &tree);
    BatchMod {
        tree,
        analysis,
        mapped: Default::default(),
    }
}

/// LSPDFR's manual-install layout, made up (A120).
fn lspdfr(e: &Env) {
    for (rel, data) in [
        ("RAGEPluginHook.exe", &b"rph"[..]),
        ("EasyHook64.dll", b"hook"),
        ("XInput1_4.dll", b"rph xinput"),
        ("DefaultSkin.png", b"png"),
        ("RPH_Readme.txt", b"read me"),
        ("plugins/LSPD First Response.dll", b"lspdfr"),
        ("lspdfr/lspdfr.ini", b"[a]"),
        ("lspdfr/LSPDFR Configurator.exe", b"cfg"),
        ("lspdfr/audio/scanner/A.wav", b"wav"),
        ("lspdfr/data/agency.xml", b"<a/>"),
    ] {
        put(&e.downloads, &format!("LSPDFR/{rel}"), data);
    }
    // LSPDFR ships empty folders it reads from.
    std::fs::create_dir_all(e.downloads.join("LSPDFR/lspdfr/data/custom")).expect("mkdir");
}

fn callouts(e: &Env) {
    put(
        &e.downloads,
        "Calls/Grand Theft Auto V/plugins/lspdfr/Calls.dll",
        b"calls",
    );
    put(
        &e.downloads,
        "Calls/Grand Theft Auto V/plugins/lspdfr/Calls.ini",
        b"[c]",
    );
    put(&e.downloads, "Calls/README.txt", b"hi");
}

/// "Eski yedekleri temizle" as the user would run it; how many files went.
fn clean_backups(db: &Db, backups: &Path) -> u64 {
    use gtaforge_core::backup_cleanup as bc;
    let p = bc::plan(db, backups).expect("clean-up plan");
    bc::run(db, backups, p.files, p.bytes)
        .expect("clean-up")
        .files
}

#[test]
fn lspdfr_and_a_callout_pack_install_and_the_users_xinput_comes_back() {
    let e = env();
    lspdfr(&e);
    callouts(&e);
    put(&e.game, "XInput1_4.dll", b"user's own");
    let mut batch = vec![analyse(&e, "LSPDFR"), analyse(&e, "Calls")];
    script_check::annotate(&e.db, &e.game, &mut batch).expect("check");
    // The existing XInput1_4.dll is asked about; nothing else.
    let x = batch[0]
        .analysis
        .claims
        .iter()
        .find(|c| c.title == "XInput1_4.dll")
        .expect("xinput part");
    let q = x.question.as_ref().expect("asked");
    assert_eq!(q.code, "xinput_exists", "names the file");
    answers::save(&e.db, &batch[0].analysis.mod_id, &q.key, Some("replace")).expect("answer");
    script_check::annotate(&e.db, &e.game, &mut batch).expect("check");
    for m in &batch {
        for c in &m.analysis.claims {
            assert!(c.question.is_none() && c.blocker.is_none(), "{c:?}");
            assert_eq!(c.kind, PartKind::RagePlugin);
        }
    }

    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("install");
    for rel in [
        "RAGEPluginHook.exe",
        "EasyHook64.dll",
        "DefaultSkin.png",
        "plugins/LSPD First Response.dll",
        "lspdfr/LSPDFR Configurator.exe",
        "lspdfr/audio/scanner/A.wav",
        "plugins/lspdfr/Calls.dll",
        "plugins/lspdfr/Calls.ini",
    ] {
        assert!(e.game.join(rel).is_file(), "{rel}");
    }
    assert!(
        e.game.join("lspdfr/data/custom").is_dir(),
        "empty folder of the archive made"
    );
    assert!(!e.game.join("RPH_Readme.txt").exists());
    assert!(!e.game.join("README.txt").exists());
    assert_eq!(
        std::fs::read(e.game.join("XInput1_4.dll")).expect("x"),
        b"rph xinput"
    );

    // Old backups are cleaned first: what removal needs must stay (38).
    clean_backups(&e.db, &e.backups);
    // As the app does: the backup folder is given, the user's file is in it.
    let ids: Vec<String> = mod_install::installed(&e.db)
        .expect("list")
        .into_iter()
        .map(|m| m.id)
        .collect();
    let p =
        mod_install::prepare_uninstall_many(&e.db, &e.game, &e.work, &e.backups, &ids, &|_, _| {})
            .expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    assert!(!e.game.join("RAGEPluginHook.exe").exists());
    assert!(
        !e.game.join("plugins/lspdfr").exists(),
        "emptied folder removed"
    );
    assert!(
        !e.game.join("lspdfr/audio").exists(),
        "emptied folder removed"
    );
    assert_eq!(
        std::fs::read(e.game.join("XInput1_4.dll")).expect("x"),
        b"user's own",
        "the user's copy is back"
    );
}

#[test]
fn xinput_is_asked_even_when_the_game_has_none() {
    let e = env();
    lspdfr(&e);
    let mut batch = vec![analyse(&e, "LSPDFR")];
    script_check::annotate(&e.db, &e.game, &mut batch).expect("check");
    let key = {
        let x = batch[0]
            .analysis
            .claims
            .iter()
            .find(|c| c.title == "XInput1_4.dll")
            .expect("xinput part");
        x.question.as_ref().expect("asked").key.clone()
    };
    answers::save(&e.db, &batch[0].analysis.mod_id, &key, Some("skip")).expect("answer");
    script_check::annotate(&e.db, &e.game, &mut batch).expect("check");
    let x = batch[0]
        .analysis
        .claims
        .iter()
        .find(|c| c.title == "XInput1_4.dll")
        .expect("xinput part");
    assert_eq!(
        x.blocker.as_ref().map(|b| b.code.as_str()),
        Some("xinput_skipped")
    );
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("install");
    assert!(e.game.join("RAGEPluginHook.exe").is_file());
    assert!(!e.game.join("XInput1_4.dll").exists());
}

#[test]
fn a_failing_write_leaves_the_game_folder_unchanged() {
    let e = env();
    lspdfr(&e);
    let mut batch = vec![analyse(&e, "LSPDFR")];
    script_check::annotate(&e.db, &e.game, &mut batch).expect("check");
    let journal = Journal::new(&e.db, &e.backups);
    for (step, stage) in [(0usize, Stage::AfterWriteTmp), (0, Stage::AfterRename)] {
        let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10)
            .expect("prepare");
        let fault = move |i: usize, s: Stage| {
            if i >= step && s == stage {
                Err(std::io::Error::other("injected"))
            } else {
                Ok(())
            }
        };
        let r = mod_install::commit_install_with(
            &e.db,
            |plan| journal.apply_with_faults(&e.game, plan, &fault),
            p,
        );
        assert!(
            matches!(
                r,
                Err(mod_install::InstallError::Journal(JournalError::Io { .. }))
            ),
            "{r:?}"
        );
        assert!(!e.game.join("RAGEPluginHook.exe").exists());
        assert!(
            !e.game
                .join("plugins")
                .join("LSPD First Response.dll")
                .exists()
        );
        assert!(mod_install::installed(&e.db).expect("list").is_empty());
    }
}

/// A127: an ELS car's VCFs go to `ELS/pack_default/` and go with the mod;
/// ELS's own files there stay.
#[test]
fn els_vcfs_install_and_go_with_the_mod() {
    let e = env();
    put(&e.game, "ELS.asi", b"els");
    put(&e.game, "ELS/pack_default/POLICE.xml", b"<vcfroot/>");
    let vcf = b"<?xml version=\"1.0\"?>\n<vcfroot Description=\"x\"/>";
    put(&e.downloads, "Car/ELS/sfpd23chgr.xml", vcf);
    put(&e.downloads, "Car/Read Me.txt", b"hi");
    let mut batch = vec![analyse(&e, "Car")];
    script_check::annotate(&e.db, &e.game, &mut batch).expect("check");
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("install");
    assert_eq!(
        std::fs::read(e.game.join("ELS/pack_default/sfpd23chgr.xml")).expect("vcf"),
        vcf
    );
    // A130: the same file where ELS V2 reads it.
    assert_eq!(
        std::fs::read(e.game.join("ELSV2/vehicles/sfpd23chgr.xml")).expect("vcf v2"),
        vcf
    );
    let ids: Vec<String> = mod_install::installed(&e.db)
        .expect("list")
        .into_iter()
        .map(|m| m.id)
        .collect();
    let p =
        mod_install::prepare_uninstall_many(&e.db, &e.game, &e.work, &e.backups, &ids, &|_, _| {})
            .expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    assert!(!e.game.join("ELS/pack_default/sfpd23chgr.xml").exists());
    assert!(!e.game.join("ELSV2/vehicles/sfpd23chgr.xml").exists());
    assert!(
        !e.game.join("ELSV2/vehicles").exists(),
        "no empty ELS V2 vehicles folder left"
    );
    assert!(
        e.game.join("ELS/pack_default/POLICE.xml").is_file(),
        "ELS's own file stays"
    );
    assert!(e.game.join("ELS.asi").is_file());
}
