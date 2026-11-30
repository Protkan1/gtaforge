//! Intake: safe unpacking of dropped folders and archives. Fixtures are built
//! in code; nothing here is a real mod.

use std::io::{Cursor, Write};
use std::path::Path;

use gtaforge_core::deps::archive::{ArchiveError, Limits};
use gtaforge_core::intake::{IntakeError, IntakeLimits, SourceKind, import, sniff_archive};

fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        w.start_file(*name, zip::write::SimpleFileOptions::default())
            .expect("start");
        w.write_all(data).expect("write");
    }
    w.finish().expect("finish").into_inner()
}

fn sevenz_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = sevenz_rust2::ArchiveWriter::new(Cursor::new(Vec::new())).expect("7z");
    for (name, data) in entries {
        w.push_archive_entry(sevenz_rust2::ArchiveEntry::new_file(name), Some(*data))
            .expect("push");
    }
    w.finish().expect("finish").into_inner()
}

fn write(path: &Path, data: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(path, data).expect("write");
}

fn rels(imp: &gtaforge_core::intake::Imported) -> Vec<&str> {
    imp.files.iter().map(|f| f.rel.as_str()).collect()
}

#[test]
fn sniffs_by_magic_not_extension() {
    let t = tempfile::tempdir().expect("tmp");
    let z = t.path().join("a.7z");
    write(&z, &zip_bytes(&[("x", b"1")]));
    assert_eq!(sniff_archive(&z).expect("sniff"), Some(SourceKind::Zip));
    let s = t.path().join("b.zip");
    write(&s, &sevenz_bytes(&[("x", b"1")]));
    assert_eq!(
        sniff_archive(&s).expect("sniff"),
        Some(SourceKind::SevenZip)
    );
    let r = t.path().join("c.bin");
    write(&r, b"Rar!\x1a\x07\x01\x00junk");
    assert_eq!(sniff_archive(&r).expect("sniff"), Some(SourceKind::Rar));
    let n = t.path().join("d.zip");
    write(&n, b"not an archive");
    assert_eq!(sniff_archive(&n).expect("sniff"), None);
}

#[test]
fn zip_with_nested_7z_and_zip_is_fully_unpacked() {
    let t = tempfile::tempdir().expect("tmp");
    let inner_zip = zip_bytes(&[("deep/readme.txt", b"hello")]);
    let inner_7z = sevenz_bytes(&[
        ("Add-On/car/dlc.rpf", b"7FPR...not real"),
        ("Add-On/install.txt", b"put it in lml"),
    ]);
    let outer = zip_bytes(&[
        ("Car v1/Legacy.7z", &inner_7z),
        ("Car v1/extras.zip", &inner_zip),
        ("Car v1/notes.txt", b"n"),
    ]);
    let src = t.path().join("download.zip");
    write(&src, &outer);
    let staging = t.path().join("staging");
    let imp = import(&src, &staging, IntakeLimits::default()).expect("import");
    assert_eq!(imp.kind, SourceKind::Zip);
    assert_eq!(
        rels(&imp),
        [
            "Car v1/Legacy.7z/Add-On/car/dlc.rpf",
            "Car v1/Legacy.7z/Add-On/install.txt",
            "Car v1/extras.zip/deep/readme.txt",
            "Car v1/notes.txt",
        ]
    );
    assert!(imp.root.starts_with(staging.join(&imp.id)));
    assert_eq!(
        std::fs::read(imp.root.join("Car v1/extras.zip/deep/readme.txt")).expect("read"),
        b"hello"
    );
}

#[test]
fn folder_import_copies_without_touching_the_source() {
    let t = tempfile::tempdir().expect("tmp");
    let src = t.path().join("My Car");
    write(&src.join("stream/car.yft"), b"RSC7");
    write(&src.join("data/vehicles.meta"), b"<x/>");
    write(&src.join("pack.zip"), &zip_bytes(&[("a.txt", b"a")]));
    let imp = import(&src, &t.path().join("st"), IntakeLimits::default()).expect("import");
    assert_eq!(imp.kind, SourceKind::Folder);
    assert_eq!(
        rels(&imp),
        ["data/vehicles.meta", "pack.zip/a.txt", "stream/car.yft"]
    );
    assert!(src.join("pack.zip").is_file(), "source folder is unchanged");
    // Same content, same id.
    let again = import(&src, &t.path().join("st"), IntakeLimits::default()).expect("again");
    assert_eq!(again.id, imp.id);
}

#[test]
fn nesting_deeper_than_the_limit_is_refused() {
    let t = tempfile::tempdir().expect("tmp");
    let mut data = zip_bytes(&[("leaf.txt", b"x")]);
    for _ in 0..3 {
        data = zip_bytes(&[("n.zip", &data)]);
    }
    let src = t.path().join("deep.zip");
    write(&src, &data);
    let limits = IntakeLimits {
        max_depth: 2,
        ..IntakeLimits::default()
    };
    assert!(matches!(
        import(&src, &t.path().join("st"), limits),
        Err(IntakeError::TooDeep(2))
    ));
    let ok = import(&src, &t.path().join("st2"), IntakeLimits::default()).expect("depth 3 is fine");
    assert_eq!(rels(&ok), ["n.zip/n.zip/n.zip/leaf.txt"]);
}

#[test]
fn zip_slip_is_refused_also_when_nested() {
    let t = tempfile::tempdir().expect("tmp");
    let evil = zip_bytes(&[("../../evil.asi", b"MZ")]);
    let outer = zip_bytes(&[("ok/inner.zip", &evil)]);
    let src = t.path().join("x.zip");
    write(&src, &outer);
    let r = import(&src, &t.path().join("st"), IntakeLimits::default());
    assert!(
        matches!(r, Err(IntakeError::Archive(ArchiveError::UnsafeName(_)))),
        "{r:?}"
    );
    assert!(!t.path().join("evil.asi").exists());
}

#[test]
fn sevenz_traversal_names_are_refused() {
    let t = tempfile::tempdir().expect("tmp");
    let src = t.path().join("x.7z");
    write(&src, &sevenz_bytes(&[("../evil.dll", b"MZ")]));
    let r = import(&src, &t.path().join("st"), IntakeLimits::default());
    assert!(
        matches!(r, Err(IntakeError::Archive(ArchiveError::UnsafeName(_)))),
        "{r:?}"
    );
}

#[test]
fn size_limits_count_written_bytes_across_nested_archives() {
    let t = tempfile::tempdir().expect("tmp");
    let big = vec![7u8; 600];
    let inner = sevenz_bytes(&[("a.bin", &big), ("b.bin", &big)]);
    let src = t.path().join("x.zip");
    write(&src, &zip_bytes(&[("in.7z", &inner)]));
    let limits = IntakeLimits {
        archive: Limits {
            max_total_bytes: 1_000,
            max_ratio: 10_000,
            ..Limits::default()
        },
        ..IntakeLimits::default()
    };
    let r = import(&src, &t.path().join("st"), limits);
    assert!(
        matches!(r, Err(IntakeError::Archive(ArchiveError::TooLarge(_)))),
        "{r:?}"
    );
}

#[test]
fn compression_bombs_are_refused() {
    let t = tempfile::tempdir().expect("tmp");
    let zeros = vec![0u8; 4 << 20];
    let src = t.path().join("bomb.7z");
    write(&src, &sevenz_bytes(&[("z.bin", &zeros)]));
    let r = import(&src, &t.path().join("st"), IntakeLimits::default());
    assert!(
        matches!(r, Err(IntakeError::Archive(ArchiveError::TooLarge(_)))),
        "{r:?}"
    );
}

#[test]
fn unsupported_and_broken_inputs_are_errors() {
    let t = tempfile::tempdir().expect("tmp");
    let txt = t.path().join("readme.txt");
    write(&txt, b"hello");
    assert!(matches!(
        import(&txt, &t.path().join("st"), IntakeLimits::default()),
        Err(IntakeError::Unsupported(_))
    ));
    let rar = t.path().join("broken.rar");
    write(&rar, b"Rar!\x1a\x07\x01\x00garbage garbage garbage");
    assert!(import(&rar, &t.path().join("st"), IntakeLimits::default()).is_err());
    let z = t.path().join("broken.zip");
    write(&z, b"PK\x03\x04garbage");
    assert!(import(&z, &t.path().join("st"), IntakeLimits::default()).is_err());
}

/// Real RAR archives on the test machine (not in the repo):
/// `GTAFORGE_TEST_RAR=<path>;<path> cargo test -p gtaforge-core --test intake -- --ignored`
#[test]
#[ignore = "needs real RAR files via GTAFORGE_TEST_RAR"]
fn real_rar_archives_unpack() {
    let Ok(list) = std::env::var("GTAFORGE_TEST_RAR") else {
        return;
    };
    let t = tempfile::tempdir().expect("tmp");
    for p in list.split(';').filter(|p| !p.is_empty()) {
        let limits = IntakeLimits {
            archive: Limits {
                max_entries: 20_000,
                max_total_bytes: 8 << 30,
                ..Limits::default()
            },
            ..IntakeLimits::default()
        };
        let imp = import(Path::new(p), t.path(), limits).expect("import");
        let total: u64 = imp.files.iter().map(|f| f.size).sum();
        println!("{} files, {total} bytes", imp.files.len());
        assert_eq!(imp.kind, SourceKind::Rar);
        assert!(!imp.files.is_empty());
    }
}

#[test]
fn cancelling_stops_and_removes_the_staging_folder() {
    use std::sync::atomic::AtomicBool;
    let t = tempfile::tempdir().expect("tmp");
    let src = t.path().join("x.7z");
    write(
        &src,
        &sevenz_bytes(&[("a.bin", b"aaaa"), ("b.bin", b"bbbb")]),
    );
    let staging = t.path().join("st");
    let cancel = AtomicBool::new(true);
    let r =
        gtaforge_core::intake::import_cancellable(&src, &staging, IntakeLimits::default(), &cancel);
    assert!(matches!(r, Err(IntakeError::Cancelled)), "{r:?}");
    let left: Vec<_> = std::fs::read_dir(&staging)
        .map(|d| d.flatten().collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "staging cleaned up");
    let ok = gtaforge_core::intake::import_cancellable(
        &src,
        &staging,
        IntakeLimits::default(),
        &AtomicBool::new(false),
    );
    assert!(ok.is_ok());
}

#[test]
fn locked_files_count_as_transient_other_errors_do_not() {
    use gtaforge_core::intake::IntakeError;
    let denied = IntakeError::Io(std::io::Error::from_raw_os_error(5));
    let sharing = IntakeError::Io(std::io::Error::from_raw_os_error(32));
    let missing = IntakeError::Io(std::io::Error::from(std::io::ErrorKind::NotFound));
    assert!(denied.is_transient());
    assert!(sharing.is_transient());
    assert!(!missing.is_transient());
    assert!(!IntakeError::Cancelled.is_transient());
    assert!(!IntakeError::Encrypted("x".into()).is_transient());
}

/// M3 finding: a readme.docx or a NuGet package is a zip file, but it is a
/// document / developer package, not part of the mod: kept as one file.
#[test]
fn zip_based_documents_are_not_unpacked() {
    let t = tempfile::tempdir().expect("tmp");
    let docx = zip_bytes(&[("word/document.xml", b"<w/>")]);
    let nupkg = zip_bytes(&[("lib/x.dll", b"MZ")]);
    let src = t.path().join("Trainer.zip");
    write(
        &src,
        &zip_bytes(&[
            ("TrainerV.asi", b"MZ"),
            ("readme.docx", &docx),
            ("dev/Lib.2.2.0.nupkg", &nupkg),
        ]),
    );
    let imp = import(&src, &t.path().join("st"), IntakeLimits::default()).expect("import");
    let mut r = rels(&imp);
    r.sort_unstable();
    assert_eq!(r, ["TrainerV.asi", "dev/Lib.2.2.0.nupkg", "readme.docx"]);
}
