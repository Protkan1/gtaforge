//! Analyses one mod archive or folder outside the app and prints the
//! report's parts (developer tool; writes only below `<store>`).
//!
//! `cargo run -p gtaforge-core --example analyze -- <archive> <store>`
//! imports `<archive>` into `<store>`; with `--stored <id>` the earlier
//! import in `<store>/<id>/files` is read again instead. Further
//! `key=value` arguments are the user's answers (`variant:…`).

use std::path::Path;

use gtaforge_core::engine::{self, Handler};
use gtaforge_core::intake::{IntakeLimits, import};
use gtaforge_core::modtree::ModTree;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [src, store, rest @ ..] = args.as_slice() else {
        eprintln!("usage: analyze <archive> <store> [--stored <id>] [key=value …]");
        std::process::exit(2);
    };
    let answers: std::collections::BTreeMap<String, String> = rest
        .iter()
        .filter_map(|a| a.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let tree = if let [flag, id, ..] = rest
        && flag == "--stored"
    {
        ModTree::from_dir(id, src, &Path::new(store).join(id).join("files")).expect("tree")
    } else {
        let limits = IntakeLimits::confirmed(u64::MAX / 4);
        let imp = import(Path::new(src), Path::new(store), limits).expect("import");
        eprintln!("stored as {}", imp.id);
        ModTree::from_import(&imp).expect("tree")
    };
    let hs = gtaforge_core::handlers::with_answers(&answers);
    let refs: Vec<&dyn Handler> = hs.iter().map(AsRef::as_ref).collect();
    let t = std::time::Instant::now();
    let a = engine::analyze(&refs, &tree);
    eprintln!("analyse: {:?}", t.elapsed());
    if answers.contains_key("time") {
        let issues = gtaforge_core::compat::known_issues();
        let sizes = gtaforge_core::compat::sizes_of(issues.iter().map(|i| i.size));
        let t = std::time::Instant::now();
        let n = gtaforge_core::compat::tree_hashes_sized(&tree, &sizes).len();
        eprintln!("known-issue hashes: {n} in {:?}", t.elapsed());
        let t = std::time::Instant::now();
        let b = gtaforge_core::disk_usage::install_bytes(&tree, &a);
        eprintln!("install bytes: {b} in {:?}", t.elapsed());
    }
    println!("{}", serde_json::to_string_pretty(&a).expect("json"));
}
