//! Vehicle handler on synthetic mods built in code. The layout of the
//! multi-variant fixture copies a real HD car mod used on the test machine
//! (Add-On / Replace / FiveM / debadged copies, language packs, tuning
//! parts); all content here is made up.

use std::path::Path;

use gtaforge_core::engine::{self, Handler, PartDetail};
use gtaforge_core::handlers::vehicle::{VehicleDetail, VehicleHandler, VehicleSource};
use gtaforge_core::intake::{IntakeLimits, import};
use gtaforge_core::modtree::ModTree;
use gtaforge_core::rpf::Builder;

fn rsc(version: u32, payload: &[u8]) -> Vec<u8> {
    let mut v = b"RSC7".to_vec();
    v.extend_from_slice(&version.to_le_bytes());
    v.extend_from_slice(&[0, 0, 8, 0, 12, 0, 6, 0xd9]);
    // A real deflate body: the pack check inflates every resource.
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    std::io::Write::write_all(&mut e, payload).expect("deflate");
    v.extend(e.finish().expect("deflate"));
    v
}

fn vehicles_meta(model: &str, audio: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CVehicleModelInfo__InitDataList>\n  <InitDatas>\n    <Item>\n      <modelName>{model}</modelName>\n      <txdName>{model}</txdName>\n      <handlingId>{model}</handlingId>\n      <gameName>{model}</gameName>\n      <vehicleMakeName>MAKER</vehicleMakeName>\n      <audioNameHash>{audio}</audioNameHash>\n      <vehicleClass>VC_SEDAN</vehicleClass>\n    </Item>\n  </InitDatas>\n</CVehicleModelInfo__InitDataList>\n"
    )
}

fn handling_meta(model: &str) -> String {
    format!(
        "<CHandlingDataMgr><HandlingData><Item type=\"CHandlingData\"><handlingName>{model}</handlingName><SubHandlingData><Item type=\"CCarHandlingData\"/><Item type=\"NULL\"/><Item type=\"NULL\"/></SubHandlingData></Item></HandlingData></CHandlingDataMgr>"
    )
}

const CARCOLS: &str = "<CVehicleModelInfoVarGlobal><Kits><Item><kitName>1254_car_modkit</kitName><id value=\"1254\" /></Item></Kits><Lights><Item><id value=\"7\" /></Item></Lights></CVehicleModelInfoVarGlobal>";

/// A ready add-on pack shaped like the real one: metas in `data/`,
/// `%PLATFORM%/vehicles.rpf`, tuning `_mods.rpf`, a language pack.
fn dlc_rpf(model: &str, hi: bool) -> Vec<u8> {
    dlc_rpf_lang(model, hi, false)
}

/// With `opaque_lang` the language archive is bytes that do not open as
/// RPF7 (seen in real car packs, gfveh002 / gfveh003).
fn dlc_rpf_lang(model: &str, hi: bool, opaque_lang: bool) -> Vec<u8> {
    let content = format!(
        "<CDataFileMgr__ContentsOfDataFileXml><dataFiles>\
         <Item><filename>dlc_{model}:/data/vehicles.meta</filename><fileType>VEHICLE_METADATA_FILE</fileType></Item>\
         <Item><filename>dlc_{model}:/data/carcols.meta</filename><fileType>CARCOLS_FILE</fileType></Item>\
         <Item><filename>dlc_{model}:/data/handling.meta</filename><fileType>HANDLING_FILE</fileType></Item>\
         <Item><filename>dlc_{model}:/%PLATFORM%/vehicles.rpf</filename><fileType>RPF_FILE</fileType></Item>\
         <Item><filename>dlc_{model}:/%PLATFORM%/vehiclemods/{model}_mods.rpf</filename><fileType>RPF_FILE</fileType></Item>\
         </dataFiles></CDataFileMgr__ContentsOfDataFileXml>"
    );
    let setup = format!(
        "\u{feff}<SSetupData><deviceName>dlc_{model}</deviceName><nameHash>{model}</nameHash></SSetupData>"
    );
    let mut veh = Builder::new();
    veh.add_file(&format!("{model}.yft"), rsc(162, b"model"))
        .expect("add");
    if hi {
        veh.add_file(&format!("{model}_hi.yft"), rsc(162, b"hi"))
            .expect("add");
    }
    veh.add_file(&format!("{model}.ytd"), rsc(13, b"tex"))
        .expect("add");
    let mut mods = Builder::new();
    mods.add_file(&format!("{model}_bonnet_a.yft"), rsc(162, b"part"))
        .expect("add");
    let mut lang = Builder::new();
    lang.add_file("global.gxt2", b"2TXG text".to_vec())
        .expect("add");
    let mut b = Builder::new();
    b.add_file("setup2.xml", setup.into_bytes()).expect("add");
    b.add_file("content.xml", content.into_bytes())
        .expect("add");
    b.add_file(
        "data/vehicles.meta",
        vehicles_meta(model, "ADDER").into_bytes(),
    )
    .expect("add");
    b.add_file("data/handling.meta", handling_meta(model).into_bytes())
        .expect("add");
    b.add_file("data/carcols.meta", CARCOLS.as_bytes().to_vec())
        .expect("add");
    b.add_nested("x64/vehicles.rpf", veh).expect("nest");
    b.add_nested(&format!("x64/vehiclemods/{model}_mods.rpf"), mods)
        .expect("nest");
    if opaque_lang {
        b.add_file(
            "x64/data/lang/americandlc.rpf",
            vec![0x7d, 0x91, 0x51, 0x6b],
        )
        .expect("add");
    } else {
        b.add_nested("x64/data/lang/americandlc.rpf", lang)
            .expect("nest");
    }
    b.to_bytes().expect("build")
}

fn put(root: &Path, rel: &str, data: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    std::fs::write(p, data).expect("write");
}

fn analyze(dir: &Path, h: &VehicleHandler) -> engine::Analysis {
    let staging = dir.parent().expect("parent").join("staging");
    let imp = import(dir, &staging, IntakeLimits::default()).expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    engine::analyze(&[h as &dyn Handler], &tree)
}

fn vehicle(a: &engine::Analysis, i: usize) -> &VehicleDetail {
    match &a.claims[i].detail {
        PartDetail::Vehicle(v) => v,
        _ => panic!("no vehicle detail"),
    }
}

fn codes(notes: &[gtaforge_core::engine::Note]) -> Vec<&str> {
    notes.iter().map(|n| n.code.as_str()).collect()
}

/// The real-mod layout: picks `Add-On`, ignores debadged, FiveM and Replace.
fn multi_variant_mod(root: &Path) {
    let pack = dlc_rpf("m3car", true);
    put(
        root,
        "Add-On/install_instructions.txt",
        b"Put m3car in dlcpacks",
    );
    put(root, "Add-On/m3car/dlc.rpf", &pack);
    put(
        root,
        "Replace/install_instructions.txt",
        b"Replace sentinel",
    );
    put(root, "Replace/sentinel.yft", &rsc(162, b"r"));
    put(root, "Replace/sentinel.ytd", &rsc(13, b"r"));
    put(root, "FiveM/install_instructions.txt", b"server");
    put(root, "FiveM/m3car/fxmanifest.lua", b"fx_version 'cerulean'");
    put(
        root,
        "FiveM/m3car/data/Car/vehicles.meta",
        vehicles_meta("m3car", "ADDER").as_bytes(),
    );
    put(
        root,
        "FiveM/m3car/data/Car/handling.meta",
        handling_meta("m3car").as_bytes(),
    );
    put(root, "FiveM/m3car/stream/Car/m3car.yft", &rsc(162, b"f"));
    put(root, "FiveM/m3car/stream/Car/m3car.ytd", &rsc(13, b"f"));
    put(
        root,
        "debadged/Add-On/install_instructions.txt",
        b"debadged",
    );
    put(root, "debadged/Add-On/m3car/dlc.rpf", &pack);
    put(root, "debadged/Replace/sentinel.yft", &rsc(162, b"r"));
    put(root, "debadged/FiveM/m3car/fxmanifest.lua", b"fx");
    put(root, "template.dds", b"DDS |fake texture template");
}

#[test]
fn multi_variant_mod_picks_badged_add_on_and_ignores_the_rest() {
    let t = tempfile::tempdir().expect("tmp");
    let root = t.path().join("Car v2");
    multi_variant_mod(&root);
    let a = analyze(&root, &VehicleHandler::default());

    assert_eq!(a.claims.len(), 1, "{:#?}", a.claims);
    let c = &a.claims[0];
    assert_eq!(c.title, "m3car");
    assert_eq!(c.files, ["Add-On/m3car/dlc.rpf"]);
    assert!(c.question.is_none() && c.blocker.is_none());
    assert!(codes(&c.evidence).contains(&"variant_chosen"));
    assert_eq!(c.score, 95);
    assert_eq!(c.needs, ["lml"]);

    let reason = |rel: &str| {
        c.ignored
            .iter()
            .find(|i| i.rel == rel)
            .map(|i| i.reason.code.as_str())
    };
    assert_eq!(
        reason("debadged/Add-On/m3car/dlc.rpf"),
        Some("variant_alternative")
    );
    assert_eq!(
        reason("FiveM/m3car/stream/Car/m3car.yft"),
        Some("variant_fivem")
    );
    assert_eq!(reason("Replace/sentinel.yft"), Some("variant_replace"));
    assert_eq!(
        reason("debadged/Replace/sentinel.yft"),
        Some("variant_replace")
    );
    assert_eq!(
        reason("debadged/FiveM/m3car/fxmanifest.lua"),
        Some("variant_fivem")
    );

    assert!(a.unclaimed.is_empty(), "unclaimed: {:?}", a.unclaimed);
    assert_eq!(a.extras, ["template.dds"]);
    assert!(
        a.readmes
            .contains(&"Add-On/install_instructions.txt".to_string())
    );
    assert!(a.is_clear());

    let v = vehicle(&a, 0);
    assert_eq!(
        v.source,
        VehicleSource::Pack {
            rel: "Add-On/m3car/dlc.rpf".into()
        }
    );
    assert_eq!(v.dlc_name.as_deref(), Some("m3car"));
    assert_eq!(v.models.len(), 1);
    assert_eq!(v.models[0].make_name, "MAKER");
    assert_eq!(
        v.handling_items, 2,
        "CHandlingData + CCarHandlingData, NULLs not counted"
    );
    assert_eq!(
        (v.modkit_ids.as_slice(), v.light_ids.as_slice()),
        ([1254].as_slice(), [7].as_slice())
    );
    assert_eq!(v.archives, 4, "dlc + vehicles + mods + language pack");
    assert!(v.has_name_text);
    assert!(v.large_resources.is_empty());
    assert!(
        codes(&c.infos).contains(&"audio_reused"),
        "a base-game sound is information, not a warning: {:?}",
        c.infos
    );
    assert!(!codes(&c.warnings).contains(&"audio_reused"));
    assert!(!codes(&c.warnings).contains(&"name_text_missing"));
}

#[test]
fn equally_near_variants_make_the_user_choose() {
    let t = tempfile::tempdir().expect("tmp");
    let root = t.path().join("Car");
    let pack = dlc_rpf("m3car", true);
    put(&root, "Badged/m3car/dlc.rpf", &pack);
    put(&root, "Debadged/m3car/dlc.rpf", &pack);
    let a = analyze(&root, &VehicleHandler::default());
    assert_eq!(a.claims.len(), 1);
    let q = a.claims[0].question.as_ref().expect("question");
    assert_eq!(q.code, "choose_variant");
    let ids: Vec<&str> = q.options.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["Badged/m3car", "Debadged/m3car"]);
    assert!(!a.is_clear());

    // The answer picks the other variant.
    let h = VehicleHandler::default().with_choice("dlc:m3car", "Debadged/m3car");
    let a = analyze(&root, &h);
    assert!(a.claims[0].question.is_none());
    assert_eq!(a.claims[0].files, ["Debadged/m3car/dlc.rpf"]);
    assert!(a.is_clear());

    // The question key carries the group, so a stored answer configures
    // the handlers (`handlers::with_answers`).
    assert_eq!(q.key, "variant:dlc:m3car");
    let mut answers = std::collections::BTreeMap::new();
    answers.insert(q.key.clone(), "Debadged/m3car".to_string());
    let hs = gtaforge_core::handlers::with_answers(&answers);
    let refs: Vec<&dyn gtaforge_core::engine::Handler> = hs.iter().map(AsRef::as_ref).collect();
    let tree = gtaforge_core::modtree::ModTree::from_dir("id", "m", &root).expect("tree");
    let a = gtaforge_core::engine::analyze(&refs, &tree);
    assert!(a.claims[0].question.is_none());
    assert_eq!(a.claims[0].files, ["Debadged/m3car/dlc.rpf"]);
}

#[test]
fn an_encrypted_pack_is_left_to_the_map_handler() {
    // A48: GTAForge cannot read it, so it is not a car part; the map handler
    // installs it unchanged (`tests/map_mods.rs`).
    let t = tempfile::tempdir().expect("tmp");
    let root = t.path().join("Enc");
    let mut pack = dlc_rpf("enc", true);
    pack[12..16].copy_from_slice(&0x0FEF_FFFFu32.to_le_bytes()); // NG tag
    put(&root, "enc/dlc.rpf", &pack);
    let a = analyze(&root, &VehicleHandler::default());
    assert!(a.claims.is_empty(), "{:#?}", a.claims);
}

#[test]
fn loose_car_in_lml_layout_with_warnings() {
    let t = tempfile::tempdir().expect("tmp");
    let root = t.path().join("Loose Car");
    put(&root, "loosecar/stream/loosecar.yft", &rsc(162, b"m"));
    put(&root, "loosecar/stream/loosecar.ytd", &rsc(13, b"t"));
    put(
        &root,
        "loosecar/data/vehicles.meta",
        vehicles_meta("loosecar", "loosecar").as_bytes(),
    );
    put(
        &root,
        "loosecar/data/handling.meta",
        handling_meta("loosecar").as_bytes(),
    );
    put(
        &root,
        "loosecar/data/carvariations.meta",
        b"<CVehicleModelInfoVariation/>",
    );
    let a = analyze(&root, &VehicleHandler::default());
    assert_eq!(a.claims.len(), 1, "{:#?}", a.claims);
    let c = &a.claims[0];
    assert_eq!(c.score, 85);
    assert_eq!(
        vehicle(&a, 0).source,
        VehicleSource::Loose {
            dir: "loosecar".into()
        }
    );
    assert_eq!(vehicle(&a, 0).handling_items, 2);
    let w = codes(&c.warnings);
    assert!(w.contains(&"lod_hi_missing"), "{w:?}");
    assert!(w.contains(&"name_text_missing"), "{w:?}");
    assert!(!w.contains(&"audio_reused"), "audio name equals model name");
    assert!(a.unclaimed.is_empty(), "{:?}", a.unclaimed);
}

#[test]
fn a_language_archive_that_does_not_open_is_reported() {
    for (opaque, expected) in [(true, true), (false, false)] {
        let t = tempfile::tempdir().expect("tmp");
        let root = t.path().join("Car");
        put(
            &root,
            "langcar/dlc.rpf",
            &dlc_rpf_lang("langcar", true, opaque),
        );
        let a = analyze(&root, &VehicleHandler::default());
        assert_eq!(
            codes(&a.claims[0].infos).contains(&"lang_archive_left_out"),
            expected,
            "{opaque}"
        );
    }
}

#[test]
fn engine_sound_is_info_for_base_game_and_warning_otherwise() {
    for (sound, info, warn) in [("ADDER", true, false), ("SOMEMODSOUND", false, true)] {
        let t = tempfile::tempdir().expect("tmp");
        let root = t.path().join("Car");
        put(&root, "sndcar/stream/sndcar.yft", &rsc(162, b"m"));
        put(&root, "sndcar/stream/sndcar_hi.yft", &rsc(162, b"m"));
        put(
            &root,
            "sndcar/data/vehicles.meta",
            vehicles_meta("sndcar", sound).as_bytes(),
        );
        put(
            &root,
            "sndcar/data/handling.meta",
            handling_meta("sndcar").as_bytes(),
        );
        let a = analyze(&root, &VehicleHandler::default());
        let c = &a.claims[0];
        assert_eq!(codes(&c.infos).contains(&"audio_reused"), info, "{sound}");
        assert_eq!(
            codes(&c.warnings).contains(&"audio_unknown"),
            warn,
            "{sound}"
        );
    }
}

#[test]
fn large_resources_are_flagged_for_the_a19_rule() {
    let t = tempfile::tempdir().expect("tmp");
    let root = t.path().join("HD");
    let mut big = rsc(13, b"");
    big.resize(16 << 20, 0);
    put(&root, "hdcar/stream/hdcar.ytd", &big);
    put(&root, "hdcar/stream/hdcar.yft", &rsc(162, b"m"));
    put(&root, "hdcar/stream/hdcar_hi.yft", &rsc(162, b"m"));
    put(
        &root,
        "hdcar/data/vehicles.meta",
        vehicles_meta("hdcar", "hdcar").as_bytes(),
    );
    let a = analyze(&root, &VehicleHandler::default());
    let v = vehicle(&a, 0);
    assert_eq!(v.large_resources, ["hdcar/stream/hdcar.ytd"]);
    assert!(codes(&a.claims[0].infos).contains(&"large_resource_separate"));
}

#[test]
fn broken_meta_is_a_warning_not_a_failure() {
    let t = tempfile::tempdir().expect("tmp");
    let root = t.path().join("Broken");
    put(&root, "car/car.yft", &rsc(162, b"m"));
    put(
        &root,
        "car/vehicles.meta",
        b"<CVehicleModelInfo__InitDataList><InitDatas><Item><modelName>car</modelName></Item>",
    );
    let a = analyze(&root, &VehicleHandler::default());
    assert_eq!(a.claims.len(), 1);
    let w = codes(&a.claims[0].warnings);
    assert!(
        w.contains(&"xml_broken") && w.contains(&"no_vehicle_models"),
        "{w:?}"
    );
    assert!(a.claims[0].score < engine::CONFIDENT);
}

/// A36: a layout entry named after the car itself but defined nowhere in
/// the mod (seen in a car that crashed the game a few seconds after spawn).
#[test]
fn self_named_layout_entry_that_is_not_defined_is_a_warning() {
    let t = tempfile::tempdir().expect("tmp");
    let root = t.path().join("Pal Car");
    put(&root, "palcar/stream/palcar.yft", &rsc(162, b"m"));
    put(&root, "palcar/stream/palcar_hi.yft", &rsc(162, b"m"));
    put(&root, "palcar/stream/palcar.ytd", &rsc(13, b"t"));
    put(
        &root,
        "palcar/data/vehicles.meta",
        b"<CVehicleModelInfo__InitDataList><InitDatas><Item>          <modelName>palcar</modelName><txdName>palcar</txdName><handlingId>palcar</handlingId>          <gameName>palcar</gameName><audioNameHash>BISON</audioNameHash>          <layout>LAYOUT_PALCAR</layout>          <coverBoundOffsets>palcar_COVER_OFFSET_INFO</coverBoundOffsets>          <explosionInfo>EXPLOSION_INFO_DEFAULT</explosionInfo>          <firstPersonDrivebyData><Item>STD_ISSI_FRONT_LEFT</Item></firstPersonDrivebyData>          </Item></InitDatas></CVehicleModelInfo__InitDataList>",
    );
    put(
        &root,
        "palcar/data/vehiclelayouts.meta",
        b"<CVehicleMetadataMgr><VehicleLayoutInfos><Item type=\"CVehicleLayoutInfo\">          <Name>LAYOUT_PALCAR</Name></Item></VehicleLayoutInfos>          <VehicleCoverBoundOffsetInfos><Item type=\"CVehicleCoverBoundOffsetInfo\">          <Name>DOMINATOR_COVER_OFFSET_INFO</Name></Item></VehicleCoverBoundOffsetInfos>          </CVehicleMetadataMgr>",
    );
    put(
        &root,
        "palcar/data/handling.meta",
        handling_meta("palcar").as_bytes(),
    );
    let a = analyze(&root, &VehicleHandler::default());
    assert_eq!(a.claims.len(), 1, "{:#?}", a.claims);
    let undefined: Vec<&gtaforge_core::engine::Note> = a.claims[0]
        .warnings
        .iter()
        .filter(|n| n.code == "layout_ref_undefined")
        .collect();
    assert_eq!(undefined.len(), 1, "{:?}", a.claims[0].warnings);
    assert_eq!(
        undefined[0].args,
        ["palcar", "coverBoundOffsets", "palcar_COVER_OFFSET_INFO"]
    );
}

#[test]
fn unrelated_files_stay_unclaimed() {
    let t = tempfile::tempdir().expect("tmp");
    let root = t.path().join("Script");
    put(&root, "MyScript.asi", b"MZ not really");
    put(&root, "readme.txt", b"copy to the game folder");
    let a = analyze(&root, &VehicleHandler::default());
    assert!(a.claims.is_empty());
    assert_eq!(a.unclaimed, ["MyScript.asi"]);
    assert_eq!(a.readmes, ["readme.txt"]);
}

/// Real mods on the test machine (not in the repo):
/// `GTAFORGE_TEST_MODS=<archive>;<archive> cargo test -p gtaforge-core --test vehicle_handler -- --ignored --nocapture`
#[test]
#[ignore = "needs real mods via GTAFORGE_TEST_MODS"]
fn real_mods() {
    let Ok(list) = std::env::var("GTAFORGE_TEST_MODS") else {
        return;
    };
    let t = tempfile::tempdir().expect("tmp");
    for p in list.split(';').filter(|p| !p.is_empty()) {
        let limits = IntakeLimits {
            archive: gtaforge_core::deps::archive::Limits {
                max_total_bytes: 8 << 30,
                ..Default::default()
            },
            ..IntakeLimits::default()
        };
        let t0 = std::time::Instant::now();
        let imp = import(Path::new(p), t.path(), limits).expect("import");
        let t1 = t0.elapsed();
        let tree = ModTree::from_import(&imp).expect("tree");
        let h = VehicleHandler::default();
        let a = engine::analyze(&[&h as &dyn Handler], &tree);
        println!(
            "TIME {p}: import {:.1}s, analyse {:.1}s",
            t1.as_secs_f64(),
            (t0.elapsed() - t1).as_secs_f64()
        );
        println!(
            "NAME {:?} | clean {:?} | image {:?}",
            gtaforge_core::presentation::display_name(&tree, &a),
            gtaforge_core::presentation::clean_name(&imp.source_name),
            gtaforge_core::presentation::pick_image(&tree)
        );
        for c in &a.claims {
            println!(
                "claim {} score {} files {:?}\n  evidence {:?}\n  warnings {:?}\n  question {:?} blocker {:?}\n  ignored {}",
                c.title,
                c.score,
                c.files,
                codes(&c.evidence),
                c.warnings
                    .iter()
                    .map(|w| format!("{}{:?}", w.code, w.args))
                    .collect::<Vec<_>>(),
                c.question.as_ref().map(|q| &q.code),
                c.blocker.as_ref().map(|b| &b.code),
                c.ignored.len()
            );
            if let PartDetail::Vehicle(v) = &c.detail {
                println!(
                    "  detail: dlc {:?} models {:?} handling {} kits {:?} lights {:?} archives {} text {} large {:?}",
                    v.dlc_name,
                    v.models.iter().map(|m| &m.model_name).collect::<Vec<_>>(),
                    v.handling_items,
                    v.modkit_ids,
                    v.light_ids,
                    v.archives,
                    v.has_name_text,
                    v.large_resources
                );
            }
        }
        println!(
            "unclaimed {:?}\nreadmes {:?}\nextras {:?}\nclear {}",
            a.unclaimed,
            a.readmes,
            a.extras,
            a.is_clear()
        );
    }
}
