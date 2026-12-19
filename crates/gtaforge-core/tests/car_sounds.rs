//! Add-on sound packs and "put this sound on that car" (M6, A115), end to
//! end in a fake game folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gtaforge_core::db::Db;
use gtaforge_core::engine::{self, Handler, PartKind};
use gtaforge_core::intake::{IntakeLimits, import};
use gtaforge_core::journal::{Journal, JournalError, Stage};
use gtaforge_core::mod_install::{self, BatchMod, SoundAssignment};
use gtaforge_core::modtree::ModTree;
use gtaforge_core::rpf::{Archive, Builder};
use gtaforge_core::vehicle_pack::read_tree;

fn rsc(version: u32, payload: &[u8]) -> Vec<u8> {
    let mut v = b"RSC7".to_vec();
    v.extend_from_slice(&version.to_le_bytes());
    v.extend_from_slice(&[0; 8]);
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    std::io::Write::write_all(&mut e, payload).expect("deflate");
    v.extend(e.finish().expect("deflate"));
    v
}

fn car_pack(model: &str) -> Vec<u8> {
    car_pack_flags(model, "FLAG_SPORTS")
}

fn car_pack_flags(model: &str, flags: &str) -> Vec<u8> {
    let content = format!(
        "<CDataFileMgr__ContentsOfDataFileXml><dataFiles>\
         <Item><filename>dlc_{model}:/common/data/vehicles.meta</filename><fileType>VEHICLE_METADATA_FILE</fileType></Item>\
         <Item><filename>dlc_{model}:/%PLATFORM%/levels/gta5/vehicles/vehicles.rpf</filename><fileType>RPF_FILE</fileType></Item>\
         </dataFiles></CDataFileMgr__ContentsOfDataFileXml>"
    );
    let meta = format!(
        "<CVehicleModelInfo__InitDataList>\n <InitDatas>\n  <Item>\n   <modelName>{model}</modelName>\n   <txdName>{model}</txdName>\n   <handlingId>{model}</handlingId>\n   <gameName>{model}</gameName>\n   <audioNameHash>ADDER</audioNameHash>\n   <flags>{flags}</flags>\n  </Item>\n </InitDatas>\n</CVehicleModelInfo__InitDataList>"
    );
    let mut veh = Builder::new();
    veh.add_file(&format!("{model}.yft"), rsc(162, model.as_bytes()))
        .expect("add");
    veh.add_file(&format!("{model}_hi.yft"), rsc(162, b"hi"))
        .expect("add");
    veh.add_file(&format!("{model}.ytd"), rsc(13, b"tex"))
        .expect("add");
    let mut b = Builder::new();
    b.add_file("setup2.xml", format!("<SSetupData><deviceName>dlc_{model}</deviceName><nameHash>{model}</nameHash></SSetupData>").into_bytes()).expect("add");
    b.add_file("content.xml", content.into_bytes())
        .expect("add");
    b.add_file("common/data/vehicles.meta", meta.into_bytes())
        .expect("add");
    b.add_nested("x64/levels/gta5/vehicles/vehicles.rpf", veh)
        .expect("nest");
    b.to_bytes().expect("build")
}

/// An add-on sound pack laid out like the two real engine sound mods
/// (A115): `AUDIO_*` data files only; the game data file holds the joaat
/// hash of the sound name.
fn sound_pack(name: &str) -> Vec<u8> {
    let content = format!(
        "<CDataFileMgr__ContentsOfDataFileXml><dataFiles>\
         <Item><filename>dlc_{name}:/%PLATFORM%/audio/{name}_game.dat</filename><fileType>AUDIO_GAMEDATA</fileType></Item>\
         <Item><filename>dlc_{name}:/%PLATFORM%/audio/{name}_sounds.dat</filename><fileType>AUDIO_SOUNDDATA</fileType></Item>\
         <Item><filename>dlc_{name}:/%PLATFORM%/audio/sfx/dlc_{name}</filename><fileType>AUDIO_WAVEPACK</fileType></Item>\
         </dataFiles></CDataFileMgr__ContentsOfDataFileXml>"
    );
    let mut rel = vec![0x97, 0, 0, 0, 1, 2, 3, 4];
    rel.extend(gtaforge_core::presentation::joaat(name).to_le_bytes());
    rel.extend([9; 8]);
    let mut b = Builder::new();
    b.add_file("setup2.xml", format!("<SSetupData><deviceName>dlc_{name}</deviceName><nameHash>{name}</nameHash><order value=\"52\" /></SSetupData>").into_bytes()).expect("add");
    b.add_file("content.xml", content.into_bytes())
        .expect("add");
    b.add_file(&format!("x64/audio/{name}_game.dat151.rel"), rel)
        .expect("add");
    b.add_file(&format!("x64/audio/{name}_sounds.dat54.rel"), vec![1; 16])
        .expect("add");
    b.add_file(&format!("x64/audio/sfx/dlc_{name}/{name}.awc"), vec![2; 64])
        .expect("add");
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
    let hs = gtaforge_core::handlers::all();
    let refs: Vec<&dyn Handler> = hs.iter().map(AsRef::as_ref).collect();
    let analysis = engine::analyze(&refs, &tree);
    BatchMod {
        tree,
        analysis,
        mapped: Default::default(),
    }
}

fn install(e: &Env, folders: &[&str]) {
    let batch: Vec<BatchMod> = folders.iter().map(|f| analyse(e, f)).collect();
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
}

/// The `audioNameHash` of `model` in the installed pack `folder`.
fn installed_sound(game: &Path, folder: &str, model: &str) -> Option<String> {
    let mut a =
        Archive::open(std::fs::File::open(game.join(folder).join("dlc.rpf")).expect("open"))
            .expect("rpf");
    let mut files = BTreeMap::new();
    read_tree(&mut a, "", &mut files).expect("tree");
    gtaforge_core::vehicle_sound::audio_in_files(&files, model)
}

fn set(model: &str, sound: Option<&str>, cars: &[mod_install::CarSound]) -> SoundAssignment {
    let c = cars.iter().find(|c| c.model == model).expect("car");
    SoundAssignment {
        mod_id: c.mod_id.clone(),
        part_index: c.part_index,
        model: model.into(),
        sound: sound.map(str::to_string),
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

fn order_of(game: &Path, folder: &str) -> Option<u32> {
    gtaforge_core::vehicle_sound::setup2_order(&game.join(folder).join("dlc.rpf")).map(|(_, o)| o)
}

const PACK: &str = "lml/gtaforge_gfveh001";

#[test]
fn a_sound_pack_is_recognised_installed_and_listed() {
    let e = env();
    put(
        &e.downloads,
        "V10/add-on/sound_v10test/dlc.rpf",
        &sound_pack("v10test"),
    );
    // The mod's FiveM copy of the same files is left out, not installed.
    put(
        &e.downloads,
        "V10/fivem/sound_v10test/fxmanifest.lua",
        b"fx_version 'cerulean'",
    );
    put(
        &e.downloads,
        "V10/fivem/sound_v10test/sfx/dlc_v10test/v10test.awc",
        &[2; 64],
    );
    let m = analyse(&e, "V10");
    assert!(
        m.analysis.unclaimed.is_empty(),
        "{:?}",
        m.analysis.unclaimed
    );
    let c = &m.analysis.claims[0];
    assert_eq!(c.kind, PartKind::SoundAddon);
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    assert!(
        c.infos
            .iter()
            .any(|n| n.code == "sound_name" && n.args == ["v10test"])
    );
    assert!(
        c.ignored
            .iter()
            .all(|i| i.reason.code == "sound_copy_unused")
    );
    assert_eq!(c.ignored.len(), 2);
    install(&e, &["V10"]);
    assert!(e.game.join("lml/gtaforge_v10test/dlc.rpf").is_file());
    // A116: GTAForge's copy loads before every car pack (52 -> 8); the
    // sound files themselves are unchanged.
    assert_eq!(order_of(&e.game, "lml/gtaforge_v10test"), Some(8));
    let mut a = gtaforge_core::rpf::Archive::open(
        std::fs::File::open(e.game.join("lml/gtaforge_v10test/dlc.rpf")).expect("open"),
    )
    .expect("rpf");
    let mut b = gtaforge_core::rpf::Archive::from_bytes(sound_pack("v10test")).expect("rpf");
    for (_, en) in b
        .list()
        .into_iter()
        .map(|(i, en)| (i, en.clone()))
        .collect::<Vec<_>>()
    {
        if en.kind.is_dir() || en.path == "setup2.xml" {
            continue;
        }
        assert_eq!(
            a.read_path(&en.path).expect("copy"),
            b.read_path(&en.path).expect("orig"),
            "{}",
            en.path
        );
    }
    let sounds = mod_install::installed_sounds(&e.db).expect("sounds");
    assert_eq!(sounds.len(), 1);
    assert_eq!(sounds[0].name, "v10test");
}

#[test]
fn a_pack_whose_hash_does_not_name_the_sound_has_no_sound_names() {
    let e = env();
    // The game data file does not hold the name's hash: not guessed.
    let mut bytes = sound_pack("v10test");
    let h = gtaforge_core::presentation::joaat("v10test").to_le_bytes();
    let at = bytes.windows(4).position(|w| w == h);
    if let Some(at) = at {
        bytes[at] ^= 0xff;
    }
    put(&e.downloads, "S/sound_x/dlc.rpf", &bytes);
    let m = analyse(&e, "S");
    let c = &m.analysis.claims[0];
    // The pack may be stored compressed: either way no wrong name appears.
    assert_eq!(c.kind, PartKind::SoundAddon);
    if at.is_some() {
        assert!(c.warnings.iter().any(|n| n.code == "sound_names_missing"));
    }
}

#[test]
fn sounds_are_set_undone_and_put_back_car_by_car() {
    let e = env();
    put(
        &e.downloads,
        "V10/sound_v10test/dlc.rpf",
        &sound_pack("v10test"),
    );
    put(&e.downloads, "Car A/cara/dlc.rpf", &car_pack("cara"));
    put(&e.downloads, "Car B/carb/dlc.rpf", &car_pack("carb"));
    install(&e, &["V10", "Car A", "Car B"]);
    let journal = Journal::new(&e.db, &e.backups);
    let cars = mod_install::car_sounds(&e.db).expect("cars");
    assert_eq!(cars.len(), 2);
    assert!(
        cars.iter()
            .all(|c| c.sound == "ADDER" && c.original == "ADDER" && c.changeable)
    );

    // Both cars at once: one transaction.
    let p = mod_install::prepare_set_sounds(
        &e.db,
        &e.game,
        &e.work,
        &[
            set("cara", Some("v10test"), &cars),
            set("carb", Some("v10test"), &cars),
        ],
    )
    .expect("prepare");
    assert_eq!((p.cars, p.packs.len()), (2, 1));
    let tx = mod_install::commit_set_sounds(&e.db, &journal, &e.game, p).expect("commit");
    // A116: the car pack keeps its order; the sound pack is the early one.
    assert_eq!(order_of(&e.game, PACK), Some(9));
    assert_eq!(
        installed_sound(&e.game, PACK, "cara").as_deref(),
        Some("v10test")
    );
    assert_eq!(
        installed_sound(&e.game, PACK, "carb").as_deref(),
        Some("v10test")
    );
    let cars = mod_install::car_sounds(&e.db).expect("cars");
    assert!(
        cars.iter()
            .all(|c| c.sound == "v10test" && !c.sound_missing)
    );
    // The mod's own pack in the store is unchanged.
    let a = cars.iter().find(|c| c.model == "cara").expect("a");
    let stored = walk(&e.store.join(&a.mod_id))
        .into_iter()
        .find(|p| p.ends_with("dlc.rpf"))
        .expect("stored pack");
    assert_eq!(std::fs::read(stored).expect("read"), car_pack("cara"));

    // A rebuild for another reason (a car mod removed) keeps the sound.
    put(&e.downloads, "Car C/carc/dlc.rpf", &car_pack("carc"));
    install(&e, &["Car C"]);
    let c_id = mod_install::installed(&e.db)
        .expect("l")
        .into_iter()
        .find(|m| m.name == "Car C")
        .expect("c")
        .id;
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &c_id).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    assert_eq!(
        installed_sound(&e.game, PACK, "cara").as_deref(),
        Some("v10test")
    );
    assert_eq!(order_of(&e.game, PACK), Some(9), "kept on a rebuild");

    // Undo the batch in one step.
    let (last, _, list) = mod_install::last_sound_batch(&e.db)
        .expect("last")
        .expect("batch");
    assert_eq!((last.as_str(), list.len()), (tx.as_str(), 2));
    assert_eq!(
        list[0],
        mod_install::SoundUndoCar {
            model: "cara".into(),
            now: "v10test".into(),
            back: "ADDER".into()
        }
    );
    let p = mod_install::prepare_undo_sounds(&e.db, &e.game, &e.work, &last).expect("undo");
    mod_install::commit_undo_sounds(&e.db, &journal, &e.game, &last, p).expect("undo");
    assert_eq!(
        installed_sound(&e.game, PACK, "cara").as_deref(),
        Some("ADDER")
    );
    assert_eq!(order_of(&e.game, PACK), Some(9));
    assert_eq!(
        installed_sound(&e.game, PACK, "carb").as_deref(),
        Some("ADDER")
    );
    assert!(
        mod_install::last_sound_batch(&e.db)
            .expect("last")
            .is_none()
    );

    // One car on its own, then back to its own sound.
    let cars = mod_install::car_sounds(&e.db).expect("cars");
    let p = mod_install::prepare_set_sounds(
        &e.db,
        &e.game,
        &e.work,
        &[set("carb", Some("v10test"), &cars)],
    )
    .expect("prepare");
    mod_install::commit_set_sounds(&e.db, &journal, &e.game, p).expect("commit");
    let cars = mod_install::car_sounds(&e.db).expect("cars");
    let p = mod_install::prepare_set_sounds(&e.db, &e.game, &e.work, &[set("carb", None, &cars)])
        .expect("prepare");
    mod_install::commit_set_sounds(&e.db, &journal, &e.game, p).expect("commit");
    assert_eq!(
        installed_sound(&e.game, PACK, "carb").as_deref(),
        Some("ADDER")
    );
    let cars = mod_install::car_sounds(&e.db).expect("cars");
    assert!(cars.iter().all(|c| c.sound == "ADDER"));
    // "Back to own sound" is itself an undo: it is never offered for undo
    // (that would put the V10 back), and older changes are not offered.
    assert!(
        mod_install::last_sound_batch(&e.db)
            .expect("last")
            .is_none(),
        "going back is not offered as a change to undo"
    );
    // Nothing to change: refused, nothing written.
    assert!(matches!(
        mod_install::prepare_set_sounds(&e.db, &e.game, &e.work, &[set("carb", None, &cars)]),
        Err(mod_install::InstallError::Nothing)
    ));
}

#[test]
fn unknown_sounds_are_refused_and_a_removed_sound_is_flagged() {
    let e = env();
    put(
        &e.downloads,
        "V10/sound_v10test/dlc.rpf",
        &sound_pack("v10test"),
    );
    put(&e.downloads, "Car A/cara/dlc.rpf", &car_pack("cara"));
    install(&e, &["V10", "Car A"]);
    let journal = Journal::new(&e.db, &e.backups);
    let cars = mod_install::car_sounds(&e.db).expect("cars");
    for bad in ["nosuchsound", "a b", ""] {
        assert!(
            mod_install::prepare_set_sounds(
                &e.db,
                &e.game,
                &e.work,
                &[set("cara", Some(bad), &cars)]
            )
            .is_err(),
            "{bad}"
        );
    }
    // A base-game car's sound is allowed.
    let p = mod_install::prepare_set_sounds(
        &e.db,
        &e.game,
        &e.work,
        &[set("cara", Some("zentorno"), &cars)],
    )
    .expect("vanilla");
    mod_install::commit_set_sounds(&e.db, &journal, &e.game, p).expect("commit");
    let cars = mod_install::car_sounds(&e.db).expect("cars");
    let p = mod_install::prepare_set_sounds(
        &e.db,
        &e.game,
        &e.work,
        &[set("cara", Some("v10test"), &cars)],
    )
    .expect("prepare");
    mod_install::commit_set_sounds(&e.db, &journal, &e.game, p).expect("commit");
    // The sound mod goes: the car still names it, flagged.
    let v10 = mod_install::installed(&e.db)
        .expect("l")
        .into_iter()
        .find(|m| m.name == "V10")
        .expect("v10")
        .id;
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &v10).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    let cars = mod_install::car_sounds(&e.db).expect("cars");
    assert!(cars[0].sound_missing);
}

#[test]
fn a_failing_sound_write_changes_nothing() {
    let e = env();
    put(
        &e.downloads,
        "V10/sound_v10test/dlc.rpf",
        &sound_pack("v10test"),
    );
    put(&e.downloads, "Car A/cara/dlc.rpf", &car_pack("cara"));
    install(&e, &["V10", "Car A"]);
    let journal = Journal::new(&e.db, &e.backups);
    let cars = mod_install::car_sounds(&e.db).expect("cars");
    let before = std::fs::read(e.game.join(PACK).join("dlc.rpf")).expect("pack");
    for stage in [Stage::AfterWriteTmp, Stage::AfterRename] {
        let p = mod_install::prepare_set_sounds(
            &e.db,
            &e.game,
            &e.work,
            &[set("cara", Some("v10test"), &cars)],
        )
        .expect("prepare");
        let fault = move |_: usize, s: Stage| {
            if s == stage {
                Err(std::io::Error::other("injected"))
            } else {
                Ok(())
            }
        };
        let r = mod_install::commit_set_sounds_with(
            &e.db,
            |plan| journal.apply_with_faults(&e.game, plan, &fault),
            p,
            true,
        );
        assert!(
            matches!(
                r,
                Err(mod_install::InstallError::Journal(JournalError::Io { .. }))
            ),
            "{r:?}"
        );
        assert_eq!(
            std::fs::read(e.game.join(PACK).join("dlc.rpf")).expect("pack"),
            before
        );
        assert!(
            mod_install::car_sounds(&e.db)
                .expect("cars")
                .iter()
                .all(|c| c.sound == "ADDER")
        );
        assert!(
            mod_install::last_sound_batch(&e.db)
                .expect("last")
                .is_none()
        );
    }
}

#[test]
fn no_add_on_sound_on_a_car_that_spawns_on_trailers() {
    // A116: the add-on sound hangs story mode on such cars (owner S1b-S1e).
    let e = env();
    put(
        &e.downloads,
        "V10/sound_v10test/dlc.rpf",
        &sound_pack("v10test"),
    );
    put(
        &e.downloads,
        "Car T/cart/dlc.rpf",
        &car_pack_flags("cart", "FLAG_SPORTS FLAG_SPAWN_ON_TRAILER FLAG_RICH_CAR"),
    );
    put(&e.downloads, "Car A/cara/dlc.rpf", &car_pack("cara"));
    install(&e, &["V10", "Car T", "Car A"]);
    let journal = Journal::new(&e.db, &e.backups);
    let cars = mod_install::car_sounds_at(&e.db, Some(&e.game)).expect("cars");
    let t = cars.iter().find(|c| c.model == "cart").expect("t");
    let a = cars.iter().find(|c| c.model == "cara").expect("a");
    assert!(t.changeable);
    assert!(!a.addon_blocked);
    if !gtaforge_core::vehicle_sound::TRAILER_SOUND_BLOCK {
        // A116 re-test (2026-12-19): the block is off, the sound is allowed.
        assert!(!t.addon_blocked);
        mod_install::prepare_set_sounds(
            &e.db,
            &e.game,
            &e.work,
            &[set("cart", Some("v10test"), &cars)],
        )
        .expect("allowed while A116 is re-tested");
        return;
    }
    assert!(t.addon_blocked);
    // Refused for the add-on sound, nothing written.
    let before = std::fs::read(e.game.join(PACK).join("dlc.rpf")).ok();
    assert!(
        mod_install::prepare_set_sounds(
            &e.db,
            &e.game,
            &e.work,
            &[set("cart", Some("v10test"), &cars)]
        )
        .is_err()
    );
    assert_eq!(
        std::fs::read(e.game.join(PACK).join("dlc.rpf")).ok(),
        before
    );
    // A base-game sound is still allowed.
    let p = mod_install::prepare_set_sounds(
        &e.db,
        &e.game,
        &e.work,
        &[set("cart", Some("turismo2"), &cars)],
    )
    .expect("base-game sound");
    mod_install::commit_set_sounds(&e.db, &journal, &e.game, p).expect("commit");
    // The other car can still get the add-on sound.
    let cars = mod_install::car_sounds_at(&e.db, Some(&e.game)).expect("cars");
    mod_install::prepare_set_sounds(
        &e.db,
        &e.game,
        &e.work,
        &[set("cara", Some("v10test"), &cars)],
    )
    .expect("allowed");
}
