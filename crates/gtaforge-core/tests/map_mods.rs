//! M4: map packs (detection, own LML pack, removal), the A35 exception for
//! car packs other mods read from, loose map files and Menyoo placements.

use std::path::{Path, PathBuf};

use gtaforge_core::db::Db;
use gtaforge_core::engine::{self, Handler, PartDetail, PartKind};
use gtaforge_core::handlers::map::MapHandler;
use gtaforge_core::handlers::vehicle::VehicleHandler;
use gtaforge_core::intake::{IntakeLimits, import};
use gtaforge_core::journal::{Journal, JournalError, Stage};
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

/// A map pack: placements and archetypes in a nested archive; optionally a
/// car and a path into another pack.
fn map_pack(name: &str, car: Option<&str>, reads_from: Option<&str>) -> Vec<u8> {
    let mut items = format!(
        "<Item><filename>dlc_{name}:/%PLATFORM%/levels/gta5/{name}.rpf</filename><fileType>RPF_FILE</fileType></Item>\
         <Item><filename>dlc_{name}:/%PLATFORM%/levels/gta5/{name}.ytyp</filename><fileType>DLC_ITYP_REQUEST</fileType></Item>"
    );
    if let Some(other) = reads_from {
        items.push_str(&format!(
            "<Item><filename>dlc_{other}:/%PLATFORM%/levels/gta5/{other}.ytyp</filename><fileType>DLC_ITYP_REQUEST</fileType></Item>"
        ));
    }
    if car.is_some() {
        items.push_str(&format!(
            "<Item><filename>dlc_{name}:/common/data/vehicles.meta</filename><fileType>VEHICLE_METADATA_FILE</fileType></Item>"
        ));
    }
    let mut level = Builder::new();
    level
        .add_file(&format!("{name}_place.ymap"), rsc(2, b"placements"))
        .expect("add");
    level
        .add_file(&format!("{name}_hi.ybn"), rsc(43, b"bounds"))
        .expect("add");
    level
        .add_file(&format!("{name}_prop.ydr"), rsc(165, b"model"))
        .expect("add");
    let mut b = Builder::new();
    b.add_file(
        "setup2.xml",
        format!("<SSetupData><deviceName>dlc_{name}</deviceName><nameHash>{name}</nameHash></SSetupData>")
            .into_bytes(),
    )
    .expect("add");
    b.add_file(
        "content.xml",
        format!("<CDataFileMgr__ContentsOfDataFileXml><dataFiles>{items}</dataFiles></CDataFileMgr__ContentsOfDataFileXml>")
            .into_bytes(),
    )
    .expect("add");
    b.add_file(&format!("x64/levels/gta5/{name}.ytyp"), rsc(2, b"arch"))
        .expect("add");
    if let Some(model) = car {
        b.add_file(
            "common/data/vehicles.meta",
            format!("<CVehicleModelInfo__InitDataList><InitDatas><Item><modelName>{model}</modelName></Item></InitDatas></CVehicleModelInfo__InitDataList>").into_bytes(),
        )
        .expect("add");
    }
    b.add_nested(&format!("x64/levels/gta5/{name}.rpf"), level)
        .expect("nest");
    b.to_bytes().expect("build")
}

/// A car pack whose content reads from `reads_from` (A35).
fn car_pack(model: &str, reads_from: Option<&str>) -> Vec<u8> {
    let extra = reads_from.map_or(String::new(), |o| {
        format!("<Item><filename>dlc_{o}:/common/data/handling.meta</filename><fileType>HANDLING_FILE</fileType></Item>")
    });
    let mut veh = Builder::new();
    veh.add_file(&format!("{model}.yft"), rsc(162, model.as_bytes()))
        .expect("add");
    veh.add_file(&format!("{model}_hi.yft"), rsc(162, b"hi"))
        .expect("add");
    veh.add_file(&format!("{model}.ytd"), rsc(13, b"t"))
        .expect("add");
    let mut b = Builder::new();
    b.add_file("setup2.xml", format!("<SSetupData><deviceName>dlc_{model}</deviceName><nameHash>{model}</nameHash></SSetupData>").into_bytes()).expect("add");
    b.add_file(
        "content.xml",
        format!(
            "<CDataFileMgr__ContentsOfDataFileXml><dataFiles>\
             <Item><filename>dlc_{model}:/common/data/vehicles.meta</filename><fileType>VEHICLE_METADATA_FILE</fileType></Item>\
             <Item><filename>dlc_{model}:/%PLATFORM%/levels/gta5/vehicles/vehicles.rpf</filename><fileType>RPF_FILE</fileType></Item>\
             {extra}</dataFiles></CDataFileMgr__ContentsOfDataFileXml>"
        )
        .into_bytes(),
    )
    .expect("add");
    b.add_file(
        "common/data/vehicles.meta",
        format!("<CVehicleModelInfo__InitDataList><InitDatas><Item><modelName>{model}</modelName><txdName>{model}</txdName><handlingId>{model}</handlingId><gameName>{model}</gameName><audioNameHash>{model}</audioNameHash></Item></InitDatas></CVehicleModelInfo__InitDataList>").into_bytes(),
    )
    .expect("add");
    b.add_nested("x64/levels/gta5/vehicles/vehicles.rpf", veh)
        .expect("nest");
    b.to_bytes().expect("build")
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

fn analyse(e: &Env, folder: &str) -> BatchMod {
    let imp = import(&e.downloads.join(folder), &e.store, IntakeLimits::default()).expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let v = VehicleHandler::default();
    let m = MapHandler::default();
    let analysis = engine::analyze(&[&v as &dyn Handler, &m], &tree);
    BatchMod {
        tree,
        analysis,
        mapped: Default::default(),
    }
}

fn codes(notes: &[engine::Note]) -> Vec<&str> {
    notes.iter().map(|n| n.code.as_str()).collect()
}

#[test]
fn a_map_pack_is_one_map_claim_even_with_a_car_inside() {
    let e = env();
    put(
        &e.downloads,
        "Beach Bar/beachbar/dlc.rpf",
        &map_pack("beachbar", Some("barcar"), Some("mpbeach")),
    );
    let m = analyse(&e, "Beach Bar");
    assert_eq!(m.analysis.claims.len(), 1, "{:#?}", m.analysis.claims);
    let c = &m.analysis.claims[0];
    assert_eq!(
        (c.kind, c.score, c.title.as_str()),
        (PartKind::MapAddon, 95, "beachbar")
    );
    let PartDetail::Map(d) = &c.detail else {
        panic!("map detail");
    };
    assert_eq!((d.ymaps, d.ytyps, d.collisions, d.models), (1, 1, 1, 1));
    assert_eq!(d.archives, 2);
    assert!(d.vehicles);
    assert_eq!(d.device.as_deref(), Some("dlc_beachbar"));
    assert_eq!(d.pack_refs, ["mpbeach"]);
    assert!(codes(&c.infos).contains(&"map_with_vehicles"));
    assert!(
        m.analysis.unclaimed.is_empty(),
        "{:?}",
        m.analysis.unclaimed
    );
}

#[test]
fn a_map_pack_installs_as_its_own_pack_and_is_removed_without_a_trace() {
    let e = env();
    put(
        &e.downloads,
        "Beach Bar/beachbar/dlc.rpf",
        &map_pack("beachbar", None, None),
    );
    put(&e.downloads, "Car A/cara/dlc.rpf", &car_pack("cara", None));
    let batch = vec![analyse(&e, "Beach Bar"), analyse(&e, "Car A")];
    let journal = Journal::new(&e.db, &e.backups);
    let before: Vec<_> = walk(&e.game);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    assert_eq!(p.packs, ["gfveh001"], "the car is merged, the map is not");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    let shipped = std::fs::read(e.downloads.join("Beach Bar/beachbar/dlc.rpf")).expect("read");
    assert_eq!(
        std::fs::read(e.game.join("lml/gtaforge_beachbar/dlc.rpf")).expect("installed"),
        shipped,
        "installed unchanged"
    );
    let ix =
        std::fs::read_to_string(e.game.join("lml/gtaforge_beachbar/install.xml")).expect("xml");
    assert!(ix.contains("<DlcRpf>dlc.rpf</DlcRpf>"));
    let list = mod_install::installed(&e.db).expect("list");
    let map = list.iter().find(|m| m.name == "Beach Bar").expect("map");
    assert_eq!(map.parts[0].kind, "map");
    assert_eq!(map.parts[0].folder, "lml/gtaforge_beachbar");
    assert_eq!(
        mod_install::own_pack_names(&e.db)
            .expect("names")
            .into_iter()
            .collect::<Vec<_>>(),
        ["beachbar"]
    );
    for m in mod_install::installed(&e.db).expect("list") {
        let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &m.id).expect("plan");
        mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    }
    assert_eq!(walk(&e.game), before, "game folder as before");
}

#[test]
fn a_failing_map_install_leaves_the_game_unchanged() {
    let e = env();
    put(
        &e.downloads,
        "Beach Bar/beachbar/dlc.rpf",
        &map_pack("beachbar", None, None),
    );
    let batch = vec![analyse(&e, "Beach Bar")];
    let journal = Journal::new(&e.db, &e.backups);
    let before = walk(&e.game);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    let fault = |i: usize, s: Stage| {
        if i == 1 && s == Stage::AfterRename {
            Err(std::io::Error::other("injected"))
        } else {
            Ok(())
        }
    };
    let r = mod_install::commit_install_with(
        &e.db,
        |plan| journal.apply_with_faults(&e.game, plan, &fault),
        p,
    );
    assert!(
        matches!(
            r,
            Err(mod_install::InstallError::Journal(JournalError::Io { .. }))
        ),
        "{r:?}"
    );
    assert_eq!(walk(&e.game), before);
    assert!(mod_install::installed(&e.db).expect("list").is_empty());
}

#[test]
fn a_car_pack_another_mod_reads_from_keeps_its_own_name() {
    let e = env();
    put(
        &e.downloads,
        "Base Car/basecar/dlc.rpf",
        &car_pack("basecar", None),
    );
    put(
        &e.downloads,
        "Kit Car/kitcar/dlc.rpf",
        &car_pack("kitcar", Some("basecar")),
    );
    put(&e.downloads, "Car A/cara/dlc.rpf", &car_pack("cara", None));
    let batch = vec![
        analyse(&e, "Base Car"),
        analyse(&e, "Kit Car"),
        analyse(&e, "Car A"),
    ];
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    assert_eq!(
        std::fs::read(e.game.join("lml/gtaforge_basecar/dlc.rpf")).expect("own pack"),
        std::fs::read(e.downloads.join("Base Car/basecar/dlc.rpf")).expect("shipped"),
        "base car installed unchanged under its own name"
    );
    let list = mod_install::installed(&e.db).expect("list");
    let kit = list.iter().find(|m| m.name == "Kit Car").expect("kit");
    assert_eq!(
        kit.parts[0].pack.as_deref(),
        Some("gfveh001"),
        "the reader is merged"
    );
    let a = list.iter().find(|m| m.name == "Car A").expect("a");
    assert_eq!(a.parts[0].pack.as_deref(), Some("gfveh001"));
}

/// Like [`analyse`], with the replace handler too (M5d: game-named
/// collision files are replace parts).
fn analyse_all(e: &Env, folder: &str) -> BatchMod {
    let imp = import(&e.downloads.join(folder), &e.store, IntakeLimits::default()).expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let v = VehicleHandler::default();
    let m = MapHandler::default();
    let r = gtaforge_core::handlers::replace::ReplaceHandler::default();
    let analysis = engine::analyze(&[&v as &dyn Handler, &m, &r], &tree);
    BatchMod {
        tree,
        analysis,
        mapped: Default::default(),
    }
}

#[test]
fn loose_map_files_become_a_built_pack_and_game_collision_a_replace_part() {
    let e = env();
    put(&e.downloads, "Police/policevw.ymap", &rsc(2, b"placements"));
    put(
        &e.downloads,
        "Police/policevw_desk.ydr",
        &rsc(165, b"model"),
    );
    put(&e.downloads, "Police/hw1_09_0.ybn", &rsc(43, b"bounds"));
    let m = analyse_all(&e, "Police");
    let claims = &m.analysis.claims;
    assert_eq!(claims.len(), 2, "{claims:#?}");
    let map = claims.iter().find(|c| c.handler == "map").expect("map");
    assert_eq!(map.kind, PartKind::MapAddon);
    assert_eq!(map.files, ["policevw.ymap", "policevw_desk.ydr"]);
    assert!(map.blocker.is_none() && map.warnings.is_empty());
    assert!(codes(&map.infos).contains(&"map_loose_built"));
    let PartDetail::Map(d) = &map.detail else {
        panic!("map detail")
    };
    assert!(d.generated);
    let name = d.dlc_name.clone().expect("name");
    assert!(name.starts_with("gfmap_policevw_"), "{name}");
    let rep = claims
        .iter()
        .find(|c| c.handler == "replace")
        .expect("replace");
    let PartDetail::Replace(r) = &rep.detail else {
        panic!("replace detail")
    };
    assert_eq!(r.category.as_str(), "map");
    assert_eq!(r.model, "hw1_09_0");
    assert_eq!(r.files[0].target, "hw1_09_0.ybn");
    assert_eq!(r.files[0].game_path, None, "by name (A77)");

    let journal = Journal::new(&e.db, &e.backups);
    let before = walk(&e.game);
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &[m], &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    let folder = e.game.join(format!("lml/gtaforge_{name}"));
    let ix = std::fs::read_to_string(folder.join("install.xml")).expect("xml");
    assert!(ix.contains("<DlcRpf>dlc.rpf</DlcRpf>"));
    let f = std::fs::File::open(folder.join("dlc.rpf")).expect("pack");
    let mut a = gtaforge_core::rpf::Archive::open(f).expect("open");
    let mut files = std::collections::BTreeMap::new();
    gtaforge_core::vehicle_pack::read_tree(&mut a, "", &mut files).expect("tree");
    let inner = format!("x64/levels/gta5/{name}.rpf");
    assert_eq!(
        files
            .get(&format!("{inner}/policevw.ymap"))
            .map(Vec::as_slice),
        Some(rsc(2, b"placements").as_slice())
    );
    assert!(files.contains_key(&format!("{inner}/policevw_desk.ydr")));
    assert!(
        !files.keys().any(|k| k.ends_with(".ybn")),
        "{:?}",
        files.keys()
    );
    let content = String::from_utf8(files["content.xml"].clone()).expect("utf8");
    assert!(content.contains(&format!(
        "<filename>dlc_{name}:/%PLATFORM%/levels/gta5/{name}.rpf</filename>"
    )));
    assert!(content.contains(r#"<overlay value="true" />"#));
    let setup = String::from_utf8(files["setup2.xml"].clone()).expect("utf8");
    assert!(setup.contains(&format!("<deviceName>dlc_{name}</deviceName>")));
    assert!(setup.contains("GROUP_STARTUP"));
    let list = mod_install::installed(&e.db).expect("list");
    assert_eq!(list.len(), 1);
    let kinds: Vec<&str> = list[0].parts.iter().map(|p| p.kind.as_str()).collect();
    assert!(kinds.contains(&"map"), "{kinds:?}");
    for m in list {
        let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &m.id).expect("plan");
        mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    }
    assert_eq!(walk(&e.game), before, "game folder as before");
}

#[test]
fn online_map_variants_warn_and_game_named_placements_are_noted() {
    let e = env();
    put(&e.downloads, "Mirror/hei_id2_21_g.ymap", &rsc(2, b"p"));
    put(
        &e.downloads,
        "Mirror/hei_id2_21_g_strm_0.ymap",
        &rsc(2, b"p"),
    );
    put(&e.downloads, "Mirror/id2_21_g_0.ybn", &rsc(43, b"b"));
    put(&e.downloads, "Mirror/hei_id2_rdb_3.ybn", &rsc(43, b"b"));
    let m = analyse_all(&e, "Mirror");
    let map = m
        .analysis
        .claims
        .iter()
        .find(|c| c.handler == "map")
        .expect("map");
    assert_eq!(codes(&map.warnings), ["map_online_variant"]);
    assert_eq!(
        codes(&map.infos),
        ["map_loose_built"],
        "routes verified (A79)"
    );
    let reps: Vec<(&str, Vec<&str>)> = m
        .analysis
        .claims
        .iter()
        .filter(|c| c.handler == "replace")
        .map(|c| (c.title.as_str(), codes(&c.warnings)))
        .collect();
    assert_eq!(
        reps,
        [
            ("hei_id2_rdb_3", vec!["map_online_variant"]),
            ("id2_21_g_0", vec![])
        ]
    );
}

#[test]
fn loose_collision_alone_waits_and_server_builds_are_left_out() {
    let e = env();
    put(&e.downloads, "Loose/newplace_0.ybn", &rsc(43, b"b"));
    let m = analyse_all(&e, "Loose");
    assert!(m.analysis.claims.is_empty(), "{:#?}", m.analysis.claims);
    assert_eq!(codes(&m.analysis.infos), ["loose_map_wait"]);

    // A mod with a story mode pack and alt:V / RageMP copies (Pink Cage).
    put(
        &e.downloads,
        "Pool/Singleplayer/dlc.rpf",
        &map_pack("nopool", None, None),
    );
    put(
        &e.downloads,
        "Pool/RageMP/dlc.rpf",
        &map_pack("nopool", None, None),
    );
    put(&e.downloads, "Pool/AltV/pool/resource.cfg", b"type: dlc");
    put(
        &e.downloads,
        "Pool/AltV/pool/stream/hw1_16_strm_0.ymap",
        &rsc(2, b"p"),
    );
    put(
        &e.downloads,
        "Pool/AltV/pool/stream/hw1_16_0.ybn",
        &rsc(43, b"b"),
    );
    let m = analyse_all(&e, "Pool");
    let claims = &m.analysis.claims;
    assert_eq!(claims.len(), 1, "{claims:#?}");
    assert_eq!(claims[0].files, ["Singleplayer/dlc.rpf"]);
    assert!(claims[0].question.is_none());
    assert!(
        claims[0]
            .ignored
            .iter()
            .any(|i| i.reason.code == "variant_server")
    );
}

#[test]
fn water_xml_is_a_data_file_by_its_game_path() {
    let e = env();
    put(
        &e.downloads,
        "Flood/water.xml",
        b"<?xml version=\"1.0\"?>\n<WaterData><WaterQuads /></WaterData>",
    );
    let m = analyse_all(&e, "Flood");
    let c = &m.analysis.claims[0];
    let PartDetail::Replace(r) = &c.detail else {
        panic!("replace")
    };
    assert_eq!(r.category.as_str(), "data");
    assert_eq!(
        r.files[0].game_path.as_deref(),
        Some("update:/common/data/levels/gta5/water.xml")
    );
}

#[test]
fn two_map_packs_with_one_name_and_a_game_pack_name_are_pack_conflicts() {
    use gtaforge_core::conflicts::{self, ConflictKind, InstalledIndex, PartRef, Resolution};
    let e = env();
    put(
        &e.downloads,
        "Bar One/beachbar/dlc.rpf",
        &map_pack("beachbar", None, None),
    );
    put(
        &e.downloads,
        "Bar Two/beachbar/dlc.rpf",
        &map_pack("beachbar", None, None),
    );
    put(
        &e.downloads,
        "Heist/mpheist/dlc.rpf",
        &map_pack("mpheist", None, None),
    );
    let batch = [
        analyse(&e, "Bar One"),
        analyse(&e, "Bar Two"),
        analyse(&e, "Heist"),
    ];
    let details: Vec<(String, _)> = batch
        .iter()
        .map(|m| {
            let PartDetail::Map(d) = &m.analysis.claims[0].detail else {
                panic!("map");
            };
            (
                mod_install::part_key(&m.analysis.mod_id, 0),
                d.as_pack_detail(),
            )
        })
        .collect();
    let parts: Vec<PartRef<'_>> = details
        .iter()
        .map(|(k, d)| PartRef { key: k, detail: d })
        .collect();
    let mut installed = InstalledIndex::default();
    let game = gtaforge_core::handlers::map::MapDetail {
        dlc_name: Some("mpheist".into()),
        ..Default::default()
    };
    installed.add("GTA V", &game.as_pack_detail());
    let found = conflicts::find(&parts, &installed);
    let packs: Vec<(&str, usize, &Vec<String>)> = found
        .iter()
        .filter(|c| c.kind == ConflictKind::PackName)
        .map(|c| (c.value.as_str(), c.suggestions.len(), &c.installed))
        .collect();
    assert_eq!(packs.len(), 2, "{found:#?}");
    assert_eq!(
        (packs[0].0, packs[0].1),
        ("beachbar", 1),
        "the second one is skipped"
    );
    assert_eq!((packs[1].0, packs[1].1), ("mpheist", 1));
    assert_eq!(packs[1].2, &vec!["GTA V".to_string()]);
    assert!(
        found
            .iter()
            .flat_map(|c| &c.suggestions)
            .all(|s| matches!(s, Resolution::Skip { .. }))
    );
}

/// A car pack with its own `vehiclelayouts.meta`, listed before or after
/// `vehicles.meta`, and optionally a file of a type the merge does not know.
fn layout_car(model: &str, layouts_first: bool, extra_type: Option<&str>) -> Vec<u8> {
    let veh_item = format!(
        "<Item><filename>dlc_{model}:/common/data/vehicles.meta</filename><fileType>VEHICLE_METADATA_FILE</fileType></Item>"
    );
    let lay_item = format!(
        "<Item><filename>dlc_{model}:/common/data/ai/vehiclelayouts.meta</filename><fileType>VEHICLE_LAYOUTS_FILE</fileType></Item>"
    );
    let mut items = if layouts_first {
        format!("{lay_item}{veh_item}")
    } else {
        format!("{veh_item}{lay_item}")
    };
    if let Some(t) = extra_type {
        items.push_str(&format!("<Item><filename>dlc_{model}:/common/data/extra.meta</filename><fileType>{t}</fileType></Item>"));
    }
    items.push_str(&format!("<Item><filename>dlc_{model}:/%PLATFORM%/levels/gta5/vehicles/vehicles.rpf</filename><fileType>RPF_FILE</fileType></Item>"));
    let mut veh = Builder::new();
    veh.add_file(&format!("{model}.yft"), rsc(162, model.as_bytes()))
        .expect("add");
    veh.add_file(&format!("{model}_hi.yft"), rsc(162, b"hi"))
        .expect("add");
    veh.add_file(&format!("{model}.ytd"), rsc(13, b"t"))
        .expect("add");
    let mut b = Builder::new();
    b.add_file("setup2.xml", format!("<SSetupData><deviceName>dlc_{model}</deviceName><nameHash>{model}</nameHash></SSetupData>").into_bytes()).expect("add");
    b.add_file("content.xml", format!("<CDataFileMgr__ContentsOfDataFileXml><dataFiles>{items}</dataFiles></CDataFileMgr__ContentsOfDataFileXml>").into_bytes()).expect("add");
    b.add_file("common/data/vehicles.meta", format!("<CVehicleModelInfo__InitDataList><InitDatas><Item><modelName>{model}</modelName><txdName>{model}</txdName><handlingId>{model}</handlingId><gameName>{model}</gameName><audioNameHash>{model}</audioNameHash></Item></InitDatas></CVehicleModelInfo__InitDataList>").into_bytes()).expect("add");
    b.add_file(
        "common/data/ai/vehiclelayouts.meta",
        b"<CVehicleMetadataMgr><VehicleLayoutInfos/></CVehicleMetadataMgr>".to_vec(),
    )
    .expect("add");
    if extra_type.is_some() {
        b.add_file("common/data/extra.meta", b"<Extra/>".to_vec())
            .expect("add");
    }
    b.add_nested("x64/levels/gta5/vehicles/vehicles.rpf", veh)
        .expect("nest");
    b.to_bytes().expect("build")
}

/// A36 safety rule: a car whose own load order or file types a merged pack
/// cannot keep is installed as shipped, under its own name.
#[test]
fn a_car_the_merge_cannot_keep_as_shipped_gets_its_own_pack() {
    let e = env();
    put(
        &e.downloads,
        "First/lfirst/dlc.rpf",
        &layout_car("lfirst", true, None),
    );
    put(
        &e.downloads,
        "After/lafter/dlc.rpf",
        &layout_car("lafter", false, None),
    );
    put(
        &e.downloads,
        "Odd/lodd/dlc.rpf",
        &layout_car("lodd", false, Some("CONTENT_UNLOCKING_META_FILE")),
    );
    let batch = vec![
        analyse(&e, "First"),
        analyse(&e, "After"),
        analyse(&e, "Odd"),
    ];
    let detail = |m: &BatchMod| match &m.analysis.claims[0].detail {
        PartDetail::Vehicle(v) => v.keep_apart.clone(),
        _ => panic!("vehicle"),
    };
    assert_eq!(detail(&batch[0]), ["layouts_first"]);
    assert!(detail(&batch[1]).is_empty());
    assert_eq!(detail(&batch[2]), ["type:CONTENT_UNLOCKING_META_FILE"]);
    assert!(codes(&batch[0].analysis.claims[0].infos).contains(&"merge_kept_apart"));
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    assert_eq!(p.packs, ["gfveh001"], "only the plain car is merged");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    for (folder, mod_name) in [("lfirst", "First"), ("lodd", "Odd")] {
        assert_eq!(
            std::fs::read(e.game.join(format!("lml/gtaforge_{folder}/dlc.rpf"))).expect("own pack"),
            std::fs::read(e.downloads.join(format!("{mod_name}/{folder}/dlc.rpf")))
                .expect("shipped"),
        );
    }
    let names = mod_install::own_pack_names(&e.db).expect("names");
    assert!(
        names.contains("lfirst") && names.contains("lodd"),
        "{names:?}"
    );
}

fn walk(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).expect("dir").flatten() {
            let p = e.path();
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

const SPOONER: &[u8] = b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<SpoonerPlacements><Placement><HashName>prop_a</HashName></Placement><Placement><HashName>prop_b</HashName></Placement></SpoonerPlacements>";

/// M4 owner set: High / Ultra variants of one pack ask; a FiveM copy is
/// ignored, not "unrecognised"; a Menyoo file is its own part.
#[test]
fn variants_ask_fivem_is_ignored_and_menyoo_is_a_part() {
    let e = env();
    put(
        &e.downloads,
        "Chalet/GTA5/VERSION/HIGH/chalet2/dlc.rpf",
        &map_pack("chalet2", None, None),
    );
    put(
        &e.downloads,
        "Chalet/GTA5/VERSION/ULTRA/chalet2/dlc.rpf",
        &map_pack("chalet2", None, None),
    );
    put(&e.downloads, "Chalet/GTA5/chalet.xml", SPOONER);
    put(
        &e.downloads,
        "Chalet/FIVEM/chalet/__resource.lua",
        b"files {}",
    );
    put(
        &e.downloads,
        "Chalet/FIVEM/chalet/stream/cs1_15c.ymap",
        &rsc(2, b"p"),
    );
    let m = analyse(&e, "Chalet");
    assert_eq!(m.analysis.claims.len(), 2, "{:#?}", m.analysis.claims);
    let by = |k: PartKind| {
        m.analysis
            .claims
            .iter()
            .find(|c| c.kind == k)
            .expect("claim kind")
    };
    let map = by(PartKind::MapAddon);
    let q = map.question.as_ref().expect("variant question");
    assert_eq!(q.code, "choose_variant");
    assert_eq!(q.options.len(), 2);
    let menyoo = by(PartKind::MenyooPlacement);
    let PartDetail::Placement(pd) = &menyoo.detail else {
        panic!("placement");
    };
    assert_eq!(pd.target, "menyooStuff/Spooner/chalet.xml");
    assert_eq!(pd.placements, 2);
    assert!(
        m.analysis.unclaimed.is_empty(),
        "{:?}",
        m.analysis.unclaimed
    );
    assert!(
        m.analysis.infos.is_empty(),
        "no loose-map note for FiveM: {:?}",
        m.analysis.infos
    );
    assert!(
        map.ignored.iter().any(|i| i.reason.code == "variant_fivem"),
        "{:?}",
        map.ignored
    );
    // The user's answer picks the variant.
    let ultra = q
        .options
        .iter()
        .find(|o| o.id.ends_with("ULTRA/chalet2"))
        .expect("ultra")
        .id
        .clone();
    let mut choices = std::collections::BTreeMap::new();
    choices.insert("map:chalet2".to_string(), ultra.clone());
    let h = MapHandler { choices };
    let claims = h.detect(&m.tree);
    let map = claims
        .iter()
        .find(|c| c.kind == PartKind::MapAddon)
        .expect("map");
    assert!(map.question.is_none());
    assert_eq!(map.files, [format!("{ultra}/dlc.rpf")]);
}

/// A38: a Menyoo placement goes into Menyoo's Spooner folder through the
/// journal, needs Menyoo, never replaces a file GTAForge did not write, and
/// its removal leaves Menyoo's own files alone.
#[test]
fn a_menyoo_placement_is_installed_and_removed_through_the_journal() {
    let e = env();
    put(&e.downloads, "Ramp/ramp.xml", SPOONER);
    put(&e.downloads, "Taken/taken.xml", SPOONER);
    let mut batch = vec![analyse(&e, "Ramp")];
    // Without Menyoo: blocked.
    gtaforge_core::script_check::annotate(&e.db, &e.game, &mut batch).expect("annotate");
    assert_eq!(
        batch[0].analysis.claims[0]
            .blocker
            .as_ref()
            .map(|b| b.code.as_str()),
        Some("menyoo_missing")
    );
    // With Menyoo and its own files.
    put(&e.game, "Menyoo.asi", b"MZ");
    put(&e.game, "menyooStuff/menyooConfig.ini", b"[settings]");
    put(
        &e.game,
        "menyooStuff/Spooner/taken.xml",
        b"<SpoonerPlacements/>",
    );
    put(
        &e.game,
        "menyooStuff/Spooner/mine.xml",
        b"<SpoonerPlacements/>",
    );
    let mut taken = vec![analyse(&e, "Taken")];
    gtaforge_core::script_check::annotate(&e.db, &e.game, &mut taken).expect("annotate");
    assert_eq!(
        taken[0].analysis.claims[0]
            .blocker
            .as_ref()
            .map(|b| b.code.as_str()),
        Some("placement_exists")
    );
    gtaforge_core::script_check::annotate(&e.db, &e.game, &mut batch).expect("annotate");
    assert!(batch[0].analysis.claims[0].blocker.is_none());
    let before = walk(&e.game);
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    assert_eq!(
        std::fs::read(e.game.join("menyooStuff/Spooner/ramp.xml")).expect("installed"),
        SPOONER
    );
    let list = mod_install::installed(&e.db).expect("list");
    assert_eq!(list[0].parts[0].kind, "menyooPlacement");
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &list[0].id).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    assert_eq!(walk(&e.game), before, "Menyoo's own files untouched");
}

/// A39: an OIV package that only builds a map pack (and lists it in
/// dlclist.xml) is built by GTAForge into its own LML pack; any other OIV
/// step blocks.
#[test]
fn an_oiv_map_package_is_built_into_its_own_pack() {
    use gtaforge_core::rpf::Archive;
    let e = env();
    let assembly = r#"<?xml version="1.0" encoding="UTF-8"?>
<package version="2.1" target="Five">
  <metadata><name>Track</name></metadata>
  <content>
    <archive path="update\x64\dlcpacks\track\dlc.rpf" createIfNotExist="True" type="RPF7">
      <add source="dlc\content.xml">content.xml</add>
      <add source="dlc\setup2.xml">setup2.xml</add>
      <archive path="x64\levels\gta5\track.rpf" createIfNotExist="True" type="RPF7">
        <add source="stream\track.ymap">track.ymap</add>
        <add source="stream\track.ytyp">track.ytyp</add>
        <add source="stream\track_0.ydr">track_0.ydr</add>
        <add source="stream\track_0_col.ybn">track_0_col.ybn</add>
      </archive>
    </archive>
    <archive path="update\update.rpf" createIfNotExist="False" type="RPF7">
      <xml path="common\data\dlclist.xml">
        <add xpath="/SMandatoryPacksData/Paths" append="Last"><Item>dlcpacks:/track/</Item></add>
      </xml>
    </archive>
  </content>
</package>"#;
    let base = "Track/Singleplayer/Track.oiv";
    put(
        &e.downloads,
        &format!("{base}/assembly.xml"),
        assembly.as_bytes(),
    );
    put(
        &e.downloads,
        &format!("{base}/content/dlc/setup2.xml"),
        b"<SSetupData><deviceName>dlc_track</deviceName><nameHash>track</nameHash></SSetupData>",
    );
    put(&e.downloads, &format!("{base}/content/dlc/content.xml"), b"<CDataFileMgr__ContentsOfDataFileXml><dataFiles><Item><filename>dlc_track:/%PLATFORM%/levels/gta5/track.rpf</filename><fileType>RPF_FILE</fileType></Item></dataFiles></CDataFileMgr__ContentsOfDataFileXml>");
    put(
        &e.downloads,
        &format!("{base}/content/stream/track.ymap"),
        &rsc(2, b"placements"),
    );
    put(
        &e.downloads,
        &format!("{base}/content/stream/track.ytyp"),
        &rsc(2, b"arch"),
    );
    put(
        &e.downloads,
        &format!("{base}/content/stream/track_0.ydr"),
        &rsc(165, b"model"),
    );
    put(
        &e.downloads,
        &format!("{base}/content/stream/track_0_col.ybn"),
        &rsc(43, b"bounds"),
    );
    put(
        &e.downloads,
        "Track/FiveM/track/fxmanifest.lua",
        b"fx_version 'cerulean'",
    );
    put(
        &e.downloads,
        "Track/FiveM/track/stream/track.ymap",
        &rsc(2, b"placements"),
    );
    let m = analyse(&e, "Track");
    assert_eq!(m.analysis.claims.len(), 1, "{:#?}", m.analysis.claims);
    let c = &m.analysis.claims[0];
    assert_eq!(
        (c.kind, c.title.as_str(), c.score),
        (PartKind::MapAddon, "track", 95)
    );
    assert!(c.blocker.is_none(), "{:?}", c.blocker);
    assert!(codes(&c.infos).contains(&"oiv_dlclist_skipped"));
    assert!(
        m.analysis.unclaimed.is_empty(),
        "{:?}",
        m.analysis.unclaimed
    );
    let PartDetail::Map(d) = &c.detail else {
        panic!("map");
    };
    assert_eq!(
        (d.ymaps, d.ytyps, d.models, d.collisions, d.archives),
        (1, 1, 1, 1, 2)
    );
    // M4 H6 check: the built pack holds every collision file, byte for byte,
    // in an archive content.xml registers; a recipe that breaks this fails.
    std::fs::create_dir_all(&e.work).expect("work");
    let built = e.work.join("check.rpf");
    gtaforge_core::handlers::map::build_oiv_pack(&m.tree, &d.build, &built).expect("build");
    gtaforge_core::handlers::map::verify_built_pack(&m.tree, &d.build, &built).expect("verified");
    let ybn = |files: &std::collections::BTreeMap<String, Vec<u8>>| {
        files.keys().filter(|k| k.ends_with(".ybn")).count()
    };
    let mut built_files = std::collections::BTreeMap::new();
    gtaforge_core::vehicle_pack::read_tree(
        &mut Archive::open(std::fs::File::open(&built).expect("open")).expect("rpf"),
        "",
        &mut built_files,
    )
    .expect("tree");
    assert_eq!(
        ybn(&built_files),
        d.build.iter().filter(|b| b.path.ends_with(".ybn")).count()
    );
    // A collision file outside the registered archive is caught.
    let mut moved = d.build.clone();
    moved
        .iter_mut()
        .find(|b| b.path.ends_with(".ybn"))
        .expect("ybn")
        .path = "x64/levels/gta5/other.rpf/track_0_col.ybn".into();
    let bad = e.work.join("bad.rpf");
    gtaforge_core::handlers::map::build_oiv_pack(&m.tree, &moved, &bad).expect("build");
    let err = gtaforge_core::handlers::map::verify_built_pack(&m.tree, &moved, &bad)
        .expect_err("unregistered archive");
    assert!(err.contains("RPF_FILE"), "{err}");
    let journal = Journal::new(&e.db, &e.backups);
    let before = walk(&e.game);
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &[m], &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    let mut a = Archive::open(
        std::fs::File::open(e.game.join("lml/gtaforge_track/dlc.rpf")).expect("pack"),
    )
    .expect("rpf");
    let mut files = std::collections::BTreeMap::new();
    gtaforge_core::vehicle_pack::read_tree(&mut a, "", &mut files).expect("tree");
    assert!(
        files.contains_key("setup2.xml") && files.contains_key("content.xml"),
        "{:?}",
        files.keys()
    );
    assert_eq!(
        files
            .get("x64/levels/gta5/track.rpf/track.ymap")
            .map(Vec::as_slice),
        Some(rsc(2, b"placements").as_slice())
    );
    assert!(files.contains_key("x64/levels/gta5/track.rpf/track_0.ydr"));
    for m in mod_install::installed(&e.db).expect("list") {
        let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &m.id).expect("plan");
        mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    }
    assert_eq!(walk(&e.game), before);

    // Any other OIV step blocks the part.
    let other = assembly.replace(
        r#"<archive path="update\update.rpf""#,
        r#"<archive path="x64a.rpf" createIfNotExist="False" type="RPF7"><add source="dlc\setup2.xml">x.xml</add></archive><archive path="update\update.rpf""#,
    );
    put(
        &e.downloads,
        &format!("Other/{base}/assembly.xml"),
        other.as_bytes(),
    );
    for f in [
        "content/dlc/setup2.xml",
        "content/dlc/content.xml",
        "content/stream/track.ymap",
        "content/stream/track.ytyp",
        "content/stream/track_0.ydr",
        "content/stream/track_0_col.ybn",
    ] {
        let data = std::fs::read(
            e.downloads
                .join(format!("Track/Singleplayer/Track.oiv/{f}")),
        )
        .expect("copy");
        put(&e.downloads, &format!("Other/{base}/{f}"), &data);
    }
    let m = analyse(&e, "Other");
    assert_eq!(
        m.analysis.claims[0]
            .blocker
            .as_ref()
            .map(|b| b.code.as_str()),
        Some("oiv_other_steps")
    );
}

/// M4 owner finding: a FiveM `__resource.lua` next to a map is a FiveM
/// copy, not "unsupported LUA" (all handlers, as the app runs them).
#[test]
fn fivem_lua_is_not_reported_as_unsupported_lua() {
    let e = env();
    put(
        &e.downloads,
        "Chalet/GTA5/chalet2/dlc.rpf",
        &map_pack("chalet2", None, None),
    );
    put(
        &e.downloads,
        "Chalet/FIVEM/chalet/__resource.lua",
        b"files {}",
    );
    put(
        &e.downloads,
        "Lua Mod/scripts/fly.lua",
        b"function tick() end",
    );
    let all = |folder: &str| {
        let imp =
            import(&e.downloads.join(folder), &e.store, IntakeLimits::default()).expect("import");
        let tree = ModTree::from_import(&imp).expect("tree");
        let hs = gtaforge_core::handlers::with_answers(&std::collections::BTreeMap::new());
        let refs: Vec<&dyn Handler> = hs.iter().map(AsRef::as_ref).collect();
        engine::analyze(&refs, &tree)
    };
    let chalet = all("Chalet");
    assert!(
        chalet.infos.iter().all(|n| n.code != "lua_unsupported"),
        "{:?}",
        chalet.infos
    );
    assert!(chalet.unclaimed.is_empty(), "{:?}", chalet.unclaimed);
    let lua = all("Lua Mod");
    assert!(lua.infos.iter().any(|n| n.code == "lua_unsupported"));
}

/// M4 close: a known issue keyed by a map file is found whether the map
/// comes as loose files or inside a ready pack, and only on listed builds.
#[test]
fn known_issues_match_map_files_loose_and_inside_packs() {
    use gtaforge_core::compat::{self, BuildRange, KnownIssue};
    let e = env();
    let ymap = rsc(2, b"placements of beachbar");
    put(&e.downloads, "Loose/stream/beachbar_place.ymap", &ymap);
    put(
        &e.downloads,
        "Packed/beachbar/dlc.rpf",
        &map_pack("beachbar", None, None),
    );
    let issue = |sha: String, size: u64| KnownIssue {
        sha256: sha,
        size: Some(size),
        no_patch: false,
        patch_fixes: false,
        verdict: gtaforge_core::compat::Verdict::Broken,
        note: None,
        note_en: None,
        issue_en: None,
        name: "Beach Bar".into(),
        builds: BuildRange {
            min: Some(2545),
            max: None,
            listed: Vec::new(),
        },
        issue: "no collision".into(),
        source: "test".into(),
        outfit: false,
        package: false,
    };
    let loose = analyse(&e, "Loose");
    let sha = gtaforge_core::hash::sha256_bytes(&ymap);
    let issues = vec![issue(sha, ymap.len() as u64)];
    let hit = compat::known_issue_for(&issues, 3889, &|sz| {
        compat::tree_hashes_sized(&loose.tree, sz)
    });
    assert!(hit.is_some(), "loose map file matched");
    assert!(
        compat::known_issue_for(&issues, 2372, &|sz| compat::tree_hashes_sized(
            &loose.tree,
            sz
        ))
        .is_none()
    );
    // Inside the ready pack: the placement file in its nested archive.
    let packed = analyse(&e, "Packed");
    let inner_file = rsc(2, b"placements");
    let inner = gtaforge_core::hash::sha256_bytes(&inner_file);
    let issues = vec![issue(inner, inner_file.len() as u64)];
    assert!(
        compat::known_issue_for(&issues, 3889, &|sz| compat::tree_hashes_sized(
            &packed.tree,
            sz
        ))
        .is_some(),
        "map file inside the pack matched"
    );
}

/// M4 close: the user's own change to a settings file is not damage; it is
/// kept when the mod leaves the game and comes back with it.
#[test]
fn the_users_own_settings_survive_removal_and_reinstall() {
    let e = env();
    put(&e.game, "Menyoo.asi", b"MZ");
    put(&e.game, "menyooStuff/menyooConfig.ini", b"[settings]");
    put(&e.downloads, "Ramp/ramp.xml", SPOONER);
    let mut batch = vec![analyse(&e, "Ramp")];
    gtaforge_core::script_check::annotate(&e.db, &e.game, &mut batch).expect("annotate");
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    assert!(p.restored.is_empty());
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("install");
    let target = e.game.join("menyooStuff/Spooner/ramp.xml");
    // The user saves the placements again in Menyoo.
    let mine = b"<SpoonerPlacements><Placement><HashName>my_prop</HashName></Placement></SpoonerPlacements>";
    std::fs::write(&target, mine).expect("edit");
    let id = mod_install::installed(&e.db).expect("list")[0].id.clone();
    // Disable: the stored copy stays (M3.5).
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &id)
        .expect("plan")
        .keeping_store();
    assert_eq!(p.kept_settings.len(), 1, "the user's file is kept");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    assert!(!target.exists());
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("again");
    assert_eq!(p.restored, ["menyooStuff/Spooner/ramp.xml"]);
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("install again");
    assert_eq!(std::fs::read(&target).expect("back"), mine);
    // Kept once: a later removal of an unchanged file keeps nothing.
    let id = mod_install::installed(&e.db).expect("list")[0].id.clone();
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &id).expect("plan");
    assert!(p.kept_settings.is_empty(), "{:?}", p.kept_settings.len());
}

/// A38: a Map Editor map goes into `scripts/AutoloadMaps/` (the folder
/// `MapEditor.dll` names), needs Map Editor (installed or in the batch),
/// and its place is read from the map.
#[test]
fn a_map_editor_map_is_installed_into_autoload_maps() {
    let e = env();
    let xml = b"<?xml version=\"1.0\"?><Map><Objects><MapObject><Type>Prop</Type><Position><X>-1845.5</X><Y>-585.8</Y><Z>10.5</Z></Position></MapObject></Objects><Metadata><TeleportPoint xsi:nil=\"true\" /></Metadata></Map>";
    put(&e.downloads, "Outpost/Highway outpost.xml", xml);
    let mut batch = vec![analyse(&e, "Outpost")];
    let c = &batch[0].analysis.claims[0];
    assert_eq!(c.kind, PartKind::MapEditorPlacement);
    let PartDetail::Placement(pd) = &c.detail else {
        panic!("placement");
    };
    assert_eq!(pd.target, "scripts/AutoloadMaps/Highway outpost.xml");
    let loc = gtaforge_core::mod_facts::location(&batch[0].tree, None).expect("location");
    assert_eq!(
        (loc.source, loc.at.x, loc.at.z),
        ("mapEditor", -1845.5, 10.5)
    );
    gtaforge_core::script_check::annotate(&e.db, &e.game, &mut batch).expect("annotate");
    assert_eq!(
        batch[0].analysis.claims[0]
            .blocker
            .as_ref()
            .map(|b| b.code.as_str()),
        Some("mapeditor_missing")
    );
    put(&e.game, "scripts/MapEditor.dll", b"MZ");
    gtaforge_core::script_check::annotate(&e.db, &e.game, &mut batch).expect("annotate");
    assert!(batch[0].analysis.claims[0].blocker.is_none());
    let before = walk(&e.game);
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("install");
    assert_eq!(
        std::fs::read(e.game.join("scripts/AutoloadMaps/Highway outpost.xml")).expect("installed"),
        xml
    );
    let list = mod_install::installed(&e.db).expect("list");
    assert_eq!(list[0].parts[0].kind, "mapEditorPlacement");
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &list[0].id).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    assert_eq!(walk(&e.game), before);
}

#[test]
fn an_encrypted_pack_is_installed_unchanged_with_a_warning() {
    // A48: the content cannot be read (NG); the pack goes in as shipped.
    let e = env();
    let mut pack = car_pack("secret", None);
    pack[12..16].copy_from_slice(&0x0FEF_FFFFu32.to_le_bytes()); // NG tag
    put(&e.downloads, "Locked/dlcpacks/lockedcity/dlc.rpf", &pack);
    let m = analyse(&e, "Locked");
    assert_eq!(m.analysis.claims.len(), 1, "{:#?}", m.analysis.claims);
    let c = &m.analysis.claims[0];
    assert_eq!(
        (c.kind, c.score, c.title.as_str()),
        (PartKind::MapAddon, 95, "lockedcity")
    );
    assert!(c.blocker.is_none());
    assert_eq!(codes(&c.warnings), ["pack_unchecked"]);
    let PartDetail::Map(d) = &c.detail else {
        panic!("map detail");
    };
    assert!(d.unchecked);
    let journal = Journal::new(&e.db, &e.backups);
    let before = walk(&e.game);
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &[m], &[], 10).expect("prepare");
    assert!(p.skipped.is_empty(), "{:?}", p.skipped);
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    assert_eq!(
        std::fs::read(e.game.join("lml/gtaforge_lockedcity/dlc.rpf")).expect("installed"),
        pack,
        "installed unchanged"
    );
    for m in mod_install::installed(&e.db).expect("list") {
        let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &m.id).expect("plan");
        mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    }
    assert_eq!(walk(&e.game), before);
}
