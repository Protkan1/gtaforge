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
    let a = engine::analyze(&refs, &tree);
    println!("{}", serde_json::to_string_pretty(&a).expect("json"));
}
