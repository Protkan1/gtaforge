//! M6: a ready add-on weapon pack is a weapon part (not a car), installed
//! unchanged as its own LML pack, with its spawn names.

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

fn weapon_pack() -> Vec<u8> {
    let mut models = Builder::new();
    models
        .add_file("w_pi_automatic.ydr", rsc(165, b"model"))
        .expect("add");
    let mut b = Builder::new();
    b.add_file(
        "setup2.xml",
        b"<SSetupData><deviceName>dlc_AUTOMATICPISTOL</deviceName><nameHash>AUTOMATICPISTOL</nameHash></SSetupData>".to_vec(),
    )
    .expect("add");
    b.add_file(
        "content.xml",
        b"<CDataFileMgr__ContentsOfDataFileXml><dataFiles>\
          <Item><filename>dlc_AUTOMATICPISTOL:/common/data/ai/weaponautomaticpistol.meta</filename><fileType>WEAPONINFO_FILE</fileType></Item>\
          <Item><filename>dlc_AUTOMATICPISTOL:/%PLATFORM%/models/cdimages/weapons.rpf</filename><fileType>RPF_FILE</fileType></Item>\
          </dataFiles></CDataFileMgr__ContentsOfDataFileXml>".to_vec(),
    )
    .expect("add");
    b.add_file(
        "common/data/ai/weaponautomaticpistol.meta",
        b"<CWeaponInfoBlob><Infos><Item><Infos><Item type=\"CWeaponInfo\"><Name>WEAPON_AUTOMATICPISTOL</Name>\
          <AttachPoints><Item><Components><Item><Name>COMPONENT_X</Name></Item></Components></Item></AttachPoints>\
          </Item></Infos></Item></Infos></CWeaponInfoBlob>".to_vec(),
    )
    .expect("add");
    b.add_nested("x64/models/cdimages/weapons.rpf", models)
        .expect("nest");
    b.to_bytes().expect("build")
}

#[test]
fn a_weapon_pack_is_a_weapon_with_its_spawn_name_and_goes_without_a_trace() {
    let e = env();
    let pack = weapon_pack();
    put(&e.downloads, "Pistol/slick_automaticpistol/dlc.rpf", &pack);
    let imp = import(
        &e.downloads.join("Pistol"),
        &e.store,
        IntakeLimits::default(),
    )
    .expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let hs = gtaforge_core::handlers::all();
    let refs: Vec<&dyn engine::Handler> = hs.iter().map(AsRef::as_ref).collect();
    let analysis = engine::analyze(&refs, &tree);
    assert_eq!(analysis.claims.len(), 1, "{:?}", analysis.claims);
    let c = &analysis.claims[0];
    assert_eq!(c.kind, PartKind::WeaponAddon);
    assert!(c.warnings.is_empty() && c.blocker.is_none(), "{c:?}");
    let PartDetail::Map(d) = &c.detail else {
        panic!("detail")
    };
    assert_eq!(
        d.weapons,
        ["WEAPON_AUTOMATICPISTOL"],
        "components are not weapons"
    );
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
        std::fs::read(e.game.join("lml/gtaforge_automaticpistol/dlc.rpf")).expect("installed"),
        pack,
        "installed unchanged"
    );
    let list = mod_install::installed(&e.db).expect("list");
    assert_eq!(list[0].parts[0].kind, "weapon");
    assert_eq!(list[0].parts[0].weapons, ["WEAPON_AUTOMATICPISTOL"]);
    assert!(list[0].parts[0].models.is_empty(), "not a car");
    for m in list {
        let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &m.id).expect("plan");
        mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    }
    assert_eq!(walk(&e.game), before, "game folder as before");
}
