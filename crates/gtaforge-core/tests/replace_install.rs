//! Replace mods (M5a) into a fake game folder: one LML folder per model,
//! the winner last in `lml/mods.xml` `<LoadOrder>` (A58), removal, "make
//! winner", and a failing write.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gtaforge_core::db::Db;
use gtaforge_core::engine::{self, Handler};
use gtaforge_core::intake::{IntakeLimits, import};
use gtaforge_core::journal::{Journal, JournalError, Stage};
use gtaforge_core::lml::load_order;
use gtaforge_core::mod_install::{self, BatchMod};
use gtaforge_core::modtree::ModTree;
use gtaforge_core::replace_install;

fn put(root: &Path, rel: &str, data: &[u8]) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    std::fs::write(p, data).expect("write");
}

const MODS_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<ModsManager>\r\n  <Mods>\r\n    <Mod folder=\"other\">\r\n      <Name>Other</Name>\r\n      <Enabled>true</Enabled>\r\n    </Mod>\r\n  </Mods>\r\n  <LoadOrder>\r\n    <Mod>other</Mod>\r\n  </LoadOrder>\r\n</ModsManager>\r\n";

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
    put(&game, "lml/mods.xml", MODS_XML.as_bytes());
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

fn analyse(e: &Env, folder: &str, answers: &BTreeMap<String, String>) -> BatchMod {
    let imp = import(&e.downloads.join(folder), &e.store, IntakeLimits::default()).expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let hs = gtaforge_core::handlers::with_answers(answers);
    let refs: Vec<&dyn Handler> = hs.iter().map(AsRef::as_ref).collect();
    BatchMod {
        analysis: engine::analyze(&refs, &tree),
        tree,
        mapped: Default::default(),
    }
}

/// A resource file (RSC7 header) with `payload`.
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

fn adder_mod(e: &Env, name: &str, body: &[u8]) {
    put(&e.downloads, &format!("{name}/adder.yft"), &rsc(162, body));
    put(&e.downloads, &format!("{name}/adder.ytd"), &rsc(13, b"tex"));
}

fn mods_xml(e: &Env) -> String {
    std::fs::read_to_string(e.game.join("lml/mods.xml")).expect("mods.xml")
}

fn install(e: &Env, batch: &[BatchMod]) {
    let journal = Journal::new(&e.db, &e.backups);
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, batch, &[], 10).expect("prepare");
    assert!(p.skipped.is_empty(), "{:?}", p.skipped);
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
}

fn id_of(e: &Env, name: &str) -> String {
    mod_install::installed(&e.db)
        .expect("list")
        .into_iter()
        .find(|m| m.name == name)
        .expect("installed")
        .id
}

#[test]
fn replace_mods_get_their_own_folder_and_the_newest_wins() {
    let e = env();
    adder_mod(&e, "Adder A", b"model a");
    adder_mod(&e, "Adder B", b"model b, longer");
    let none = BTreeMap::new();

    install(&e, &[analyse(&e, "Adder A", &none)]);
    let a = e.game.join("lml/gtaforge_rep_adder");
    assert_eq!(
        std::fs::read(a.join("replace/adder.yft")).expect("yft"),
        rsc(162, b"model a")
    );
    let ix = std::fs::read_to_string(a.join("install.xml")).expect("install.xml");
    assert!(ix.contains("<FilePath>replace/adder.yft</FilePath>"));
    assert!(ix.contains("<FilePath>replace/adder.ytd</FilePath>"));
    assert_eq!(load_order(&mods_xml(&e)), ["other", "gtaforge_rep_adder"]);
    assert!(mods_xml(&e).contains("<Mod folder=\"gtaforge_rep_adder\">"));
    assert!(
        !mods_xml(&e).replace("\r\n", "").contains('\n'),
        "CRLF kept"
    );

    // A second mod for the same car: its own folder, last in the order.
    install(&e, &[analyse(&e, "Adder B", &none)]);
    assert_eq!(
        load_order(&mods_xml(&e)),
        ["other", "gtaforge_rep_adder", "gtaforge_rep_adder_"]
    );
    let models = replace_install::replaced_models(&e.db).expect("models");
    assert_eq!(models.len(), 1);
    let names: Vec<&str> = models[0]
        .parts
        .iter()
        .map(|p| p.mod_name.as_str())
        .collect();
    assert_eq!(names, ["Adder A", "Adder B"], "winner last");

    // Make A the winner: only the order changes.
    let a_id = id_of(&e, "Adder A");
    let journal = Journal::new(&e.db, &e.backups);
    let p = replace_install::prepare_set_winner(&e.db, &e.game, &e.work, &a_id, 0)
        .expect("plan")
        .expect("not winning yet");
    replace_install::commit_set_winner(&e.db, |plan| journal.apply(&e.game, plan), p)
        .expect("winner");
    assert_eq!(
        load_order(&mods_xml(&e)),
        ["other", "gtaforge_rep_adder_", "gtaforge_rep_adder"]
    );
    assert!(
        replace_install::prepare_set_winner(&e.db, &e.game, &e.work, &a_id, 0)
            .expect("plan")
            .is_none(),
        "already the winner"
    );

    // Removing the winner: its folder and entries go, B is used again.
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &a_id).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    assert!(!a.exists());
    assert_eq!(load_order(&mods_xml(&e)), ["other", "gtaforge_rep_adder_"]);
    assert!(!mods_xml(&e).contains("\"gtaforge_rep_adder\""));
    let models = replace_install::replaced_models(&e.db).expect("models");
    assert_eq!(models[0].parts.len(), 1);
}

#[test]
fn keeping_the_installed_version_puts_the_new_mod_first() {
    let e = env();
    adder_mod(&e, "Adder A", b"model a");
    adder_mod(&e, "Adder B", b"model b, longer");
    install(&e, &[analyse(&e, "Adder A", &BTreeMap::new())]);

    let keep: BTreeMap<String, String> = [(
        "variant:replace:adder:winner".to_string(),
        "keep".to_string(),
    )]
    .into();
    let b = analyse(&e, "Adder B", &keep);
    let installed = replace_install::installed_replaces(&e.db).expect("installed");
    let gtaforge_core::engine::PartDetail::Replace(d) = &b.analysis.claims[0].detail else {
        panic!("replace claim expected: {:?}", b.analysis.claims);
    };
    assert!(d.keep_installed);
    let new = [replace_install::NewReplace {
        mod_id: &b.analysis.mod_id,
        mod_name: &b.analysis.mod_name,
        part_index: 0,
        detail: d,
    }];
    let c = replace_install::conflicts(&installed, &new);
    assert_eq!(c.len(), 1);
    assert!(c[0].keep_installed);

    install(&e, &[b]);
    assert_eq!(
        load_order(&mods_xml(&e)),
        ["other", "gtaforge_rep_adder_", "gtaforge_rep_adder"],
        "the installed A stays last and wins"
    );
}

#[test]
fn a_failing_replace_install_changes_nothing() {
    let e = env();
    adder_mod(&e, "Adder A", b"model a");
    let batch = vec![analyse(&e, "Adder A", &BTreeMap::new())];
    let journal = Journal::new(&e.db, &e.backups);
    let before = mods_xml(&e);
    // Ops: two files, install.xml, mods.xml; fail on the last one.
    for (step, stage) in [(1usize, Stage::AfterWriteTmp), (3, Stage::AfterRename)] {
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
                .join("lml/gtaforge_rep_adder/replace/adder.yft")
                .exists()
        );
        assert_eq!(mods_xml(&e), before, "mods.xml restored");
        assert!(
            replace_install::installed_replaces(&e.db)
                .expect("db")
                .is_empty()
        );
    }
}

#[test]
fn whole_data_files_get_their_game_path_and_one_winner() {
    let e = env();
    let blob = |n: &str| {
        format!("<?xml version=\"1.0\"?>\n<CWeaponInfoBlob><!-- {n} --></CWeaponInfoBlob>")
    };
    put(&e.downloads, "Guns A/weapons.meta", blob("a").as_bytes());
    put(
        &e.downloads,
        "Guns B/data/weapons.meta",
        blob("b").as_bytes(),
    );
    let none = BTreeMap::new();
    install(&e, &[analyse(&e, "Guns A", &none)]);
    let dir = e.game.join("lml/gtaforge_rep_weapons_meta");
    let ix = std::fs::read_to_string(dir.join("install.xml")).expect("install.xml");
    assert!(ix.contains(
        "<GamePath>update:/common/data/ai/weapons.meta</GamePath>\n        <FilePath>replace/weapons.meta</FilePath>"
    ));
    assert!(dir.join("replace/weapons.meta").exists());

    // A second weapons.meta mod: no merge (A64), the newer one wins.
    install(&e, &[analyse(&e, "Guns B", &none)]);
    assert_eq!(
        load_order(&mods_xml(&e)),
        [
            "other",
            "gtaforge_rep_weapons_meta",
            "gtaforge_rep_weapons_meta_"
        ]
    );
    let models = replace_install::replaced_models(&e.db).expect("models");
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].parts.len(), 2);
}

#[test]
fn sound_awc_files_are_taken_out_of_the_archive_with_their_audio_path() {
    let e = env();
    let mut b = gtaforge_core::rpf::Builder::new();
    b.add_file("weapons.awc", b"loud bang".to_vec())
        .expect("add");
    let mut rpf = std::io::Cursor::new(Vec::new());
    b.write(&mut rpf).expect("write");
    put(&e.downloads, "Sounds/RESIDENT.rpf", rpf.get_ref());
    install(&e, &[analyse(&e, "Sounds", &BTreeMap::new())]);
    let dir = e.game.join("lml/gtaforge_rep_resident");
    assert_eq!(
        std::fs::read(dir.join("replace/resident/weapons.awc")).expect("awc"),
        b"loud bang"
    );
    let ix = std::fs::read_to_string(dir.join("install.xml")).expect("install.xml");
    assert!(ix.contains(
        "<GamePath>audio:/sfx/resident/weapons.awc</GamePath>\n        <FilePath>replace/resident/weapons.awc</FilePath>"
    ));
    assert!(
        !dir.join("replace/RESIDENT.rpf").exists(),
        "not the archive"
    );
}

/// Disk use (owner, 2026-12-12): each mod's game files, by kind; the
/// store, backups and lml as their own rows; hard-linked files count once
/// (in the store); the result is kept for the next opening.
#[test]
fn disk_usage_counts_each_mod_by_kind_and_keeps_the_scan() {
    let e = env();
    let mut b = gtaforge_core::rpf::Builder::new();
    b.add_file("nodes1007.ynd", vec![7; 300]).expect("add");
    let mut rpf = std::io::Cursor::new(Vec::new());
    b.write(&mut rpf).expect("write");
    put(&e.downloads, "Road/paths.rpf", rpf.get_ref());
    put(
        &e.downloads,
        "Water/water.xml",
        b"<?xml version=\"1.0\"?><WaterData />",
    );
    install(&e, &[analyse(&e, "Road", &BTreeMap::new())]);
    install(&e, &[analyse(&e, "Water", &BTreeMap::new())]);
    use gtaforge_core::disk_usage;
    assert!(disk_usage::cached(&e.db).expect("cached").is_none());
    let u = disk_usage::scan(&e.db, &e.game, &e.store, &e.backups).expect("scan");
    let group = u
        .mods
        .children
        .iter()
        .find(|g| g.key == "group:replace")
        .expect("replace group");
    assert_eq!(group.children.len(), 2, "{group:#?}");
    let road = group
        .children
        .iter()
        .find(|m| m.label.starts_with("Road"))
        .expect("road");
    assert!(road.apparent >= 300, "{road:?}");
    assert_eq!(road.real, road.apparent, "no hard link yet");
    assert!(
        u.lml.apparent >= u.mods.apparent,
        "lml holds the mod folders"
    );
    assert!(u.store.apparent > 0);
    assert_eq!(u.total_real, u.mods.real + u.store.real + u.backups.real);
    assert_eq!(disk_usage::cached(&e.db).expect("cached"), Some(u));
}

/// M5d round 1 (A80): a whole `paths.rpf` is never installed as the
/// archive (the game crashed); its `nodes*.ynd` go in one by one, by name.
#[test]
fn a_whole_paths_archive_is_installed_file_by_file() {
    let e = env();
    let mut b = gtaforge_core::rpf::Builder::new();
    b.add_file("nodes1007.ynd", b"RSC7 nodes a".to_vec())
        .expect("add");
    b.add_file("nodes1008.ynd", b"RSC7 nodes b".to_vec())
        .expect("add");
    let mut rpf = std::io::Cursor::new(Vec::new());
    b.write(&mut rpf).expect("write");
    put(&e.downloads, "Road Fix/Main File/paths.rpf", rpf.get_ref());
    let m = analyse(&e, "Road Fix", &BTreeMap::new());
    let c = &m.analysis.claims[0];
    assert_eq!(c.title, "paths.rpf");
    assert_eq!(c.infos[0].code, "replace_whole_archive");
    install(&e, &[m]);
    let dir = e.game.join("lml/gtaforge_rep_paths");
    assert_eq!(
        std::fs::read(dir.join("replace/nodes1008.ynd")).expect("ynd"),
        b"RSC7 nodes b"
    );
    let ix = std::fs::read_to_string(dir.join("install.xml")).expect("install.xml");
    assert!(ix.contains("<FilePath>replace/nodes1007.ynd</FilePath>"));
    assert!(!ix.contains("<GamePath>"), "by name: {ix}");
    assert!(!ix.contains("paths.rpf"), "never the whole archive: {ix}");
}

#[test]
fn a_reshade_preset_goes_to_the_root_and_comes_out_again() {
    let e = env();
    put(
        &e.downloads,
        "Chromatix/Chromatix 2.0.ini",
        b"Techniques=ZenLC@Zenteon_LocalContrast.fx,C@Colourfulness.fx,ZenTurboGI@Zenteon_TurboGI.fx,R@lumenite_RTAO.fx\n",
    );
    put(&e.downloads, "Chromatix/dxgi.dll", b"MZ bundled");
    put(
        &e.game,
        "ReShade.ini",
        b"[GENERAL]\nEffectSearchPaths=.\\reshade-shaders\\Shaders\\**\nPresetPath=.\\Mine.ini\n",
    );
    put(
        &e.game,
        "reshade-shaders/Shaders/ZenteonFX/Zenteon_LocalContrast.fx",
        b"x",
    );
    put(&e.game, "Mine.ini", b"Techniques=\n");
    put(
        &e.game,
        "reshade-shaders/Shaders/ZenteonFX/Zenteon_TurboGI.fx",
        b"x",
    );
    let preset_path = |e: &Env| {
        gtaforge_core::reshade::preset_path(
            &std::fs::read_to_string(e.game.join("ReShade.ini")).expect("ini"),
        )
        .expect("PresetPath")
    };
    let mut batch = vec![analyse(&e, "Chromatix", &BTreeMap::new())];
    gtaforge_core::handlers::reshade_preset::annotate(&e.game, &mut batch);
    let c = &batch[0].analysis.claims[0];
    let codes: Vec<&str> = c.warnings.iter().map(|n| n.code.as_str()).collect();
    assert!(codes.contains(&"reshade_missing_shaders") && codes.contains(&"reshade_not_installed"));
    assert_eq!(
        c.warnings
            .iter()
            .find(|n| n.code == "reshade_missing_shaders")
            .expect("w")
            .args[0],
        "Colourfulness.fx, lumenite_RTAO.fx"
    );
    // A missing effect is not listed as heavy (owner, M5c).
    assert_eq!(
        c.warnings
            .iter()
            .find(|n| n.code == "reshade_heavy")
            .expect("w")
            .args[0],
        "Zenteon_TurboGI.fx"
    );
    install(&e, &batch);
    assert_eq!(
        preset_path(&e),
        r".\Chromatix 2.0.ini",
        "the new preset starts"
    );
    assert!(e.game.join("Chromatix 2.0.ini").is_file());
    assert!(
        !e.game.join("dxgi.dll").exists(),
        "bundled DLLs are never installed"
    );

    // The same preset again: the file is there, so the part is blocked.
    let mut again = vec![analyse(&e, "Chromatix", &BTreeMap::new())];
    gtaforge_core::handlers::reshade_preset::annotate(&e.game, &mut again);
    assert_eq!(
        again[0].analysis.claims[0]
            .blocker
            .as_ref()
            .map(|b| b.code.as_str()),
        Some("reshade_preset_exists")
    );

    let journal = Journal::new(&e.db, &e.backups);
    let id = id_of(&e, "Chromatix");
    // The user picks it again by hand in ReShade (an absolute path).
    let ini = std::fs::read_to_string(e.game.join("ReShade.ini")).expect("ini");
    let abs = e.game.join("Chromatix 2.0.ini").display().to_string();
    std::fs::write(
        e.game.join("ReShade.ini"),
        gtaforge_core::reshade::set_preset_path(&ini, &abs),
    )
    .expect("w");
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &id).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    assert!(!e.game.join("Chromatix 2.0.ini").exists());
    assert!(
        e.game.join("ReShade.ini").is_file(),
        "the user's ReShade.ini stays"
    );
    assert_eq!(
        preset_path(&e),
        r".\Mine.ini",
        "the preset before comes back"
    );

    // Its earlier preset is gone meanwhile: ReShade's default instead.
    install(&e, &[analyse(&e, "Chromatix", &BTreeMap::new())]);
    std::fs::remove_file(e.game.join("Mine.ini")).expect("rm");
    let id = id_of(&e, "Chromatix");
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &id).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    assert_eq!(preset_path(&e), gtaforge_core::reshade::DEFAULT_PRESET);
}

fn reshade_dll() -> Vec<u8> {
    let mut b = b"MZ".to_vec();
    b.extend(
        "crosire's ReShade post-processing injector for 64-bit"
            .encode_utf16()
            .flat_map(u16::to_le_bytes),
    );
    b
}

#[test]
fn reshade_from_the_archive_goes_in_as_an_asi_with_the_end_key() {
    let e = env();
    put(&e.downloads, "Pack/Look.ini", b"Techniques=A@A.fx\n");
    put(&e.downloads, "Pack/dxgi.dll", &reshade_dll());
    put(&e.game, "dinput8.dll", b"MZ loader");
    let mut batch = vec![analyse(&e, "Pack", &BTreeMap::new())];
    gtaforge_core::handlers::reshade_preset::annotate(&e.game, &mut batch);
    let c = &batch[0].analysis.claims[0];
    assert!(c.infos.iter().any(|n| n.code == "reshade_auto_asi"));
    assert!(!c.warnings.iter().any(|n| n.code == "reshade_not_installed"));
    install(&e, &batch);
    assert_eq!(
        std::fs::read(e.game.join("ReShade.asi")).expect("asi"),
        reshade_dll()
    );
    assert!(
        !e.game.join("dxgi.dll").exists(),
        "never under the proxy name"
    );
    let ini = std::fs::read_to_string(e.game.join("ReShade.ini")).expect("ini");
    assert!(ini.contains("KeyOverlay=35,0,0,0"), "{ini}");
    assert_eq!(
        gtaforge_core::reshade::preset_path(&ini).as_deref(),
        Some(r".\Look.ini")
    );
    let journal = Journal::new(&e.db, &e.backups);
    let id = id_of(&e, "Pack");
    let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &id).expect("plan");
    mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    assert!(!e.game.join("ReShade.asi").exists() && !e.game.join("Look.ini").exists());
}

#[test]
fn reshade_from_the_archive_is_left_out_when_unsafe_or_present() {
    // ReShade already there: the user's copy stays, the archive's is not used.
    let e = env();
    put(&e.downloads, "Pack/Look.ini", b"Techniques=A@A.fx\n");
    put(&e.downloads, "Pack/d3d11.dll", &reshade_dll());
    put(&e.game, "dinput8.dll", b"MZ loader");
    put(&e.game, "ReShade.asi", b"MZ users own");
    let mut batch = vec![analyse(&e, "Pack", &BTreeMap::new())];
    gtaforge_core::handlers::reshade_preset::annotate(&e.game, &mut batch);
    // `b"MZ users own"` is not ReShade by its resource, so ReShade counts
    // as missing here; give it a real one.
    std::fs::write(e.game.join("ReShade.asi"), reshade_dll()).expect("w");
    gtaforge_core::handlers::reshade_preset::annotate(&e.game, &mut batch);
    assert!(
        batch[0].analysis.claims[0]
            .infos
            .iter()
            .any(|n| n.code == "reshade_binary_kept")
    );
    install(&e, &batch);
    assert!(!e.game.join("d3d11.dll").exists());

    // No ASI loader: nothing moved or installed, a warning instead.
    let e = env();
    put(&e.downloads, "Pack/Look.ini", b"Techniques=A@A.fx\n");
    put(&e.downloads, "Pack/dxgi.dll", &reshade_dll());
    let mut batch = vec![analyse(&e, "Pack", &BTreeMap::new())];
    gtaforge_core::handlers::reshade_preset::annotate(&e.game, &mut batch);
    assert!(
        batch[0].analysis.claims[0]
            .warnings
            .iter()
            .any(|n| n.code == "reshade_no_loader")
    );
    install(&e, &batch);
    assert!(!e.game.join("ReShade.asi").exists() && !e.game.join("dxgi.dll").exists());
    assert!(e.game.join("Look.ini").is_file());
}
