//! RAR read in this process (no worker registered), while other threads
//! allocate: before the fix in `third_party/unrar` (PATCHES.md) every one of
//! these crashed the test process with an access violation within a few
//! dozen archives.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gtaforge_core::intake::{IntakeLimits, estimate, import};

fn fixtures() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/archives/rar-multipart")
}

/// Threads that allocate and free all the time, so memory just past a
/// buffer is often unmapped.
fn churn() -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    for _ in 0..4 {
        let stop = stop.clone();
        std::thread::spawn(move || {
            let mut v: Vec<Vec<u8>> = Vec::new();
            while !stop.load(Ordering::Relaxed) {
                v.push(vec![7u8; 1 + (v.len() * 37) % 5000]);
                if v.len() > 2000 {
                    v.clear();
                }
            }
        });
    }
    stop
}

fn repeat(f: impl Fn(&Path, usize)) {
    let stop = churn();
    let t = tempfile::tempdir().expect("tmp");
    for n in [
        "set.part1.rar",
        "set.part2.rar",
        "set.part3.rar",
        "old.rar",
        "old.r00",
        "old.r01",
    ] {
        std::fs::copy(fixtures().join(n), t.path().join(n)).expect("copy fixture");
    }
    for i in 0..60 {
        f(t.path(), i);
    }
    stop.store(true, Ordering::Relaxed);
}

#[test]
fn listing_multi_part_sets_repeatedly() {
    repeat(|d, _| {
        estimate(&d.join("set.part1.rar")).expect("estimate");
        estimate(&d.join("old.rar")).expect("estimate");
    });
}

#[test]
fn unpacking_multi_part_sets_repeatedly() {
    repeat(|d, i| {
        let st = d.join(format!("st{i}"));
        let limits = IntakeLimits {
            rar_stream_above: if i % 2 == 0 { 0 } else { u64::MAX },
            ..IntakeLimits::default()
        };
        import(&d.join("set.part2.rar"), &st, limits).expect("import");
        std::fs::remove_dir_all(&st).expect("clean");
    });
}
