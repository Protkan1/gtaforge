//! Map handler (M4, `docs/milestones/M4.md`): add-on map packs, MLO
//! interiors and the map part of house / garage mods.
//!
//! - A ready `dlc.rpf` that holds map files (`.ymap` placements or `.ytyp`
//!   archetypes, also inside nested archives) is a **map pack**. It is
//!   installed unchanged as its own LML pack, keeps its own device name and
//!   is never merged (owner answer 1). A pack with cars **and** map files is
//!   a map pack too (the vehicle handler leaves it alone).
//! - Loose map files are not installed yet (owner answer 4): files under a
//!   folder named like a game archive (`x64i.rpf/…`, `update.rpf/…`) or a
//!   readme that says to put them into one are a *map replacement* (type F,
//!   M5); other loose map files wait for the owner's test (type D).
//! - Menyoo / Map Editor `.xml` placements (type E) are recognised by their
//!   root element (A37) and explained, not installed (owner answer 3).

use std::collections::BTreeSet;
use std::io::{Read, Seek};

use crate::engine::{Claim, Handler, Note, PartDetail, PartKind};
use crate::modtree::{FileKind, ModFile, ModTree, RpfEncryption};
use crate::rpf::{Archive, EntryKind};
use crate::xmldom;

const SCORE_PACK: u8 = 95;
const SCORE_INCOMPLETE: u8 = 50;
const MAX_META: u64 = 4 << 20;
/// All file types of a map mod (for loose files).
const LOOSE_MAP_EXTS: [&str; 4] = ["ymap", "ytyp", "ybn", "ymf"];

/// Facts about one map pack.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapDetail {
    /// The pack, `ModFile::rel`.
    pub rel: String,
    /// `setup2.xml` `nameHash`.
    pub dlc_name: Option<String>,
    /// `setup2.xml` `deviceName` (lower case), e.g. `dlc_mymap`.
    pub device: Option<String>,
    pub ymaps: u32,
    pub ytyps: u32,
    /// Collision files (`.ybn`).
    pub collisions: u32,
    /// Models (`.ydr`, `.ydd`, `.yft`) and texture dictionaries (`.ytd`).
    pub models: u32,
    pub textures: u32,
    /// RPF archives the game opens for this pack (the pack and nested ones).
    pub archives: u32,
    /// The pack also registers cars (`VEHICLE_METADATA_FILE`).
    pub vehicles: bool,
    /// Other packs its `content.xml` reads from (A35).
    pub pack_refs: Vec<String>,
}

impl MapDetail {
    /// The pack facts conflicts and the install record use (pack name,
    /// packs it reads from), in the shape of a vehicle part.
    pub fn as_pack_detail(&self) -> crate::handlers::vehicle::VehicleDetail {
        crate::handlers::vehicle::VehicleDetail {
            source: crate::handlers::vehicle::VehicleSource::Pack {
                rel: self.rel.clone(),
            },
            dlc_name: self.dlc_name.clone(),
            models: Vec::new(),
            handling_items: 0,
            modkit_ids: Vec::new(),
            siren_ids: Vec::new(),
            light_ids: Vec::new(),
            archives: self.archives,
            large_resources: Vec::new(),
            has_name_text: false,
            pack_refs: self.pack_refs.clone(),
            own_pack: true,
            keep_apart: Vec::new(),
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct MapHandler;

impl Handler for MapHandler {
    fn id(&self) -> &'static str {
        "map"
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        tree.files
            .iter()
            .filter(|f| is_pack_file(f))
            .filter_map(|f| {
                let d = map_facts(tree, f)?;
                Some(claim_of(f, d))
            })
            .collect()
    }

    fn notes(&self, tree: &ModTree) -> Vec<Note> {
        let mut out = Vec::new();
        let packs: Vec<String> = tree
            .files
            .iter()
            .filter(|f| is_pack_file(f))
            .map(|f| f.dir().to_string())
            .collect();
        let loose: Vec<&ModFile> = tree
            .files
            .iter()
            .filter(|f| LOOSE_MAP_EXTS.contains(&ext_of(&f.rel).as_str()))
            .filter(|f| !packs.iter().any(|d| under(&f.rel, d)))
            .collect();
        if !loose.is_empty() {
            let names = short_list(loose.iter().map(|f| f.name()));
            if loose.iter().any(|f| in_game_archive_folder(&f.rel)) || readme_says_replace(tree) {
                out.push(Note::new("map_replacement", &[&names]));
            } else {
                out.push(Note::new("loose_map_wait", &[&names]));
            }
        }
        let menyoo: Vec<&str> = tree
            .files
            .iter()
            .filter(|f| matches!(&f.kind, FileKind::Xml { root } if placement_root(root)))
            .map(ModFile::name)
            .collect();
        if !menyoo.is_empty() {
            out.push(Note::new("menyoo_map", &[&short_list(menyoo.into_iter())]));
        }
        out
    }
}

/// Root elements of Menyoo / Map Editor placement files (A37).
fn placement_root(root: &str) -> bool {
    root.eq_ignore_ascii_case("SpoonerPlacements") || root.eq_ignore_ascii_case("Map")
}

fn is_pack_file(f: &ModFile) -> bool {
    f.name().eq_ignore_ascii_case("dlc.rpf")
        && matches!(
            f.kind,
            FileKind::Rpf {
                encryption: RpfEncryption::Open | RpfEncryption::None
            }
        )
}

/// True when `f` is a `dlc.rpf` with map content (the vehicle handler
/// leaves such packs to this handler).
pub fn is_map_pack(tree: &ModTree, f: &ModFile) -> bool {
    is_pack_file(f) && map_facts(tree, f).is_some()
}

/// The map facts of a pack, `None` when it holds no map files.
pub fn map_facts(tree: &ModTree, f: &ModFile) -> Option<MapDetail> {
    let file = std::fs::File::open(tree.path(&f.rel)).ok()?;
    let mut a = Archive::open(file).ok()?;
    let mut d = MapDetail {
        rel: f.rel.clone(),
        archives: 1,
        ..MapDetail::default()
    };
    scan(&mut a, &mut d, 0);
    if d.ymaps == 0 && d.ytyps == 0 {
        return None;
    }
    if let Some(setup) = parse_in(&mut a, "setup2.xml") {
        d.dlc_name = setup.text_at("nameHash").map(|s| s.trim().to_string());
        d.device = setup
            .text_at("deviceName")
            .map(|s| s.trim().to_ascii_lowercase());
    }
    if let Some(content) = parse_in(&mut a, "content.xml") {
        let mut refs = BTreeSet::new();
        if let Some(df) = content.child("dataFiles") {
            for item in df.children_named("Item") {
                if let Some(f) = item.text_at("filename")
                    && let Some(other) =
                        crate::handlers::vehicle::other_pack(f, d.device.as_deref())
                {
                    refs.insert(other);
                }
                if item
                    .text_at("fileType")
                    .is_some_and(|t| t.eq_ignore_ascii_case("VEHICLE_METADATA_FILE"))
                {
                    d.vehicles = true;
                }
            }
        }
        d.pack_refs = refs.into_iter().collect();
    }
    Some(d)
}

fn scan<R: Read + Seek>(a: &mut Archive<R>, d: &mut MapDetail, nesting: u32) {
    let items: Vec<_> = a
        .list()
        .into_iter()
        .map(|(id, e)| (id, e.name.to_ascii_lowercase(), e.kind))
        .collect();
    for (id, name, kind) in items {
        match ext_of(&name).as_str() {
            "ymap" => d.ymaps += 1,
            "ytyp" => d.ytyps += 1,
            "ybn" => d.collisions += 1,
            "ydr" | "ydd" | "yft" => d.models += 1,
            "ytd" => d.textures += 1,
            "rpf" if nesting < 4 => {
                if matches!(kind, EntryKind::Binary { .. }) {
                    d.archives += 1;
                    if let Ok(mut n) = a.open_nested(id) {
                        scan(&mut n, d, nesting + 1);
                    }
                }
            }
            _ => {}
        }
    }
}

fn parse_in<R: Read + Seek>(a: &mut Archive<R>, path: &str) -> Option<xmldom::Element> {
    let id = a.find(path)?;
    if a.entry(id).is_some_and(|e| e.kind.size() > MAX_META) {
        return None;
    }
    let bytes = a.read(id).ok()?;
    xmldom::parse(&String::from_utf8_lossy(&bytes)).ok()
}

fn claim_of(f: &ModFile, d: MapDetail) -> Claim {
    let title = d.dlc_name.clone().unwrap_or_else(|| {
        f.dir()
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("dlc")
            .to_string()
    });
    let mut warnings = Vec::new();
    let mut infos = Vec::new();
    if d.dlc_name.is_none() || d.device.is_none() {
        warnings.push(Note::new("setup2_missing", &[&f.rel]));
    }
    if d.vehicles {
        infos.push(Note::new("map_with_vehicles", &[&title]));
    }
    infos.push(Note::new("map_own_pack", &[&title]));
    let score = if warnings.is_empty() {
        SCORE_PACK
    } else {
        SCORE_INCOMPLETE
    };
    Claim {
        handler: "map".into(),
        kind: PartKind::MapAddon,
        title,
        files: vec![f.rel.clone()],
        ignored: Vec::new(),
        score,
        evidence: vec![Note::new(
            "map_files_found",
            &[&d.ymaps.to_string(), &d.ytyps.to_string()],
        )],
        warnings,
        infos,
        needs: vec!["lml".into()],
        question: None,
        blocker: None,
        detail: PartDetail::Map(Box::new(d)),
    }
}

fn ext_of(rel: &str) -> String {
    rel.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn under(rel: &str, dir: &str) -> bool {
    dir.is_empty() || rel.starts_with(&format!("{dir}/"))
}

/// A folder named like a game archive (`x64i.rpf`, `update.rpf`, …): the
/// files are meant to go into the game's own archives (OpenIV style).
fn in_game_archive_folder(rel: &str) -> bool {
    rel.split('/').rev().skip(1).any(|seg| {
        let s = seg.to_ascii_lowercase();
        s.ends_with(".rpf") && s != "dlc.rpf"
    })
}

/// The author's notes tell the user to put files into a game archive.
fn readme_says_replace(tree: &ModTree) -> bool {
    tree.files
        .iter()
        .filter(|f| matches!(f.kind, FileKind::Text) && ext_of(&f.rel) == "txt")
        .filter_map(|f| tree.read_text(&f.rel, 256 << 10).ok())
        .any(|t| {
            let t = t.to_ascii_lowercase();
            names_game_archive(&t)
                || (t.contains("update.rpf") && (t.contains(".ymap") || t.contains(".ytyp")))
        })
}

/// `x64<letter>.rpf` (the game's own archives) somewhere in `text`.
fn names_game_archive(text: &str) -> bool {
    text.match_indices("x64").any(|(i, _)| {
        let rest = &text.as_bytes()[i + 3..];
        rest.len() >= 5 && rest[0].is_ascii_lowercase() && &rest[1..5] == b".rpf"
    })
}

fn short_list<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let all: Vec<&str> = names.collect();
    let mut s = all.iter().take(5).copied().collect::<Vec<_>>().join(", ");
    if all.len() > 5 {
        s.push_str(&format!(" (+{})", all.len() - 5));
    }
    s
}
