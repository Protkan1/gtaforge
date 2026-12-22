//! M6, A105: loose add-on ped models become one pack per model that
//! GTAForge builds (peds.meta + PEDSTREAM_FILE archive), installed and
//! removed through the journal.

use std::path::{Path, PathBuf};

use gtaforge_core::db::Db;
use gtaforge_core::engine::{self, Handler, PartDetail, PartKind};
use gtaforge_core::handlers::ped::PedHandler;
use gtaforge_core::handlers::replace::ReplaceHandler;
use gtaforge_core::intake::{IntakeLimits, import};
use gtaforge_core::journal::Journal;
use gtaforge_core::mod_install::{self, BatchMod};
use gtaforge_core::modtree::ModTree;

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

/// A ped mod like Mai Shiranui V: outfits in folders, a ReadMe in a
/// Windows code page (a 0x95 bullet, not UTF-8).
fn ped_mod(e: &Env, readme: &[u8], models: &[(&str, &str)]) {
    for (dir, m) in models {
        for (ext, ver) in [("yft", 162), ("ydd", 165), ("ytd", 13), ("ymt", 2)] {
            put(
                &e.downloads,
                &format!("Ped Mod/{dir}/{m}.{ext}"),
                &rsc(ver, format!("{m}.{ext}").as_bytes()),
            );
        }
    }
    put(&e.downloads, "Ped Mod/ReadMe.txt", readme);
}

fn analyse(e: &Env) -> BatchMod {
    let imp = import(
        &e.downloads.join("Ped Mod"),
        &e.store,
        IntakeLimits::default(),
    )
    .expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let p = PedHandler::default();
    let r = ReplaceHandler::default();
    let analysis = engine::analyze(&[&p as &dyn Handler, &r], &tree);
    BatchMod {
        tree,
        analysis,
        mapped: Default::default(),
    }
}

const MAI_README: &[u8] =
    b"\x95 Added Kimono\n2. Add new peds. Set it Female and False (Is Streamed)\n";

#[test]
fn each_outfit_is_its_own_ped_pack_and_goes_without_a_trace() {
    let e = env();
    ped_mod(&e, MAI_README, &[("Korean", "Mai"), ("SNK", "MaiS")]);
    let m = analyse(&e);
    let peds: Vec<_> = m
        .analysis
        .claims
        .iter()
        .filter(|c| c.kind == PartKind::PedAddon)
        .collect();
    assert_eq!(
        peds.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(),
        ["Mai", "MaiS"]
    );
    for c in &peds {
        assert!(c.blocker.is_none() && c.question.is_none(), "{c:?}");
        assert_eq!(c.files.len(), 4);
    }
    assert!(
        !m.analysis.claims.iter().any(|c| c.handler == "replace"),
        "not a replacement"
    );

    let journal = Journal::new(&e.db, &e.backups);
    let before = walk(&e.game);
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &[m], &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");

    let folder = e.game.join("lml/gtaforge_gfped_mai");
    let ix = std::fs::read_to_string(folder.join("install.xml")).expect("xml");
    assert!(ix.contains("<DlcRpf>dlc.rpf</DlcRpf>"));
    let f = std::fs::File::open(folder.join("dlc.rpf")).expect("pack");
    let mut a = gtaforge_core::rpf::Archive::open(f).expect("open");
    let mut files = std::collections::BTreeMap::new();
    gtaforge_core::vehicle_pack::read_tree(&mut a, "", &mut files).expect("tree");
    let inner = "x64/models/cdimages/gfped_mai.rpf";
    for ext in ["yft", "ydd", "ytd", "ymt"] {
        assert!(
            files.contains_key(&format!("{inner}/Mai.{ext}")),
            "{ext}: {:?}",
            files.keys()
        );
    }
    assert!(
        !files.keys().any(|k| k.contains("MaiS")),
        "one model per pack"
    );
    let meta = String::from_utf8(files["common/data/peds.meta"].clone()).expect("utf8");
    assert!(meta.contains("<Name>Mai</Name>"));
    assert!(meta.contains("<Pedtype>CIVFEMALE</Pedtype>"));
    let content = String::from_utf8(files["content.xml"].clone()).expect("utf8");
    assert!(content.contains("<fileType>PED_METADATA_FILE</fileType>"));
    assert!(
        content.contains(
            "<filename>dlc_gfped_mai:/%PLATFORM%/models/cdimages/gfped_mai.rpf</filename>"
        )
    );
    assert!(content.contains("<fileType>PEDSTREAM_FILE</fileType>"));
    assert!(e.game.join("lml/gtaforge_gfped_mais/dlc.rpf").is_file());

    let list = mod_install::installed(&e.db).expect("list");
    assert_eq!(list.len(), 1);
    let parts: Vec<(&str, &[String])> = list[0]
        .parts
        .iter()
        .map(|p| (p.kind.as_str(), p.peds.as_slice()))
        .collect();
    assert_eq!(
        parts,
        [
            ("ped", &["Mai".to_string()][..]),
            ("ped", &["MaiS".to_string()][..])
        ]
    );
    assert!(
        list[0].parts.iter().all(|p| p.models.is_empty()),
        "peds are not cars"
    );
    for m in list {
        let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &m.id).expect("plan");
        mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    }
    assert_eq!(walk(&e.game), before, "game folder as before");
}

#[test]
fn each_ped_is_named_after_its_own_folder_and_shows_its_picture() {
    let e = env();
    ped_mod(
        &e,
        MAI_README,
        &[
            ("Korean Style Custom", "Mai"),
            ("Korean Style Custom", "MaiX"),
            ("SNK Shiranui Mai", "MaiS"),
        ],
    );
    put(
        &e.downloads,
        "Ped Mod/SNK Shiranui Mai/b.jpg",
        b"\xFF\xD8\xFF\xE0jpeg",
    );
    put(
        &e.downloads,
        "Ped Mod/SNK Shiranui Mai/a.png",
        b"\x89PNG\r\n\x1a\npng",
    );
    let m = analyse(&e);
    let detail = |t: &str| {
        let c = m
            .analysis
            .claims
            .iter()
            .find(|c| c.title == t)
            .expect("claim");
        let PartDetail::Map(d) = &c.detail else {
            panic!("detail")
        };
        (d.ped_label.clone(), d.ped_picture.clone())
    };
    assert_eq!(
        detail("MaiS"),
        (
            Some("SNK Shiranui Mai".to_string()),
            Some("SNK Shiranui Mai/a.png".to_string())
        )
    );
    // Two models in one folder: the folder says nothing about either.
    assert_eq!(detail("Mai"), (None, None));
}

#[test]
fn without_readme_settings_the_user_is_asked_and_streamed_is_blocked() {
    let e = env();
    ped_mod(&e, b"Have fun\n", &[("A", "Kira")]);
    let c = analyse(&e).analysis.claims.remove(0);
    let q = c.question.expect("asked");
    assert_eq!(q.code, "ped_gender");
    assert_eq!(q.key, "variant:ped:kira");

    let e = env();
    ped_mod(
        &e,
        b"Ped Type: male, Is streamed: False\n",
        &[("A", "Kira")],
    );
    let c = analyse(&e).analysis.claims.remove(0);
    assert!(c.blocker.is_none(), "male, not streamed: A106 template");
    assert!(c.question.is_none());

    let e = env();
    ped_mod(
        &e,
        b"Ped Type: female, Is streamed: True\n",
        &[("A", "Kira")],
    );
    let c = analyse(&e).analysis.claims.remove(0);
    assert_eq!(c.blocker.expect("blocked").code, "ped_streamed_unsupported");
    let PartDetail::Map(d) = c.detail else {
        panic!("detail")
    };
    assert_eq!(d.peds, ["Kira"]);
}

#[test]
fn a_large_texture_goes_into_the_pack_and_a_switched_off_outfit_stays_out() {
    let e = env();
    ped_mod(&e, MAI_README, &[("Korean", "Mai"), ("SNK", "MaiS")]);
    // Mai.ytd as in the real mod: 16 MiB or more, graphics flag byte 14 set.
    let mut big = b"RSC7".to_vec();
    big.extend_from_slice(&13u32.to_le_bytes());
    big.extend_from_slice(&0x0002_0000u32.to_le_bytes());
    big.extend_from_slice(&0xDE04_0C00u32.to_le_bytes());
    // A real deflate body of 16 MiB or more (stored blocks), as the pack
    // check inflates it.
    let raw: Vec<u8> = (0..17_000_000u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::none());
    std::io::Write::write_all(&mut enc, &raw).expect("deflate");
    big.extend(enc.finish().expect("deflate"));
    put(&e.downloads, "Ped Mod/Korean/Mai.ytd", &big);
    let imp = import(
        &e.downloads.join("Ped Mod"),
        &e.store,
        IntakeLimits::default(),
    )
    .expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let p = PedHandler {
        choices: [("ped-off:mais".to_string(), "skip".to_string())].into(),
    };
    let analysis = engine::analyze(&[&p as &dyn Handler], &tree);
    let mais = analysis
        .claims
        .iter()
        .find(|c| c.title == "MaiS")
        .expect("MaiS");
    assert!(mais.is_off());
    let mai = analysis
        .claims
        .iter()
        .find(|c| c.title == "Mai")
        .expect("Mai");
    assert!(mai.blocker.is_none(), "{:?}", mai.blocker);
    let m = BatchMod {
        tree,
        analysis,
        mapped: Default::default(),
    };
    let journal = Journal::new(&e.db, &e.backups);
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &[m], &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    assert!(
        !e.game.join("lml/gtaforge_gfped_mais").exists(),
        "switched off"
    );
    let f = std::fs::File::open(e.game.join("lml/gtaforge_gfped_mai/dlc.rpf")).expect("pack");
    let mut a = gtaforge_core::rpf::Archive::open(f).expect("open");
    let mut files = std::collections::BTreeMap::new();
    gtaforge_core::vehicle_pack::read_tree(&mut a, "", &mut files).expect("tree");
    assert!(
        files["x64/models/cdimages/gfped_mai.rpf/Mai.ytd"] == big,
        "large texture byte for byte"
    );
}

/// Spider-Man as shipped: male outfits (the user answers), two in folders
/// of the same name, and "Closed Eyes" textures beside some of them.
#[test]
fn male_outfits_get_the_male_entry_and_closed_eyes_is_a_choice() {
    let e = env();
    ped_mod(
        &e,
        b"Import all files into peds.rpf\n",
        &[
            ("Homecoming", "SM_Home"),
            ("Unmasked/Homecoming", "SM_HomeU"),
        ],
    );
    let closed = rsc(13, b"closed eyes");
    put(
        &e.downloads,
        "Ped Mod/Homecoming/Closed Eyes/SM_Home.ytd",
        &closed,
    );
    let imp = import(
        &e.downloads.join("Ped Mod"),
        &e.store,
        IntakeLimits::default(),
    )
    .expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let p = PedHandler {
        choices: [
            // One answer for the whole mod (the card's question).
            ("ped-gender".to_string(), "male".to_string()),
            ("ped-alt:sm_home".to_string(), "on".to_string()),
        ]
        .into(),
    };
    let analysis = engine::analyze(&[&p as &dyn Handler], &tree);
    assert!(analysis.unclaimed.is_empty(), "{:?}", analysis.unclaimed);
    let labels: Vec<_> = analysis
        .claims
        .iter()
        .map(|c| {
            let PartDetail::Map(d) = &c.detail else {
                panic!("detail")
            };
            (
                c.title.clone(),
                d.ped_label.clone(),
                d.ped_alt.clone(),
                d.ped_male,
            )
        })
        .collect();
    assert_eq!(
        labels,
        [
            (
                "SM_Home".to_string(),
                Some("Homecoming".to_string()),
                Some("Closed Eyes".to_string()),
                true
            ),
            (
                "SM_HomeU".to_string(),
                Some("Unmasked / Homecoming".to_string()),
                None,
                true
            ),
        ]
    );
    assert!(analysis.claims.iter().all(|c| c.blocker.is_none()));
    let m = BatchMod {
        tree,
        analysis,
        mapped: Default::default(),
    };
    let journal = Journal::new(&e.db, &e.backups);
    let before = walk(&e.game);
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &[m], &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    let f = std::fs::File::open(e.game.join("lml/gtaforge_gfped_sm_home/dlc.rpf")).expect("pack");
    let mut a = gtaforge_core::rpf::Archive::open(f).expect("open");
    let mut files = std::collections::BTreeMap::new();
    gtaforge_core::vehicle_pack::read_tree(&mut a, "", &mut files).expect("tree");
    assert!(
        files["x64/models/cdimages/gfped_sm_home.rpf/SM_Home.ytd"] == closed,
        "the closed-eyes texture, under the model's name"
    );
    let meta = String::from_utf8(files["common/data/peds.meta"].clone()).expect("utf8");
    assert!(meta.contains("<Name>SM_Home</Name>"));
    assert!(meta.contains("<Pedtype>CIVMALE</Pedtype>"));
    assert!(meta.contains("<MovementClipSet>move_m@generic</MovementClipSet>"));
    assert!(meta.contains("<IsStreamedGfx value=\"false\" />"));
    assert!(!meta.contains("FEMALE") && !meta.contains("move_f@"));
    for m in mod_install::installed(&e.db).expect("list") {
        let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &m.id).expect("plan");
        mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    }
    assert_eq!(walk(&e.game), before, "game folder as before");
}

/// A110: an owner entry about one outfit's own file finds that outfit only
/// (the whole mod is not marked); the real list names the Unmasked model.
#[test]
fn an_outfit_entry_finds_only_that_outfit() {
    use gtaforge_core::compat::{self, KnownIssue};
    let e = env();
    ped_mod(
        &e,
        b"Import all files into peds.rpf\n",
        &[
            ("Homecoming", "SM_Home"),
            ("Unmasked/Homecoming", "SM_HomeU"),
        ],
    );
    let imp = import(
        &e.downloads.join("Ped Mod"),
        &e.store,
        IntakeLimits::default(),
    )
    .expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let p = PedHandler {
        choices: [("ped-gender".to_string(), "male".to_string())].into(),
    };
    let analysis = engine::analyze(&[&p as &dyn Handler], &tree);
    let ydd = tree
        .files
        .iter()
        .find(|f| f.rel.ends_with("SM_HomeU.ydd"))
        .expect("ydd");
    let sha = compat::cached_sha256(&tree.path(&ydd.rel)).expect("sha");
    let entry = KnownIssue {
        sha256: sha,
        size: Some(ydd.size),
        name: "test".into(),
        no_patch: false,
        patch_fixes: false,
        note: None,
        note_en: None,
        issue_en: None,
        builds: serde_json::from_str(r#"{"listed":[3889]}"#).expect("builds"),
        verdict: compat::Verdict::default(),
        issue: "hangs".into(),
        source: "test".into(),
        outfit: true,
        package: false,
    };
    let entries = [entry];
    let hits = compat::outfit_hits(&tree, &analysis, &entries);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].1, "SM_HomeU");
    // Outfit entries are not mod-wide entries.
    assert!(compat::known_issues().iter().all(|i| !i.outfit));
    assert!(
        compat::outfit_known_issues()
            .iter()
            .any(|i| i.size == Some(933_267))
    );
    // A114 closed: Lara Style II works (tested), installed ticked, with a
    // note about one load error on the first start; keyed by a texture.
    assert!(
        compat::outfit_known_issues()
            .iter()
            .all(|i| !i.name.contains("LaraX"))
    );
    assert!(
        compat::known_issues()
            .iter()
            .any(|i| i.size == Some(1_635_649)
                && i.verdict == compat::Verdict::Works
                && i.note.is_some())
    );
}

/// A streamed female ped like Lara Style II (A114): `<model>.yft`,
/// `<model>.ymt` and a folder of component files; extras that replace
/// component files; Menyoo saved outfits.
fn streamed_mod(e: &Env) {
    let base = "Ped Mod/Lara (Add-On Ped)";
    for (f, v) in [("LaraX.yft", 162), ("LaraX.ymt", 2)] {
        put(&e.downloads, &format!("{base}/{f}"), &rsc(v, f.as_bytes()));
    }
    for f in [
        "head_000_r.ydd",
        "head_diff_000_a_whi.ytd",
        "accs_001_u.ydd",
        "accs_002_u.ydd",
        "accs_diff_002_a_uni.ytd",
        "berd_001_u.ydd",
        "uppr_diff_000_d_whi.ytd",
        "uppr_diff_000_e_whi.ytd",
    ] {
        put(
            &e.downloads,
            &format!("{base}/LaraX/{f}"),
            &rsc(165, f.as_bytes()),
        );
    }
    let extra = |dir: &str, f: &str| {
        put(
            &e.downloads,
            &format!("Ped Mod/Extras/{dir}/{f}"),
            &rsc(165, format!("{dir} {f}").as_bytes()),
        );
    };
    extra("Alternative Denim Jacket", "accs_002_u.ydd");
    extra("Alternative Denim Jacket", "accs_diff_002_a_uni.ytd");
    extra("Weapon Holster", "accs_001_u.ydd");
    extra("Weapon Holster", "accs_002_u.ydd");
    extra("Alternative Sunglasses", "berd_001_u.ydd");
    extra(
        "Texture Alternative/Off Shoulder Top/Part 01",
        "uppr_diff_000_d_whi.ytd",
    );
    extra(
        "Texture Alternative/Off Shoulder Top/Part 02",
        "uppr_diff_000_e_whi.ytd",
    );
    put(
        &e.downloads,
        "Ped Mod/Extras/Outfits Preset (Menyoo PC)/Lara - Yoga.xml",
        b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n<OutfitPedData>\n</OutfitPedData>\n",
    );
    put(
        &e.downloads,
        "Ped Mod/01-Readme.txt",
        b"Model Name: LaraX\nPed Type: Female\nIs Streamed: True\n",
    );
}

fn analyse_with(e: &Env, choices: &[(&str, &str)]) -> BatchMod {
    let imp = import(
        &e.downloads.join("Ped Mod"),
        &e.store,
        IntakeLimits::default(),
    )
    .expect("import");
    let tree = ModTree::from_import(&imp).expect("tree");
    let p = PedHandler {
        choices: choices
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect(),
    };
    let r = ReplaceHandler::default();
    let analysis = engine::analyze(&[&p as &dyn Handler, &r], &tree);
    BatchMod {
        tree,
        analysis,
        mapped: Default::default(),
    }
}

#[test]
fn a_streamed_ped_installs_with_its_folder_and_chosen_extras() {
    let e = env();
    streamed_mod(&e);
    let m = analyse_with(
        &e,
        &[
            ("ped-part:larax:extras_alternative_denim_jacket", "on"),
            // Shares accs_002 with the jacket: the jacket (first) wins.
            ("ped-part:larax:extras_weapon_holster", "on"),
            (
                "ped-part:larax:extras_texture_alternative_off_shoulder_top",
                "on",
            ),
        ],
    );
    assert!(
        m.analysis.unclaimed.is_empty(),
        "{:?}",
        m.analysis.unclaimed
    );
    let c = m
        .analysis
        .claims
        .iter()
        .find(|c| c.kind == PartKind::PedAddon)
        .expect("ped");
    assert_eq!(c.title, "LaraX");
    assert!(c.blocker.is_none() && c.question.is_none(), "{c:?}");
    // A114 closed (owner game test): no "untested" warning any more.
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    // A known-issue outfit entry keyed by `<model>.ymt` (A114) can match.
    assert!(
        c.files.iter().any(|f| f.ends_with("LaraX.ymt")),
        "{:?}",
        c.files
    );
    let PartDetail::Map(d) = &c.detail else {
        panic!("map detail")
    };
    assert!(d.ped_streamed && !d.ped_male);
    let parts: Vec<(&str, &str, bool, bool)> = d
        .ped_parts
        .iter()
        .map(|p| (p.key.as_str(), p.label.as_str(), p.texture, p.on))
        .collect();
    assert_eq!(
        parts,
        [
            (
                "extras_alternative_denim_jacket",
                "Denim Jacket",
                false,
                true
            ),
            ("extras_alternative_sunglasses", "Sunglasses", false, false),
            (
                "extras_texture_alternative_off_shoulder_top",
                "Off Shoulder Top",
                true,
                true
            ),
            ("extras_weapon_holster", "Weapon Holster", false, false),
        ]
    );
    assert_eq!(d.ped_parts[0].excludes, ["extras_weapon_holster"]);
    let outfits = m
        .analysis
        .claims
        .iter()
        .find(|c| c.kind == PartKind::MenyooPlacement)
        .expect("outfits");
    assert!(outfits.blocker.is_none());

    let journal = Journal::new(&e.db, &e.backups);
    let before = walk(&e.game);
    let p = mod_install::prepare_install(&e.db, &e.game, &e.work, &[m], &[], 10).expect("prepare");
    mod_install::commit_install(&e.db, &journal, &e.game, p).expect("commit");
    let f = std::fs::File::open(e.game.join("lml/gtaforge_gfped_larax/dlc.rpf")).expect("pack");
    let mut a = gtaforge_core::rpf::Archive::open(f).expect("open");
    let mut files = std::collections::BTreeMap::new();
    gtaforge_core::vehicle_pack::read_tree(&mut a, "", &mut files).expect("tree");
    let inner = "x64/models/cdimages/gfped_larax.rpf";
    let body = |k: &str| files.get(&format!("{inner}/{k}")).cloned().expect(k);
    assert_eq!(body("LaraX.ymt"), rsc(2, b"LaraX.ymt"));
    assert_eq!(body("LaraX/head_000_r.ydd"), rsc(165, b"head_000_r.ydd"));
    assert_eq!(
        body("LaraX/accs_002_u.ydd"),
        rsc(165, b"Alternative Denim Jacket accs_002_u.ydd")
    );
    assert_eq!(body("LaraX/accs_001_u.ydd"), rsc(165, b"accs_001_u.ydd"));
    // Part 01 and Part 02 together.
    assert_eq!(
        body("LaraX/uppr_diff_000_d_whi.ytd"),
        rsc(
            165,
            b"Texture Alternative/Off Shoulder Top/Part 01 uppr_diff_000_d_whi.ytd"
        )
    );
    assert_eq!(
        body("LaraX/uppr_diff_000_e_whi.ytd"),
        rsc(
            165,
            b"Texture Alternative/Off Shoulder Top/Part 02 uppr_diff_000_e_whi.ytd"
        )
    );
    let meta = String::from_utf8(files["common/data/peds.meta"].clone()).expect("utf8");
    assert!(meta.contains("<Name>LaraX</Name>"));
    assert!(meta.contains("<IsStreamedGfx value=\"true\" />"));
    assert!(meta.contains("<Pedtype>CIVFEMALE</Pedtype>"));
    assert!(e.game.join("menyooStuff/Outfit/Lara - Yoga.xml").is_file());

    for m in mod_install::installed(&e.db).expect("list") {
        let p = mod_install::prepare_uninstall(&e.db, &e.game, &e.work, &m.id).expect("plan");
        mod_install::commit_uninstall(&e.db, &journal, &e.game, p).expect("remove");
    }
    assert_eq!(walk(&e.game), before, "game folder as before");
}
