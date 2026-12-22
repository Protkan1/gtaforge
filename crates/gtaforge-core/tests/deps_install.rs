//! End-to-end dependency install/uninstall against a temp game folder, with a
//! test manifest and synthetic zip files (no third-party binaries).

use std::io::Write;
use std::path::Path;

use gtaforge_core::db::Db;
use gtaforge_core::deps::Manifest;
use gtaforge_core::deps::install::{self, InstallError, Prepared};
use gtaforge_core::hash::sha256_file;
use gtaforge_core::journal::Journal;
use zip::write::SimpleFileOptions;

fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let f = std::fs::File::create(path).expect("create");
    let mut w = zip::ZipWriter::new(f);
    for (name, data) in entries {
        w.start_file(*name, SimpleFileOptions::default())
            .expect("start");
        w.write_all(data).expect("write");
    }
    w.finish().expect("finish");
}

fn manifest(sha: &str) -> Manifest {
    Manifest::parse(&format!(
        r#"{{
  "schemaVersion": 1, "checkedAt": "test",
  "dependencies": [
    {{
      "id": "loader", "name": "Test Loader", "requirement": "required", "requirementNote": "",
      "officialPage": "https://example.invalid/", "install": "copyFiles", "directDownload": false,
      "detect": {{ "anyOf": ["dinput8.dll"], "verified": true }},
      "releases": [{{ "version": "2.0", "date": "x", "downloadUrl": null, "archive": "zip",
        "sha256": "{sha}",
        "files": [ {{ "match": "dinput8.dll", "to": "dinput8.dll" }},
                   {{ "match": "loader.ini", "to": "loader.ini", "optional": true }} ] }}]
    }},
    {{
      "id": "tool", "name": "Tool", "requirement": "optional", "requirementNote": "",
      "officialPage": "https://example.invalid/", "install": "ownInstaller", "directDownload": false,
      "detect": {{ "anyOf": ["tool.asi"], "verified": true }},
      "releases": [{{ "version": "1", "date": "x", "downloadUrl": null, "archive": null, "sha256": "{sha}", "files": [] }}]
    }}
  ]
}}"#
    ))
    .expect("manifest")
}

struct Env {
    tmp: tempfile::TempDir,
    db: Db,
}

impl Env {
    fn new() -> Self {
        let tmp = tempfile::tempdir().expect("tmp");
        let game = tmp.path().join("game");
        std::fs::create_dir_all(&game).expect("mkdir");
        std::fs::write(game.join("GTA5.exe"), b"exe").expect("exe");
        std::fs::write(game.join("dinput8.dll"), b"users old loader").expect("loader");
        Self {
            tmp,
            db: Db::open_in_memory().expect("db"),
        }
    }
    fn game(&self) -> std::path::PathBuf {
        self.tmp.path().join("game")
    }
    fn p(&self, name: &str) -> std::path::PathBuf {
        self.tmp.path().join(name)
    }
}

#[test]
fn verified_zip_installs_and_uninstall_restores_the_users_file() {
    let e = Env::new();
    let z = e.p("loader.zip");
    make_zip(
        &z,
        &[("x64/dinput8.dll", b"new loader"), ("readme.txt", b"hi")],
    );
    let m = manifest(&sha256_file(&z).expect("hash"));
    let dep = m.get("loader").expect("dep");
    let rel = dep.latest().expect("release");

    let prepared = install::prepare(dep, rel, &z, &e.game(), &e.p("staging")).expect("prepare");
    let Prepared::Copy { plan, preview } = prepared else {
        panic!("expected copy install")
    };
    assert_eq!(preview.items.len(), 1, "optional loader.ini is absent");
    assert!(preview.items[0].replaces);
    // `prepare` must not touch the game.
    assert_eq!(
        std::fs::read(e.game().join("dinput8.dll")).expect("read"),
        b"users old loader"
    );

    let j = Journal::new(&e.db, e.p("backups"));
    install::install(&j, &e.db, &e.game(), &plan, &preview).expect("install");
    assert_eq!(
        std::fs::read(e.game().join("dinput8.dll")).expect("read"),
        b"new loader"
    );
    assert_eq!(
        install::installed_deps(&e.db).expect("list")["loader"].0,
        "2.0"
    );

    // A clean-up of old backups keeps what the undo needs (38).
    let c = gtaforge_core::backup_cleanup::plan(&e.db, &e.p("backups")).expect("plan");
    assert_eq!((c.files, c.kept_files), (0, 1));

    install::uninstall(&j, &e.db, "loader", false).expect("uninstall");
    assert_eq!(
        std::fs::read(e.game().join("dinput8.dll")).expect("read"),
        b"users old loader"
    );
    assert!(install::installed_deps(&e.db).expect("list").is_empty());
}

#[test]
fn wrong_hash_is_refused_before_anything_happens() {
    let e = Env::new();
    let z = e.p("loader.zip");
    make_zip(&z, &[("dinput8.dll", b"tampered")]);
    let m = manifest(&"1".repeat(64));
    let dep = m.get("loader").expect("dep");
    let r = install::prepare(
        dep,
        dep.latest().expect("rel"),
        &z,
        &e.game(),
        &e.p("staging"),
    );
    assert!(matches!(r, Err(InstallError::HashMismatch { .. })), "{r:?}");
    assert!(
        !e.p("staging").exists(),
        "nothing may be extracted from an unverified file"
    );
}

#[test]
fn zip_slip_in_a_verified_archive_is_still_refused() {
    let e = Env::new();
    let z = e.p("evil.zip");
    make_zip(&z, &[("dinput8.dll", b"x"), ("../../evil.dll", b"pwned")]);
    let m = manifest(&sha256_file(&z).expect("hash"));
    let dep = m.get("loader").expect("dep");
    let r = install::prepare(
        dep,
        dep.latest().expect("rel"),
        &z,
        &e.game(),
        &e.p("staging"),
    );
    assert_eq!(
        r.map(|_| ()).map_err(|e| e.code().to_owned()),
        Err("E_ARCHIVE_UNSAFE".to_owned())
    );
    assert!(!e.tmp.path().join("evil.dll").exists());
}

#[test]
fn archive_without_the_expected_file_is_refused() {
    let e = Env::new();
    let z = e.p("wrong.zip");
    make_zip(&z, &[("something_else.dll", b"x")]);
    let m = manifest(&sha256_file(&z).expect("hash"));
    let dep = m.get("loader").expect("dep");
    let r = install::prepare(
        dep,
        dep.latest().expect("rel"),
        &z,
        &e.game(),
        &e.p("staging"),
    );
    assert!(matches!(r, Err(InstallError::MissingFile(_))), "{r:?}");
}

#[test]
fn own_installer_is_only_returned_after_hash_check() {
    let e = Env::new();
    let exe = e.p("setup.exe");
    std::fs::write(&exe, b"MZ fake installer").expect("write");
    let m = manifest(&sha256_file(&exe).expect("hash"));
    let dep = m.get("tool").expect("dep");
    let prepared =
        install::prepare(dep, dep.latest().expect("rel"), &exe, &e.game(), &e.p("s")).expect("ok");
    assert!(matches!(prepared, Prepared::Installer { .. }));
    assert!(prepared.preview().runs_installer);

    let m = manifest(&"2".repeat(64));
    let dep = m.get("tool").expect("dep");
    assert!(install::prepare(dep, dep.latest().expect("rel"), &exe, &e.game(), &e.p("s")).is_err());
}

#[test]
fn uninstalling_something_we_did_not_install_is_an_error() {
    let e = Env::new();
    let j = Journal::new(&e.db, e.p("backups"));
    let r = install::uninstall(&j, &e.db, "loader", false);
    assert!(matches!(r, Err(InstallError::NotInstalled(_))));
}
