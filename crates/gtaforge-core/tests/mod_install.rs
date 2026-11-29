//! End-to-end install / uninstall of vehicle mods into a fake game folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gtaforge_core::db::Db;
use gtaforge_core::engine::{self, Handler};
use gtaforge_core::handlers::vehicle::VehicleHandler;
use gtaforge_core::intake::{IntakeLimits, import};
use gtaforge_core::journal::{Journal, JournalError, Stage};
use gtaforge_core::mod_install::{self, BatchMod};
use gtaforge_core::modtree::ModTree;
use gtaforge_core::rpf::{Archive, Builder};
use gtaforge_core::vehicle_pack::read_tree;

fn rsc(version: u32, payload: &[u8]) -> Vec<u8> {
    let mut v = b"RSC7".to_vec();
    v.extend_from_slice(&version.to_le_bytes());
    v.extend_from_slice(&[0; 8]);
    v.extend_from_slice(payload);
    v
}

fn vehicles_meta(model: &str) -> String {
    format!(
        "<CVehicleModelInfo__InitDataList><InitDatas><Item><modelName>{model}</modelName><txdName>{model}</txdName><handlingId>{model}</handlingId><gameName>{model}</gameName><audioNameHash>{model}</audioNameHash></Item></InitDatas></CVehicleModelInfo__InitDataList>"
    )
}

fn dlc_rpf(model: &str) -> Vec<u8> {
    dlc_rpf_with(model, b"tex")
}

/// A pack whose texture dictionary carries `texture` (size tests).
fn dlc_rpf_with(model: &str, texture: &[u8]) -> Vec<u8> {
    let content = format!(
        "<CDataFileMgr__ContentsOfDataFileXml><dataFiles>\
         <Item><filename>dlc_{model}:/common/data/vehicles.meta</filename><fileType>VEHICLE_METADATA_FILE</fileType></Item>\
         <Item><filename>dlc_{model}:/%PLATFORM%/levels/gta5/vehicles/vehicles.rpf</filename><fileType>RPF_FILE</fileType></Item>\
         </dataFiles></CDataFileMgr__ContentsOfDataFileXml>"
    );
    let mut veh = Builder::new();
    veh.add_file(&format!("{model}.yft"), rsc(162, model.as_bytes()))
        .expect("add");
    veh.add_file(&format!("{model}_hi.yft"), rsc(162, b"hi"))
        .expect("add");
    veh.add_file(&format!("{model}.ytd"), rsc(13, texture))
        .expect("add");
    let mut b = Builder::new();
    b.add_file("setup2.xml", format!("<SSetupData><deviceName>dlc_{model}</deviceName><nameHash>{model}</nameHash></SSetupData>").into_bytes()).expect("add");
    b.add_file("content.xml", content.into_bytes())
        .expect("add");
    b.add_file(
        "common/data/vehicles.meta",
        vehicles_meta(model).into_bytes(),
    )
    .expect("add");
    b.add_nested("x64/levels/gta5/vehicles/vehicles.rpf", veh)
        .expect("nest");
    b.to_bytes().expect("build")
}

fn put(root: &Path, rel: &str, data: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    std::fs::write(p, data).expect("write");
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
    put(&game, "lml/mods.xml", b"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ModsManager>\n  <Mods>\n  </Mods>\n  <LoadOrder>\n  </LoadOrder>\n</ModsManager>");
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
    let h = VehicleHandler::default();
    let analysis = engine::analyze(&[&h as &dyn Handler], &tree);
    BatchMod {
        tree,
        analysis,
        mapped: Default::default(),
    }
}

fn pack_models(game: &Path, folder: &str) -> Vec<String> {
    let mut a =
        Archive::open(std::fs::File::open(game.join(folder).join("dlc.rpf")).expect("open"))
            .expect("rpf");
    let mut files = BTreeMap::new();
    read_tree(&mut a, "", &mut files).expect("tree");
    files
        .keys()
        .filter_map(|k| {
            k.strip_prefix("x64/levels/gta5/vehicles/vehicles.rpf/")?
                .strip_suffix(".yft")
                .map(str::to_string)
        })
        .filter(|n| !n.ends_with("_hi"))
        .collect()
}

#[test]
fn install_merges_cars_and_uninstall_rebuilds_the_pack() {
    let e = env();
    put(&e.downloads, "Car A/cara/dlc.rpf", &dlc_rpf("cara"));
    put(&e.downloads, "Car B/carb/dlc.rpf", &dlc_rpf("carb"));
    // A loose car with a 16 MiB texture dictionary (A19 rule).
    let mut big = rsc(13, b"");
    big.resize(16 << 20, 0);
    put(&e.downloads, "HD Car/hdcar/stream/hdcar.ytd", &big);
    put(
        &e.downloads,
        "HD Car/hdcar/stream/hdcar.yft",
        &rsc(162, b"m"),
    );
    put(
        &e.downloads,
        "HD Car/hdcar/stream/hdcar_hi.yft",
        &rsc(162, b"m"),
    );
    put(
        &e.downloads,
        "HD Car/hdcar/data/vehicles.meta",
        vehicles_meta("hdcar").as_bytes(),
    );

    let batch = vec![
        analyse(&e, "Car A"),
        analyse(&e, "Car B"),
        analyse(&e, "HD Car"),
    ];
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    assert_eq!(p.packs, ["gfveh001"]);
    assert!(p.skipped.is_empty(), "{:?}", p.skipped);
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");

    assert_eq!(
        pack_models(&e.game, "lml/gtaforge_gfveh001"),
        ["cara", "carb"]
    );
    assert!(e.game.join("lml/gtaforge_gfveh001/install.xml").is_file());
    assert!(
        e.game.join("lml/gtaforge_hdcar/stream/hdcar.ytd").is_file(),
        "large car installed loose"
    );
    let ix = std::fs::read_to_string(e.game.join("lml/gtaforge_hdcar/install.xml")).expect("xml");
    assert!(ix.contains("<StreamingFiles>stream</StreamingFiles>"));

    let list = mod_install::installed(&e.db).expect("installed");
    assert_eq!(list.len(), 3);
    let car_a = list.iter().find(|m| m.name == "Car A").expect("a");
    assert_eq!(car_a.parts[0].pack.as_deref(), Some("gfveh001"));
    assert_eq!(car_a.parts[0].models, ["cara"]);

    // Simulate LML having registered the folders.
    put(&e.game, "lml/mods.xml", b"<ModsManager>\n  <Mods>\n    <Mod folder=\"gtaforge_gfveh001\">\n      <Name>x</Name>\n    </Mod>\n    <Mod folder=\"gtaforge_hdcar\">\n      <Name>y</Name>\n    </Mod>\n  </Mods>\n  <LoadOrder>\n    <Mod>gtaforge_gfveh001</Mod>\n    <Mod>gtaforge_hdcar</Mod>\n  </LoadOrder>\n</ModsManager>");

    // Removing Car A rebuilds the pack with Car B only.
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &car_a.id).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove a");
    assert_eq!(pack_models(&e.game, "lml/gtaforge_gfveh001"), ["carb"]);
    assert_eq!(mod_install::installed(&e.db).expect("list").len(), 2);

    // Removing the HD car removes its folder and its mods.xml entry.
    let hd = mod_install::installed(&e.db)
        .expect("list")
        .into_iter()
        .find(|m| m.name == "HD Car")
        .expect("hd");
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &hd.id).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove hd");
    assert!(!e.game.join("lml/gtaforge_hdcar/stream/hdcar.ytd").exists());
    assert!(
        !e.game.join("lml/gtaforge_hdcar").exists(),
        "emptied folder is removed"
    );
    let xml = std::fs::read_to_string(e.game.join("lml/mods.xml")).expect("mods.xml");
    assert!(
        !xml.contains("gtaforge_hdcar") && xml.contains("gtaforge_gfveh001"),
        "{xml}"
    );

    // Removing the last car removes the pack.
    let b = mod_install::installed(&e.db).expect("list").remove(0);
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &b.id).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove b");
    assert!(!e.game.join("lml/gtaforge_gfveh001/dlc.rpf").exists());
    assert!(!e.game.join("lml/gtaforge_gfveh001").exists());
    assert!(e.game.join("lml").is_dir(), "lml itself stays");
    // Folders no installed mod owns are found (read-only).
    std::fs::create_dir_all(e.game.join("lml/gtaforge_gfveh009")).expect("dir");
    put(&e.game, "lml/gtaforge_stray/dlc.rpf", b"x");
    put(&e.game, "lml/othermod/dlc.rpf", b"x");
    let orphans = mod_install::orphan_folders(&e.db, &e.game).expect("orphans");
    assert_eq!(
        orphans
            .iter()
            .map(|o| (o.folder.as_str(), o.empty))
            .collect::<Vec<_>>(),
        [
            ("lml/gtaforge_gfveh009", true),
            ("lml/gtaforge_stray", false)
        ]
    );
    assert!(mod_install::installed(&e.db).expect("list").is_empty());
    assert!(
        !std::fs::read_to_string(e.game.join("lml/mods.xml"))
            .expect("x")
            .contains("gfveh001")
    );
}

#[test]
fn install_reports_pack_and_write_progress() {
    use std::cell::RefCell;
    let e = env();
    put(&e.downloads, "Car A/cara/dlc.rpf", &dlc_rpf("cara"));
    put(&e.downloads, "Car B/carb/dlc.rpf", &dlc_rpf("carb"));
    let batch = vec![analyse(&e, "Car A"), analyse(&e, "Car B")];
    let packs = RefCell::new(Vec::new());
    let p = mod_install::prepare_install_with(&e.db, &e.game, &e.work, &batch, &[], 1, &|d, t| {
        packs.borrow_mut().push((d, t));
    })
    .expect("prepare");
    assert_eq!(*packs.borrow(), [(0, 2), (1, 2), (2, 2)]);
    let journal = Journal::new(&e.db, &e.backups);
    let steps = RefCell::new(Vec::new());
    mod_install::commit_install_with(
        &e.db,
        |plan| {
            journal.apply_with_progress(&e.game, plan, &|d, t| {
                steps.borrow_mut().push((d, t));
            })
        },
        p,
    )
    .expect("commit");
    let steps = steps.into_inner();
    let total = steps.last().expect("steps").1;
    assert_eq!(steps.len(), total);
    assert_eq!(steps.last(), Some(&(total, total)));
}

#[test]
fn orphan_folders_are_cleaned_through_the_journal_and_can_be_restored() {
    let e = env();
    std::fs::create_dir_all(e.game.join("lml/gtaforge_gfveh001")).expect("dir");
    put(&e.game, "lml/gtaforge_stray/dlc.rpf", b"pack");
    put(&e.game, "lml/gtaforge_stray/sub/install.xml", b"<x/>");
    std::fs::create_dir_all(e.game.join("lml/gtaforge_stray/emptysub")).expect("dir");
    put(&e.game, "lml/othermod/dlc.rpf", b"x");
    let orphans = mod_install::orphan_folders(&e.db, &e.game).expect("orphans");
    let stray = orphans
        .iter()
        .find(|o| o.folder == "lml/gtaforge_stray")
        .expect("stray");
    assert_eq!((stray.files, stray.bytes, stray.empty), (2, 8, false));

    // Only current GTAForge orphans are accepted.
    for bad in [
        "lml",
        "lml/othermod",
        "lml/gtaforge_missing",
        "lml/../GTA5.exe",
    ] {
        assert!(
            mod_install::orphan_clean_plan(&e.db, &e.game, &[bad.to_string()]).is_err(),
            "{bad}"
        );
    }

    let journal = Journal::new(&e.db, &e.backups);
    let plan = mod_install::orphan_clean_plan(
        &e.db,
        &e.game,
        &["lml/gtaforge_gfveh001".into(), "lml/gtaforge_stray".into()],
    )
    .expect("plan");
    let tx = journal.apply(&e.game, &plan).expect("clean");
    assert!(!e.game.join("lml/gtaforge_gfveh001").exists());
    assert!(!e.game.join("lml/gtaforge_stray").exists());
    assert!(
        e.game.join("lml/othermod/dlc.rpf").is_file(),
        "not ours, untouched"
    );
    assert!(e.game.join("lml").is_dir());

    // Undo brings every folder and file back.
    journal.revert(&tx, false).expect("revert");
    assert!(e.game.join("lml/gtaforge_gfveh001").is_dir());
    assert!(e.game.join("lml/gtaforge_stray/emptysub").is_dir());
    assert_eq!(
        std::fs::read(e.game.join("lml/gtaforge_stray/sub/install.xml")).expect("restored"),
        b"<x/>"
    );
}

#[test]
fn manual_mappings_install_unrecognised_files_and_are_removed_with_the_mod() {
    use mod_install::{MapTarget, mapped_path};
    let e = env();
    // Paths and checks.
    assert_eq!(
        mapped_path("Tool/MyTool.asi", MapTarget::Root, &e.game).expect("root"),
        Some("MyTool.asi".into())
    );
    assert!(mapped_path("Tool/readme.pdf", MapTarget::Root, &e.game).is_err());
    assert_eq!(
        mapped_path(
            "Tool/scripts/MyTool/config.ini",
            MapTarget::Scripts,
            &e.game
        )
        .expect("s"),
        Some("scripts/MyTool/config.ini".into())
    );
    assert_eq!(
        mapped_path("Tool/MyTool.dll", MapTarget::Scripts, &e.game).expect("s"),
        Some("scripts/MyTool.dll".into())
    );
    assert_eq!(
        mapped_path("x.asi", MapTarget::Skip, &e.game).expect("skip"),
        None
    );
    put(&e.game, "dinput8.dll", b"loader");
    assert!(
        mapped_path("Tool/dinput8.dll", MapTarget::Root, &e.game).is_err(),
        "never replaces a file"
    );

    put(&e.downloads, "Car A/cara/dlc.rpf", &dlc_rpf("cara"));
    put(&e.downloads, "Car A/Tool/MyTool.asi", b"asi");
    put(&e.downloads, "Car A/Tool/scripts/MyTool/config.ini", b"[x]");
    put(&e.downloads, "Car A/Tool/notes.bin", b"?");
    let mut m = analyse(&e, "Car A");
    assert!(
        m.analysis
            .unclaimed
            .contains(&"Tool/MyTool.asi".to_string()),
        "{:?}",
        m.analysis.unclaimed
    );
    m.mapped.insert("Tool/MyTool.asi".into(), "root".into());
    m.mapped
        .insert("Tool/scripts/MyTool/config.ini".into(), "scripts".into());
    m.mapped.insert("Tool/notes.bin".into(), "skip".into());
    m.mapped.insert("cara/dlc.rpf".into(), "root".into()); // not unrecognised: ignored
    let journal = Journal::new(&e.db, &e.backups);
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &[m], &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("install");
    assert_eq!(
        std::fs::read(e.game.join("MyTool.asi")).expect("asi"),
        b"asi"
    );
    assert!(e.game.join("scripts/MyTool/config.ini").is_file());
    assert!(!e.game.join("notes.bin").exists());
    assert!(!e.game.join("dlc.rpf").exists());

    let list = mod_install::installed(&e.db).expect("list");
    let manual = list[0]
        .parts
        .iter()
        .find(|p| p.title == mod_install::MANUAL_PART)
        .expect("manual part");
    assert!(manual.models.is_empty());

    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &list[0].id).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    assert!(!e.game.join("MyTool.asi").exists());
    assert!(
        !e.game.join("scripts/MyTool").exists(),
        "emptied folder removed"
    );
    assert!(e.game.join("dinput8.dll").is_file(), "not ours, untouched");
}

#[test]
fn renames_are_applied_and_survive_a_rebuild() {
    let e = env();
    put(&e.downloads, "One/dup/dlc.rpf", &dlc_rpf("dupcar"));
    put(&e.downloads, "Two/dup/dlc.rpf", &dlc_rpf("dupcar"));
    put(
        &e.downloads,
        "Two/readme.txt",
        b"another upload of the same car",
    );
    put(&e.downloads, "Three/x/dlc.rpf", &dlc_rpf("other"));
    let batch = vec![analyse(&e, "One"), analyse(&e, "Two"), analyse(&e, "Three")];
    // Same model twice: without a resolution the batch is refused.
    assert!(mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).is_err());
    let parts: Vec<_> = batch
        .iter()
        .map(|m| match &m.analysis.claims[0].detail {
            engine::PartDetail::Vehicle(v) => {
                (mod_install::part_key(&m.analysis.mod_id, 0), (**v).clone())
            }
            engine::PartDetail::None => panic!("detail"),
        })
        .collect();
    let refs: Vec<_> = parts
        .iter()
        .map(|(k, d)| gtaforge_core::conflicts::PartRef { key: k, detail: d })
        .collect();
    let found = gtaforge_core::conflicts::find(&refs, &Default::default());
    let resolutions: Vec<_> = found.iter().flat_map(|c| c.suggestions.clone()).collect();
    assert!(!resolutions.is_empty());
    let journal = Journal::new(&e.db, &e.backups);
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &resolutions, 10)
        .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    assert_eq!(
        pack_models(&e.game, "lml/gtaforge_gfveh001"),
        ["dupcar", "dupcar2", "other"]
    );

    // Removing "Three" rebuilds the pack; the stored rename is applied again.
    let three = mod_install::installed(&e.db)
        .expect("l")
        .into_iter()
        .find(|m| m.name == "Three")
        .expect("3");
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &three.id).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    assert_eq!(
        pack_models(&e.game, "lml/gtaforge_gfveh001"),
        ["dupcar", "dupcar2"]
    );
}

#[test]
fn a_failing_write_leaves_game_and_registry_unchanged() {
    let e = env();
    put(&e.downloads, "Car A/cara/dlc.rpf", &dlc_rpf("cara"));
    let batch = vec![analyse(&e, "Car A")];
    let journal = Journal::new(&e.db, &e.backups);
    for (step, stage) in [(0usize, Stage::AfterWriteTmp), (1, Stage::AfterRename)] {
        let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10)
            .expect("prepare");
        let fault = move |i: usize, s: Stage| {
            if i == step && s == stage {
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
        assert!(
            !e.game
                .join("lml/gtaforge_gfveh001")
                .join("dlc.rpf")
                .exists()
        );
        assert!(mod_install::installed(&e.db).expect("list").is_empty());
    }
    // A later attempt still works.
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    assert!(
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).is_err(),
        "already installed"
    );
}

/// Real mods on the test machine, installed into a temporary fake game:
/// `GTAFORGE_TEST_MODS=<a>;<b> cargo test -p gtaforge-core --test mod_install -- --ignored --nocapture`
#[test]
#[ignore = "needs real mods via GTAFORGE_TEST_MODS"]
fn real_mods_into_a_fake_game() {
    let Ok(list) = std::env::var("GTAFORGE_TEST_MODS") else {
        return;
    };
    let e = env();
    let limits = IntakeLimits {
        archive: gtaforge_core::deps::archive::Limits {
            max_total_bytes: 8 << 30,
            ..Default::default()
        },
        ..IntakeLimits::default()
    };
    let h = VehicleHandler::default();
    let batch: Vec<BatchMod> = list
        .split(';')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let imp = import(Path::new(p), &e.store, limits).expect("import");
            let tree = ModTree::from_import(&imp).expect("tree");
            let analysis = engine::analyze(&[&h as &dyn Handler], &tree);
            BatchMod {
                tree,
                analysis,
                mapped: Default::default(),
            }
        })
        .collect();
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    println!(
        "packs {:?} skipped {:?} ops {}",
        p.packs,
        p.skipped,
        p.plan.ops.len()
    );
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    let mut a = Archive::open(
        std::fs::File::open(e.game.join("lml/gtaforge_gfveh001/dlc.rpf")).expect("open"),
    )
    .expect("rpf");
    let mut files = BTreeMap::new();
    read_tree(&mut a, "", &mut files).expect("tree");
    for k in files.keys() {
        if !k.contains("_mods.rpf/") {
            println!("  {k} ({} bytes)", files[k].len());
        }
    }
    println!("{}", String::from_utf8_lossy(&files["content.xml"]));
}

#[test]
fn gtaforge_gameconfig_takes_over_and_gives_back_the_community_mod() {
    use gtaforge_core::{gameconfig, limits};
    let e = env();
    let community = "<!-- credits: Dilapidated, PNWParksFan -->\n<Item>\n  <PoolName>chandlingobject</PoolName>\n  <PoolSize value=\"2500\" />\n</Item>\n<ArchiveCount value=\"6024\" />\n";
    put(
        &e.game,
        "lml/gameconfig/versions/3889/gameconfig.xml",
        community.as_bytes(),
    );
    put(
        &e.game,
        "lml/gameconfig/install.xml",
        b"<EasyInstall><Name>Gameconfig 3889</Name><Resources><Resource><FileReplacement><GamePath>update:/common/data/gameconfig.xml</GamePath><FilePath>versions/3889/gameconfig.xml</FilePath></FileReplacement></Resource></Resources></EasyInstall>",
    );
    put(
        &e.game,
        "lml/othermod/install.xml",
        b"<EasyInstall><Name>x</Name></EasyInstall>",
    );
    let mut l = limits::for_build(3889).expect("3889");
    l.gameconfig_sha256 = gtaforge_core::hash::sha256_bytes(community.as_bytes());
    let cache = e.work.join("cache");

    let others = gameconfig::other_mods(&e.game, Some(&l.gameconfig_sha256));
    assert_eq!(others.len(), 1, "othermod does not replace the gameconfig");
    assert_eq!(
        (others[0].folder.as_str(), others[0].pinned),
        ("lml/gameconfig", true)
    );
    assert_eq!(others[0].name.as_deref(), Some("Gameconfig 3889"));

    let p = gameconfig::prepare(&e.game, &cache, &e.work, &l, 4000).expect("prepare");
    assert_eq!(
        (p.value, p.disable.as_slice()),
        (4000, ["lml/gameconfig".to_string()].as_slice())
    );
    let journal = Journal::new(&e.db, &e.backups);
    let tx = journal.apply(&e.game, &p.plan).expect("apply");
    gameconfig::record(
        &e.db,
        Some(&gameconfig::Installed {
            tx: tx.clone(),
            chandlingobject: p.value,
            disabled: p.disable.clone(),
        }),
    )
    .expect("record");

    assert!(
        !e.game.join("lml/gameconfig").exists(),
        "community mod disabled"
    );
    assert!(
        e.game.join("lml/othermod/install.xml").is_file(),
        "unrelated mod untouched"
    );
    let ours = std::fs::read_to_string(
        e.game
            .join("lml/gtaforge_gameconfig/versions/3889/gameconfig.xml"),
    )
    .expect("ours");
    assert_eq!(
        ours,
        community.replace("value=\"2500\"", "value=\"4000\""),
        "comments kept"
    );
    let active = limits::find_gameconfig(&e.game).expect("active");
    assert_eq!(
        active.file,
        "lml/gtaforge_gameconfig/versions/3889/gameconfig.xml"
    );
    assert_eq!(active.chandlingobject, Some(4000));
    assert!(
        mod_install::orphan_folders(&e.db, &e.game)
            .expect("orphans")
            .is_empty(),
        "our gameconfig folder is known"
    );
    // The pinned source is cached, so a later raise works without the community mod.
    assert!(gameconfig::pinned_source(&e.game, &cache, &l).is_some());

    // Removing ours brings the community mod back.
    journal.revert(&tx, false).expect("revert");
    gameconfig::record(&e.db, None).expect("clear");
    assert!(!e.game.join("lml/gtaforge_gameconfig").exists());
    assert_eq!(
        std::fs::read_to_string(e.game.join("lml/gameconfig/versions/3889/gameconfig.xml"))
            .expect("back"),
        community
    );
    assert!(e.game.join("lml/gameconfig/install.xml").is_file());
}

#[test]
fn last_install_lists_only_the_mods_of_the_newest_install() {
    let e = env();
    put(&e.downloads, "Car A/cara/dlc.rpf", &dlc_rpf("cara"));
    put(&e.downloads, "Car B/carb/dlc.rpf", &dlc_rpf("carb"));
    put(&e.downloads, "Car C/carc/dlc.rpf", &dlc_rpf("carc"));
    let journal = Journal::new(&e.db, &e.backups);
    assert!(mod_install::last_install(&e.db).expect("none").is_none());
    let first = vec![analyse(&e, "Car A")];
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &first, &[], 10).expect("p1");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("i1");
    let second = vec![analyse(&e, "Car B"), analyse(&e, "Car C")];
    let ids: Vec<String> = second.iter().map(|m| m.analysis.mod_id.clone()).collect();
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &second, &[], 10).expect("p2");
    let tx = mod_install::commit_install(&e.db, &journal, &e.game, p).expect("i2");
    let (last_tx, _, last_ids) = mod_install::last_install(&e.db).expect("q").expect("some");
    assert_eq!(last_tx, tx);
    let mut want = ids.clone();
    want.sort();
    let mut got = last_ids.clone();
    got.sort();
    assert_eq!(got, want);
    // Undoing it leaves Car A.
    for id in &last_ids {
        let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, id).expect("plan");
        mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    }
    let left = mod_install::installed(&e.db).expect("list");
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].name, "Car A");
}

/// M2 2.13: 100 synthetic cars (about 3 MB of incompressible texture
/// each), analysed one after another (the app runs four at a time) and
/// installed as one batch. Run in release:
/// `cargo test --release -p gtaforge-core --test mod_install perf_100 -- --ignored --nocapture`
#[test]
#[ignore = "performance check, writes about 1 GB to the temp folder"]
fn perf_100_cars_analyse_and_install() {
    use std::time::Instant;
    let e = env();
    let mut seed = 0x2545_f491_u32;
    let mut noise = |n: usize| -> Vec<u8> {
        (0..n)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as u8
            })
            .collect()
    };
    let t0 = Instant::now();
    for i in 0..100 {
        let model = format!("perf{i:03}");
        // Each pack unique and realistically large (incompressible texture).
        let pack = dlc_rpf_with(&model, &noise(3 << 20));
        put(&e.downloads, &format!("Car {i:03}/{model}/dlc.rpf"), &pack);
    }
    let made = t0.elapsed();
    let t1 = Instant::now();
    let batch: Vec<BatchMod> = (0..100)
        .map(|i| analyse(&e, &format!("Car {i:03}")))
        .collect();
    let analysed = t1.elapsed();
    let installable = batch
        .iter()
        .map(|m| m.analysis.claims.iter().filter(|c| c.score >= 70).count())
        .sum::<usize>();
    let journal = Journal::new(&e.db, &e.backups);
    let t2 = Instant::now();
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    let packs = p.packs.len();
    let prepared = t2.elapsed();
    let t3 = Instant::now();
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("install");
    let written = t3.elapsed();
    println!(
        "PERF fixtures {made:.1?} | analyse 100 {analysed:.1?} | build {packs} packs {prepared:.1?} | write {written:.1?} | installable {installable}"
    );
    assert_eq!(packs, 10);
    assert_eq!(mod_install::installed(&e.db).expect("list").len(), 100);
}
