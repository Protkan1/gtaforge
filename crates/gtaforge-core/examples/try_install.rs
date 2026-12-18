//! Installs one mod into a game folder and takes it out again, outside the
//! app (developer tool). Use a copy of the game folder, never the real one.
//!
//! `cargo run -p gtaforge-core --example try_install -- <archive> <work> <game>`
//! imports `<archive>` into `<work>/store`, keeps its own database, journal
//! and backups below `<work>`, installs into `<game>`, prints what was
//! written, then uninstalls and checks that `<game>` is as before.

use std::collections::BTreeMap;
use std::path::Path;

use gtaforge_core::db::Db;
use gtaforge_core::engine::{self, Handler};
use gtaforge_core::intake::{IntakeLimits, import};
use gtaforge_core::journal::Journal;
use gtaforge_core::mod_install::{self, BatchMod};
use gtaforge_core::modtree::ModTree;

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p
                    .strip_prefix(root)
                    .expect("below root")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, std::fs::read(&p).unwrap_or_default());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [src, work, game, rest @ ..] = args.as_slice() else {
        eprintln!("usage: try_install <archive> <work> <game> [key=value …]");
        std::process::exit(2);
    };
    let (work, game) = (Path::new(work), Path::new(game));
    let before = snapshot(game);
    let db = Db::open(&work.join("try.sqlite")).expect("db");
    let imp = import(
        Path::new(src),
        &work.join("store"),
        IntakeLimits::confirmed(u64::MAX / 4),
    )
    .expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    // `key=value` arguments are the user's answers (`variant:…`).
    let answers: std::collections::BTreeMap<String, String> = rest
        .iter()
        .filter_map(|a| a.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let hs = gtaforge_core::handlers::with_answers(&answers);
    let refs: Vec<&dyn Handler> = hs.iter().map(AsRef::as_ref).collect();
    let m = BatchMod {
        analysis: engine::analyze(&refs, &tree),
        tree,
        mapped: Default::default(),
    };
    println!(
        "claims: {:?}",
        m.analysis
            .claims
            .iter()
            .map(|c| (c.title.as_str(), c.score, c.files.len()))
            .collect::<Vec<_>>()
    );
    println!("unclaimed: {:?}", m.analysis.unclaimed);
    let journal = Journal::new(&db, work.join("backups"));
    let p = mod_install::prepare_install(
        &db,
        game,
        &work.join("work"),
        std::slice::from_ref(&m),
        &[],
        10,
    )
    .expect("prepare");
    mod_install::commit_install(&db, &journal, game, p).expect("commit");
    for s in mod_install::installed_sounds(&db).expect("sounds") {
        println!("sound: {} ({})", s.name, s.mod_name);
    }
    let after = snapshot(game);
    let added: Vec<&String> = after.keys().filter(|k| !before.contains_key(*k)).collect();
    let changed: Vec<&String> = after
        .iter()
        .filter(|(k, v)| before.get(*k).is_some_and(|b| b != *v))
        .map(|(k, _)| k)
        .collect();
    println!(
        "installed: {} new files, {} changed",
        added.len(),
        changed.len()
    );
    for f in added.iter().filter(|f| !f.starts_with("lml/")).take(40) {
        println!("  + {f}");
    }
    for f in &changed {
        println!("  ~ {f}");
    }
    let lml: std::collections::BTreeSet<&str> = added
        .iter()
        .filter_map(|f| f.strip_prefix("lml/")?.split('/').next())
        .collect();
    println!("lml folders: {lml:?}");
    let u = mod_install::prepare_uninstall(&db, game, &work.join("work"), &m.analysis.mod_id)
        .expect("prepare uninstall");
    mod_install::commit_uninstall(&db, &journal, game, u).expect("uninstall");
    let back = snapshot(game);
    let left: Vec<&String> = back.keys().filter(|k| !before.contains_key(*k)).collect();
    let lost: Vec<&String> = before
        .iter()
        .filter(|(k, v)| back.get(*k) != Some(*v))
        .map(|(k, _)| k)
        .collect();
    println!(
        "after uninstall: {} left behind, {} not restored",
        left.len(),
        lost.len()
    );
    for f in left.iter().chain(lost.iter()).take(20) {
        println!("  ! {f}");
    }
    if !left.is_empty() || !lost.is_empty() {
        std::process::exit(1);
    }
}
