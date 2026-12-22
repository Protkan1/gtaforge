//! What a RAR archive may not do (release-blockers 41): be unpacked half
//! without a word, leave the folder, bring links, or fail without telling
//! the user what to do. Every refusal leaves nothing behind.

use std::path::{Path, PathBuf};

use gtaforge_core::deps::archive::ArchiveError;
use gtaforge_core::intake::{
    Imported, IntakeError, IntakeLimits, estimate, import, use_rar_worker,
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/archives")
        .join(name)
}

/// Imports through the worker process, as the app does. After an error the
/// staging folder must be empty.
fn read(path: &Path) -> Result<(tempfile::TempDir, Imported), IntakeError> {
    use_rar_worker(env!("CARGO_BIN_EXE_gtaforge-rar-worker").into(), vec![]);
    let t = tempfile::tempdir().expect("tmp");
    let st = t.path().join("st");
    match import(path, &st, IntakeLimits::default()) {
        Ok(i) => Ok((t, i)),
        Err(e) => {
            let left = std::fs::read_dir(&st).map_or(0, Iterator::count);
            assert_eq!(left, 0, "nothing stays after {e}");
            Err(e)
        }
    }
}

fn rels(i: &Imported) -> Vec<&str> {
    i.files.iter().map(|f| f.rel.as_str()).collect()
}

// --- a tiny RAR 4 writer for stored entries ---

const NEXT_VOLUME: u16 = 1;

struct File4 {
    name: &'static str,
    data: &'static [u8],
    flags: u16,
    method: u8,
    unpack: u8,
    host: u8,
    attr: u32,
    /// Wrong checksum.
    broken: bool,
}

fn file(name: &'static str, data: &'static [u8]) -> File4 {
    File4 {
        name,
        data,
        flags: 0,
        method: 0x30,
        unpack: 29,
        host: 2,
        attr: 0x20,
        broken: false,
    }
}

fn crc(b: &[u8]) -> u32 {
    let mut c = flate2::Crc::new();
    c.update(b);
    c.sum()
}

/// CRC-16 of the header, type, flags, size, body.
fn block(kind: u8, flags: u16, body: &[u8]) -> Vec<u8> {
    let mut b = vec![kind];
    b.extend(flags.to_le_bytes());
    b.extend(u16::try_from(7 + body.len()).expect("size").to_le_bytes());
    b.extend(body);
    let mut out = crc(&b).to_le_bytes()[..2].to_vec();
    out.extend(b);
    out
}

/// `end`: the flags of the closing block, `None` for none.
fn rar4(volume: bool, files: &[File4], end: Option<u16>) -> Vec<u8> {
    let mut out = b"Rar!\x1a\x07\x00".to_vec();
    out.extend(block(0x73, u16::from(volume), &[0; 6]));
    for f in files {
        let size = u32::try_from(f.data.len()).expect("size").to_le_bytes();
        let mut h = Vec::new();
        h.extend(size);
        h.extend(size);
        h.push(f.host);
        h.extend((crc(f.data) ^ u32::from(f.broken)).to_le_bytes());
        h.extend(0x5a21_0000u32.to_le_bytes());
        h.push(f.unpack);
        h.push(f.method);
        h.extend(u16::try_from(f.name.len()).expect("name").to_le_bytes());
        h.extend(f.attr.to_le_bytes());
        h.extend(f.name.as_bytes());
        out.extend(block(0x74, 0x8000 | f.flags, &h));
        out.extend(f.data);
    }
    if let Some(flags) = end {
        out.extend(block(0x7b, 0x4000 | flags, &[]));
    }
    out
}

fn put(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, bytes).expect("write");
    p
}

fn try_rar4(
    files: &[File4],
    end: Option<u16>,
) -> Result<(tempfile::TempDir, Imported), IntakeError> {
    let t = tempfile::tempdir().expect("tmp");
    read(&put(t.path(), "mod.rar", &rar4(false, files, end)))
}

#[test]
fn a_whole_rar4_archive_is_read() {
    let (_t, i) =
        try_rar4(&[file("a.txt", b"one"), file("d\\b.txt", b"two")], Some(0)).expect("ok");
    assert_eq!(rels(&i), ["a.txt", "d/b.txt"]);
    assert_eq!(std::fs::read(i.root.join("d/b.txt")).expect("b"), b"two");
}

#[test]
fn an_archive_cut_off_between_two_files_is_damaged_not_half() {
    // The reader alone would report one file and no error.
    let r = try_rar4(&[file("a.txt", b"one")], None);
    assert!(matches!(&r, Err(IntakeError::Damaged(n)) if n == "mod.rar"));
    assert_eq!(r.err().map(|e| e.code()), Some("E_INTAKE_DAMAGED"));

    // RAR 5: every way to cut the file is an error, never fewer files.
    let whole = std::fs::read(fixture("rar/copies.rar")).expect("fixture");
    let t = tempfile::tempdir().expect("tmp");
    let full = read(&fixture("rar/copies.rar"))
        .expect("whole")
        .1
        .files
        .len();
    for cut in (10..whole.len())
        .step_by(97)
        .chain([whole.len() - 8, whole.len() - 1])
    {
        let p = put(t.path(), "cut.rar", &whole[..cut]);
        match estimate(&p) {
            Ok(e) => assert_eq!(e.entries, full, "cut at {cut}"),
            Err(e) => assert!(matches!(e, IntakeError::Damaged(_)), "cut at {cut}: {e}"),
        }
    }
    let p = put(t.path(), "cut.rar", &whole[..whole.len() - 8]);
    assert!(matches!(read(&p), Err(IntakeError::Damaged(_))));
}

#[test]
fn a_checksum_error_is_reported_and_leaves_nothing() {
    let mut bad = file("b.txt", b"two");
    bad.broken = true;
    let r = try_rar4(&[file("a.txt", b"one"), bad], Some(0));
    assert!(matches!(r, Err(IntakeError::Damaged(_))));

    // In a set, the damaged part is named (data.bin runs through all three).
    let t = tempfile::tempdir().expect("tmp");
    for n in 1..=3 {
        let name = format!("set.part{n}.rar");
        let mut b = std::fs::read(fixture("rar-multipart").join(&name)).expect("fixture");
        if n == 2 {
            b[20_000] ^= 1;
        }
        put(t.path(), &name, &b);
    }
    let r = read(&t.path().join("set.part1.rar"));
    let Err(IntakeError::MissingPart(n)) = &r else {
        panic!("{:?}", r.err());
    };
    assert_eq!(n, "set.part1.rar – set.part3.rar");
}

#[test]
fn a_missing_last_part_is_noticed_also_between_two_files() {
    // Each volume holds whole files, so nothing is split across them.
    let t = tempfile::tempdir().expect("tmp");
    let one = rar4(true, &[file("a.txt", b"one")], Some(NEXT_VOLUME));
    let two = rar4(true, &[file("b.txt", b"two")], Some(0));
    let p = put(t.path(), "m.part1.rar", &one);
    let r = read(&p);
    assert!(
        matches!(&r, Err(IntakeError::MissingPart(n)) if n == "m.part2.rar"),
        "{:?}",
        r.err()
    );
    // Only the second part: the first one is asked for.
    let alone = tempfile::tempdir().expect("tmp");
    let copy = std::fs::read(fixture("rar-multipart/set.part2.rar")).expect("fixture");
    let r = read(&put(alone.path(), "set.part2.rar", &copy));
    assert!(
        matches!(&r, Err(IntakeError::MissingPart(n)) if n == "set.part1.rar"),
        "{:?}",
        r.err()
    );
    // A second part that is cut off is named.
    put(t.path(), "m.part2.rar", &two[..two.len() - 7]);
    let r = read(&p);
    assert!(
        matches!(&r, Err(IntakeError::MissingPart(n)) if n == "m.part2.rar"),
        "{:?}",
        r.err()
    );
    put(t.path(), "m.part2.rar", &two);
    assert_eq!(rels(&read(&p).expect("whole").1), ["a.txt", "b.txt"]);
}

#[test]
fn passwords_are_told_before_anything_is_written() {
    for n in ["rar/password.rar", "rar/password-names.rar"] {
        let p = fixture(n);
        assert!(
            matches!(estimate(&p), Err(IntakeError::Encrypted(_))),
            "{n}"
        );
        assert!(matches!(read(&p), Err(IntakeError::Encrypted(_))), "{n}");
    }
}

#[test]
fn names_that_leave_the_folder_are_refused() {
    for name in [
        "../evil.asi",
        "a/../../evil.asi",
        "C:\\evil.asi",
        "\\evil.asi",
        "x.txt:s",
        "NUL",
    ] {
        let r = try_rar4(&[file("a.txt", b"one"), file(name, b"x")], Some(0));
        assert!(
            matches!(&r, Err(IntakeError::Archive(ArchiveError::UnsafeName(_)))),
            "{name}: {:?}",
            r.err()
        );
    }
}

#[test]
fn links_out_of_the_archive_are_refused() {
    let unix = File4 {
        host: 3,
        attr: 0o120_777,
        ..file("link", b"../../target")
    };
    let windows = File4 {
        attr: 0x420,
        ..file("link", b"x")
    };
    for f in [unix, windows] {
        let r = try_rar4(&[file("a.txt", b"one"), f], Some(0));
        assert!(
            matches!(&r, Err(IntakeError::Archive(ArchiveError::Symlink(_)))),
            "{:?}",
            r.err()
        );
    }
    assert!(matches!(
        read(&fixture("rar/junction.rar")),
        Err(IntakeError::Archive(ArchiveError::Symlink(_)))
    ));
}

#[test]
fn kinds_that_cannot_be_read_ask_the_user_to_unpack() {
    let solid = File4 {
        flags: 0x10,
        method: 0x33,
        ..file("b.txt", b"two")
    };
    let old = File4 {
        method: 0x33,
        unpack: 20,
        ..file("b.txt", b"two")
    };
    for f in [solid, old] {
        let r = try_rar4(&[file("a.txt", b"one"), f], Some(0));
        let Err(e) = r else { panic!("not refused") };
        assert_eq!(e.code(), "E_INTAKE_UNREADABLE", "{e}");
        assert_eq!(e.detail(), "mod.rar");
    }
}

#[test]
fn files_stored_once_and_solid_archives_are_complete() {
    for n in ["rar/copies.rar", "rar/solid.rar"] {
        let est = estimate(&fixture(n)).expect("estimate");
        assert_eq!((est.entries, est.unpacked), (3, 3000 + 3000 + 4400), "{n}");
        let (_t, i) = read(&fixture(n)).expect(n);
        assert_eq!(rels(&i), ["a.bin", "readme.txt", "sub/b.bin"], "{n}");
        let get = |f: &str| std::fs::read(i.root.join(f)).expect(f);
        assert_eq!(get("a.bin").len(), 3000);
        assert_eq!(get("a.bin"), get("sub/b.bin"), "{n}");
    }
}
