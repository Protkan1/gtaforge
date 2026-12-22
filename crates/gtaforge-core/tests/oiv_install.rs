//! OIV install packages (M6a) into a fake game folder: new packs through
//! LML `<DlcRpf>`, replacements by game path and by name, a whole archive
//! file by file, game-root files with their data folder and `.bin`
//! companion (A34, A85), deletes set aside and put back, uninstall, and a
//! failing write. Made-up package names only.

use std::path::{Path, PathBuf};

use gtaforge_core::compat;
use gtaforge_core::db::Db;
use gtaforge_core::engine::{self, Handler, PartDetail, PartKind};
use gtaforge_core::intake::{IntakeLimits, import};
use gtaforge_core::journal::{Journal, JournalError, Op, Plan, Stage};
use gtaforge_core::mod_install::{self, BatchMod};
use gtaforge_core::modtree::ModTree;

fn put(root: &Path, rel: &str, data: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    std::fs::write(p, data).expect("write");
}

const MODS_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<ModsManager>\r\n  <Mods>\r\n  </Mods>\r\n  <LoadOrder>\r\n  </LoadOrder>\r\n</ModsManager>\r\n";

struct Env {
    _t: tempfile::TempDir,
    game: PathBuf,
    store: PathBuf,
    work: PathBuf,
    backups: PathBuf,
    downloads: PathBuf,
    db_path: PathBuf,
    db: Db,
}

fn env() -> Env {
    let t = tempfile::tempdir().expect("tmp");
    let root = t.path().to_path_buf();
    let game = root.join("game");
    put(&game, "GTA5.exe", b"MZ");
    put(&game, "lml/mods.xml", MODS_XML.as_bytes());
    // Files the package deletes; the user's own ASI loader stays.
    put(&game, "d3d11.dll", b"user d3d11");
    put(&game, "dinput8.dll", b"user loader");
    put(&game, "HeapAdjuster.asi", b"user heap");
    put(&game, "reshade-shaders/Shaders/ReShade.fxh", b"user fxh");
    Env {
        game,
        store: root.join("store"),
        work: root.join("work"),
        backups: root.join("backups"),
        downloads: root.join("downloads"),
        db: Db::open(&root.join("gf.sqlite")).expect("db"),
        db_path: root.join("gf.sqlite"),
        _t: t,
    }
}

fn rpf(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut b = gtaforge_core::rpf::Builder::new();
    for (name, data) in files {
        b.add_file(name, data.to_vec()).expect("add");
    }
    let mut out = std::io::Cursor::new(Vec::new());
    b.write(&mut out).expect("write");
    out.into_inner()
}

const ASSEMBLY: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<package version="2.1" target="Five">
<metadata><name>Fake Visuals - Part One</name></metadata>
<content>
<archive path="update\update.rpf" createIfNotExist="True" type="RPF7">
<add source="mod\clouds.xml">\common\data\clouds.xml</add>
<add source="mod\logo.bik">\x64\movies\rockstar_logos.bik</add>
<add source="mod\area_metadata.rpf">\x64\levels\gta5\_citye\area_01\area_metadata.rpf</add>
</archive>
<archive path="update\update.rpf" createIfNotExist="False" type="RPF7">
<text path="common\data\dlclist.xml" createIfNotExist="False">
<insert where="Before" line="*&lt;/Paths&gt;*" condition="Mask">		&lt;Item&gt;dlcpacks:/FAKE_one/&lt;/Item&gt;</insert>
</text>
</archive>
<archive path="x64e.rpf" createIfNotExist="True" type="RPF7">
<archive path="\levels\gta5\vehicles.rpf" createIfNotExist="True" type="RPF7">
<add source="mod\vehshare.ytd">vehshare.ytd</add>
</archive>
</archive>
<archive path="update\update2.rpf" createIfNotExist="True" type="RPF7">
<add source="mod\u2\default.fxc">\common\shaders\win32_40_final\default.fxc</add>
</archive>
<add source="mod\GTAV\GTAV.HeapAdjuster.asi">GTAV.HeapAdjuster.asi</add>
<add source="mod\FAKE_one\dlc.rpf">update\x64\dlcpacks\FAKE_one\dlc.rpf</add>
<add source="mod\GTAV\FakeVis.asi">FakeVis.asi</add>
<add source="mod\GTAV\FakeVis.bin">FakeVis.bin</add>
<add source="mod\GTAV\Lib\x.dll">FakeVis\Libraries\x.dll</add>
<add source="mod\GTAV\dinput8.dll">dinput8.dll</add>
<add source="mod\Start.bat">Start FakeVis.bat</add>
<delete>d3d11.dll</delete>
<delete>dxgi.dll</delete>
<delete>\old-shaders\</delete>
</content>
</package>"#;

fn fake_package(e: &Env) {
    let p = "Fake Visuals/files/1. Fake Visuals - PART ONE.oiv";
    put(
        &e.downloads,
        &format!("{p}/assembly.xml"),
        ASSEMBLY.as_bytes(),
    );
    put(
        &e.downloads,
        &format!("{p}/content/mod/clouds.xml"),
        b"<clouds/>",
    );
    put(
        &e.downloads,
        &format!("{p}/content/mod/area_metadata.rpf"),
        &rpf(&[("area_lights.ymap", b"RSC7 lights")]),
    );
    put(
        &e.downloads,
        &format!("{p}/content/mod/vehshare.ytd"),
        b"RSC7 tex",
    );
    put(
        &e.downloads,
        &format!("{p}/content/mod/FAKE_one/dlc.rpf"),
        &rpf(&[("setup2.xml", b"<SSetupData/>")]),
    );
    put(
        &e.downloads,
        &format!("{p}/content/mod/GTAV/FakeVis.asi"),
        b"MZ asi",
    );
    put(
        &e.downloads,
        &format!("{p}/content/mod/GTAV/FakeVis.bin"),
        b"bin",
    );
    put(
        &e.downloads,
        &format!("{p}/content/mod/GTAV/Lib/x.dll"),
        b"MZ dll",
    );
    put(
        &e.downloads,
        &format!("{p}/content/mod/GTAV/dinput8.dll"),
        b"MZ ldr",
    );
    put(
        &e.downloads,
        &format!("{p}/content/mod/Start.bat"),
        b"start",
    );
    put(
        &e.downloads,
        &format!("{p}/content/mod/logo.bik"),
        b"BIKi movie",
    );
    put(
        &e.downloads,
        &format!("{p}/content/mod/u2/default.fxc"),
        b"fxc u2",
    );
    put(
        &e.downloads,
        &format!("{p}/content/mod/GTAV/GTAV.HeapAdjuster.asi"),
        b"MZ heap 2",
    );
    // NVE-style add-ons and uninstaller: listed, not installed.
    let opt = "Fake Visuals/files/Optional Add-Ons/1. Darker/INSTALL - Darker.oiv";
    put(
        &e.downloads,
        &format!("{opt}/assembly.xml"),
        ASSEMBLY.as_bytes(),
    );
    let un = "Fake Visuals/files/Fake Uninstaller/UNINSTALL - Fake.oiv";
    put(
        &e.downloads,
        &format!("{un}/assembly.xml"),
        ASSEMBLY.as_bytes(),
    );
    // The package's own ReShade next to it (NVE's `dxgi.asi` + preset).
    put(
        &e.downloads,
        "Fake Visuals/files/ReShade Shaders/FakeVis.ini",
        b"[GENERAL]\r\nTechniques=Fake@Fake.fx\r\n",
    );
    let marker: Vec<u8> = "crosire's ReShade"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    put(
        &e.downloads,
        "Fake Visuals/files/ReShade Shaders/dxgi.asi",
        &marker,
    );
    // The package's own ReShade.ini turns an add-on off (NVE: Generic Depth).
    put(
        &e.downloads,
        "Fake Visuals/files/ReShade Shaders/ReShade.ini",
        b"[ADDON]\r\nDisabledAddons=Generic Depth\r\n",
    );
    put(
        &e.downloads,
        "Fake Visuals/files/ReShade Shaders/reshade-shaders/Shaders/Fake.fx",
        b"technique Fake {}",
    );
    put(
        &e.downloads,
        "Fake Visuals/files/ReShade Shaders/reshade-shaders/Shaders/ReShade.fxh",
        b"mod fxh",
    );
    put(
        &e.downloads,
        "Fake Visuals/files/ReShade Shaders/reshade-shaders/Textures/Fake/a.png",
        b"png",
    );
}

fn analyse(e: &Env, folder: &str) -> BatchMod {
    let imp = import(&e.downloads.join(folder), &e.store, IntakeLimits::default()).expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let hs = gtaforge_core::handlers::all();
    let refs: Vec<&dyn Handler> = hs.iter().map(AsRef::as_ref).collect();
    BatchMod {
        analysis: engine::analyze(&refs, &tree),
        tree,
        mapped: Default::default(),
    }
}

fn read(e: &Env, rel: &str) -> String {
    String::from_utf8_lossy(&std::fs::read(e.game.join(rel)).unwrap_or_default()).into_owned()
}

#[test]
fn an_oiv_package_installs_as_one_part_and_comes_out_again() {
    let e = env();
    fake_package(&e);
    let m = analyse(&e, "Fake Visuals");
    let oiv: Vec<_> = m
        .analysis
        .claims
        .iter()
        .filter(|c| c.kind == PartKind::OivPackage)
        .collect();
    assert_eq!(
        oiv.len(),
        1,
        "only the main package: {:?}",
        m.analysis.claims
    );
    assert_eq!(oiv[0].title, "Fake Visuals - Part One");
    assert!(oiv[0].blocker.is_none());
    let codes: Vec<&str> = m.analysis.infos.iter().map(|n| n.code.as_str()).collect();
    assert!(codes.contains(&"oiv_optional_listed"), "{codes:?}");
    assert!(codes.contains(&"oiv_uninstall_unused"), "{codes:?}");
    assert!(
        !codes.contains(&"oiv_package_unsupported"),
        "installable now: {codes:?}"
    );

    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");

    // The new pack: its own LML folder with `<DlcRpf>` (A39, A81); nothing
    // writes dlclist.xml.
    let pack = "lml/gtaforge_fake_one";
    assert!(e.game.join(pack).join("dlc.rpf").is_file());
    assert!(read(&e, &format!("{pack}/install.xml")).contains("<DlcRpf>dlc.rpf</DlcRpf>"));
    assert!(!e.game.join("update").exists());
    // Replacements: by game path in update.rpf, by name elsewhere, a whole
    // archive file by file (A80, A85).
    let files = "lml/gtaforge_fake_visuals_-_part_one_files";
    let ix = read(&e, &format!("{files}/install.xml"));
    let lml: Vec<String> = std::fs::read_dir(e.game.join("lml"))
        .expect("lml")
        .map(|d| d.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert!(!ix.is_empty(), "{lml:?}");
    assert!(
        ix.contains("<GamePath>update:/common/data/clouds.xml</GamePath>"),
        "{ix}"
    );
    assert!(ix.contains("<FilePath>replace/update/common/data/clouds.xml</FilePath>"));
    assert!(ix.contains("<FilePath>replace/vehshare.ytd</FilePath>"));
    assert!(ix.contains("<FilePath>replace/area_lights.ymap</FilePath>"));
    assert!(!ix.contains("area_metadata.rpf"), "never the whole archive");
    assert_eq!(
        read(&e, &format!("{files}/replace/area_lights.ymap")),
        "RSC7 lights"
    );
    // Game-root files with the data folder (A34) and the `.bin` (A85); the
    // user's ASI loader is kept; the launcher is never installed.
    assert_eq!(read(&e, "FakeVis.asi"), "MZ asi");
    assert_eq!(read(&e, "FakeVis.bin"), "bin");
    assert_eq!(read(&e, "FakeVis/Libraries/x.dll"), "MZ dll");
    assert_eq!(read(&e, "dinput8.dll"), "user loader");
    assert!(!e.game.join("Start FakeVis.bat").exists());
    // Deletes: set aside (d3d11.dll was there), missing ones skipped.
    assert!(!e.game.join("d3d11.dll").exists());

    let id = mod_install::installed(&e.db)
        .expect("list")
        .into_iter()
        .find(|x| x.name == "Fake Visuals")
        .expect("installed")
        .id;
    let journal = Journal::new(&e.db, &e.backups);
    let u = mod_install::prepare_uninstall_many(
        &e.db,
        &e.game,
        &e.work,
        &e.backups,
        std::slice::from_ref(&id),
        &|_, _| {},
    )
    .expect("prepare uninstall");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, u).expect("uninstall");
    assert_eq!(read(&e, "d3d11.dll"), "user d3d11", "put back");
    assert_eq!(read(&e, "dinput8.dll"), "user loader");
    for gone in ["FakeVis.asi", "FakeVis.bin", "FakeVis", pack, files] {
        assert!(!e.game.join(gone).exists(), "{gone} left behind");
    }
}

#[test]
fn a_failing_oiv_install_changes_nothing() {
    let e = env();
    fake_package(&e);
    let m = analyse(&e, "Fake Visuals");
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    let last = p.plan.ops.len() - 1;
    let fault = move |i: usize, s: Stage| {
        if i == last && s == Stage::AfterStep {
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
    assert_eq!(read(&e, "d3d11.dll"), "user d3d11");
    assert!(!e.game.join("FakeVis.asi").exists());
    assert!(!e.game.join("FakeVis.bin").exists());
    assert!(!e.game.join("lml/gtaforge_fake_one").exists());
    assert!(mod_install::installed(&e.db).expect("list").is_empty());
}

#[test]
fn the_preset_comes_with_its_shaders_and_the_reshade_build_stays_out() {
    let e = env();
    fake_package(&e);
    let m = analyse(&e, "Fake Visuals");
    let preset = m
        .analysis
        .claims
        .iter()
        .find(|c| c.kind == PartKind::ReShadePreset)
        .expect("preset");
    assert!(preset.blocker.is_none(), "A91: {:?}", preset.blocker);
    // When something takes NVE's own ReShade build, it is held back on
    // purpose (A90); here the fake DLL is no PE, so nothing claims it.
    for c in &m.analysis.claims {
        if c.files.iter().any(|f| f.ends_with("dxgi.asi")) && c.kind != PartKind::ReShadePreset {
            assert_eq!(
                c.blocker.as_ref().map(|b| b.code.as_str()),
                Some("oiv_reshade_build")
            );
        }
    }
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    assert_eq!(
        read(&e, "FakeVis.ini"),
        "[GENERAL]\r\nTechniques=Fake@Fake.fx\r\n"
    );
    assert_eq!(
        read(&e, "reshade-shaders/Shaders/Fake.fx"),
        "technique Fake {}"
    );
    assert_eq!(read(&e, "reshade-shaders/Textures/Fake/a.png"), "png");
    assert_eq!(
        read(&e, "reshade-shaders/Shaders/ReShade.fxh"),
        "user fxh",
        "the user's shader stays"
    );
    assert!(!e.game.join("dxgi.asi").exists());
}

#[test]
fn movies_update2_and_a_second_heap_adjuster() {
    let e = env();
    fake_package(&e);
    let m = analyse(&e, "Fake Visuals");
    let oiv = m
        .analysis
        .claims
        .iter()
        .find(|c| c.kind == PartKind::OivPackage)
        .expect("oiv");
    let codes: Vec<&str> = oiv.warnings.iter().map(|n| n.code.as_str()).collect();
    assert!(codes.contains(&"oiv_movie_left_out"), "{codes:?}");
    assert!(codes.contains(&"oiv_shaders_warning"), "{codes:?}");
    let shaders = match &oiv.detail {
        gtaforge_core::engine::PartDetail::Oiv(p) => p.shaders.clone().expect("shaders"),
        _ => panic!("oiv detail"),
    };
    assert!(!shaders.on && !shaders.known_works);
    let infos: Vec<&str> = oiv.infos.iter().map(|n| n.code.as_str()).collect();
    assert!(infos.contains(&"oiv_heavy_graphics"), "{infos:?}");
    let mut batch = vec![m];
    gtaforge_core::handlers::oiv::annotate(&e.game, &mut batch);
    let oiv = batch[0]
        .analysis
        .claims
        .iter()
        .find(|c| c.kind == PartKind::OivPackage)
        .expect("oiv");
    let kept = oiv
        .infos
        .iter()
        .find(|n| n.code == "oiv_tool_kept")
        .expect("A90 note");
    assert_eq!(kept.args, ["HeapAdjuster.asi", "GTAV.HeapAdjuster.asi"]);
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    let files = "lml/gtaforge_fake_visuals_-_part_one_files";
    let ix = read(&e, &format!("{files}/install.xml"));
    // Shaders of an untested package: written, switched off.
    assert!(!ix.contains("default.fxc"), "{ix}");
    assert!(
        e.game
            .join(format!(
                "{files}/replace/update2/common/shaders/win32_40_final/default.fxc"
            ))
            .is_file()
    );
    assert!(!ix.contains("rockstar_logos"), "A89: movie left out: {ix}");
    assert!(!e.game.join("GTAV.HeapAdjuster.asi").exists(), "A90");
    assert_eq!(read(&e, "HeapAdjuster.asi"), "user heap");
}

/// A92: the package's own ReShade build replaces the user's only when
/// chosen, and the user's comes back when the package goes.
#[test]
fn the_package_s_reshade_build_replaces_the_user_s_only_when_chosen() {
    let e = env();
    fake_package(&e);
    let marker: Vec<u8> = "crosire's ReShade"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let mut user = marker.clone();
    user.extend_from_slice(b" user 6.8");
    put(&e.game, "ReShade.asi", &user);
    put(
        &e.game,
        "ReShade.ini",
        b"[ADDON]\r\nDisabledAddons=\r\n\r\n[GENERAL]\r\nPresetPath=.\\Mine.ini\r\n",
    );
    put(&e.game, "Mine.ini", b"[GENERAL]\r\n");
    let ini = |e: &Env, key: &str, section: &str| {
        gtaforge_core::reshade::ini_get(&read(e, "ReShade.ini"), section, key).unwrap_or_default()
    };
    let imp = import(
        &e.downloads.join("Fake Visuals"),
        &e.store,
        IntakeLimits::default(),
    )
    .expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let dir = tree
        .oiv_dirs()
        .into_iter()
        .find(|d| d.contains("PART ONE"))
        .expect("dir");
    // Not chosen: offered, the user's ReShade stays.
    let plain = engine::analyze(
        &gtaforge_core::handlers::all()
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<&dyn Handler>>(),
        &tree,
    );
    let offered = plain
        .claims
        .iter()
        .find_map(|c| match &c.detail {
            gtaforge_core::engine::PartDetail::Oiv(p) => p.reshade_build.clone(),
            _ => None,
        })
        .expect("offered");
    assert!(!offered.used);
    assert!(offered.source.ends_with("dxgi.asi"));

    let mut answers = std::collections::BTreeMap::new();
    answers.insert(
        format!(
            "{}{}",
            gtaforge_core::answers::VARIANT,
            gtaforge_core::oiv::reshade_build_key(&dir)
        ),
        "use".to_string(),
    );
    let hs = gtaforge_core::handlers::with_answers(&answers);
    let refs: Vec<&dyn Handler> = hs.iter().map(AsRef::as_ref).collect();
    let m = BatchMod {
        analysis: engine::analyze(&refs, &tree),
        tree,
        mapped: Default::default(),
    };
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    // Under its own name, so the ASI loader loads it before the package's
    // add-on; the user's ReShade is set aside.
    assert_eq!(
        std::fs::read(e.game.join("dxgi.asi")).expect("build"),
        marker,
        "the package's build is in"
    );
    assert!(!e.game.join("ReShade.asi").exists(), "no second ReShade");
    // The preset and the build both change ReShade.ini in one install: both
    // changes are in it (T3+T4: the preset step undid Generic Depth off).
    assert_eq!(ini(&e, "DisabledAddons", "ADDON"), "Generic Depth");
    assert_eq!(ini(&e, "PresetPath", "GENERAL"), ".\\FakeVis.ini");

    // Old backups are cleaned first: what removal needs must stay (38).
    clean_backups(&e.db, &e.backups);
    let id = mod_install::installed(&e.db)
        .expect("list")
        .into_iter()
        .find(|x| x.name == "Fake Visuals")
        .expect("installed")
        .id;
    let u = mod_install::prepare_uninstall_many(
        &e.db,
        &e.game,
        &e.work,
        &e.backups,
        std::slice::from_ref(&id),
        &|_, _| {},
    )
    .expect("prepare uninstall");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, u).expect("uninstall");
    assert_eq!(
        std::fs::read(e.game.join("ReShade.asi")).expect("asi"),
        user,
        "the user's ReShade is back"
    );
    assert!(!e.game.join("dxgi.asi").exists());
    assert_eq!(ini(&e, "DisabledAddons", "ADDON"), "");
    assert_eq!(ini(&e, "PresetPath", "GENERAL"), ".\\Mine.ini");
}

fn install_plain(e: &Env) -> String {
    let m = analyse(e, "Fake Visuals");
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    mod_install::installed(&e.db)
        .expect("list")
        .into_iter()
        .find(|x| x.name == "Fake Visuals")
        .expect("installed")
        .id
}

/// "Eski yedekleri temizle" as the user would run it; how many files went.
fn clean_backups(db: &Db, backups: &Path) -> u64 {
    use gtaforge_core::backup_cleanup as bc;
    let p = bc::plan(db, backups).expect("clean-up plan");
    bc::run(db, backups, p.files, p.bytes)
        .expect("clean-up")
        .files
}

fn switch(e: &Env, id: &str, on: bool) {
    clean_backups(&e.db, &e.backups);
    let journal = Journal::new(&e.db, &e.backups);
    let p = mod_install::prepare_reshade_build(&e.db, &e.game, &e.work, &e.backups, id, on)
        .expect("prepare switch")
        .expect("a change");
    mod_install::commit_reshade_build(&e.db, |plan| journal.apply(&e.game, plan), p)
        .expect("switch");
}

fn uninstall(e: &Env, id: &str) {
    clean_backups(&e.db, &e.backups);
    let journal = Journal::new(&e.db, &e.backups);
    let u = mod_install::prepare_uninstall_many(
        &e.db,
        &e.game,
        &e.work,
        &e.backups,
        &[id.to_string()],
        &|_, _| {},
    )
    .expect("prepare uninstall");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, u).expect("uninstall");
}

fn user_reshade(e: &Env) -> Vec<u8> {
    let mut user: Vec<u8> = "crosire's ReShade"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    user.extend_from_slice(b" user 6.8");
    put(&e.game, "ReShade.asi", &user);
    user
}

/// A92: the choice is switched in the Garage, both ways, without a
/// re-install; removal afterwards leaves the user's ReShade.
#[test]
fn the_reshade_build_is_switched_after_install() {
    let e = env();
    fake_package(&e);
    let user = user_reshade(&e);
    let user_ini = "[ADDON]\r\nDisabledAddons=\r\n\r\n[GENERAL]\r\nPresetPath=.\\Mine.ini\r\n";
    put(&e.game, "ReShade.ini", user_ini.as_bytes());
    let disabled = |e: &Env| {
        gtaforge_core::reshade::ini_get(&read(e, "ReShade.ini"), "ADDON", "DisabledAddons")
            .unwrap_or_default()
    };
    let id = install_plain(&e);
    assert_eq!(
        mod_install::reshade_build_choice(&e.db, &id).expect("choice"),
        Some(false)
    );
    assert!(
        mod_install::prepare_reshade_build(&e.db, &e.game, &e.work, &e.backups, &id, false)
            .expect("same")
            .is_none(),
        "already the user's"
    );

    let preset_before = gtaforge_core::reshade::preset_path(&read(&e, "ReShade.ini"));
    switch(&e, &id, true);
    assert_eq!(
        mod_install::reshade_build_choice(&e.db, &id).expect("choice"),
        Some(true)
    );
    assert!(e.game.join("dxgi.asi").is_file());
    assert!(!e.game.join("ReShade.asi").exists());
    assert_eq!(disabled(&e), "Generic Depth", "as the package's ini wants");
    assert_eq!(
        gtaforge_core::reshade::preset_path(&read(&e, "ReShade.ini")),
        preset_before,
        "the rest of the ini stays"
    );

    switch(&e, &id, false);
    assert_eq!(
        mod_install::reshade_build_choice(&e.db, &id).expect("choice"),
        Some(false)
    );
    assert!(!e.game.join("dxgi.asi").exists());
    assert_eq!(
        std::fs::read(e.game.join("ReShade.asi")).expect("asi"),
        user
    );
    assert_eq!(disabled(&e), "", "the user's value is back");

    switch(&e, &id, true);
    assert_eq!(disabled(&e), "Generic Depth");
    uninstall(&e, &id);
    assert!(!e.game.join("dxgi.asi").exists());
    assert_eq!(
        std::fs::read(e.game.join("ReShade.asi")).expect("asi"),
        user
    );
    assert_eq!(disabled(&e), "", "removal puts the user's value back");
}

/// An install from before the build kept its name (the build written over
/// `ReShade.asi`) is put right by switching it on.
#[test]
fn an_older_build_in_place_of_reshade_asi_is_put_right() {
    let e = env();
    fake_package(&e);
    let user = user_reshade(&e);
    let id = install_plain(&e);
    // The older form: the build over ReShade.asi, the user's file backed up.
    let sha = gtaforge_core::hash::sha256_file(&e.game.join("ReShade.asi")).expect("sha");
    std::fs::create_dir_all(&e.backups).expect("dir");
    std::fs::write(e.backups.join(&sha), &user).expect("backup");
    let build = std::fs::read(
        e.downloads
            .join("Fake Visuals/files/ReShade Shaders/dxgi.asi"),
    )
    .expect("build");
    std::fs::write(e.game.join("ReShade.asi"), &build).expect("older");
    let conn = rusqlite::Connection::open(&e.db_path).expect("db");
    let (files, replaced): (String, String) = conn
        .query_row(
            "SELECT files_json, replaced_json FROM installed_part WHERE mod_id = ?1 AND kind = 'oivPackage'",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .expect("row");
    let mut files: Vec<String> = serde_json::from_str(&files).expect("files");
    let mut replaced: Vec<(String, String)> = serde_json::from_str(&replaced).expect("replaced");
    files.push("ReShade.asi".into());
    replaced.push(("ReShade.asi".into(), sha));
    conn.execute(
        "UPDATE installed_part SET files_json = ?2, replaced_json = ?3, renames_json = '[]' WHERE mod_id = ?1 AND kind = 'oivPackage'",
        rusqlite::params![
            id,
            serde_json::to_string(&files).expect("j"),
            serde_json::to_string(&replaced).expect("j")
        ],
    )
    .expect("older row");
    drop(conn);

    assert_eq!(
        mod_install::reshade_build_choice(&e.db, &id).expect("choice"),
        Some(false)
    );
    switch(&e, &id, true);
    assert_eq!(
        std::fs::read(e.game.join("dxgi.asi")).expect("build"),
        build
    );
    assert!(!e.game.join("ReShade.asi").exists());
    uninstall(&e, &id);
    assert_eq!(
        std::fs::read(e.game.join("ReShade.asi")).expect("asi"),
        user
    );
    assert!(!e.game.join("dxgi.asi").exists());
}

#[test]
fn a_ticked_movie_is_installed() {
    let e = env();
    fake_package(&e);
    let imp = import(
        &e.downloads.join("Fake Visuals"),
        &e.store,
        IntakeLimits::default(),
    )
    .expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let dir = tree
        .oiv_dirs()
        .into_iter()
        .find(|d| d.contains("PART ONE"))
        .expect("dir");
    let mut answers = std::collections::BTreeMap::new();
    answers.insert(
        format!(
            "{}{}",
            gtaforge_core::answers::VARIANT,
            gtaforge_core::oiv::movies_key(&dir)
        ),
        "install".to_string(),
    );
    let hs = gtaforge_core::handlers::with_answers(&answers);
    let refs: Vec<&dyn Handler> = hs.iter().map(AsRef::as_ref).collect();
    let analysis = engine::analyze(&refs, &tree);
    let oiv = analysis
        .claims
        .iter()
        .find(|c| c.kind == PartKind::OivPackage)
        .expect("oiv");
    assert!(oiv.warnings.iter().any(|n| n.code == "oiv_movie_installed"));
    let m = BatchMod {
        analysis,
        tree,
        mapped: Default::default(),
    };
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    let ix = read(&e, "lml/gtaforge_fake_visuals_-_part_one_files/install.xml");
    assert!(ix.contains("<GamePath>update:/x64/movies/rockstar_logos.bik</GamePath>"));
}

/// Shaders installed switched off are switched on and off in the Garage;
/// an uninstall leaves nothing behind.
#[test]
fn shaders_installed_off_are_switched_in_the_garage() {
    let e = env();
    fake_package(&e);
    let id = install_plain(&e);
    let journal = Journal::new(&e.db, &e.backups);
    let groups = mod_install::oiv_file_groups(&e.db, &e.game, &id).expect("groups");
    let g = groups
        .iter()
        .find(|g| g.key == "shaders")
        .expect("shader group")
        .clone();
    assert!(!g.on, "{groups:?}");
    let xml = format!("lml/{}/install.xml", g.folder);
    let set = |on: bool| {
        let p = mod_install::prepare_oiv_files(
            &e.db, &e.game, &e.work, &id, g.part, &g.folder, &g.key, on,
        )
        .expect("prepare")
        .expect("a change");
        mod_install::commit_oiv_files(&e.db, |plan| journal.apply(&e.game, plan), p)
            .expect("commit");
    };
    set(true);
    assert!(
        read(&e, &xml)
            .contains("<GamePath>update2:/common/shaders/win32_40_final/default.fxc</GamePath>")
    );
    set(false);
    assert!(!read(&e, &xml).contains("default.fxc"));
    uninstall(&e, &id);
    assert!(!e.game.join("lml").join(&g.folder).exists());
}

/// A ticked shader box installs them switched on.
#[test]
fn ticked_shaders_install_on() {
    let e = env();
    fake_package(&e);
    let imp = import(
        &e.downloads.join("Fake Visuals"),
        &e.store,
        IntakeLimits::default(),
    )
    .expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let dir = tree
        .oiv_dirs()
        .into_iter()
        .find(|d| d.contains("PART ONE"))
        .expect("dir");
    let mut answers = std::collections::BTreeMap::new();
    answers.insert(
        format!(
            "{}{}",
            gtaforge_core::answers::VARIANT,
            gtaforge_core::oiv::shaders_key(&dir)
        ),
        "install".to_string(),
    );
    let hs = gtaforge_core::handlers::with_answers(&answers);
    let refs: Vec<&dyn Handler> = hs.iter().map(AsRef::as_ref).collect();
    let analysis = engine::analyze(&refs, &tree);
    let m = BatchMod {
        analysis,
        tree,
        mapped: Default::default(),
    };
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    let ix = read(&e, "lml/gtaforge_fake_visuals_-_part_one_files/install.xml");
    assert!(ix.contains("<GamePath>update2:/common/shaders/win32_40_final/default.fxc</GamePath>"));
}

/// A85: a root `.bin` alone (no `.asi` of its name) is still refused.
#[test]
fn a_root_bin_without_its_asi_is_refused() {
    let e = env();
    let src = e.work.join("x.bin");
    put(&e.work, "x.bin", b"bin");
    let journal = Journal::new(&e.db, &e.backups);
    let plan = gtaforge_core::journal::Plan {
        kind: "test".into(),
        label: "bin".into(),
        ops: vec![gtaforge_core::journal::Op::Put {
            rel: "Other.bin".into(),
            source: src,
            expected_replace: false,
        }],
        data_folders: Vec::new(),
    };
    assert!(journal.apply(&e.game, &plan).is_err());
}

const SETTINGS: &str = "<?xml version=\"1.0\"?>\r\n<Settings>\r\n  <graphics>\r\n    <ReflectionMSAA value=\"4\" />\r\n    <MSAA value=\"4\" />\r\n    <VSync value=\"1\" />\r\n  </graphics>\r\n</Settings>\r\n";

fn settings(e: &Env) -> PathBuf {
    e.game
        .parent()
        .expect("root")
        .join("Documents/Rockstar Games/GTA V")
}

fn sync(e: &Env) -> gtaforge_core::game_settings::Synced {
    let journal = Journal::new(&e.db, &e.backups);
    gtaforge_core::game_settings::sync(
        &e.db,
        &settings(e),
        &e.work.join("settings"),
        |dir, plan| journal.apply(dir, plan),
    )
    .expect("sync")
}

fn msaa_now(e: &Env) -> (String, String) {
    let t = std::fs::read_to_string(settings(e).join("settings.xml")).expect("settings");
    gtaforge_core::game_settings::msaa(&t).expect("values")
}

fn package_asking_for_msaa_off(e: &Env) {
    fake_package(e);
    put(
        &e.downloads,
        "Fake Visuals/files/README - Install Guide.html",
        b"<ul><li>New clouds. Players <b>must disable</b> in-game MSAA to use them.</li></ul>",
    );
    put(&settings(e), "settings.xml", SETTINGS.as_bytes());
}

/// A94: MSAA goes off with the mod (journaled, values remembered) and comes
/// back when the mod is removed.
#[test]
fn msaa_is_turned_off_for_a_mod_that_asks_and_comes_back_with_it() {
    use gtaforge_core::game_settings::Synced;
    let e = env();
    package_asking_for_msaa_off(&e);
    let m = analyse(&e, "Fake Visuals");
    let oiv = m
        .analysis
        .claims
        .iter()
        .find(|c| c.kind == PartKind::OivPackage)
        .expect("package");
    let PartDetail::Oiv(p) = &oiv.detail else {
        panic!("detail")
    };
    let asked = p.msaa_off.as_ref().expect("asked");
    assert!(asked.turn_off, "on by default");
    assert!(asked.document.ends_with("README - Install Guide.html"));

    let id = install_plain(&e);
    assert_eq!(
        mod_install::msaa_choice(&e.db, &id).expect("choice"),
        Some(true)
    );
    assert_eq!(sync(&e), Synced::TurnedOff(("4".into(), "4".into())));
    assert_eq!(msaa_now(&e), ("0".into(), "0".into()));
    let text = std::fs::read_to_string(settings(&e).join("settings.xml")).expect("settings");
    assert!(
        text.contains("<VSync value=\"1\" />"),
        "nothing else changes"
    );
    assert_eq!(sync(&e), Synced::Same, "already off");

    // The Garage switch: keep MSAA, then off again.
    assert!(mod_install::set_msaa_choice(&e.db, &id, false).expect("set"));
    assert_eq!(sync(&e), Synced::PutBack(("4".into(), "4".into())));
    assert_eq!(msaa_now(&e), ("4".into(), "4".into()));
    assert!(mod_install::set_msaa_choice(&e.db, &id, true).expect("set"));
    assert_eq!(sync(&e), Synced::TurnedOff(("4".into(), "4".into())));

    // Removal (Geri Al) puts the values back.
    uninstall(&e, &id);
    assert_eq!(sync(&e), Synced::PutBack(("4".into(), "4".into())));
    assert_eq!(
        std::fs::read_to_string(settings(&e).join("settings.xml")).expect("s"),
        SETTINGS
    );
}

#[test]
fn msaa_the_user_set_again_is_left_alone() {
    use gtaforge_core::game_settings::Synced;
    let e = env();
    package_asking_for_msaa_off(&e);
    let id = install_plain(&e);
    assert!(matches!(sync(&e), Synced::TurnedOff(_)));
    put(
        &settings(&e),
        "settings.xml",
        SETTINGS.replace("value=\"4\"", "value=\"2\"").as_bytes(),
    );
    uninstall(&e, &id);
    assert_eq!(sync(&e), Synced::LeftAsUserSet);
    assert_eq!(msaa_now(&e), ("2".into(), "2".into()));
    assert_eq!(sync(&e), Synced::Same, "forgotten");
}

#[test]
fn a_mod_left_unticked_keeps_msaa() {
    use gtaforge_core::game_settings::Synced;
    let e = env();
    package_asking_for_msaa_off(&e);
    let mut m = analyse(&e, "Fake Visuals");
    for c in &mut m.analysis.claims {
        if let PartDetail::Oiv(p) = &mut c.detail
            && let Some(x) = &mut p.msaa_off
        {
            x.turn_off = false;
        }
    }
    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    assert_eq!(sync(&e), Synced::Same);
    assert_eq!(msaa_now(&e), ("4".into(), "4".into()));
}

#[test]
fn a_settings_transaction_may_only_replace_settings_xml() {
    let e = env();
    put(&settings(&e), "settings.xml", SETTINGS.as_bytes());
    put(&settings(&e), "other.xml", b"<x/>");
    put(&e.work, "src.xml", b"<y/>");
    let journal = Journal::new(&e.db, &e.backups);
    let plan = |rel: &str, replace: bool| Plan {
        kind: gtaforge_core::game_settings::KIND.into(),
        label: "t".into(),
        ops: vec![Op::Put {
            rel: rel.into(),
            source: e.work.join("src.xml"),
            expected_replace: replace,
        }],
        data_folders: Vec::new(),
    };
    for (rel, replace) in [
        ("other.xml", true),
        ("new.xml", true),
        ("settings.xml", false),
    ] {
        assert!(
            journal.apply(&settings(&e), &plan(rel, replace)).is_err(),
            "{rel}"
        );
    }
    let tx = journal
        .apply(&settings(&e), &plan("settings.xml", true))
        .expect("settings.xml");
    assert_eq!(
        std::fs::read(settings(&e).join("settings.xml")).expect("s"),
        b"<y/>"
    );
    journal.revert(&tx, false).expect("revert");
    assert_eq!(
        std::fs::read_to_string(settings(&e).join("settings.xml")).expect("s"),
        SETTINGS
    );
}

/// A package installed before A94 is read once from its stored copy: it
/// shows the choice as "keep", and switching it on turns MSAA off.
#[test]
fn a_package_installed_before_msaa_choices_is_adopted() {
    use gtaforge_core::game_settings::Synced;
    let e = env();
    package_asking_for_msaa_off(&e);
    let id = install_plain(&e);
    // Simulate the older record: no MSAA change on the part.
    let conn = rusqlite::Connection::open(&e.db_path).expect("db");
    conn.execute(
        "UPDATE installed_part SET renames_json = '[]' WHERE mod_id = ?1",
        [&id],
    )
    .expect("old record");
    drop(conn);
    assert_eq!(
        mod_install::msaa_choice(&e.db, &id).expect("choice"),
        Some(false)
    );
    assert_eq!(sync(&e), Synced::Same);
    assert!(mod_install::set_msaa_choice(&e.db, &id, true).expect("set"));
    assert_eq!(sync(&e), Synced::TurnedOff(("4".into(), "4".into())));
}

/// A95: a package whose game-root program names `settings.xml` gets a copy
/// of the file at install; the fields it names come back when it goes, the
/// user's other changes stay.
#[test]
fn settings_a_mod_changes_itself_come_back_when_it_goes() {
    let e = env();
    fake_package(&e);
    put(
        &e.downloads,
        "Fake Visuals/files/1. Fake Visuals - PART ONE.oiv/content/mod/GTAV/FakeVis.asi",
        b"MZ asi read from settings.xml <SamplingMode value=\"",
    );
    let xml = SETTINGS.replace(
        "<VSync value=\"1\" />",
        "<VSync value=\"1\" />\r\n    <SamplingMode value=\"0\" />",
    );
    put(&settings(&e), "settings.xml", xml.as_bytes());
    let m = analyse(&e, "Fake Visuals");
    let oiv = m
        .analysis
        .claims
        .iter()
        .find(|c| c.kind == PartKind::OivPackage)
        .expect("package");
    assert!(
        oiv.infos
            .iter()
            .any(|n| n.code == "oiv_changes_game_settings")
    );
    let id = install_plain(&e);
    sync(&e);
    // The mod changes Frame Scaling in the game; the user changes VSync.
    let path = settings(&e).join("settings.xml");
    let played = xml
        .replace("<SamplingMode value=\"0\"", "<SamplingMode value=\"2\"")
        .replace("<VSync value=\"1\"", "<VSync value=\"0\"");
    put(&settings(&e), "settings.xml", played.as_bytes());
    sync(&e);
    assert_eq!(
        std::fs::read_to_string(&path).expect("s"),
        played,
        "nothing while installed"
    );
    uninstall(&e, &id);
    sync(&e);
    let after = std::fs::read_to_string(&path).expect("s");
    assert!(
        after.contains("<SamplingMode value=\"0\""),
        "the mod's field is back"
    );
    assert!(
        after.contains("<VSync value=\"0\""),
        "the user's change stays"
    );
    assert_eq!(sync(&e), gtaforge_core::game_settings::Synced::Same);
    assert_eq!(
        std::fs::read_to_string(&path).expect("s"),
        after,
        "once only"
    );
}

const ADDON_CLOUDS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<package version="2.0" target="Five"><metadata><name>Brighter Clouds</name></metadata>
<content><archive path="update\update.rpf" createIfNotExist="True" type="RPF7">
<add source="mod\clouds.xml">\common\data\clouds.xml</add>
</archive></content></package>"#;

fn trash_assembly(name: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package version="2.0" target="Five"><metadata><name>{name}</name></metadata>
<content><archive path="x64h.rpf" createIfNotExist="True" type="RPF7">
<archive path="\levels\gta5\props\roadside\v_rubbish.rpf" createIfNotExist="True" type="RPF7">
<add source="mod\v_rubbish.ytyp">v_rubbish.ytyp</add>
</archive></archive></content></package>"#
    )
}

/// The fake package with three optional add-ons: one that changes a file
/// the package changes too, and two variants of one group.
fn package_with_addons(e: &Env) {
    fake_package(e);
    let base = "Fake Visuals/files/Optional Add-Ons";
    let clouds = format!("{base}/1. Brighter Clouds/INSTALL - Brighter Clouds.oiv");
    put(
        &e.downloads,
        &format!("{clouds}/assembly.xml"),
        ADDON_CLOUDS.as_bytes(),
    );
    put(
        &e.downloads,
        &format!("{clouds}/content/mod/clouds.xml"),
        b"<clouds bright/>",
    );
    put(
        &e.downloads,
        &format!("{base}/1. Brighter Clouds/UNINSTALL - Brighter Clouds.oiv/assembly.xml"),
        ADDON_CLOUDS.as_bytes(),
    );
    for (v, body) in [("More Trash", "RSC7 more"), ("No Trash", "RSC7 none")] {
        let d = format!("{base}/2. Trash Modifier/{v}/INSTALL - {v}.oiv");
        put(
            &e.downloads,
            &format!("{d}/assembly.xml"),
            trash_assembly(v).as_bytes(),
        );
        put(
            &e.downloads,
            &format!("{d}/content/mod/v_rubbish.ytyp"),
            body.as_bytes(),
        );
    }
}

fn tick(m: &mut BatchMod, titles: &[&str]) {
    for c in &mut m.analysis.claims {
        if let PartDetail::Oiv(p) = &mut c.detail {
            for a in &mut p.addons {
                a.selected = titles.contains(&a.title.as_str());
            }
        }
    }
}

fn addon_switch(e: &Env, id: &str, title: &str, on: bool) {
    let dir = mod_install::installed_addons(&e.db, id)
        .expect("addons")
        .into_iter()
        .find(|a| a.title == title)
        .expect("addon")
        .dir;
    let journal = Journal::new(&e.db, &e.backups);
    let p = mod_install::prepare_oiv_addon(
        &e.db,
        &e.game,
        &e.work.join(format!("addon-{title}-{on}")),
        &e.backups,
        id,
        &dir,
        on,
    )
    .expect("prepare")
    .expect("a change");
    mod_install::commit_oiv_addon(&e.db, |plan| journal.apply(&e.game, plan), p).expect("commit");
}

fn rubbish(e: &Env) -> Option<String> {
    let lml = e.game.join("lml");
    for d in std::fs::read_dir(&lml).ok()?.flatten() {
        let p = d.path().join("replace").join("v_rubbish.ytyp");
        if p.is_file() {
            return Some(std::fs::read_to_string(p).expect("ytyp"));
        }
    }
    None
}

#[test]
fn optional_addons_are_offered_installed_switched_and_removed() {
    let e = env();
    package_with_addons(&e);
    let mut m = analyse(&e, "Fake Visuals");
    let main = m
        .analysis
        .claims
        .iter()
        .find(|c| c.kind == PartKind::OivPackage)
        .expect("package");
    let PartDetail::Oiv(p) = &main.detail else {
        panic!("detail")
    };
    let titles: Vec<&str> = p.addons.iter().map(|a| a.title.as_str()).collect();
    assert_eq!(
        titles,
        ["Brighter Clouds", "Darker", "More Trash", "No Trash"],
        "no uninstallers"
    );
    assert!(p.addons.iter().all(|a| !a.selected && a.blocked.is_none()));
    let more = &p.addons[2];
    assert_eq!(more.slug, "more_trash");
    assert_eq!(
        more.conflicts,
        [p.addons[3].dir.clone()],
        "variants of one group"
    );
    assert!(p.addons[0].conflicts.is_empty());

    tick(&mut m, &["Brighter Clouds", "More Trash"]);
    let journal = Journal::new(&e.db, &e.backups);
    let prep =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, prep).expect("commit");
    let id = mod_install::installed(&e.db).expect("list")[0].id.clone();
    let on: Vec<String> = mod_install::installed_addons(&e.db, &id)
        .expect("addons")
        .into_iter()
        .filter(|a| a.selected)
        .map(|a| a.title)
        .collect();
    assert_eq!(on, ["Brighter Clouds", "More Trash"]);
    assert_eq!(rubbish(&e).as_deref(), Some("RSC7 more"));
    // The add-ons come after the package in LML's load order: they win
    // `clouds.xml`, which both change.
    let order = gtaforge_core::lml::load_order(&read(&e, "lml/mods.xml"));
    let last_two: Vec<&str> = order.iter().rev().take(2).map(String::as_str).collect();
    assert!(
        last_two.iter().any(|f| f.contains("brighter_clouds")),
        "{order:?}"
    );
    assert!(
        last_two.iter().any(|f| f.contains("more_trash")),
        "{order:?}"
    );

    // Garage: the other variant replaces the first one.
    addon_switch(&e, &id, "No Trash", true);
    assert_eq!(rubbish(&e).as_deref(), Some("RSC7 none"));
    let on: Vec<String> = mod_install::installed_addons(&e.db, &id)
        .expect("addons")
        .into_iter()
        .filter(|a| a.selected)
        .map(|a| a.title)
        .collect();
    assert_eq!(on, ["Brighter Clouds", "No Trash"]);
    // Off again: its folder and its load-order line go.
    addon_switch(&e, &id, "No Trash", false);
    assert_eq!(rubbish(&e), None);
    let order = gtaforge_core::lml::load_order(&read(&e, "lml/mods.xml"));
    assert!(!order.iter().any(|f| f.contains("trash")), "{order:?}");

    uninstall(&e, &id);
    let left: Vec<String> = std::fs::read_dir(e.game.join("lml"))
        .expect("lml")
        .flatten()
        .map(|d| d.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("gtaforge_"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Every file below `root`, with its bytes.
fn files_of(root: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for d in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = d.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                let rel = p
                    .strip_prefix(root)
                    .expect("below")
                    .to_string_lossy()
                    .into_owned();
                out.insert(rel, std::fs::read(&p).expect("read"));
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// A Garage add-on switch that fails half-way changes neither the game
/// folder nor the installed add-ons, both ways.
#[test]
fn a_failing_addon_switch_changes_nothing() {
    let e = env();
    package_with_addons(&e);
    let mut m = analyse(&e, "Fake Visuals");
    tick(&mut m, &["More Trash"]);
    let journal = Journal::new(&e.db, &e.backups);
    let prep =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, prep).expect("commit");
    let id = mod_install::installed(&e.db).expect("list")[0].id.clone();
    let ticked = |e: &Env| -> Vec<String> {
        mod_install::installed_addons(&e.db, &id)
            .expect("addons")
            .into_iter()
            .filter(|a| a.selected)
            .map(|a| a.title)
            .collect()
    };
    let dir = |title: &str| {
        mod_install::installed_addons(&e.db, &id)
            .expect("addons")
            .into_iter()
            .find(|a| a.title == title)
            .expect("addon")
            .dir
    };
    // Switching to the other variant (remove one, add one), then removing.
    for (k, (title, on)) in [("No Trash", true), ("More Trash", false)]
        .into_iter()
        .enumerate()
    {
        let before = files_of(&e.game);
        let p = mod_install::prepare_oiv_addon(
            &e.db,
            &e.game,
            &e.work.join(format!("fail-{k}")),
            &e.backups,
            &id,
            &dir(title),
            on,
        )
        .expect("prepare")
        .expect("a change");
        let last = p.plan.ops.len() - 1;
        let fault = move |i: usize, s: Stage| {
            if i == last && s == Stage::AfterStep {
                Err(std::io::Error::other("injected"))
            } else {
                Ok(())
            }
        };
        let r = mod_install::commit_oiv_addon(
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
        assert!(files_of(&e.game) == before, "the game folder is as before");
        assert_eq!(ticked(&e), ["More Trash"]);
    }
}

/// M4.5b: one layout of a map mod that comes as several packages.
fn map_layout(name: &str) -> String {
    format!(
        r#"<package><metadata><name>Big Map {name}</name></metadata><content>
<archive path="update\update.rpf" type="RPF7">
<xml path="common/data/dlclist.xml">
<add append="Last" xpath="/SMandatoryPacksData/Paths"><Item>dlcpacks:/bigpack/</Item></add>
</xml>
<add source="gta5.meta">\common\data\levels\gta5\gta5.meta</add>
<add source="content.xml">\dlc_patch\mpheist\content.xml</add>
<delete>dlc_patch\mpbattle\content.xml</delete>
</archive>
<archive path="update\x64\dlcpacks\bigpack\dlc.rpf" type="RPF7">
<add source="big_metadata.rpf">\x64\levels\big_metadata.rpf</add>
</archive>
<add source="Map{name}.asi">Map{name}.asi</add>
<add source="Menu.dll">Scripts/Menu.dll</add>
<add source="NativeUI.dll">Scripts/NativeUI.dll</add>
<add source="NativeUI.xml">Scripts/NativeUI.xml</add>
<add source="HeapAdjuster.asi">HeapAdjuster.asi</add>
<add source="HeapAdjuster.ini">HeapAdjuster.ini</add>
<add source="ScriptHookVDotNet.asi">ScriptHookVDotNet.asi</add>
<add source="ScriptHookVDotNet.ini">ScriptHookVDotNet.ini</add>
<add source="GTAV.ResourceAdjuster.asi">GTAV.ResourceAdjuster.asi</add>
</content></package>"#
    )
}

fn big_map(e: &Env) -> Vec<u8> {
    let pack = rpf(&[("setup2.xml", b"<SSetupData/>")]);
    for name in ["East", "Centered"] {
        let p = format!("Big Map/Big Map {name}.oiv");
        put(
            &e.downloads,
            &format!("{p}/assembly.xml"),
            map_layout(name).as_bytes(),
        );
        put(
            &e.downloads,
            &format!("{p}/content/big_metadata.rpf"),
            &rpf(&[("_manifest.ymf", b"big manifest"), ("big.ytyp", b"ytyp")]),
        );
        for f in [
            "gta5.meta",
            "content.xml",
            "Menu.dll",
            "NativeUI.dll",
            "NativeUI.xml",
            "HeapAdjuster.asi",
            "HeapAdjuster.ini",
            "ScriptHookVDotNet.asi",
            "ScriptHookVDotNet.ini",
            "GTAV.ResourceAdjuster.asi",
        ] {
            put(
                &e.downloads,
                &format!("{p}/content/{f}"),
                format!("{name} {f}").as_bytes(),
            );
        }
        put(
            &e.downloads,
            &format!("{p}/content/Map{name}.asi"),
            b"MZ map",
        );
    }
    put(&e.downloads, "Big Map/dlcpacks/bigpack/dlc.rpf", &pack);
    put(&e.downloads, "Big Map/EXTRAS/Fuel/Fuel.asi", b"MZ fuel");
    put(&e.game, "ScriptHookVDotNet-Loader.asi", b"user shvdn");
    put(&e.game, "scripts/NativeUI.dll", b"user nativeui");
    pack
}

#[test]
fn a_chosen_layout_installs_with_its_loose_pack_and_the_user_s_tools_stay() {
    let e = env();
    let pack = big_map(&e);
    let imp = import(
        &e.downloads.join("Big Map"),
        &e.store,
        IntakeLimits::default(),
    )
    .expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let answers = [(
        "variant:oiv:layout:".to_string(),
        "Big Map East.oiv".to_string(),
    )]
    .into();
    let hs = gtaforge_core::handlers::with_answers(&answers);
    let refs: Vec<&dyn Handler> = hs.iter().map(AsRef::as_ref).collect();
    let mut batch = [BatchMod {
        analysis: engine::analyze(&refs, &tree),
        tree,
        mapped: Default::default(),
    }];
    gtaforge_core::handlers::oiv::annotate(&e.game, &mut batch);
    let m = &batch[0];
    assert!(
        m.analysis.unclaimed.is_empty(),
        "{:?}",
        m.analysis.unclaimed
    );
    // The map pack and the script in EXTRAS are the package's, not parts
    // of their own.
    assert!(m.analysis.overlaps.is_empty(), "{:?}", m.analysis.overlaps);
    let kinds: Vec<PartKind> = m.analysis.claims.iter().map(|c| c.kind).collect();
    assert_eq!(kinds, [PartKind::OivPackage]);
    let c = m
        .analysis
        .claims
        .iter()
        .find(|c| c.kind == PartKind::OivPackage)
        .expect("package");
    assert!(c.question.is_none());
    let codes: Vec<&str> = c.infos.iter().map(|n| n.code.as_str()).collect();
    assert!(codes.contains(&"oiv_tool_kept"), "{codes:?}");
    assert!(codes.contains(&"oiv_settings_kept"), "{codes:?}");
    // A102: files the package puts inside a pack never go by name.
    let warned: Vec<&str> = c.warnings.iter().map(|n| n.code.as_str()).collect();
    assert!(warned.contains(&"oiv_skip_pack_edit"), "{warned:?}");

    let journal = Journal::new(&e.db, &e.backups);
    let p =
        mod_install::prepare_install(&e.db, &e.game, &e.work, &batch, &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");

    assert_eq!(read(&e, "MapEast.asi"), "MZ map");
    assert!(!e.game.join("MapCentered.asi").exists(), "the other layout");
    assert!(!e.game.join("Fuel.asi").exists(), "EXTRAS stay out");
    assert_eq!(read(&e, "scripts/Menu.dll"), "East Menu.dll");
    assert_eq!(
        read(&e, "GTAV.ResourceAdjuster.asi"),
        "East GTAV.ResourceAdjuster.asi"
    );
    // The user's tools stay, with their own settings.
    assert_eq!(read(&e, "HeapAdjuster.asi"), "user heap");
    assert!(!e.game.join("HeapAdjuster.ini").exists());
    assert!(
        !e.game.join("ScriptHookVDotNet.asi").exists(),
        "a second SHVDN loader"
    );
    assert!(!e.game.join("ScriptHookVDotNet.ini").exists());
    assert_eq!(read(&e, "scripts/NativeUI.dll"), "user nativeui");
    assert!(!e.game.join("scripts/NativeUI.xml").exists());
    // The loose pack is registered with LML; the data file by game path.
    let lml: Vec<PathBuf> = walk(&e.game.join("lml"));
    assert!(
        lml.iter()
            .any(|p| p.ends_with("dlc.rpf") && std::fs::read(p).expect("read") == pack),
        "{lml:?}"
    );
    assert!(read(&e, "lml/gtaforge_bigpack/install.xml").contains("<DlcRpf>dlc.rpf</DlcRpf>"));
    assert!(
        lml.iter().any(|p| {
            p.ends_with("install.xml")
                && std::fs::read_to_string(p)
                    .expect("read")
                    .contains("update:/common/data/levels/gta5/gta5.meta")
        }),
        "gta5.meta by game path"
    );
    assert!(
        !lml.iter()
            .any(|p| p.ends_with("_manifest.ymf") || p.ends_with("big.ytyp")),
        "{lml:?}"
    );

    let id = mod_install::installed(&e.db)
        .expect("list")
        .into_iter()
        .find(|x| x.name == "Big Map")
        .expect("installed")
        .id;
    // M4.5b: a group of the package's files switched off and on in the
    // Garage; the files stay, only LML's list changes.
    let groups = mod_install::oiv_file_groups(&e.db, &e.game, &id).expect("groups");
    let keys: Vec<&str> = groups.iter().map(|g| g.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "update:/common/data/levels/gta5",
            "update:/dlc_patch",
            "scripts"
        ]
    );
    assert!(groups.iter().all(|g| g.on));
    let g = groups[1].clone();
    let xml = format!("lml/{}/install.xml", g.folder);
    let files = |on: bool| {
        let p = mod_install::prepare_oiv_files(
            &e.db, &e.game, &e.work, &id, g.part, &g.folder, &g.key, on,
        )
        .expect("prepare")
        .expect("a change");
        mod_install::commit_oiv_files(&e.db, |plan| journal.apply(&e.game, plan), p)
            .expect("commit");
    };
    files(false);
    assert!(!read(&e, &xml).contains("dlc_patch/mpheist/content.xml"));
    assert!(read(&e, &xml).contains("gta5.meta"));
    assert!(
        e.game
            .join(format!("lml/{}/{}", g.folder, g.files[0]))
            .is_file()
    );
    let now = mod_install::oiv_file_groups(&e.db, &e.game, &id).expect("groups");
    assert_eq!(
        now.iter().map(|g| g.on).collect::<Vec<_>>(),
        [true, false, true]
    );
    assert!(
        mod_install::prepare_oiv_files(
            &e.db, &e.game, &e.work, &id, g.part, &g.folder, &g.key, false
        )
        .expect("prepare")
        .is_none(),
        "already off"
    );
    files(true);
    assert!(read(&e, &xml).contains("update:/dlc_patch/mpheist/content.xml"));
    assert!(
        mod_install::oiv_file_groups(&e.db, &e.game, &id)
            .expect("groups")
            .iter()
            .all(|g| g.on)
    );
    files(false);
    // The package's scripts (root `.asi`, SHVDN scripts), one group: off
    // takes them out of the game folder through the journal, on puts them
    // back from the store. The user's own tools are not in it.
    let s = groups[2].clone();
    assert!(s.folder.is_empty());
    assert_eq!(
        s.files,
        [
            "MapEast.asi",
            "Scripts/Menu.dll",
            "GTAV.ResourceAdjuster.asi"
        ]
    );
    let scripts = |on: bool| {
        let p = mod_install::prepare_oiv_files(
            &e.db, &e.game, &e.work, &id, s.part, &s.folder, &s.key, on,
        )
        .expect("prepare")
        .expect("a change");
        mod_install::commit_oiv_files(&e.db, |plan| journal.apply(&e.game, plan), p)
            .expect("commit");
    };
    scripts(false);
    assert!(!e.game.join("MapEast.asi").exists());
    assert!(!e.game.join("scripts/Menu.dll").exists());
    assert_eq!(read(&e, "HeapAdjuster.asi"), "user heap");
    assert_eq!(read(&e, "scripts/NativeUI.dll"), "user nativeui");
    let st = mod_install::oiv_file_groups(&e.db, &e.game, &id).expect("groups");
    assert!(!st[2].on);
    scripts(true);
    assert!(e.game.join("MapEast.asi").is_file());
    assert!(e.game.join("scripts/Menu.dll").is_file());
    // Uninstalled while its scripts are off: nothing is missing.
    scripts(false);
    uninstall(&e, &id);
    assert!(!e.game.join("MapEast.asi").exists());
    assert!(!e.game.join("scripts/Menu.dll").exists());
    assert_eq!(read(&e, "scripts/NativeUI.dll"), "user nativeui");
    assert!(
        !walk(&e.game.join("lml"))
            .iter()
            .any(|p| p.ends_with("dlc.rpf")),
        "the pack is gone"
    );
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

/// A Redux-shaped package: textures in many game archives, data files in
/// `update.rpf`, ReShade presets and shaders in the game folder.
#[test]
fn many_folders_group_by_meaning_and_reshade_looks_switch() {
    let e = env();
    let p = "Big Overhaul/Big Overhaul.oiv";
    let mut asm = String::from(
        "<package version=\"2.1\" target=\"Five\"><metadata><name>Big Overhaul</name></metadata><content>\n",
    );
    for i in 0..14 {
        asm.push_str(&format!(
            "<archive path=\"x64{c}.rpf\" type=\"RPF7\"><add source=\"t\\{i}.ytd\">levels\\gta5\\t{i}.ytd</add></archive>\n",
            c = (b'a' + i as u8) as char
        ));
        put(&e.downloads, &format!("{p}/content/t/{i}.ytd"), b"RSC7");
    }
    asm.push_str(
        "<archive path=\"update\\update.rpf\" type=\"RPF7\">\
<add source=\"d\\weapons.meta\">common\\data\\ai\\weapons.meta</add>\
<add source=\"d\\w_rain.xml\">common\\data\\timecycle\\w_rain.xml</add></archive>\n\
<add source=\"r\\Look.ini\">Look.ini</add>\
<add source=\"r\\Look.fx\">reshade-shaders\\Shaders\\Look.fx</add>\n</content></package>",
    );
    put(&e.downloads, &format!("{p}/assembly.xml"), asm.as_bytes());
    put(
        &e.downloads,
        &format!("{p}/content/d/weapons.meta"),
        b"<w/>",
    );
    put(&e.downloads, &format!("{p}/content/d/w_rain.xml"), b"<t/>");
    put(
        &e.downloads,
        &format!("{p}/content/r/Look.ini"),
        b"Techniques=Look@Look.fx\r\n",
    );
    put(
        &e.downloads,
        &format!("{p}/content/r/Look.fx"),
        b"technique Look {}",
    );
    let m = analyse(&e, "Big Overhaul");
    let journal = Journal::new(&e.db, &e.backups);
    let prep =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, prep).expect("commit");
    assert_eq!(
        read(&e, "reshade-shaders/Shaders/Look.fx"),
        "technique Look {}"
    );
    let id = m.analysis.mod_id.clone();
    let groups = mod_install::oiv_file_groups(&e.db, &e.game, &id).expect("groups");
    let mut keys: Vec<&str> = groups.iter().map(|g| g.key.as_str()).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["gameplay", "models", "reshade", "visuals"]);
    let size = |k: &str| {
        groups
            .iter()
            .find(|g| g.key == k)
            .map_or(0, |g| g.files.len())
    };
    assert_eq!(
        (size("models"), size("gameplay"), size("visuals")),
        (14, 1, 1)
    );

    let switch = |key: &str, on: bool| {
        let g = mod_install::oiv_file_groups(&e.db, &e.game, &id)
            .expect("groups")
            .into_iter()
            .find(|g| g.key == key)
            .expect("group");
        let p = mod_install::prepare_oiv_files(
            &e.db, &e.game, &e.work, &id, g.part, &g.folder, &g.key, on,
        )
        .expect("prepare")
        .expect("a change");
        mod_install::commit_oiv_files(&e.db, |plan| journal.apply(&e.game, plan), p)
            .expect("commit");
    };
    // The gameplay group off: only its entry leaves LML's list.
    switch("gameplay", false);
    let folder = &groups
        .iter()
        .find(|g| g.key == "gameplay")
        .expect("g")
        .folder;
    let xml = read(&e, &format!("lml/{folder}/install.xml"));
    assert!(
        !xml.contains("weapons.meta") && xml.contains("w_rain.xml"),
        "{xml}"
    );
    // The looks off: presets and shaders leave the game folder; the user's
    // own shader stays.
    switch("reshade", false);
    assert!(!e.game.join("Look.ini").exists());
    assert!(!e.game.join("reshade-shaders/Shaders/Look.fx").exists());
    assert_eq!(read(&e, "reshade-shaders/Shaders/ReShade.fxh"), "user fxh");
    switch("reshade", true);
    assert!(e.game.join("Look.ini").is_file());
    switch("gameplay", true);
    assert!(
        mod_install::oiv_file_groups(&e.db, &e.game, &id)
            .expect("groups")
            .iter()
            .all(|g| g.on)
    );
    // Off again, then uninstall: nothing is left behind.
    switch("reshade", false);
    let u = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &id).expect("prepare");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, u).expect("uninstall");
    assert!(!e.game.join(format!("lml/{folder}")).exists());
    assert_eq!(read(&e, "reshade-shaders/Shaders/ReShade.fxh"), "user fxh");
}

/// After Hours SP: an empty folder in the script's own folder is created
/// (the script reads it at start), and removed with the script.
#[test]
fn a_script_gets_its_empty_folders_and_they_go_with_it() {
    let e = env();
    let code = b"using GTA;\npublic class Club : Script {\n  string d = \"./scripts/Club/Audio\";\n  void A() { new System.Media.SoundPlayer(\"./scripts/Club/Crowd.wav\").Play(); }\n}";
    put(&e.downloads, "Club/scripts/Club.cs", code);
    put(&e.downloads, "Club/scripts/Club/Crowd.wav", b"RIFF");
    std::fs::create_dir_all(e.downloads.join("Club/scripts/Club/Audio/Mix")).expect("dir");
    let m = analyse(&e, "Club");
    let journal = Journal::new(&e.db, &e.backups);
    let prep =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, prep).expect("commit");
    assert!(e.game.join("scripts/Club/Crowd.wav").is_file());
    assert!(
        e.game.join("scripts/Club/Audio/Mix").is_dir(),
        "empty folders made"
    );
    let u = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &m.analysis.mod_id)
        .expect("prepare");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, u).expect("uninstall");
    assert!(!e.game.join("scripts/Club").exists(), "nothing left");
    assert!(e.game.join("scripts").is_dir());
}

/// A112: a script package and a props-replace package side by side (the
/// Superman archive). The props package is a package of its own, not a
/// file "next to" the other: it is not blocked.
fn hero(e: &Env) -> BatchMod {
    let script = br#"<?xml version="1.0"?>
<package version="2.0" target="Five"><metadata><name>Hero script</name></metadata>
  <content><add source="Hero.dll">Scripts\Hero.dll</add></content>
</package>"#;
    let props = br#"<?xml version="1.0"?>
<package version="2.0" target="Five"><metadata><name>Hero props (Replace)</name></metadata>
  <content>
    <archive path="x64g.rpf" createIfNotExist="True" type="RPF7">
      <archive path="levels\gta5\generic\cutsobjects.rpf" createIfNotExist="True" type="RPF7">
        <add source="p_gcase_s.ydr">p_gcase_s.ydr</add>
      </archive>
    </archive>
  </content>
</package>"#;
    let mut ydr = b"RSC7".to_vec();
    ydr.extend_from_slice(&165u32.to_le_bytes());
    ydr.extend_from_slice(&[0; 8]);
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    std::io::Write::write_all(&mut enc, b"prop").expect("deflate");
    ydr.extend(enc.finish().expect("deflate"));
    put(&e.downloads, "Hero/Hero script.oiv/assembly.xml", script);
    put(
        &e.downloads,
        "Hero/Hero script.oiv/content/Hero.dll",
        b"MZ script",
    );
    put(&e.downloads, "Hero/Props (replace).oiv/assembly.xml", props);
    put(
        &e.downloads,
        "Hero/Props (replace).oiv/content/p_gcase_s.ydr",
        &ydr,
    );
    analyse(e, "Hero")
}

#[test]
fn a_replace_package_next_to_a_script_package_is_not_blocked() {
    let e = env();
    let m = hero(&e);
    let p = m
        .analysis
        .claims
        .iter()
        .find(|c| c.title.contains("props"))
        .expect("props claim");
    assert!(p.blocker.is_none(), "{:?}", p.blocker);
    assert!(matches!(p.detail, PartDetail::Replace(_)));

    // Installed: the props package alone can be switched off in the
    // Garage (one group in its own LML folder), the script stays.
    let journal = Journal::new(&e.db, &e.backups);
    let prep =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, prep).expect("commit");
    let id = m.analysis.mod_id.clone();
    let groups = mod_install::oiv_file_groups(&e.db, &e.game, &id).expect("groups");
    let g = groups
        .iter()
        .find(|g| !g.folder.is_empty())
        .expect("the props group")
        .clone();
    assert_eq!((g.key.as_str(), g.files.len()), ("package", 1), "{g:?}");
    let xml = format!("lml/{}/install.xml", g.folder);
    let p = mod_install::prepare_oiv_files(
        &e.db, &e.game, &e.work, &id, g.part, &g.folder, &g.key, false,
    )
    .expect("prepare")
    .expect("a change");
    mod_install::commit_oiv_files(&e.db, |plan| journal.apply(&e.game, plan), p).expect("commit");
    assert!(!read(&e, &xml).contains("p_gcase_s.ydr"));
    assert_eq!(read(&e, "scripts/Hero.dll"), "MZ script");
    assert!(
        !mod_install::oiv_file_groups(&e.db, &e.game, &id)
            .expect("groups")
            .iter()
            .find(|x| x.folder == g.folder)
            .expect("still listed")
            .on
    );
    uninstall(&e, &id);
    assert!(!e.game.join(&xml).exists(), "nothing left");
    assert!(!e.game.join("scripts/Hero.dll").exists());
}

/// A113: a replace package with a known problem installs switched off,
/// its problem is shown with its Garage switch, and it can be switched on.
#[test]
fn a_known_broken_package_installs_switched_off() {
    let e = env();
    let mut m = hero(&e);
    let issue: compat::KnownIssue = serde_json::from_value(serde_json::json!({
        "sha256": compat_sha(&m, "p_gcase_s.ydr"),
        "size": file_size(&m, "p_gcase_s.ydr"),
        "name": "Hero props",
        "package": true,
        "builds": {"listed": [3889]},
        "issue": "props crash",
        "source": "test"
    }))
    .expect("entry");
    let issues = [issue];
    let hits = compat::package_hits(&m.tree, &m.analysis, &issues);
    assert_eq!(hits.len(), 1);
    let (i, hit) = hits[0];
    m.analysis.claims[i]
        .warnings
        .push(gtaforge_core::engine::Note::new(
            gtaforge_core::oiv_files::PACKAGE_KNOWN_ISSUE,
            &[hit.issue.as_str()],
        ));
    let journal = Journal::new(&e.db, &e.backups);
    let prep =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, prep).expect("commit");
    let id = m.analysis.mod_id.clone();
    let g = mod_install::oiv_file_groups(&e.db, &e.game, &id)
        .expect("groups")
        .into_iter()
        .find(|g| g.key == "package")
        .expect("props group");
    assert!(!g.on);
    assert_eq!(g.note.as_deref(), Some("props crash"));
    let xml = format!("lml/{}/install.xml", g.folder);
    assert!(!read(&e, &xml).contains("p_gcase_s.ydr"));
    assert!(
        e.game
            .join(format!("lml/{}/replace/p_gcase_s.ydr", g.folder))
            .is_file()
    );
    let p = mod_install::prepare_oiv_files(
        &e.db, &e.game, &e.work, &id, g.part, &g.folder, &g.key, true,
    )
    .expect("prepare")
    .expect("a change");
    mod_install::commit_oiv_files(&e.db, |plan| journal.apply(&e.game, plan), p).expect("commit");
    assert!(read(&e, &xml).contains("<FilePath>replace/p_gcase_s.ydr</FilePath>"));
    uninstall(&e, &id);
    assert!(!e.game.join(&xml).exists());
}

fn file_size(m: &BatchMod, name: &str) -> u64 {
    m.tree
        .files
        .iter()
        .find(|f| f.rel.ends_with(name))
        .expect("file")
        .size
}

fn compat_sha(m: &BatchMod, name: &str) -> String {
    let rel = &m
        .tree
        .files
        .iter()
        .find(|f| f.rel.ends_with(name))
        .expect("file")
        .rel;
    gtaforge_core::hash::sha256_file(&m.tree.path(rel)).expect("sha")
}

/// Improved Seminole's layout (owner archive, 2026-12-18): a Legacy and an
/// Enhanced `.oiv`, and the same pack as a manual-install copy. One part
/// installs ("(Legacy)"), the Enhanced one is shown as such, the manual
/// copy is a plain line under the package, not a part with a warning.
#[test]
fn legacy_and_enhanced_packages_and_a_manual_copy() {
    let e = env();
    let semi = |edition: &str| {
        format!(
            r#"<package version="2.2" target="Five"><gameversion>{edition}</gameversion><metadata><name>Semi</name></metadata><content>
  <add source="sp_semi/dlc.rpf">update/x64/dlcpacks/sp_semi/dlc.rpf</add>
  <archive path="update\update.rpf" createIfNotExist="True" type="RPF7">
    <xml path="common/data/dlclist.xml">
      <add xpath="/SMandatoryPacksData/Paths" append="Last"><item>dlcpacks:/sp_semi/</item></add>
    </xml>
  </archive>
</content></package>"#
        )
    };
    let pack = rpf(&[("content.xml", b"<CDataFileMgr__ContentsOfDataFileXml/>")]);
    for (dir, ed) in [("Legacy", "legacy"), ("Enhanced", "enhanced")] {
        put(
            &e.downloads,
            &format!("Semi/{dir}/OIV Installer/semi - {ed}.oiv/assembly.xml"),
            semi(ed).as_bytes(),
        );
        put(
            &e.downloads,
            &format!("Semi/{dir}/OIV Installer/semi - {ed}.oiv/content/sp_semi/dlc.rpf"),
            &pack,
        );
        put(
            &e.downloads,
            &format!("Semi/{dir}/Manual Installation/sp_semi/dlc.rpf"),
            &pack,
        );
    }
    let m = analyse(&e, "Semi");
    let titles: Vec<(&str, bool)> = m
        .analysis
        .claims
        .iter()
        .map(|c| (c.title.as_str(), c.blocker.is_none()))
        .collect();
    assert!(titles.contains(&("Semi (Legacy)", true)), "{titles:?}");
    assert!(titles.contains(&("Semi (Enhanced)", false)), "{titles:?}");
    assert!(
        !m.analysis
            .claims
            .iter()
            .any(|c| c.kind != PartKind::OivPackage),
        "manual copies are no parts: {titles:?}"
    );
    let legacy = m
        .analysis
        .claims
        .iter()
        .find(|c| c.title == "Semi (Legacy)")
        .expect("legacy");
    assert!(
        legacy
            .ignored
            .iter()
            .any(|i| i.reason.code == "oiv_manual_copy"
                && i.rel == "Legacy/Manual Installation/sp_semi/dlc.rpf"),
        "{:?}",
        legacy.ignored
    );
    assert!(
        m.analysis.unclaimed.is_empty(),
        "{:?}",
        m.analysis.unclaimed
    );
}

/// A traffic mod (LA Traffic, owner 2026-12-20): its package replaces
/// `popcycle.dat` / `popgroups.ymt`, puts a `.asi` in the game folder and
/// brings its own `gameconfig.xml`, which is left out. The mod's manual
/// install and backup copies of those files are plain lines under the
/// package, not parts or "unrecognised".
#[test]
fn a_traffic_mod_s_manual_and_backup_copies_stay_with_its_package() {
    let e = env();
    let asm = r#"<?xml version="1.0" encoding="UTF-8"?>
<package version="2.0" id="{T}" target="Five">
<metadata><name>Traffic</name><version><major>1</major><minor>0</minor></version>
<author><displayName>JDoe</displayName></author><description>t</description></metadata>
<content>
<add source="a\Pool.asi">Pool.asi</add>
<archive path="update\update.rpf" createIfNotExist="True" type="RPF7">
<add source="b\gameconfig.xml">\common\data\gameconfig.xml</add>
<add source="c\popcycle.dat">\common\data\levels\gta5\popcycle.dat</add>
</archive>
</content>
</package>"#;
    let p = "Traffic/Main files/Auto/traffic.oiv";
    put(&e.downloads, &format!("{p}/assembly.xml"), asm.as_bytes());
    put(&e.downloads, &format!("{p}/content/a/Pool.asi"), b"MZ pool");
    put(
        &e.downloads,
        &format!("{p}/content/b/gameconfig.xml"),
        b"<g/>",
    );
    put(&e.downloads, &format!("{p}/content/c/popcycle.dat"), b"pop");
    put(
        &e.downloads,
        "Traffic/Main files/Manual/Pool.asi",
        b"MZ pool",
    );
    put(
        &e.downloads,
        "Traffic/Main files/Manual/update-update.rpf/popcycle.dat",
        b"pop",
    );
    put(&e.downloads, "Traffic/Backup/gameconfig.xml", b"<vanilla/>");
    let m = analyse(&e, "Traffic");
    let kinds: Vec<(&str, PartKind)> = m
        .analysis
        .claims
        .iter()
        .map(|c| (c.title.as_str(), c.kind))
        .collect();
    assert_eq!(kinds, [("Traffic", PartKind::OivPackage)]);
    let pkg = &m.analysis.claims[0];
    assert!(pkg.blocker.is_none());
    assert!(pkg.warnings.iter().any(|n| n.code == "oiv_skip_gameconfig"));
    for rel in [
        "Main files/Manual/Pool.asi",
        "Main files/Manual/update-update.rpf/popcycle.dat",
        "Backup/gameconfig.xml",
    ] {
        assert!(
            pkg.ignored
                .iter()
                .any(|i| i.rel == rel && i.reason.code == "oiv_manual_copy"),
            "{rel}: {:?}",
            pkg.ignored
        );
    }
    assert!(
        m.analysis.unclaimed.is_empty(),
        "{:?}",
        m.analysis.unclaimed
    );
}

/// A part left out on purpose is listed in the Garage's details with the
/// reason the report gave (stored per mod at install by the app).
#[test]
fn parts_left_out_are_listed_for_the_garage() {
    let e = env();
    fake_package(&e);
    let id = install_plain(&e);
    let left = mod_install::PartLeftOut {
        title: "Semi (Enhanced)".into(),
        reason: gtaforge_core::engine::Note::new("oiv_for_enhanced", &[]),
    };
    gtaforge_core::answers::save(
        &e.db,
        &id,
        &format!("{}Semi (Enhanced)", mod_install::PART_LEFT_PREFIX),
        Some(&serde_json::to_string(&left).expect("json")),
    )
    .expect("save");
    let m = mod_install::installed(&e.db)
        .expect("list")
        .into_iter()
        .find(|m| m.id == id)
        .expect("mod");
    assert_eq!(m.parts_left_out, [left]);
}

/// A135 (owner, GTA 5 Redux): the package's presets go to the game folder;
/// the chosen one (default: the "original" one) becomes ReShade's preset,
/// and the old `PresetPath` comes back when the mod goes.
#[test]
fn a_package_s_chosen_preset_is_reshade_s_until_the_mod_goes() {
    let e = env();
    put(
        &e.game,
        "ReShade.ini",
        b"[GENERAL]\r\nPresetPath=.\\ReShadePreset.ini\r\n",
    );
    put(&e.game, "ReShadePreset.ini", b"");
    let assembly = r#"<?xml version="1.0" encoding="UTF-8"?>
<package version="2.0" target="Five"><metadata><name>Looks</name></metadata>
<content>
<add source="reshade\Looks Vivid.ini">Looks Vivid.ini</add>
<add source="reshade\Looks Original.ini">Looks Original.ini</add>
<add source="reshade\Shaders\Vibrance.fx">reshade-shaders\Shaders\Vibrance.fx</add>
</content></package>"#;
    let dir = "Looks/Looks.oiv";
    put(
        &e.downloads,
        &format!("{dir}/assembly.xml"),
        assembly.as_bytes(),
    );
    for n in ["Looks Vivid", "Looks Original"] {
        put(
            &e.downloads,
            &format!("{dir}/content/reshade/{n}.ini"),
            b"Techniques=Vibrance@Vibrance.fx\r\nTechniqueSorting=Vibrance@Vibrance.fx\r\n\r\n[Vibrance.fx]\r\nVibrance=0.15\r\n",
        );
    }
    put(
        &e.downloads,
        &format!("{dir}/content/reshade/Shaders/Vibrance.fx"),
        b"technique Vibrance {}",
    );
    let m = analyse(&e, "Looks");
    let c = &m.analysis.claims[0];
    let engine::PartDetail::Oiv(p) = &c.detail else {
        panic!("oiv: {:?}", m.analysis.claims);
    };
    let rp = p.reshade_preset.as_ref().expect("presets found");
    assert_eq!(rp.chosen, "Looks Original.ini");
    assert_eq!(rp.options.len(), 2);
    let journal = Journal::new(&e.db, &e.backups);
    let plan =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, plan).expect("commit");
    let preset = || gtaforge_core::reshade::preset_path(&read(&e, "ReShade.ini"));
    assert_eq!(preset().as_deref(), Some(".\\Looks Original.ini"));
    assert!(e.game.join("Looks Original.ini").is_file());
    let id = mod_install::installed(&e.db).expect("list")[0].id.clone();
    uninstall(&e, &id);
    assert_eq!(preset().as_deref(), Some(".\\ReShadePreset.ini"));
    assert!(
        e.game.join("ReShadePreset.ini").is_file(),
        "the user's preset untouched"
    );
}

/// A135: an installed package's preset is changed in the Garage without
/// a re-install; removal still puts the user's own back.
#[test]
fn the_preset_is_changed_in_the_garage() {
    let e = env();
    put(
        &e.game,
        "ReShade.ini",
        b"[GENERAL]\r\nPresetPath=.\\ReShadePreset.ini\r\n",
    );
    let assembly = r#"<?xml version="1.0" encoding="UTF-8"?>
<package version="2.0" target="Five"><metadata><name>Looks</name></metadata>
<content>
<add source="reshade\A.ini">Looks A.ini</add>
<add source="reshade\B.ini">Looks B.ini</add>
<archive path="update\update.rpf" createIfNotExist="True" type="RPF7">
<add source="gameconfig.xml">common\data\gameconfig.xml</add>
</archive>
</content></package>"#;
    let dir = "Looks/Looks.oiv";
    put(
        &e.downloads,
        &format!("{dir}/assembly.xml"),
        assembly.as_bytes(),
    );
    put(
        &e.downloads,
        &format!("{dir}/content/gameconfig.xml"),
        b"<CDataFileMgr/>",
    );
    for n in ["A", "B"] {
        put(
            &e.downloads,
            &format!("{dir}/content/reshade/{n}.ini"),
            b"Techniques=Vibrance@Vibrance.fx\r\n",
        );
    }
    let m = analyse(&e, "Looks");
    let journal = Journal::new(&e.db, &e.backups);
    let plan =
        mod_install::prepare_install(&e.db, &e.game, &e.work, std::slice::from_ref(&m), &[], 10)
            .expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, plan).expect("commit");
    let id = mod_install::installed(&e.db).expect("list")[0].id.clone();
    let preset = || gtaforge_core::reshade::preset_path(&read(&e, "ReShade.ini"));
    assert_eq!(preset().as_deref(), Some(".\\Looks A.ini"));
    // The Garage says what the package left out.
    let part = mod_install::oiv_installed(&e.db, &id).expect("part");
    let (name, store) = mod_install::store_of(&e.db, &id)
        .expect("store")
        .expect("stored");
    let tree = ModTree::from_dir(&id, &name, &store).expect("tree");
    let left = part.expect("package").left_out(&tree);
    assert!(
        left.iter().any(|l| l.code == "oiv_skip_gameconfig"),
        "{left:?}"
    );
    let set = |name: &str| {
        let p = mod_install::prepare_reshade_preset(&e.db, &e.game, &e.work, &id, name)
            .expect("prepare")
            .expect("a change");
        mod_install::commit_reshade_build(&e.db, |plan| journal.apply(&e.game, plan), p)
            .expect("switch");
    };
    set("Looks B.ini");
    assert_eq!(preset().as_deref(), Some(".\\Looks B.ini"));
    let (opts, now) = mod_install::reshade_presets(&e.db, &e.game, &id)
        .expect("read")
        .expect("presets");
    assert_eq!((opts.len(), now.as_str()), (2, "Looks B.ini"));
    set("");
    assert_eq!(preset().as_deref(), Some(".\\ReShadePreset.ini"));
    set("Looks A.ini");
    uninstall(&e, &id);
    assert_eq!(preset().as_deref(), Some(".\\ReShadePreset.ini"));
}
