//! Dependency downloads dropped on the Install screen: recognised by their
//! content, installed, removed and undone in a temp game folder. Synthetic
//! files only; the PE product data comes from a fake reader.

use std::io::Write;
use std::path::{Path, PathBuf};

use gtaforge_core::db::Db;
use gtaforge_core::deps::Manifest;
use gtaforge_core::deps::dropped::{self, Choices, DropState, Dropped, Found, Present};
use gtaforge_core::deps::install;
use gtaforge_core::game::FileVersion;
use gtaforge_core::gameconfig;
use gtaforge_core::hash::{sha256_bytes, sha256_file};
use gtaforge_core::journal::Journal;
use zip::write::SimpleFileOptions;

const GC_XML: &[u8] = b"<!-- credits --><CGameConfig/>";
const GC_INSTALL: &[u8] = b"<EasyInstall><Name>Updated Gameconfig.xml</Name><Version>3889</Version><Resources><Resource><FileReplacement><GamePath>update:/common/data/gameconfig.xml</GamePath><FilePath>versions/3889/gameconfig.xml</FilePath></FileReplacement></Resource></Resources></EasyInstall>";

const LML_ZIP: &[(&str, &[u8])] = &[
    ("license.txt", b"l"),
    ("ModLoader/vfs.dll", b"vfs"),
    ("ModLoader/version.dll", b"version"),
    ("ModLoader/NLog.dll", b"nlog"),
    ("ModLoader/lml/_MODS GO HERE", b""),
    ("ModLoader/_PLACE ALL THIS IN THE GAME ROOT", b""),
    ("ModManager/ModManager.UI.exe", b"exe"),
    ("ModManager/NLog.dll", b"other nlog"),
];
const SHV_ZIP: &[(&str, &[u8])] = &[
    ("bin/ScriptHookV.dll", b"shv 3889"),
    ("bin/dinput8.dll", b"shv loader"),
    ("bin/NativeTrainer.asi", b"trainer"),
    ("bin/xinput1_4.dll", b"enhanced loader"),
    ("bin/args.txt", b"-nobattleye"),
    ("readme.txt", b"r"),
];
const GC_ZIP: &[(&str, &[u8])] = &[
    ("install.xml", GC_INSTALL),
    ("README.md", b"credit"),
    ("versions/3889/gameconfig.xml", GC_XML),
];

struct Env {
    tmp: tempfile::TempDir,
    db: Db,
    manifest: Manifest,
}

impl Env {
    fn new() -> Self {
        let tmp = tempfile::tempdir().expect("tmp");
        std::fs::create_dir_all(tmp.path().join("game")).expect("mkdir");
        std::fs::write(tmp.path().join("game/GTA5.exe"), b"exe").expect("exe");
        Self {
            tmp,
            db: Db::open_in_memory().expect("db"),
            manifest: Manifest::embedded().expect("manifest"),
        }
    }
    fn p(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }
    fn game(&self) -> PathBuf {
        self.p("game")
    }
    fn zip(&self, name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
        let path = self.p(name);
        let mut w = zip::ZipWriter::new(std::fs::File::create(&path).expect("create"));
        for (n, data) in entries {
            w.start_file(*n, SimpleFileOptions::default())
                .expect("start");
            w.write_all(data).expect("write");
        }
        w.finish().expect("finish");
        path
    }
    fn see(&self, path: &Path) -> Option<Dropped> {
        // Fake PE data: "shv <build>" is that build's Script Hook V.
        let product = |p: &Path| {
            let text = std::fs::read_to_string(p).ok()?;
            let build = text.strip_prefix("shv ")?.parse().ok()?;
            Some(("ScriptHookV".to_string(), FileVersion::new(build, 0, 1, 2)))
        };
        dropped::recognise(
            path,
            &self.manifest,
            &self.p("staging"),
            Some(&sha256_bytes(GC_XML)),
            &product,
        )
        .expect("recognise")
    }
    fn found(&self, path: &Path) -> Found {
        match self.see(path) {
            Some(Dropped::Dependency(f)) => *f,
            other => panic!("not a dependency: {other:?}"),
        }
    }
    fn journal(&self) -> Journal<'_> {
        Journal::new(&self.db, self.p("backups"))
    }
    fn present(&self, id: &str) -> Present {
        Present {
            ours: install::own_files(&self.journal(), &self.db, &self.game(), id).expect("own"),
            managed_gameconfig: false,
            gameconfigs: gameconfig::other_mods(&self.game(), Some(&sha256_bytes(GC_XML))),
        }
    }
    fn state(&self, f: &Found) -> DropState {
        dropped::report(f, &self.game(), Some(3889), &self.present(&f.dep_id)).state
    }
    fn install(&self, f: &Found, c: Choices) {
        let (plan, preview) =
            dropped::plan(f, &self.game(), &self.present(&f.dep_id), c).expect("plan");
        install::install(&self.journal(), &self.db, &self.game(), &plan, &preview)
            .expect("install");
    }
    fn uninstall(&self, id: &str) {
        install::uninstall(&self.journal(), &self.db, id, false).expect("uninstall");
    }
    fn tree(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut todo = vec![self.game()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(d).expect("dir").flatten() {
                let p = e.path();
                if p.is_dir() {
                    todo.push(p.clone());
                }
                out.push(
                    p.strip_prefix(self.game())
                        .expect("rel")
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
        out.sort();
        out
    }
}

#[test]
fn lml_goes_to_the_game_folder_and_leaves_nothing_behind() {
    let e = Env::new();
    let f = e.found(&e.zip("renamed by the browser (1).zip", LML_ZIP));
    assert_eq!((f.dep_id.as_str(), f.known), ("lml", false));
    assert_eq!(f.left_out[0].file, "ModManager");
    assert_eq!(e.state(&f), DropState::New);
    e.install(&f, Choices::default());
    assert_eq!(
        e.tree(),
        [
            "GTA5.exe",
            "NLog.dll",
            "lml",
            "lml/_MODS GO HERE",
            "version.dll",
            "vfs.dll"
        ]
    );
    assert_eq!(
        std::fs::read(e.game().join("NLog.dll")).expect("read"),
        b"nlog",
        "the loader's copy, not the manager's"
    );
    assert_eq!(e.state(&f), DropState::AlreadyInstalled);
    e.uninstall("lml");
    assert_eq!(e.tree(), ["GTA5.exe"]);
}

#[test]
fn script_hook_v_with_its_options() {
    let e = Env::new();
    let f = e.found(&e.zip("shv.zip", SHV_ZIP));
    assert_eq!(f.version, "3889.0.1.2");
    let r = dropped::report(&f, &e.game(), Some(3889), &e.present("scripthookv"));
    assert_eq!(r.state, DropState::New);
    let opts: Vec<_> = r.options.iter().map(|o| (o.id, o.default_on)).collect();
    assert_eq!(opts, [("args", true), ("trainer", false)]);
    assert_eq!(r.left_out[0].file, "xinput1_4.dll");
    assert!(r.notes.is_empty(), "{:?}", r.notes);

    e.install(&f, Choices::default());
    assert_eq!(
        e.tree(),
        ["GTA5.exe", "ScriptHookV.dll", "args.txt", "dinput8.dll"]
    );
    // Installed; the trainer can still be added, by reinstalling ours.
    let r = dropped::report(&f, &e.game(), Some(3889), &e.present("scripthookv"));
    assert_eq!(
        (r.state, r.can_install),
        (DropState::AlreadyInstalled, true)
    );
    e.install(
        &f,
        Choices {
            args: false,
            trainer: true,
        },
    );
    assert_eq!(
        e.tree(),
        [
            "GTA5.exe",
            "NativeTrainer.asi",
            "ScriptHookV.dll",
            "dinput8.dll"
        ]
    );
    e.uninstall("scripthookv");
    assert_eq!(e.tree(), ["GTA5.exe"]);
}

#[test]
fn the_users_loader_and_args_are_kept_and_an_old_copy_is_updated() {
    let e = Env::new();
    for (n, b) in [
        ("dinput8.dll", &b"ultimate loader"[..]),
        ("args.txt", b"-windowed"),
        ("ScriptHookV.dll", b"shv 3788"),
    ] {
        std::fs::write(e.game().join(n), b).expect("write");
    }
    let f = e.found(&e.zip("shv.zip", SHV_ZIP));
    let r = dropped::report(&f, &e.game(), Some(3889), &e.present("scripthookv"));
    assert_eq!(r.state, DropState::Update);
    let kept: Vec<_> = r.left_out.iter().map(|l| l.reason).collect();
    assert!(kept.contains(&"loaderKept") && kept.contains(&"argsKept"));
    e.install(&f, Choices::default());
    let read = |n: &str| std::fs::read(e.game().join(n)).expect("read");
    assert_eq!(read("dinput8.dll"), b"ultimate loader");
    assert_eq!(read("args.txt"), b"-windowed");
    assert_eq!(read("ScriptHookV.dll"), b"shv 3889");
    e.uninstall("scripthookv");
    assert_eq!(read("ScriptHookV.dll"), b"shv 3788", "the old copy is back");
}

/// The user copied a newer Script Hook V over GTAForge's: the next drop
/// works, and nothing of the user's is removed.
#[test]
fn a_copy_changed_by_hand_becomes_the_users() {
    let e = Env::new();
    let f = e.found(&e.zip("shv.zip", SHV_ZIP));
    e.install(&f, Choices::default());
    std::fs::write(e.game().join("ScriptHookV.dll"), b"shv 4000").expect("write");
    assert_eq!(e.state(&f), DropState::Update);
    assert!(install::installed_deps(&e.db).expect("deps").is_empty());
    e.install(&f, Choices::default());
    e.uninstall("scripthookv");
    assert_eq!(
        std::fs::read(e.game().join("ScriptHookV.dll")).expect("read"),
        b"shv 4000"
    );
}

#[test]
fn another_builds_script_hook_v_gets_a_note() {
    let e = Env::new();
    let mut files = SHV_ZIP.to_vec();
    files[0].1 = b"shv 3788";
    let f = e.found(&e.zip("shv.zip", &files));
    let r = dropped::report(&f, &e.game(), Some(3889), &Present::default());
    assert_eq!(r.notes[0].code, "buildMismatch");
    assert_eq!(r.notes[0].args, ["3788", "3889"]);
}

/// A mod that ships Script Hook V files is still a mod.
#[test]
fn mods_that_bundle_the_files_are_not_dependencies() {
    let e = Env::new();
    let mut files = SHV_ZIP.to_vec();
    files.push(("bin/MyTrainer.asi", b"x"));
    assert!(e.see(&e.zip("trainer.zip", &files)).is_none());
    let mut fake = SHV_ZIP.to_vec();
    fake[0].1 = b"something else";
    assert!(e.see(&e.zip("fake.zip", &fake)).is_none());
    assert!(
        e.see(&e.zip(
            "car.zip",
            &[
                ("install.xml", b"<EasyInstall/>"),
                ("gameconfig.xml", b"x"),
                ("dlc.rpf", b"x"),
            ],
        ))
        .is_none()
    );
}

#[test]
fn the_gameconfig_package_gets_the_right_folder() {
    let e = Env::new();
    let f = e.found(&e.zip("GTA V Gameconfig LML v3889.zip", GC_ZIP));
    assert_eq!((f.version.as_str(), f.known), ("3889", true));
    e.install(&f, Choices::default());
    let others = gameconfig::other_mods(&e.game(), Some(&sha256_bytes(GC_XML)));
    assert_eq!(others.len(), 1);
    assert_eq!(
        (others[0].folder.as_str(), others[0].pinned),
        ("lml/gameconfig", true)
    );
    assert_eq!(e.state(&f), DropState::AlreadyInstalled);
    e.uninstall("gameconfig-lml");
    assert_eq!(e.tree(), ["GTA5.exe"]);
}

/// The extracted folder works too, and a gameconfig mod in another folder
/// is never doubled.
#[test]
fn a_gameconfig_folder_and_a_second_gameconfig() {
    let e = Env::new();
    let dir = e.p("GTA V Gameconfig LML v3889");
    std::fs::create_dir_all(dir.join("versions/3889")).expect("mkdir");
    for (n, b) in GC_ZIP {
        std::fs::write(dir.join(n), b).expect("write");
    }
    let f = e.found(&dir);
    let by_hand = e.game().join("lml/My own name/versions/3889");
    std::fs::create_dir_all(&by_hand).expect("mkdir");
    std::fs::write(e.game().join("lml/My own name/install.xml"), GC_INSTALL).expect("write");
    std::fs::write(by_hand.join("gameconfig.xml"), GC_XML).expect("write");
    assert_eq!(e.state(&f), DropState::AlreadyInstalled);
    std::fs::write(by_hand.join("gameconfig.xml"), b"edited").expect("write");
    assert_eq!(e.state(&f), DropState::OtherPresent);
    let r = dropped::plan(
        &f,
        &e.game(),
        &e.present("gameconfig-lml"),
        Choices::default(),
    );
    assert_eq!(r.expect_err("refused").code(), "E_OTHER_GAMECONFIG");
}

fn prepare_download(
    e: &Env,
    file: &Path,
    build: Option<u32>,
    managed: bool,
) -> Result<install::Prepared, install::InstallError> {
    let mut dep = e.manifest.get("gameconfig-lml").expect("dep").clone();
    dep.releases[0].sha256 = Some(sha256_bytes(GC_XML));
    install::prepare_gameconfig(&dep, build, file, &e.game(), managed, &e.p("staging"))
}

#[test]
fn the_downloaded_gameconfig_gets_an_install_xml_lml_can_read() {
    let e = Env::new();
    let file = e.p("download");
    std::fs::write(&file, GC_XML).expect("write");
    let install::Prepared::Copy { plan, preview } =
        prepare_download(&e, &file, Some(3889), false).expect("prepare")
    else {
        panic!("copy")
    };
    let journal = Journal::new(&e.db, e.p("backups"));
    install::install(&journal, &e.db, &e.game(), &plan, &preview).expect("install");
    let others = gameconfig::other_mods(&e.game(), Some(&sha256_bytes(GC_XML)));
    assert_eq!(others.len(), 1);
    assert_eq!(
        (
            others[0].folder.as_str(),
            others[0].file.as_str(),
            others[0].pinned
        ),
        (
            "lml/gameconfig",
            "lml/gameconfig/versions/3889/gameconfig.xml",
            true
        )
    );
    assert_eq!(
        std::fs::read(e.game().join(&others[0].file)).expect("xml"),
        GC_XML,
        "unchanged, credits kept"
    );
    // It works now: a second one is refused.
    let again = prepare_download(&e, &file, Some(3889), false).expect_err("second");
    assert_eq!(again.code(), "E_OTHER_GAMECONFIG");
    e.uninstall("gameconfig-lml");
    assert!(!e.game().join("lml/gameconfig").exists());
}

#[test]
fn a_gameconfig_download_is_refused_when_it_does_not_fit() {
    let e = Env::new();
    let file = e.p("download");
    std::fs::write(&file, GC_XML).expect("write");
    let code = |r: Result<install::Prepared, install::InstallError>| {
        r.expect_err("refused").code().to_string()
    };
    for build in [Some(3751), Some(3900), None] {
        assert_eq!(
            code(prepare_download(&e, &file, build, false)),
            "E_GAMECONFIG_NO_RELEASE"
        );
    }
    assert_eq!(
        code(prepare_download(&e, &file, Some(3889), true)),
        "E_OTHER_GAMECONFIG"
    );
    std::fs::write(&file, b"tampered").expect("write");
    assert_eq!(
        code(prepare_download(&e, &file, Some(3889), false)),
        "E_HASH_MISMATCH"
    );
    // A working gameconfig of the user, under any folder name, stays.
    std::fs::write(&file, GC_XML).expect("write");
    let own = e.game().join("lml/My config");
    std::fs::create_dir_all(own.join("versions/3889")).expect("mkdir");
    std::fs::write(own.join("install.xml"), GC_INSTALL).expect("write");
    std::fs::write(own.join("versions/3889/gameconfig.xml"), b"mine").expect("write");
    assert_eq!(
        code(prepare_download(&e, &file, Some(3889), false)),
        "E_OTHER_GAMECONFIG"
    );
    assert!(!e.game().join("lml/gameconfig").exists());
}

/// The real download from GitHub, into an empty fake game (needs network).
#[test]
#[ignore = "downloads from GitHub"]
fn the_real_gameconfig_download_installs() {
    use gtaforge_core::deps::download::{DownloadRequest, download_verified};
    let e = Env::new();
    let dep = e.manifest.get("gameconfig-lml").expect("dep");
    let r = install::gameconfig_release(dep, Some(3889)).expect("release");
    let req = DownloadRequest {
        url: r.download_url.as_deref().expect("url"),
        expected_sha256: r.sha256.as_deref().expect("sha"),
        file_name: "gc.download",
        dest_dir: &e.p("dl"),
        max_bytes: 1 << 22,
    };
    let file = download_verified(&req, |_, _| {}).expect("download");
    let p = install::prepare_gameconfig(dep, Some(3889), &file, &e.game(), false, &e.p("staging"))
        .expect("prepare");
    let install::Prepared::Copy { plan, preview } = p else {
        panic!("copy")
    };
    let journal = Journal::new(&e.db, e.p("backups"));
    install::install(&journal, &e.db, &e.game(), &plan, &preview).expect("install");
    let limits = gtaforge_core::limits::for_build(3889).expect("limits");
    assert!(
        gameconfig::pinned_source(&e.game(), &e.p("cache"), &limits).is_some(),
        "GTAForge can manage the limits from it"
    );
}

#[test]
fn a_lone_gameconfig_xml_is_named() {
    let e = Env::new();
    let xml = e.p("gameconfig (1).xml");
    std::fs::write(&xml, GC_XML).expect("write");
    assert!(matches!(e.see(&xml), Some(Dropped::BareGameconfig)));
    let z = e.zip("gc.zip", &[("gameconfig.xml", GC_XML), ("readme.txt", b"")]);
    assert!(matches!(e.see(&z), Some(Dropped::BareGameconfig)));
    std::fs::write(e.p("other.xml"), b"<a/>").expect("write");
    assert!(e.see(&e.p("other.xml")).is_none());
}

/// The real downloads, when `GTAFORGE_DEP_ZIPS` names a folder with them
/// (never in the repo): install, uninstall and undo in an empty game folder.
#[test]
#[ignore = "needs the official downloads"]
fn real_downloads() {
    let dir = PathBuf::from(std::env::var("GTAFORGE_DEP_ZIPS").expect("GTAFORGE_DEP_ZIPS"));
    let e = Env::new();
    let sha = gtaforge_core::limits::for_build(3889)
        .expect("limits")
        .gameconfig_sha256;
    let mut found = Vec::new();
    for z in std::fs::read_dir(dir).expect("dir").flatten() {
        let r = dropped::recognise(
            &z.path(),
            &e.manifest,
            &e.p("staging"),
            Some(&sha),
            &gtaforge_core::game::pe_product,
        )
        .expect("recognise");
        if let Some(Dropped::Dependency(f)) = r {
            println!("{} {} known={}", f.dep_id, f.version, f.known);
            assert!(f.known);
            found.push(*f);
        }
    }
    let found = dropped::in_order(found);
    assert_eq!(found.len(), 3);
    for f in &found {
        println!(
            "{:#?}",
            dropped::report(f, &e.game(), Some(3889), &Present::default())
        );
        e.install(f, Choices::default());
    }
    println!("{:#?}", e.tree());
    for (source, rel) in &found[0].files {
        assert_eq!(
            sha256_file(&found[0].staging.join(source)).ok(),
            sha256_file(&e.game().join(rel)).ok()
        );
    }
    for f in &found {
        let r = dropped::report(f, &e.game(), Some(3889), &e.present(&f.dep_id));
        assert_eq!(r.state, DropState::AlreadyInstalled, "{}", f.dep_id);
    }
    for (id, _) in install::newest_first(&e.db).expect("list") {
        e.uninstall(&id);
    }
    assert_eq!(e.tree(), ["GTA5.exe"]);
}
