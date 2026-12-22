//! A ready add-on ped pack (field test 2026-12-22, A146) is a ped part, not
//! a car: installed unchanged as its own LML pack, with its spawn name.

use std::path::{Path, PathBuf};

use gtaforge_core::db::Db;
use gtaforge_core::engine::{self, PartDetail, PartKind};
use gtaforge_core::intake::{IntakeLimits, import};
use gtaforge_core::journal::Journal;
use gtaforge_core::mod_install::{self, BatchMod};
use gtaforge_core::modtree::ModTree;
use gtaforge_core::rpf::Builder;

fn rsc(version: u32, payload: &[u8]) -> Vec<u8> {
    let mut v = b"RSC7".to_vec();
    v.extend_from_slice(&version.to_le_bytes());
    v.extend_from_slice(&[0; 8]);
    // A real deflate body: the pack check inflates every resource.
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    std::io::Write::write_all(&mut e, payload).expect("deflate");
    v.extend(e.finish().expect("deflate"));
    v
}

fn put(root: &Path, rel: &str, data: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    std::fs::write(p, data).expect("write");
}

fn walk(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).expect("dir") {
            let p = e.expect("entry").path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p
                    .strip_prefix(root)
                    .expect("rel")
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, std::fs::read(&p).expect("read")));
            }
        }
    }
    out.sort();
    out
}

struct Env {
    _t: tempfile::TempDir,
    game: PathBuf,
    store: PathBuf,
    work: PathBuf,
    backups: PathBuf,
    downloads: PathBuf,
    db: Db,
}

fn env() -> Env {
    let t = tempfile::tempdir().expect("tmp");
    let root = t.path().to_path_buf();
    let game = root.join("game");
    put(&game, "GTA5.exe", b"MZ");
    put(
        &game,
        "lml/mods.xml",
        b"<ModsManager>\n  <Mods>\n  </Mods>\n  <LoadOrder>\n  </LoadOrder>\n</ModsManager>",
    );
    Env {
        game,
        store: root.join("store"),
        work: root.join("work"),
        backups: root.join("backups"),
        downloads: root.join("downloads"),
        db: Db::open_in_memory().expect("db"),
        _t: t,
    }
}

/// Shaped like a released pack: `peds.meta` is listed through the pack's
/// `CRC` device and also names a ped whose model is not in the pack.
fn ped_pack(extra: &str) -> Vec<u8> {
    let mut models = Builder::new();
    for ext in ["yft", "ydd", "ytd", "ymt"] {
        models
            .add_file(&format!("Jdoe_Ped.{ext}"), rsc(1, ext.as_bytes()))
            .expect("add");
    }
    let mut b = Builder::new();
    b.add_file(
        "setup2.xml",
        b"<SSetupData><deviceName>dlc_jdoechars</deviceName><nameHash>jdoechars</nameHash></SSetupData>".to_vec(),
    )
    .expect("add");
    b.add_file(
        "content.xml",
        format!(
            "<CDataFileMgr__ContentsOfDataFileXml><dataFiles>\
             <Item><filename>dlc_jdoecharsCRC:/common/data/peds.meta</filename><fileType>PED_METADATA_FILE</fileType></Item>\
             <Item><filename>dlc_jdoechars:/%PLATFORM%/models/cdimages/chars.rpf</filename><fileType>PEDSTREAM_FILE</fileType></Item>\
             {extra}</dataFiles></CDataFileMgr__ContentsOfDataFileXml>"
        )
        .into_bytes(),
    )
    .expect("add");
    b.add_file(
        "common/data/peds.meta",
        b"<CPedModelInfo__InitDataList><InitDatas><Item><Name>leftover</Name></Item>\
          <Item><Name>jdoe_ped</Name></Item></InitDatas></CPedModelInfo__InitDataList>"
            .to_vec(),
    )
    .expect("add");
    b.add_nested("x64/models/cdimages/chars.rpf", models)
        .expect("nest");
    b.to_bytes().expect("build")
}

fn analyse(e: &Env, answers: &[(&str, &str)]) -> (ModTree, engine::Analysis) {
    let imp = import(&e.downloads.join("Ped"), &e.store, IntakeLimits::default()).expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let answers = answers
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    let hs = gtaforge_core::handlers::with_answers(&answers);
    let refs: Vec<&dyn engine::Handler> = hs.iter().map(AsRef::as_ref).collect();
    let analysis = engine::analyze(&refs, &tree);
    (tree, analysis)
}

#[test]
fn a_ped_pack_is_a_ped_with_its_spawn_name_and_goes_without_a_trace() {
    let e = env();
    let pack = ped_pack("");
    put(&e.downloads, "Ped/jdoechars/dlc.rpf", &pack);
    let (tree, analysis) = analyse(&e, &[]);
    assert_eq!(analysis.claims.len(), 1, "{:?}", analysis.claims);
    let c = &analysis.claims[0];
    assert_eq!(c.kind, PartKind::PedAddon);
    assert_eq!(c.title, "jdoe_ped");
    assert!(
        c.warnings.is_empty() && c.blocker.is_none() && c.question.is_none(),
        "{c:?}"
    );
    let PartDetail::Map(d) = &c.detail else {
        panic!("detail")
    };
    assert_eq!(d.peds, ["jdoe_ped"], "a name without a model is no ped");
    assert!(d.pack_refs.is_empty(), "the CRC device is the pack's own");
    assert!(analysis.unclaimed.is_empty());

    let journal = Journal::new(&e.db, &e.backups);
    let before = walk(&e.game);
    let m = BatchMod {
        tree,
        analysis,
        mapped: Default::default(),
    };
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &[m], &[], 10).expect("prepare");
    assert!(p.packs.is_empty(), "never merged");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    assert_eq!(
        std::fs::read(e.game.join("lml/gtaforge_jdoechars/dlc.rpf")).expect("installed"),
        pack,
        "installed unchanged"
    );
    let list = mod_install::installed(&e.db).expect("list");
    assert_eq!(list[0].parts[0].kind, "ped");
    assert_eq!(list[0].parts[0].peds, ["jdoe_ped"]);
    assert!(list[0].parts[0].models.is_empty(), "not a car");
    for m in list {
        let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &m.id).expect("plan");
        mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    }
    assert_eq!(walk(&e.game), before, "game folder as before");
}

#[test]
fn an_unticked_ped_pack_is_left_out() {
    let e = env();
    put(&e.downloads, "Ped/jdoechars/dlc.rpf", &ped_pack(""));
    let (_, analysis) = analyse(&e, &[("variant:ped-off:jdoe_ped", "skip")]);
    assert!(analysis.claims[0].is_off());
}

#[test]
fn the_loose_model_next_to_its_pack_is_the_same_ped() {
    let e = env();
    put(&e.downloads, "Ped/jdoechars/dlc.rpf", &ped_pack(""));
    for ext in ["yft", "ydd", "ytd", "ymt"] {
        put(
            &e.downloads,
            &format!("Ped/AddonPeds/jdoe_ped.{ext}"),
            &rsc(1, ext.as_bytes()),
        );
    }
    let (_, analysis) = analyse(&e, &[]);
    let peds: Vec<_> = analysis
        .claims
        .iter()
        .filter(|c| c.kind == PartKind::PedAddon)
        .collect();
    assert_eq!(peds.len(), 1, "{peds:?}");
    assert_eq!(peds[0].files, ["jdoechars/dlc.rpf"]);
}

#[test]
fn a_pack_that_also_has_cars_stays_with_the_car_handler() {
    let e = env();
    let extra = "<Item><filename>dlc_jdoechars:/data/vehicles.meta</filename>\
                 <fileType>VEHICLE_METADATA_FILE</fileType></Item>";
    put(&e.downloads, "Ped/jdoechars/dlc.rpf", &ped_pack(extra));
    let (_, analysis) = analyse(&e, &[]);
    assert_eq!(analysis.claims.len(), 1, "{:?}", analysis.claims);
    assert_eq!(analysis.claims[0].kind, PartKind::VehicleAddon);
}
