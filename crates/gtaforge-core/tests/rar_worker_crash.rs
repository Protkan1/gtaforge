//! A RAR worker that dies without a result (as on a crash in the UnRAR
//! library) fails the import; the calling process lives on.

#![cfg(windows)]

use std::path::Path;

use gtaforge_core::intake::{IntakeLimits, import, use_rar_worker};

#[test]
fn a_crashed_worker_is_an_error_not_a_crash() {
    // `cmd /c exit 3 rem <request>`: ends at once with code 3, no output.
    use_rar_worker(
        "cmd".into(),
        vec!["/c".into(), "exit".into(), "3".into(), "rem".into()],
    );
    let t = tempfile::tempdir().expect("tmp");
    let fx = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/archives/rar-multipart");
    for n in ["set.part1.rar", "set.part2.rar", "set.part3.rar"] {
        std::fs::copy(fx.join(n), t.path().join(n)).expect("copy fixture");
    }
    let est = gtaforge_core::intake::estimate(&t.path().join("set.part1.rar"));
    assert_eq!(est.err().map(|e| e.code()), Some("E_ARCHIVE_INVALID"));
    let r = import(
        &t.path().join("set.part1.rar"),
        &t.path().join("st"),
        IntakeLimits::default(),
    );
    let e = r.expect_err("error");
    assert_eq!(e.code(), "E_ARCHIVE_INVALID");
    assert!(e.to_string().contains("RAR library stopped"), "{e}");
}
