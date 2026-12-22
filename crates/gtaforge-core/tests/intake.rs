//! Intake: safe unpacking of dropped folders and archives. Fixtures are built
//! in code; nothing here is a real mod.

use std::io::{Cursor, Write};
use std::path::Path;

use gtaforge_core::deps::archive::{ArchiveError, Limits};
use gtaforge_core::intake::{IntakeError, IntakeLimits, Phase, SourceKind, sniff_archive};

/// RAR archives are read by the worker process, as in the app
/// (`tests/rar_in_process.rs` covers the in-process path).
fn worker() {
    gtaforge_core::intake::use_rar_worker(env!("CARGO_BIN_EXE_gtaforge-rar-worker").into(), vec![]);
}

/// Registers the worker, then returns `f`.
fn w<T>(f: T) -> T {
    worker();
    f
}

fn import(
    source: &Path,
    staging: &Path,
    limits: IntakeLimits,
) -> Result<gtaforge_core::intake::Imported, IntakeError> {
    worker();
    gtaforge_core::intake::import(source, staging, limits)
}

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
        let imp = match import(Path::new(p), t.path(), limits) {
            // Kinds the reader does not know: the user unpacks those.
            Err(e @ IntakeError::Unreadable { .. }) => {
                println!("not readable: {e}");
                continue;
            }
            r => r.unwrap_or_else(|e| panic!("{p}: {e}")),
        };
        let total: u64 = imp.files.iter().map(|f| f.size).sum();
        println!("{} files, {total} bytes", imp.files.len());
        std::fs::remove_dir_all(t.path().join(&imp.id)).expect("clean");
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
    let r = w(gtaforge_core::intake::import_cancellable)(
        &src,
        &staging,
        IntakeLimits::default(),
        &cancel,
    );
    assert!(matches!(r, Err(IntakeError::Cancelled)), "{r:?}");
    let left: Vec<_> = std::fs::read_dir(&staging)
        .map(|d| d.flatten().collect())
        .unwrap_or_default();
    assert!(left.is_empty(), "staging cleaned up");
    let ok = w(gtaforge_core::intake::import_cancellable)(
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

// --- M4.5a: multi-part sets (A45), estimates and limits (A44), progress ---

const FIXTURE_DATA_SHA: &str = "d060a877edc4837c1b0a5cd174176fc6332d1b86e486d8bd2b30d13878653b47";

fn rar_fixtures() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/archives/rar-multipart")
}

/// Copies fixture files into a fresh folder (so tests can leave parts out).
fn copy_parts(to: &Path, names: &[&str]) {
    for n in names {
        std::fs::copy(rar_fixtures().join(n), to.join(n)).expect("copy fixture");
    }
}

fn data_sha(imp: &gtaforge_core::intake::Imported) -> String {
    gtaforge_core::hash::sha256_file(&imp.root.join("data.bin")).expect("hash")
}

#[test]
fn a_rar_set_is_read_from_any_part() {
    let t = tempfile::tempdir().expect("tmp");
    let d = t.path().join("in");
    std::fs::create_dir_all(&d).expect("mkdir");
    copy_parts(&d, &["set.part1.rar", "set.part2.rar", "set.part3.rar"]);
    let est = w(gtaforge_core::intake::estimate)(&d.join("set.part2.rar")).expect("estimate");
    assert_eq!(est.parts, 3);
    assert_eq!(est.name, "set.part1.rar");
    assert_eq!(est.entries, 2);
    assert!(est.unpacked >= 100_000 && est.unpacked < 100_200, "{est:?}");
    assert!(!est.needs_confirmation());
    let imp = import(
        &d.join("set.part2.rar"),
        &t.path().join("st"),
        IntakeLimits::default(),
    )
    .expect("import");
    assert_eq!(imp.kind, SourceKind::Rar);
    assert_eq!(rels(&imp), vec!["data.bin", "readme.txt"]);
    assert_eq!(data_sha(&imp), FIXTURE_DATA_SHA);
    // From another part: same content, same id.
    let again = import(
        &d.join("set.part1.rar"),
        &t.path().join("st2"),
        IntakeLimits::default(),
    )
    .expect("again");
    assert_eq!(data_sha(&again), FIXTURE_DATA_SHA);
    assert_eq!(again.id, imp.id, "one id for the whole set");
}

#[test]
fn old_rar_volume_naming_works() {
    let t = tempfile::tempdir().expect("tmp");
    copy_parts(t.path(), &["old.rar", "old.r00", "old.r01"]);
    let imp = import(
        &t.path().join("old.r01"),
        &t.path().join("st"),
        IntakeLimits::default(),
    )
    .expect("import");
    assert_eq!(data_sha(&imp), FIXTURE_DATA_SHA);
    assert_eq!(imp.source_name, "old.rar");
}

#[test]
fn a_missing_rar_part_is_named() {
    let t = tempfile::tempdir().expect("tmp");
    copy_parts(t.path(), &["set.part1.rar", "set.part3.rar"]);
    let est = w(gtaforge_core::intake::estimate)(&t.path().join("set.part1.rar"));
    assert!(
        matches!(&est, Err(IntakeError::MissingPart(n)) if n == "set.part2.rar"),
        "{est:?}"
    );
    let r = import(
        &t.path().join("set.part3.rar"),
        &t.path().join("st"),
        IntakeLimits::default(),
    );
    assert!(
        matches!(&r, Err(IntakeError::MissingPart(n)) if n == "set.part2.rar"),
        "{r:?}"
    );
    assert_eq!(r.err().map(|e| e.code()), Some("E_INTAKE_MISSING_PART"));
}

/// Splits `data` into `name.001`, `name.002`, … like 7-Zip's split option.
fn split(dir: &Path, name: &str, data: &[u8], size: usize) -> Vec<std::path::PathBuf> {
    data.chunks(size)
        .enumerate()
        .map(|(i, c)| {
            let p = dir.join(format!("{name}.{:03}", i + 1));
            write(&p, c);
            p
        })
        .collect()
}

fn noise(n: usize) -> Vec<u8> {
    let mut x: u32 = 7;
    (0..n)
        .map(|_| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (x >> 16) as u8
        })
        .collect()
}

#[test]
fn byte_split_7z_and_zip_sets_unpack_and_a_cut_set_is_noticed() {
    let t = tempfile::tempdir().expect("tmp");
    let big = noise(50_000);
    for (ext, bytes) in [
        (
            "7z",
            sevenz_bytes(&[("pack/dlc.rpf", &big), ("readme.txt", b"hi")]),
        ),
        (
            "zip",
            zip_bytes(&[("pack/dlc.rpf", &big), ("readme.txt", b"hi")]),
        ),
    ] {
        let d = t.path().join(ext);
        let parts = split(&d, &format!("Map.{ext}"), &bytes, 16_000);
        assert!(parts.len() >= 3, "{ext}");
        let est = w(gtaforge_core::intake::estimate)(&parts[1]).expect("estimate");
        assert_eq!((est.parts, est.entries), (parts.len(), 2), "{ext}");
        assert_eq!(est.unpacked, 50_002, "{ext}");
        let imp = import(
            &parts[1],
            &t.path().join(format!("st-{ext}")),
            IntakeLimits::default(),
        )
        .expect("import");
        assert_eq!(rels(&imp), vec!["pack/dlc.rpf", "readme.txt"], "{ext}");
        assert_eq!(
            std::fs::read(imp.root.join("pack/dlc.rpf")).expect("read"),
            big,
            "{ext}"
        );
        // Without the last part the archive is incomplete.
        std::fs::remove_file(parts.last().expect("last")).expect("rm");
        let missing = format!("Map.{ext}.{:03}", parts.len());
        let r = import(
            &parts[0],
            &t.path().join(format!("cut-{ext}")),
            IntakeLimits::default(),
        );
        assert!(
            matches!(&r, Err(IntakeError::MissingPart(n)) if *n == missing),
            "{ext}: {r:?}"
        );
    }
}

#[test]
fn the_estimate_counts_listed_content_and_folders() {
    let t = tempfile::tempdir().expect("tmp");
    let z = t.path().join("m.zip");
    write(
        &z,
        &zip_bytes(&[("a.bin", &[1u8; 3000]), ("b/c.txt", b"12345")]),
    );
    let est = w(gtaforge_core::intake::estimate)(&z).expect("zip");
    assert_eq!(
        (est.kind, est.entries, est.unpacked, est.parts),
        (SourceKind::Zip, 2, 3005, 1)
    );
    let f = t.path().join("folder");
    write(&f.join("x/y.bin"), &[0u8; 10]);
    write(&f.join("z.txt"), b"abc");
    let est = w(gtaforge_core::intake::estimate)(&f).expect("folder");
    assert_eq!(
        (est.kind, est.entries, est.unpacked),
        (SourceKind::Folder, 2, 13)
    );
}

#[test]
fn confirmed_limits_follow_the_estimate_and_keep_the_ratio_check() {
    use gtaforge_core::intake::CONFIRM_ABOVE;
    let d = IntakeLimits::default();
    assert_eq!(
        IntakeLimits::for_estimate(CONFIRM_ABOVE)
            .archive
            .max_total_bytes,
        d.archive.max_total_bytes
    );
    let est = 28 << 30;
    let c = IntakeLimits::for_estimate(est);
    assert_eq!(c.archive.max_total_bytes, est + d.archive.max_total_bytes);
    assert_eq!(c.archive.max_file_bytes, c.archive.max_total_bytes);
    assert_eq!(c.archive.max_ratio, d.archive.max_ratio);
    assert_eq!(c.archive.max_entries, 200_000);
    // The ratio check still stops a bomb under confirmed limits.
    let t = tempfile::tempdir().expect("tmp");
    let z = t.path().join("bomb.zip");
    write(&z, &zip_bytes(&[("zeros.bin", &vec![0u8; 4 << 20])]));
    let r = import(&z, &t.path().join("st"), c);
    assert!(
        matches!(r, Err(IntakeError::Archive(ArchiveError::TooLarge(_)))),
        "{r:?}"
    );
}

#[test]
fn progress_reports_growing_byte_counts() {
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    let t = tempfile::tempdir().expect("tmp");
    let z = t.path().join("m.7z");
    let big = noise(3 << 20);
    write(&z, &sevenz_bytes(&[("a.bin", &big), ("b.bin", b"tail")]));
    let seen = Mutex::new(Vec::new());
    let imp = w(gtaforge_core::intake::import_with_progress)(
        &z,
        &t.path().join("st"),
        IntakeLimits::default(),
        &AtomicBool::new(false),
        &|ph, n| {
            if ph == Phase::Unpacking {
                seen.lock().expect("lock").push(n);
            }
        },
    )
    .expect("import");
    let seen = seen.into_inner().expect("seen");
    assert!(seen.len() >= 3, "{seen:?}");
    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "never goes back");
    assert_eq!(seen.last().copied(), Some((3 << 20) + 4));
    assert_eq!(imp.files.len(), 2);
}

#[test]
fn a_solid_bomb_is_refused_from_its_listing_before_writing() {
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    let t = tempfile::tempdir().expect("tmp");
    let z = t.path().join("bomb.7z");
    write(&z, &sevenz_bytes(&[("zeros.bin", &vec![0u8; 8 << 20])]));
    let est = w(gtaforge_core::intake::estimate)(&z).expect("estimate");
    let written = Mutex::new(0u64);
    let r = w(gtaforge_core::intake::import_with_progress)(
        &z,
        &t.path().join("st"),
        IntakeLimits::for_estimate(est.unpacked),
        &AtomicBool::new(false),
        &|ph, n| {
            if ph == Phase::Unpacking {
                *written.lock().expect("lock") = n;
            }
        },
    );
    assert!(
        matches!(&r, Err(IntakeError::Archive(ArchiveError::TooLarge(m))) if m.contains("ratio")),
        "{r:?}"
    );
    assert_eq!(*written.lock().expect("lock"), 0, "nothing was unpacked");
}

/// Owner's machine: a real large RAR set (`GTAFORGE_BIG_RAR`, the M4.5a
/// test archive) reports progress from the start and at least every 2 s
/// (owner re-test 2026-12-04: the bar stood still for 30 s, because the id
/// read had no progress and the RAR library then used set a file to its
/// full size first).
#[test]
#[ignore = "needs a large real archive"]
fn real_large_rar_progress_is_steady() {
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    let p = std::path::PathBuf::from(std::env::var("GTAFORGE_BIG_RAR").expect("env"));
    let est = w(gtaforge_core::intake::estimate)(&p).expect("estimate");
    let t = tempfile::tempdir_in(p.parent().expect("dir")).expect("tmp");
    let t0 = std::time::Instant::now();
    let seen = Mutex::new(Vec::new());
    w(gtaforge_core::intake::import_with_progress)(
        &p,
        t.path(),
        IntakeLimits::for_estimate(est.unpacked),
        &AtomicBool::new(false),
        &|ph, n| {
            let mut v = seen.lock().expect("lock");
            if v.last()
                .is_none_or(|l: &(u128, Phase, u64)| t0.elapsed().as_millis() - l.0 >= 1000)
            {
                v.push((t0.elapsed().as_millis(), ph, n));
            }
        },
    )
    .expect("import");
    let seen = seen.into_inner().expect("seen");
    for (ms, ph, n) in &seen {
        println!("{ms:>6} ms {ph:?} {:>6} MiB", n >> 20);
    }
    assert!(seen.first().is_some_and(|f| f.0 < 2000), "late start");
    assert!(
        seen.iter()
            .any(|e| e.1 == Phase::Unpacking && e.2 > 0 && e.2 < est.unpacked),
        "no unpacking progress"
    );
    // Something is reported at least every 2 s, and it never goes back
    // within a phase.
    assert!(seen.windows(2).all(|w| w[1].0 - w[0].0 <= 2000), "gap");
    assert!(
        seen.windows(2)
            .all(|w| w[0].1 != w[1].1 || w[0].2 <= w[1].2),
        "back"
    );
}

/// Zip with a chosen compression per entry.
fn zip_with(entries: &[(&str, &[u8], zip::CompressionMethod)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data, method) in entries {
        w.start_file(
            *name,
            zip::write::SimpleFileOptions::default().compression_method(*method),
        )
        .expect("start");
        w.write_all(data).expect("write");
    }
    w.finish().expect("finish").into_inner()
}

/// Owner, 2026-12-12 (NVE): the archives inside an archive count in the
/// estimate, read from their own listings without unpacking where they are
/// stored uncompressed (deeper levels too), else by their own size; the
/// import fits the budget made from that total.
#[test]
fn nested_archives_count_in_the_estimate_and_the_budget() {
    use zip::CompressionMethod::{Deflated, Stored};
    let t = tempfile::tempdir().expect("tmp");
    let deeper = zip_with(&[("deep.bin", &[1u8; 3000], Stored)]);
    let part_one = zip_with(&[
        ("content/a.rpf", &[2u8; 5000], Stored),
        ("content/deeper.zip", &deeper, Stored),
    ]);
    // Not very compressible, so the ratio check lets it through.
    let noise: Vec<u8> = (0..7000u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    let part_two = zip_with(&[("content/b.rpf", &noise, Deflated)]);
    let z = t.path().join("pack.zip");
    write(
        &z,
        &zip_with(&[
            ("1. Part One.oiv", &part_one, Stored),
            ("2. Part Two.oiv", &part_two, Deflated),
            ("readme.txt", b"hello", Deflated),
        ]),
    );
    let est = w(gtaforge_core::intake::estimate)(&z).expect("estimate");
    let outer = (part_one.len() + part_two.len() + 5) as u64;
    assert_eq!(est.unpacked, outer);
    // Part one listed in place (5000 + its zip), its zip listed too (3000);
    // part two is compressed: its own size stands for it.
    let one = 5000 + deeper.len() as u64 + 3000;
    assert_eq!(est.nested, one + part_two.len() as u64);
    assert_eq!(est.nested_count, 3);
    assert!(!est.nested_exact);
    assert_eq!(est.budget(), outer + est.nested);
    // The byte count shown never goes back, even when a nested archive is
    // replaced by its content (the NVE strip went 18 → 15 → 17 GB).
    let seen = std::sync::Mutex::new(Vec::new());
    let imp = w(gtaforge_core::intake::import_with_progress)(
        &z,
        &t.path().join("st"),
        IntakeLimits::for_estimate(est.budget()),
        &std::sync::atomic::AtomicBool::new(false),
        &|ph, n| {
            if ph == Phase::Unpacking {
                seen.lock().expect("lock").push(n);
            }
        },
    )
    .expect("import");
    assert!(imp.files.iter().any(|f| f.rel.ends_with("deep.bin")));
    let seen = seen.into_inner().expect("seen");
    assert!(
        seen.windows(2).all(|w| w[0] <= w[1]),
        "never goes back: {seen:?}"
    );
}

/// The larger budget does not weaken the bomb check: a highly compressed
/// file inside a nested archive is still refused by its ratio.
#[test]
fn a_bomb_inside_a_nested_archive_is_still_refused() {
    use zip::CompressionMethod::{Deflated, Stored};
    let t = tempfile::tempdir().expect("tmp");
    let bomb = zip_with(&[("zeros.bin", &vec![0u8; 8 << 20], Deflated)]);
    let z = t.path().join("outer.zip");
    write(&z, &zip_with(&[("inner.oiv", &bomb, Stored)]));
    let est = w(gtaforge_core::intake::estimate)(&z).expect("estimate");
    assert!(est.nested >= 8 << 20, "listed in place: {est:?}");
    assert!(est.nested_exact);
    let r = import(
        &z,
        &t.path().join("st"),
        IntakeLimits::for_estimate(est.budget()),
    );
    assert!(
        matches!(&r, Err(IntakeError::Archive(ArchiveError::TooLarge(_)))),
        "{r:?}"
    );
}
