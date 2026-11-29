//! Synthetic add-on car stress test for the owner's machine (T8).
//!
//! ```text
//! cargo run -p gtaforge-core --example stress -- build <dlc.rpf> <model> <out> <first> <last>
//! cargo run -p gtaforge-core --example stress -- install <game> <staged> <state> <label>
//! cargo run -p gtaforge-core --example stress -- revert <game> <state> <tx>
//! ```
//!
//! `build` reads one add-on pack, renames its model to `<model>NN` for every
//! NN in `first..=last` (`vehicle_rename`), and writes one LML mod per copy:
//! `<out>/<model>NN/dlc.rpf` (deflate, A18) and an `install.xml` with
//! `<DlcRpf>`. Nothing is written to the game.
//!
//! `install` copies a staged folder (anything: car copies, limit mods) into
//! the game through GTAForge's journal, as one transaction. Paths keep their
//! layout relative to `<staged>`, so `<staged>/lml/x/...` lands in
//! `<game>/lml/x/...` and `<staged>/HeapAdjuster.asi` in the game root.
//! The journal database and backups live in `<state>`; `revert` undoes a
//! transaction. Both refuse to run while the game is running.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use gtaforge_core::db::Db;
use gtaforge_core::doctor::{GAME_PROCESSES, ProcessProbe, SystemProbes};
use gtaforge_core::journal::{Journal, Op, Plan};
use gtaforge_core::rpf::{Archive, Builder, Compression};
use gtaforge_core::vehicle_rename::{rename_pack, replace_token};

type Res<T> = Result<T, String>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = match a.as_slice() {
        ["build", src, model, out, first, last] => build(
            Path::new(src),
            model,
            Path::new(out),
            first.parse().unwrap_or(0),
            last.parse().unwrap_or(0),
        ),
        ["build-merged", src, model, out, first, last, per, prefix] => build_merged(
            Path::new(src),
            model,
            Path::new(out),
            first.parse().unwrap_or(0),
            last.parse().unwrap_or(0),
            per.parse().unwrap_or(0),
            prefix,
        ),
        ["install", game, staged, state, label] => {
            install(Path::new(game), Path::new(staged), Path::new(state), label)
        }
        ["revert", game, state, tx] => revert(Path::new(game), Path::new(state), tx),
        ["prune-mods-xml", game, state] => prune_mods_xml(Path::new(game), Path::new(state)),
        _ => {
            eprintln!("usage: stress build <dlc.rpf> <model> <out> <first> <last>");
            eprintln!(
                "       stress build-merged <dlc.rpf> <model> <out> <first> <last> <cars-per-pack> <pack-prefix>"
            );
            eprintln!("       stress install <game> <staged> <state> <label>");
            eprintln!("       stress revert <game> <state> <tx>");
            eprintln!("       stress prune-mods-xml <game> <state>");
            return ExitCode::from(2);
        }
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Reads an archive into `path -> bytes`. Nested archives become folders
/// named `*.rpf`; empty directories (and empty nested archives) are kept as
/// keys ending in `/`.
fn read_tree<R: Read + Seek>(
    a: &mut Archive<R>,
    prefix: &str,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Res<()> {
    let items: Vec<_> = a
        .list()
        .into_iter()
        .map(|(id, e)| (id, e.path.clone(), e.kind))
        .collect();
    let full = |p: &str| {
        if prefix.is_empty() {
            p.to_string()
        } else {
            format!("{prefix}/{p}")
        }
    };
    for (id, path, kind) in items {
        if kind.is_dir() {
            if a.children(id).is_empty() {
                out.insert(format!("{}/", full(&path)), Vec::new());
            }
        } else if path.to_ascii_lowercase().ends_with(".rpf") {
            let mut n = a.open_nested(id).map_err(|e| e.to_string())?;
            if n.list().is_empty() {
                out.insert(format!("{}/", full(&path)), Vec::new());
            }
            read_tree(&mut n, &full(&path), out)?;
        } else {
            out.insert(full(&path), a.read(id).map_err(|e| e.to_string())?);
        }
    }
    Ok(())
}

/// The inverse of [`read_tree`].
fn to_builder(files: &BTreeMap<String, Vec<u8>>) -> Res<Builder> {
    let mut b = Builder::new().with_compression(Compression::Deflate);
    let mut nested: BTreeMap<String, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
    for (path, data) in files {
        let parts: Vec<&str> = path.split('/').collect();
        // First non-final component that names a nested archive.
        let cut = parts[..parts.len().saturating_sub(1)]
            .iter()
            .position(|p| p.to_ascii_lowercase().ends_with(".rpf"));
        if let Some(i) = cut {
            let inner = parts[i + 1..].join("/");
            let e = nested.entry(parts[..=i].join("/")).or_default();
            if !inner.is_empty() {
                e.insert(inner, data.clone());
            }
        } else if let Some(dir) = path.strip_suffix('/') {
            b.add_dir(dir).map_err(|e| e.to_string())?;
        } else {
            b.add_file(path, data.clone()).map_err(|e| e.to_string())?;
        }
    }
    for (path, inner) in nested {
        b.add_nested(&path, to_builder(&inner)?)
            .map_err(|e| e.to_string())?;
    }
    Ok(b)
}

fn build(src: &Path, model: &str, out: &Path, first: u32, last: u32) -> Res<()> {
    if first == 0 || last < first {
        return Err("first/last must be numbers with 1 <= first <= last".into());
    }
    let mut a = Archive::open(fs::File::open(src).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut files = BTreeMap::new();
    read_tree(&mut a, "", &mut files)?;
    println!("source: {} paths", files.len());
    for i in first..=last {
        let name = format!("{model}{i:02}");
        let (renamed, report) = rename_pack(&files, model, &name).map_err(|e| e.to_string())?;
        if i == first {
            println!(
                "rename report: {} paths, {} text files, binary files mentioning the old name: {:?}",
                report.renamed_paths.len(),
                report.text_replacements.len(),
                report.binary_hits
            );
        }
        let dir = out.join(&name);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut f = fs::File::create(dir.join("dlc.rpf")).map_err(|e| e.to_string())?;
        to_builder(&renamed)?
            .write(&mut f)
            .map_err(|e| e.to_string())?;
        fs::write(dir.join("install.xml"), install_xml(&name)).map_err(|e| e.to_string())?;
    }
    println!("wrote {} mods to {}", last - first + 1, out.display());
    Ok(())
}

fn install_xml(name: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<EasyInstall>\n  <Name>{name} (GTAForge stress)</Name>\n  <Author>GTAForge test</Author>\n  <Version>1.0</Version>\n  <Addons>\n    <Addon name=\"{name}\">\n      <DlcRpf>dlc.rpf</DlcRpf>\n    </Addon>\n  </Addons>\n</EasyInstall>\n"
    )
}

fn ensure_closed() -> Res<()> {
    let running = SystemProbes.running(GAME_PROCESSES);
    if running.is_empty() {
        Ok(())
    } else {
        Err(format!("the game is running: {}", running.join(", ")))
    }
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Res<()> {
    let mut items: Vec<_> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    items.sort_by_key(|e| e.file_name());
    for e in items {
        let p = e.path();
        let meta = fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() {
            return Err(format!("{} is a symlink", p.display()));
        } else if meta.is_dir() {
            walk(root, &p, out)?;
        } else {
            let rel = p
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, p));
        }
    }
    Ok(())
}

fn open_state(state: &Path) -> Res<Db> {
    fs::create_dir_all(state.join("backups")).map_err(|e| e.to_string())?;
    Db::open(&state.join("journal.sqlite")).map_err(|e| e.to_string())
}

fn install(game: &Path, staged: &Path, state: &Path, label: &str) -> Res<()> {
    ensure_closed()?;
    let mut files = Vec::new();
    walk(staged, staged, &mut files)?;
    let ops = files
        .into_iter()
        .map(|(rel, source)| Op::Put {
            rel,
            source,
            expected_replace: false,
        })
        .collect::<Vec<_>>();
    let n = ops.len();
    let db = open_state(state)?;
    let journal = Journal::new(&db, state.join("backups"));
    let plan = Plan {
        kind: "stress-test".into(),
        label: label.into(),
        ops,
    };
    let t0 = std::time::Instant::now();
    let tx = journal.apply(game, &plan).map_err(|e| e.to_string())?;
    let line = format!("{tx}\t{label}\t{n} files\n");
    let log = state.join("transactions.tsv");
    let mut old = fs::read_to_string(&log).unwrap_or_default();
    old.push_str(&line);
    fs::write(&log, old).map_err(|e| e.to_string())?;
    println!(
        "installed {n} files in {:.1}s, tx {tx}",
        t0.elapsed().as_secs_f64()
    );
    Ok(())
}

fn revert(game: &Path, state: &Path, tx: &str) -> Res<()> {
    ensure_closed()?;
    let _ = game;
    let db = open_state(state)?;
    let journal = Journal::new(&db, state.join("backups"));
    let r = journal.revert(tx, false).map_err(|e| e.to_string())?;
    println!("reverted {tx}: {r}");
    Ok(())
}

/// `(file name, fileType)` pairs from a `content.xml` `<dataFiles>` list.
fn data_file_types(content_xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = content_xml;
    while let Some(a) = rest.find("<filename>") {
        rest = &rest[a + "<filename>".len()..];
        let Some(b) = rest.find("</filename>") else {
            break;
        };
        let file = rest[..b].to_string();
        rest = &rest[b..];
        let Some(c) = rest.find("<fileType>") else {
            break;
        };
        let after = &rest[c + "<fileType>".len()..];
        let Some(d) = after.find("</fileType>") else {
            break;
        };
        let base = file
            .rsplit('/')
            .next()
            .unwrap_or(&file)
            .to_ascii_lowercase();
        out.push((base, after[..d].to_string()));
    }
    out
}

/// Several renamed copies in one `dlc.rpf` per `per` cars. Each car's
/// `.meta` files go to `common/data/<car>/`; all resources share one nested
/// `vehicles.rpf`; identical shared files (`vehiclelayouts.meta`,
/// `dlctext.meta`) are kept once. `content.xml` is generated from the files
/// actually in the pack, with the `fileType` that the source pack's own
/// `content.xml` gives for each file name (A23).
fn build_merged(
    src: &Path,
    model: &str,
    out: &Path,
    first: u32,
    last: u32,
    per: u32,
    prefix: &str,
) -> Res<()> {
    if first == 0 || last < first || per == 0 {
        return Err("need 1 <= first <= last and cars-per-pack >= 1".into());
    }
    let mut a = Archive::open(fs::File::open(src).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut files = BTreeMap::new();
    read_tree(&mut a, "", &mut files)?;
    let content = String::from_utf8_lossy(
        files
            .get("content.xml")
            .ok_or("source has no content.xml")?,
    )
    .into_owned();
    let types = data_file_types(&content);
    let type_of = |base: &str| -> Option<String> {
        if base.ends_with(".rpf") {
            return types
                .iter()
                .find(|(b, _)| b.ends_with(".rpf"))
                .map(|(_, t)| t.clone());
        }
        types
            .iter()
            .find(|(b, _)| b == base)
            .map(|(_, t)| t.clone())
    };
    let order = |t: &str| types.iter().position(|(_, x)| x == t).unwrap_or(usize::MAX);
    const SHARED: &[&str] = &["vehiclelayouts.meta", "dlctext.meta"];

    let cars: Vec<u32> = (first..=last).collect();
    for (pi, chunk) in cars.chunks(per as usize).enumerate() {
        let pack = format!("{prefix}{:02}", pi + 1);
        let mut out_files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut setup = None;
        for &i in chunk {
            let car = format!("{model}{i:02}");
            let (renamed, _) = rename_pack(&files, model, &car).map_err(|e| e.to_string())?;
            for (path, data) in renamed {
                let lower = path.to_ascii_lowercase();
                if lower == "content.xml" {
                    continue;
                }
                if lower == "setup2.xml" {
                    if setup.is_none() {
                        let (b, _) = replace_token(&data, &car, &pack);
                        setup = Some(b);
                    }
                    continue;
                }
                let new_path = if let Some(rest) = path.strip_prefix("common/data/") {
                    let base = rest.rsplit('/').next().unwrap_or(rest);
                    if SHARED.iter().any(|s| base.eq_ignore_ascii_case(s)) || path.ends_with('/') {
                        path.clone()
                    } else {
                        format!("common/data/{car}/{base}")
                    }
                } else {
                    path.clone()
                };
                out_files.entry(new_path).or_insert(data);
            }
        }
        // Data-file list: every meta with a known type, plus every nested archive.
        let mut items: Vec<(usize, String, String)> = Vec::new();
        let mut archives = std::collections::BTreeSet::new();
        for path in out_files.keys() {
            let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
            if let Some(i) = parts
                .iter()
                .position(|p| p.to_ascii_lowercase().ends_with(".rpf"))
            {
                archives.insert(parts[..=i].join("/"));
            } else if !path.ends_with('/') {
                let base = parts
                    .last()
                    .copied()
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if let Some(t) = type_of(&base) {
                    items.push((order(&t), format!("dlc_{pack}:/{path}"), t));
                }
            }
        }
        for arc in archives {
            let base = arc.rsplit('/').next().unwrap_or(&arc).to_ascii_lowercase();
            let t = type_of(&base).ok_or("source has no RPF_FILE entry")?;
            let platform = arc
                .strip_prefix("x64/")
                .map_or(arc.clone(), |r| format!("%PLATFORM%/{r}"));
            items.push((order(&t), format!("dlc_{pack}:/{platform}"), t));
        }
        items.sort();
        let mut xml = String::from(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<CDataFileMgr__ContentsOfDataFileXml>\n\t<disabledFiles />\n\t<includedXmlFiles />\n\t<includedDataFiles />\n\t<dataFiles>\n",
        );
        for (_, f, t) in &items {
            xml.push_str(&format!(
                "\t\t<Item>\n\t\t\t<filename>{f}</filename>\n\t\t\t<fileType>{t}</fileType>\n\t\t\t<locked value=\"false\" />\n\t\t\t<disabled value=\"true\" />\n\t\t\t<persistent value=\"true\" />\n\t\t\t<overlay value=\"true\" />\n\t\t</Item>\n"
            ));
        }
        xml.push_str(&format!(
            "\t</dataFiles>\n\t<contentChangeSets>\n\t\t<Item>\n\t\t\t<changeSetName>{pack}_AUTOGEN</changeSetName>\n\t\t\t<filesToEnable>\n"
        ));
        for (_, f, _) in &items {
            xml.push_str(&format!("\t\t\t\t<Item>{f}</Item>\n"));
        }
        xml.push_str("\t\t\t</filesToEnable>\n\t\t</Item>\n\t</contentChangeSets>\n\t<patchFiles />\n</CDataFileMgr__ContentsOfDataFileXml>\n");
        out_files.insert("content.xml".into(), xml.into_bytes());
        out_files.insert(
            "setup2.xml".into(),
            setup.ok_or("source has no setup2.xml")?,
        );

        let dir = out.join(&pack);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut f = fs::File::create(dir.join("dlc.rpf")).map_err(|e| e.to_string())?;
        to_builder(&out_files)?
            .write(&mut f)
            .map_err(|e| e.to_string())?;
        fs::write(dir.join("install.xml"), install_xml(&pack)).map_err(|e| e.to_string())?;
        if pi == 0 {
            println!(
                "{pack}: {} data files, {} entries in content.xml",
                out_files.len(),
                items.len()
            );
        }
    }
    println!(
        "wrote {} packs to {}",
        cars.len().div_ceil(per as usize),
        out.display()
    );
    Ok(())
}

/// Drops `lml\mods.xml` entries whose `lml\<folder>` no longer exists,
/// as one journal transaction (the old file is backed up).
fn prune_mods_xml(game: &Path, state: &Path) -> Res<()> {
    ensure_closed()?;
    let lml = game.join("lml");
    let xml = fs::read_to_string(lml.join("mods.xml")).map_err(|e| e.to_string())?;
    let p = gtaforge_core::lml::prune_mods_xml(&xml, |f| {
        gtaforge_core::policy::rel_path(&format!("lml/{f}")).is_ok() && lml.join(f).is_dir()
    });
    println!("entries to remove: {}", p.removed.len());
    if p.removed.is_empty() {
        return Ok(());
    }
    let staged = state.join("staged-mods-xml");
    let _ = fs::remove_dir_all(&staged);
    fs::create_dir_all(staged.join("lml")).map_err(|e| e.to_string())?;
    fs::write(staged.join("lml").join("mods.xml"), &p.xml).map_err(|e| e.to_string())?;
    install(
        game,
        &staged,
        state,
        &format!("prune lml/mods.xml: {} stale mods", p.removed.len()),
    )
}
