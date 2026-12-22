//! Map handler (M4, `docs/milestones/M4.md`): add-on map packs, MLO
//! interiors and the map part of house / garage mods.
//!
//! - A ready `dlc.rpf` that holds map files (`.ymap` placements or `.ytyp`
//!   archetypes, also inside nested archives) is a **map pack**. It is
//!   installed unchanged as its own LML pack, keeps its own device name and
//!   is never merged (owner answer 1). A pack with cars **and** map files is
//!   a map pack too (the vehicle handler leaves it alone).
//! - Loose map files (M5d, A79): placements (`.ymap`), archetypes
//!   (`.ytyp`), new collision and the models / textures next to them go into
//!   a small pack GTAForge builds (`dlc.rpf` with one overlay `RPF_FILE`,
//!   loaded by LML `<DlcRpf>`; a new `.ymap` verified in M5d M2b). A
//!   collision file named after a base map block (`crate::map_names`) is a
//!   replace part by name instead (replace handler, verified A77). A loose
//!   `.ymap` named after a base block also goes into the pack (overlay,
//!   verified A79). `hei_*` files get a warning (A78).
//! - Menyoo placements (`SpoonerPlacements` `.xml`, type E) are installed
//!   into `menyooStuff/Spooner/` (owner, 2026-12-01; A38): Menyoo loads them
//!   from its menu, it has no documented autoload. Map Editor `.xml` (root
//!   `Map`) is only explained until its folder is confirmed (A38).
//! - An `.oiv` package whose only work is to create a map pack
//!   (`update\x64\dlcpacks\<name>\dlc.rpf` from loose files) and to list it
//!   in `dlclist.xml` is built into that pack by GTAForge (A39); LML loads
//!   it, so the `dlclist.xml` edit is not needed. Any other OIV step blocks
//!   the part (OIV packages in general: M6).
//! - Two packs with one name in different folders (High / Ultra, ...) are
//!   variants: the shallower one wins, equal depth asks the user.
//! - A `dlc.rpf` GTAForge cannot read (NG / AES encryption; keys are out of
//!   scope) is installed unchanged as its own LML pack too, with a warning
//!   that its content was not checked (A48).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};

use crate::engine::{
    Choice as QChoice, Claim, Handler, Ignored, Note, PartDetail, PartKind, Question,
};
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
    /// For a pack GTAForge builds from an OIV package (A39): what goes into
    /// `dlc.rpf` (path inside, nested archives as `a.rpf/b`) from which mod
    /// file. Empty for a ready `dlc.rpf` (`rel`).
    #[serde(default)]
    pub build: Vec<BuildEntry>,
    /// The pack is encrypted: nothing inside it was read (A48).
    #[serde(default)]
    pub unchecked: bool,
    /// GTAForge builds this pack from loose map files and writes its
    /// `content.xml` / `setup2.xml` itself (M5d, A79); `build` lists the files.
    #[serde(default)]
    pub generated: bool,
    /// Online-map variants (`hei_*` map files, A78) in the pack.
    #[serde(default)]
    pub online: u32,
    /// A pack of add-on peds GTAForge builds (A105): their model names,
    /// which are also their spawn names. The pack then holds a generated
    /// `peds.meta` and one `PEDSTREAM_FILE` archive instead of a map.
    #[serde(default)]
    pub peds: Vec<String>,
    /// What this ped is, for its tick box: the name of the outfit's own
    /// folder (Mai Shiranui: "Korean Style Custom"); `None` when the model
    /// does not have a folder of its own.
    #[serde(default)]
    pub ped_label: Option<String>,
    /// A picture next to the model in its own folder (`ModFile::rel`).
    #[serde(default)]
    pub ped_picture: Option<String>,
    /// A ready add-on weapon pack (M6): the `CWeaponInfo` names of its
    /// `WEAPONINFO_FILE`s, which are the spawn names (`WEAPON_…`).
    #[serde(default)]
    pub weapons: Vec<String>,
    /// The ped is male: its `peds.meta` entry is the male template (A106).
    #[serde(default)]
    pub ped_male: bool,
    /// Name of the folder with an alternative texture of the model (Spider-
    /// Man's "Closed Eyes"): offered as a tick box, `ped-alt:<model>`.
    #[serde(default)]
    pub ped_alt: Option<String>,
    /// A streamed ped (A111, A114): its component files sit in a folder
    /// named like the model inside the ped archive; `IsStreamedGfx` true.
    #[serde(default)]
    pub ped_streamed: bool,
    /// Alternative component files of a streamed ped (Lara's "Extras"),
    /// each a tick box `ped-part:<model>:<key>`; the mod's own files are the
    /// default.
    #[serde(default)]
    pub ped_parts: Vec<PedPart>,
    /// A ready add-on sound pack (A115): the sound names a car's
    /// `audioNameHash` can use.
    #[serde(default)]
    pub sounds: Vec<String>,
}

/// One set of alternative component files of a streamed ped (A114).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PedPart {
    /// Answer key part: `ped-part:<model>:<key>`.
    pub key: String,
    /// The folder's name, plain ("Denim Jacket").
    pub label: String,
    /// Texture-only alternative (only `.ytd` files).
    pub texture: bool,
    /// Installed instead of the mod's own files.
    pub on: bool,
    /// Keys of the other sets that replace one of the same files: only one
    /// of them can be on.
    pub excludes: Vec<String>,
}

/// One file of a pack GTAForge builds (A39).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildEntry {
    /// Path inside `dlc.rpf`, `/`-separated.
    pub path: String,
    /// `ModFile::rel` of the source.
    pub source: String,
}

/// A Menyoo placement file to put into `menyooStuff/Spooner/` (A38).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementDetail {
    /// The file, `ModFile::rel`.
    pub rel: String,
    /// Game-relative target, `menyooStuff/Spooner/<name>.xml`.
    pub target: String,
    /// `<Placement>` / `<MapObject>` entries in it.
    pub placements: u32,
    /// `menyoo` (default), `mapEditor` or `menyooOutfit` (A114).
    #[serde(default)]
    pub tool: String,
    /// Further files of the same part (Menyoo outfits, A114).
    #[serde(default)]
    pub more: Vec<PlacementFile>,
}

/// One more file of a placement part.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementFile {
    pub rel: String,
    pub target: String,
}

/// Where Map Editor loads maps from on start: `MapEditor.dll` itself names
/// `scripts\AutoloadMaps` (checked 2026-12-01, A38).
pub const AUTOLOAD_DIR: &str = "scripts/AutoloadMaps";

/// Where Menyoo keeps its placement files (A38).
pub const SPOONER_DIR: &str = "menyooStuff/Spooner";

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
            peds: self.peds.clone(),
            ped_label: self.ped_label.clone(),
            weapons: self.weapons.clone(),
        }
    }
}

/// The map handler; `choices` holds the user's variant answers (group key
/// -> chosen folder), as for cars.
#[derive(Debug, Default, Clone)]
pub struct MapHandler {
    pub choices: BTreeMap<String, String>,
}

impl Handler for MapHandler {
    fn id(&self) -> &'static str {
        "map"
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        let excluded = crate::handlers::vehicle::variant_roots(tree);
        let skip = |rel: &str| excluded.iter().any(|(d, _)| under(rel, d));
        // (group key, folder, claim)
        let mut cands: Vec<(String, String, Claim)> = Vec::new();
        for f in tree
            .files
            .iter()
            .filter(|f| is_pack_file(f) && !skip(&f.rel))
        {
            if let Some(d) = map_facts(tree, f) {
                let key = group_key(&d);
                cands.push((key, f.dir().to_string(), claim_of(f, d)));
            }
        }
        for f in tree
            .files
            .iter()
            .filter(|f| is_unreadable_pack(f) && !skip(&f.rel))
        {
            let c = unchecked_claim(tree, f);
            if let PartDetail::Map(d) = &c.detail {
                cands.push((group_key(d), f.dir().to_string(), c));
            }
        }
        if let Some(c) = loose_claim(tree, &skip) {
            let dir = c.files[0]
                .rsplit_once('/')
                .map_or("", |(d, _)| d)
                .to_string();
            cands.push((group_key_of(&c), dir, c));
        }
        for (dir, c) in oiv_claims(tree) {
            if skip(&dir) || left_to_oiv(tree, &dir, &c) {
                continue;
            }
            if let PartDetail::Map(d) = &c.detail {
                cands.push((group_key(d), dir, c));
            }
        }
        let mut groups: BTreeMap<String, Vec<(String, Claim)>> = BTreeMap::new();
        for (key, dir, c) in cands {
            groups.entry(key).or_default().push((dir, c));
        }
        let mut claims = Vec::new();
        let mut ignored = Vec::new();
        for (key, mut group) in groups {
            group.sort_by(|a, b| depth(&a.0).cmp(&depth(&b.0)).then_with(|| a.0.cmp(&b.0)));
            let (pick, question) = match self.choices.get(&key) {
                Some(r) if group.iter().any(|(d, _)| d == r) => {
                    (group.iter().position(|(d, _)| d == r).unwrap_or(0), None)
                }
                _ if group.len() == 1 => (0, None),
                _ if depth(&group[0].0) < depth(&group[1].0) => (0, None),
                _ => (
                    0,
                    Some(Question {
                        key: format!("{}{key}", crate::answers::VARIANT),
                        code: "choose_variant".into(),
                        options: group
                            .iter()
                            .map(|(d, _)| QChoice {
                                id: d.clone(),
                                label: Note::new("variant_folder", &[d]),
                            })
                            .collect(),
                        suggested: None,
                    }),
                ),
            };
            let (dir, mut claim) = group.remove(pick);
            for (other, c) in &group {
                for rel in &c.files {
                    ignored.push(Ignored {
                        rel: rel.clone(),
                        reason: Note::new("variant_alternative", &[other, &dir]),
                    });
                }
            }
            if !group.is_empty() && question.is_none() {
                claim.evidence.push(Note::new("variant_chosen", &[&dir]));
            }
            claim.question = question;
            claims.push(claim);
        }
        for f in tree.files.iter().filter(|f| !skip(&f.rel)) {
            if matches!(&f.kind, FileKind::Xml { root } if root.eq_ignore_ascii_case("SpoonerPlacements"))
            {
                claims.push(placement_claim(tree, f));
            } else if matches!(&f.kind, FileKind::Xml { root } if root.eq_ignore_ascii_case("Map"))
                && let Some(c) = map_editor_claim(tree, f)
            {
                claims.push(c);
            }
        }
        if let Some(first) = claims.first_mut() {
            for f in &tree.files {
                if let Some((d, code)) = excluded.iter().find(|(d, _)| under(&f.rel, d)) {
                    ignored.push(Ignored {
                        rel: f.rel.clone(),
                        reason: Note::new(code, &[d]),
                    });
                }
            }
            first.ignored = ignored;
        }
        claims
    }

    fn notes(&self, tree: &ModTree) -> Vec<Note> {
        let mut out = Vec::new();
        let excluded = crate::handlers::vehicle::variant_roots(tree);
        let packs: Vec<String> = tree
            .files
            .iter()
            .filter(|f| is_pack_file(f))
            .map(|f| f.dir().to_string())
            .chain(oiv_dirs(tree))
            .chain(excluded.into_iter().map(|(d, _)| d))
            .collect();
        let loose: Vec<&ModFile> = tree
            .files
            .iter()
            .filter(|f| LOOSE_MAP_EXTS.contains(&ext_of(&f.rel).as_str()))
            .filter(|f| !packs.iter().any(|d| under(&f.rel, d)))
            .collect();
        // Loose map files no part takes: collision files only, neither named
        // after a base map block nor next to a placement (M5d).
        let left: Vec<&&ModFile> = loose
            .iter()
            .filter(|f| !crate::map_names::is_game_map_name(f.name()))
            .collect();
        if !left.is_empty() && !loose.iter().any(|f| is_placement_ext(&f.rel)) {
            let names = short_list(left.iter().map(|f| f.name()));
            out.push(Note::new("loose_map_wait", &[&names]));
        }
        out
    }
}

fn group_key_of(c: &Claim) -> String {
    match &c.detail {
        PartDetail::Map(d) => group_key(d),
        _ => c.title.clone(),
    }
}

/// `.ymap` / `.ytyp`: the files that make a loose map (M5d).
fn is_placement_ext(rel: &str) -> bool {
    matches!(ext_of(rel).as_str(), "ymap" | "ytyp")
}

/// Model and texture files that may belong to a loose map.
const LOOSE_MODEL_EXTS: [&str; 4] = ["ydr", "ydd", "yft", "ytd"];

/// The pack name of a loose map: `gfmap_<first placement>_<6 hex>`, the hex
/// from the file names so two mods with one first file still differ.
fn loose_pack_name(files: &[&ModFile]) -> String {
    let first = files
        .iter()
        .filter(|f| is_placement_ext(&f.rel))
        .map(|f| f.name().to_ascii_lowercase())
        .min()
        .unwrap_or_default();
    let stem: String = first
        .rsplit_once('.')
        .map_or(first.as_str(), |(s, _)| s)
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(24)
        .collect();
    let mut names: Vec<String> = files
        .iter()
        .map(|f| f.name().to_ascii_lowercase())
        .collect();
    names.sort();
    let h = crate::hash::sha256_bytes(names.join("\n").as_bytes());
    format!("gfmap_{stem}_{}", &h[..6])
}

/// The pack GTAForge builds from a mod's loose map files (M5d, A79).
fn loose_claim(tree: &ModTree, skip: &dyn Fn(&str) -> bool) -> Option<Claim> {
    let packs: Vec<String> = tree
        .files
        .iter()
        .filter(|f| f.name().eq_ignore_ascii_case("dlc.rpf"))
        .map(|f| f.dir().to_string())
        .chain(oiv_dirs(tree))
        .collect();
    let free = |f: &&ModFile| {
        !skip(&f.rel)
            && !packs.iter().any(|d| under(&f.rel, d))
            && matches!(f.kind, FileKind::Resource { .. })
    };
    let placements: Vec<&ModFile> = tree
        .files
        .iter()
        .filter(free)
        .filter(|f| is_placement_ext(&f.rel))
        .collect();
    if placements.is_empty() {
        return None;
    }
    let dirs: BTreeSet<&str> = placements.iter().map(|f| f.dir()).collect();
    let mut files: Vec<&ModFile> = tree
        .files
        .iter()
        .filter(free)
        .filter(|f| {
            let ext = ext_of(&f.rel);
            match ext.as_str() {
                "ymap" | "ytyp" => true,
                // Collision named after a base block: a replace part (A77).
                "ybn" => !crate::map_names::is_game_map_name(f.name()),
                e if LOOSE_MODEL_EXTS.contains(&e) => {
                    dirs.contains(f.dir())
                        && crate::handlers::replace::match_name(f.name()).is_none()
                }
                _ => false,
            }
        })
        .collect();
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    let name = loose_pack_name(&files);
    let inner = format!("x64/levels/gta5/{name}.rpf");
    let mut d = MapDetail {
        rel: files[0].rel.clone(),
        dlc_name: Some(name.clone()),
        device: Some(format!("dlc_{name}")),
        archives: 2,
        generated: true,
        ..MapDetail::default()
    };
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    let mut dupes = Vec::new();
    for f in &files {
        let n = f.name().to_ascii_lowercase();
        if let Some(other) = seen.insert(n.clone(), f.rel.as_str()) {
            dupes.push(format!("{other}, {}", f.rel));
        }
        match ext_of(&n).as_str() {
            "ymap" => d.ymaps += 1,
            "ytyp" => d.ytyps += 1,
            "ybn" => d.collisions += 1,
            "ydr" | "ydd" | "yft" => d.models += 1,
            "ytd" => d.textures += 1,
            _ => {}
        }
        if crate::map_names::is_online_variant(&n) {
            d.online += 1;
        }
        d.build.push(BuildEntry {
            path: format!("{inner}/{}", f.name()),
            source: f.rel.clone(),
        });
    }
    let large: Vec<&str> = files
        .iter()
        .filter(|f| !can_store(tree, f))
        .map(|f| f.name())
        .collect();
    let blocker = if !dupes.is_empty() {
        Some(Note::new("map_loose_duplicate", &[&dupes.join("; ")]))
    } else if !large.is_empty() {
        Some(Note::new(
            "oiv_large_resource",
            &[&short_list(large.into_iter())],
        ))
    } else {
        None
    };
    // Game-named placements and new archetypes in this pack: verified (A79,
    // M5d loose Pink Cage test).
    let infos = vec![Note::new("map_loose_built", &[&name])];
    let mut warnings = Vec::new();
    if d.online > 0 {
        let online: Vec<&str> = files
            .iter()
            .filter(|f| crate::map_names::is_online_variant(f.name()))
            .map(|f| f.name())
            .collect();
        warnings.push(Note::new(
            "map_online_variant",
            &[&short_list(online.into_iter())],
        ));
    }
    let title = files
        .iter()
        .find(|f| is_placement_ext(&f.rel))
        .map_or_else(|| name.clone(), |f| f.name().to_string());
    Some(Claim {
        handler: "map".into(),
        kind: PartKind::MapAddon,
        title,
        files: files.iter().map(|f| f.rel.clone()).collect(),
        ignored: Vec::new(),
        score: SCORE_PACK,
        evidence: vec![Note::new(
            "map_files_found",
            &[&d.ymaps.to_string(), &d.ytyps.to_string()],
        )],
        warnings,
        infos,
        needs: vec!["lml".into()],
        answered: None,
        question: None,
        blocker,
        detail: PartDetail::Map(Box::new(d)),
    })
}

/// `content.xml` of a pack GTAForge builds from loose map files: one
/// overlay `RPF_FILE`, enabled at startup (the layout of M5d rounds B/C).
pub fn loose_content_xml(name: &str) -> String {
    let f = format!("dlc_{name}:/%PLATFORM%/levels/gta5/{name}.rpf");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CDataFileMgr__ContentsOfDataFileXml>\n  <disabledFiles />\n  <includedXmlFiles />\n  <includedDataFiles />\n  <dataFiles>\n    <Item>\n      <filename>{f}</filename>\n      <fileType>RPF_FILE</fileType>\n      <overlay value=\"true\" />\n      <disabled value=\"true\" />\n      <persistent value=\"true\" />\n    </Item>\n  </dataFiles>\n  <contentChangeSets>\n    <Item>\n      <changeSetName>{name}_AUTOGEN</changeSetName>\n      <mapChangeSetData />\n      <filesToInvalidate />\n      <filesToDisable />\n      <filesToEnable>\n        <Item>{f}</Item>\n      </filesToEnable>\n      <txdToLoad />\n      <txdToUnload />\n      <residentResources />\n      <unregisterResources />\n      <requiresLoadingScreen value=\"false\" />\n    </Item>\n  </contentChangeSets>\n  <patchFiles />\n</CDataFileMgr__ContentsOfDataFileXml>\n"
    )
}

/// `setup2.xml` of a pack GTAForge builds from loose map files.
pub fn loose_setup2_xml(name: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<SSetupData>\n  <deviceName>dlc_{name}</deviceName>\n  <datFile>content.xml</datFile>\n  <timeStamp>00/00/0000 00:00</timeStamp>\n  <nameHash>{name}</nameHash>\n  <contentChangeSets />\n  <contentChangeSetGroups>\n    <Item>\n      <NameHash>GROUP_STARTUP</NameHash>\n      <ContentChangeSets>\n        <Item>{name}_AUTOGEN</Item>\n      </ContentChangeSets>\n    </Item>\n  </contentChangeSetGroups>\n  <startupScript />\n  <scriptCallstackSize value=\"0\" />\n  <type>EXTRACONTENT_COMPAT_PACK</type>\n  <order value=\"70\" />\n  <minorOrder value=\"0\" />\n  <isLevelPack value=\"false\" />\n  <dependencyPackHash />\n  <requiredVersion />\n  <subPackCount value=\"0\" />\n</SSetupData>\n"
    )
}

/// Builds the pack of a loose map (M5d): its files plus the generated
/// `content.xml` and `setup2.xml`.
pub fn build_loose_pack(
    tree: &ModTree,
    d: &MapDetail,
    out: &std::path::Path,
) -> Result<(), crate::rpf::Error> {
    let name = d.dlc_name.clone().unwrap_or_default();
    let mut b = builder_for(tree, &d.build, "")?;
    if d.peds.is_empty() {
        b.add_file("content.xml", loose_content_xml(&name).into_bytes())?;
    } else {
        // Add-on peds (A105): their own content.xml and peds.meta.
        b.add_file(
            "content.xml",
            crate::handlers::ped::content_xml(&name).into_bytes(),
        )?;
        b.add_file(
            crate::handlers::ped::META_PATH,
            crate::handlers::ped::peds_meta(&d.peds, d.ped_male, d.ped_streamed).into_bytes(),
        )?;
    }
    b.add_file("setup2.xml", loose_setup2_xml(&name).into_bytes())?;
    let mut f = std::fs::File::create(out)?;
    b.write(&mut f)?;
    Ok(())
}

fn group_key(d: &MapDetail) -> String {
    format!(
        "map:{}",
        d.dlc_name
            .as_deref()
            .map_or_else(|| d.rel.to_ascii_lowercase(), str::to_ascii_lowercase)
    )
}

fn depth(dir: &str) -> usize {
    if dir.is_empty() {
        0
    } else {
        dir.split('/').count()
    }
}

/// A Menyoo placement file: installed into `menyooStuff/Spooner/` (A38).
fn placement_claim(tree: &ModTree, f: &ModFile) -> Claim {
    let placements = tree
        .read_text(&f.rel, 16 << 20)
        .map_or(0, |t| t.matches("<Placement>").count() as u32);
    let target = format!("{SPOONER_DIR}/{}", f.name());
    let stem = f
        .name()
        .rsplit_once('.')
        .map_or(f.name(), |(s, _)| s)
        .to_string();
    Claim {
        handler: "map".into(),
        kind: PartKind::MenyooPlacement,
        title: f.name().to_string(),
        files: vec![f.rel.clone()],
        ignored: Vec::new(),
        score: SCORE_PACK,
        evidence: vec![Note::new(
            "menyoo_placements",
            &[f.name(), &placements.to_string()],
        )],
        warnings: Vec::new(),
        infos: vec![Note::new("menyoo_load_hint", &[&stem])],
        needs: vec!["menyoo".into()],
        answered: None,
        question: None,
        blocker: None,
        detail: PartDetail::Placement(Box::new(PlacementDetail {
            rel: f.rel.clone(),
            target,
            placements,
            tool: "menyoo".into(),
            more: Vec::new(),
        })),
    }
}

/// A Map Editor map (root `Map` with `Objects/MapObject`): installed into
/// `scripts/AutoloadMaps/`, where Map Editor loads it on start (A38).
fn map_editor_claim(tree: &ModTree, f: &ModFile) -> Option<Claim> {
    let text = tree.read_text(&f.rel, 16 << 20).ok()?;
    let doc = xmldom::parse(text.trim_start_matches('\u{feff}')).ok()?;
    let objects = doc.child("Objects")?;
    let placements = objects.children_named("MapObject").count() as u32;
    Some(Claim {
        handler: "map".into(),
        kind: PartKind::MapEditorPlacement,
        title: f.name().to_string(),
        files: vec![f.rel.clone()],
        ignored: Vec::new(),
        score: SCORE_PACK,
        evidence: vec![Note::new(
            "map_editor_objects",
            &[f.name(), &placements.to_string()],
        )],
        warnings: Vec::new(),
        infos: vec![Note::new("map_editor_autoload", &[])],
        needs: vec!["shvdn".into()],
        answered: None,
        question: None,
        blocker: None,
        detail: PartDetail::Placement(Box::new(PlacementDetail {
            rel: f.rel.clone(),
            target: format!("{AUTOLOAD_DIR}/{}", f.name()),
            placements,
            tool: "mapEditor".into(),
            more: Vec::new(),
        })),
    })
}

// ------------------------------------------------------------------ OIV (A39)

/// A map package with other steps: the OIV handler installs it as a whole
/// (M6a), or it is an add-on / uninstaller of such a package; either way
/// it is not a map part.
fn left_to_oiv(tree: &ModTree, dir: &str, c: &Claim) -> bool {
    c.blocker
        .as_ref()
        .is_some_and(|b| b.code == "oiv_other_steps" || b.code == "oiv_data_edit")
        && (crate::oiv::role(dir) != crate::oiv::Role::Main || crate::oiv::installable(tree, dir))
}

/// Whether the map handler installs the `.oiv` package in `dir` as a map
/// pack (A39).
pub(crate) fn map_package(tree: &ModTree, dir: &str) -> bool {
    oiv_claims(tree)
        .iter()
        .any(|(d, c)| d == dir && !left_to_oiv(tree, d, c))
}

/// Folders of extracted `.oiv` packages (`.../x.oiv/assembly.xml`).
fn oiv_dirs(tree: &ModTree) -> Vec<String> {
    tree.files
        .iter()
        .filter(|f| {
            f.name().eq_ignore_ascii_case("assembly.xml")
                && f.dir().to_ascii_lowercase().ends_with(".oiv")
        })
        .map(|f| f.dir().to_string())
        .collect()
}

/// `update\x64\dlcpacks\<name>\dlc.rpf` -> `name`.
fn dlcpack_name(path: &str) -> Option<String> {
    let p = slash(path).to_ascii_lowercase();
    let p = p.trim_start_matches('/');
    let rest = p
        .strip_prefix("update/x64/dlcpacks/")
        .or_else(|| p.strip_prefix("mods/update/x64/dlcpacks/"))?;
    let (name, tail) = rest.split_once('/')?;
    (tail == "dlc.rpf" && !name.is_empty()).then(|| name.to_string())
}

fn slash(p: &str) -> String {
    p.replace('\\', "/")
}

/// The `update\update.rpf` step that only lists the pack in `dlclist.xml`.
fn only_dlclist(op: &xmldom::Element) -> bool {
    slash(op.attr("path").unwrap_or_default()).eq_ignore_ascii_case("update/update.rpf")
        && !op.children.is_empty()
        && op.children.iter().all(|c| {
            (c.name == "xml" || c.name == "text")
                && c.attr("path")
                    .is_some_and(|p| slash(p).eq_ignore_ascii_case("common/data/dlclist.xml"))
        })
}

/// Map-pack claims of OIV packages that only build a dlc pack (A39).
fn oiv_claims(tree: &ModTree) -> Vec<(String, Claim)> {
    let mut out = Vec::new();
    for dir in oiv_dirs(tree) {
        let rel = format!("{dir}/assembly.xml");
        let Ok(text) = tree.read_text(&rel, MAX_META) else {
            continue;
        };
        let Ok(doc) = xmldom::parse(text.trim_start_matches('\u{feff}')) else {
            continue;
        };
        let Some(content) = doc.child("content") else {
            continue;
        };
        let base = format!("{dir}/content");
        let mut entries = Vec::new();
        let mut name = None;
        let mut other = Vec::new();
        let mut dlclist = false;
        for op in &content.children {
            if op.name != "archive" {
                other.push(op.name.clone());
                continue;
            }
            let path = op.attr("path").unwrap_or_default();
            match dlcpack_name(path) {
                Some(n) if name.is_none() => {
                    name = Some(n);
                    walk_oiv(op, "", &base, &mut entries, &mut other);
                }
                _ if only_dlclist(op) => dlclist = true,
                _ => other.push(path.to_string()),
            }
        }
        let Some(name) = name else {
            continue;
        };
        let mut d = MapDetail {
            rel: rel.clone(),
            archives: 1,
            ..MapDetail::default()
        };
        for e in &entries {
            match ext_of(&e.path).as_str() {
                "ymap" => d.ymaps += 1,
                "ytyp" => d.ytyps += 1,
                "ybn" => d.collisions += 1,
                "ydr" | "ydd" | "yft" => d.models += 1,
                "ytd" => d.textures += 1,
                _ => {}
            }
        }
        if d.ymaps == 0 && d.ytyps == 0 {
            continue;
        }
        let nested: BTreeSet<String> = entries
            .iter()
            .filter_map(|e| e.path.rsplit_once('/').map(|(a, _)| a.to_ascii_lowercase()))
            .filter(|a| a.ends_with(".rpf"))
            .collect();
        d.archives += nested.len() as u32;
        let parse = |inner: &str| {
            entries
                .iter()
                .find(|e| e.path.eq_ignore_ascii_case(inner))
                .and_then(|e| tree.read_text(&e.source, MAX_META).ok())
                .and_then(|t| xmldom::parse(t.trim_start_matches('\u{feff}')).ok())
        };
        if let Some(setup) = parse("setup2.xml") {
            d.dlc_name = setup.text_at("nameHash").map(|s| s.trim().to_string());
            d.device = setup
                .text_at("deviceName")
                .map(|s| s.trim().to_ascii_lowercase());
        }
        if let Some(c) = parse("content.xml") {
            let mut refs = BTreeSet::new();
            if let Some(df) = c.child("dataFiles") {
                for item in df.children_named("Item") {
                    if let Some(f) = item.text_at("filename")
                        && let Some(o) =
                            crate::handlers::vehicle::other_pack(f, d.device.as_deref())
                    {
                        refs.insert(o);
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
        let missing: Vec<&str> = entries
            .iter()
            .filter(|e| tree.get(&e.source).is_none())
            .map(|e| e.source.as_str())
            .collect();
        let large: Vec<&str> = entries
            .iter()
            .filter(|e| tree.get(&e.source).is_some_and(|f| !can_store(tree, f)))
            .map(|e| e.path.as_str())
            .collect();
        let mut files: Vec<String> = entries.iter().map(|e| e.source.clone()).collect();
        files.push(rel.clone());
        files.sort();
        files.dedup();
        let edits = crate::oiv::read(tree, &dir)
            .as_ref()
            .and_then(crate::handlers::oiv::data_edits);
        let blocker = if let Some(edits) = edits {
            Some(Note::new("oiv_data_edit", &[&edits]))
        } else if !other.is_empty() {
            Some(Note::new("oiv_other_steps", &[&other.join(", ")]))
        } else if !missing.is_empty() {
            Some(Note::new(
                "oiv_source_missing",
                &[&short_list(missing.into_iter())],
            ))
        } else if !large.is_empty() {
            Some(Note::new(
                "oiv_large_resource",
                &[&short_list(large.into_iter())],
            ))
        } else {
            None
        };
        let mut infos = vec![Note::new("oiv_map_built", &[&name])];
        if dlclist {
            infos.push(Note::new("oiv_dlclist_skipped", &[&name]));
        }
        if d.vehicles {
            infos.push(Note::new("map_with_vehicles", &[&name]));
        }
        let title = d.dlc_name.clone().unwrap_or(name);
        d.build = entries;
        let warnings = if d.dlc_name.is_none() || d.device.is_none() {
            vec![Note::new("setup2_missing", &[&rel])]
        } else {
            Vec::new()
        };
        let score = if warnings.is_empty() {
            SCORE_PACK
        } else {
            SCORE_INCOMPLETE
        };
        out.push((
            dir.clone(),
            Claim {
                handler: "map".into(),
                kind: PartKind::MapAddon,
                title,
                files,
                ignored: Vec::new(),
                score,
                evidence: vec![Note::new(
                    "map_files_found",
                    &[&d.ymaps.to_string(), &d.ytyps.to_string()],
                )],
                warnings,
                infos,
                needs: vec!["lml".into()],
                answered: None,
                question: None,
                blocker,
                detail: PartDetail::Map(Box::new(d)),
            },
        ));
    }
    out
}

/// `<add source="a\b">x\y</add>` and nested `<archive path="...">` of an
/// OIV archive step, as paths inside the pack.
fn walk_oiv(
    el: &xmldom::Element,
    prefix: &str,
    base: &str,
    out: &mut Vec<BuildEntry>,
    other: &mut Vec<String>,
) {
    for c in &el.children {
        match c.name.as_str() {
            "add" => {
                let Some(src) = c.attr("source") else {
                    other.push("add".into());
                    continue;
                };
                let dest = slash(c.text.trim());
                out.push(BuildEntry {
                    path: format!("{prefix}{}", dest.trim_start_matches('/')),
                    source: format!("{base}/{}", slash(src).trim_start_matches('/')),
                });
            }
            "archive" => {
                let p = slash(c.attr("path").unwrap_or_default());
                walk_oiv(
                    c,
                    &format!("{prefix}{}/", p.trim_matches('/')),
                    base,
                    out,
                    other,
                );
            }
            n => other.push(n.to_string()),
        }
    }
}

/// Builds the pack of an OIV map package (A39) into `out`.
pub fn build_oiv_pack(
    tree: &ModTree,
    entries: &[BuildEntry],
    out: &std::path::Path,
) -> Result<(), crate::rpf::Error> {
    let b = builder_for(tree, entries, "")?;
    let mut f = std::fs::File::create(out)?;
    b.write(&mut f)?;
    Ok(())
}

/// Checks a pack GTAForge built (A39) before it is installed: every listed
/// file is in it, byte for byte, at its path; model, collision, placement
/// and texture files sit in a nested archive its `content.xml` registers as
/// `RPF_FILE`; every `DLC_ITYP_REQUEST` points to a file in the pack.
/// Returns what is wrong, if anything.
pub fn verify_built_pack(
    tree: &ModTree,
    entries: &[BuildEntry],
    pack: &std::path::Path,
) -> Result<(), String> {
    let file = std::fs::File::open(pack).map_err(|e| e.to_string())?;
    let mut a = Archive::open(file).map_err(|e| e.to_string())?;
    let mut files = BTreeMap::new();
    crate::vehicle_pack::read_tree(&mut a, "", &mut files).map_err(|e| e.to_string())?;
    let lower: BTreeMap<String, &Vec<u8>> = files
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v))
        .collect();
    for e in entries {
        let Some(data) = lower.get(&e.path.to_ascii_lowercase()) else {
            return Err(format!("missing in the pack: {}", e.path));
        };
        let source = std::fs::read(tree.path(&e.source)).map_err(|err| err.to_string())?;
        if **data != source {
            return Err(format!("differs from its source: {}", e.path));
        }
        // Open it as the game will: the resource body must inflate whole.
        if data.starts_with(b"RSC7") {
            crate::rpf::format::check_resource_body(data)
                .map_err(|err| format!("{}: {err}", e.path))?;
        }
    }
    let content = lower
        .get("content.xml")
        .ok_or_else(|| "no content.xml".to_string())?;
    let doc = xmldom::parse(String::from_utf8_lossy(content).trim_start_matches('\u{feff}'))
        .map_err(|e| format!("content.xml: {e}"))?;
    let mut rpfs = BTreeSet::new();
    let mut ityps = Vec::new();
    if let Some(df) = doc.child("dataFiles") {
        for item in df.children_named("Item") {
            let (Some(f), Some(t)) = (item.text_at("filename"), item.text_at("fileType")) else {
                continue;
            };
            let path = slash(f.split_once(":/").map_or(f, |(_, p)| p))
                .replace("%PLATFORM%", "x64")
                .to_ascii_lowercase();
            match t {
                // Ped models load from a PEDSTREAM_FILE archive (A105).
                "RPF_FILE" | "PEDSTREAM_FILE" => {
                    rpfs.insert(path);
                }
                "DLC_ITYP_REQUEST" => ityps.push(path),
                _ => {}
            }
        }
    }
    for e in entries {
        let p = e.path.to_ascii_lowercase();
        if !["ybn", "ydr", "ydd", "yft", "ytd", "ymap", "ytyp"].contains(&ext_of(&p).as_str()) {
            continue;
        }
        // The nearest archive on the way: a streamed ped's component files
        // sit in a folder inside the ped archive (A114).
        let parts: Vec<&str> = p.split('/').collect();
        let Some(i) = parts[..parts.len() - 1]
            .iter()
            .rposition(|s| s.ends_with(".rpf"))
        else {
            return Err(format!("not in an archive: {}", e.path));
        };
        let arc = parts[..=i].join("/");
        if !rpfs.contains(&arc) {
            return Err(format!(
                "not in an archive content.xml registers (RPF_FILE / PEDSTREAM_FILE): {}",
                e.path
            ));
        }
    }
    for i in ityps {
        if !lower.contains_key(&i) {
            return Err(format!("DLC_ITYP_REQUEST points to a missing file: {i}"));
        }
    }
    Ok(())
}

/// Whether the RPF writer can store this file in a pack GTAForge builds,
/// checked at analysis so the user never meets it at install (A19). A
/// resource of 16 MiB or more is stored when its header comes back byte
/// for byte on reading; files over 4 GiB never fit.
pub fn can_store(tree: &ModTree, f: &ModFile) -> bool {
    if f.size > u64::from(u32::MAX) {
        return false;
    }
    if f.size < u64::from(crate::rpf::format::SIZE24_MAX) {
        return true;
    }
    let mut head = [0u8; 16];
    let read = std::fs::File::open(tree.path(&f.rel))
        .and_then(|mut file| std::io::Read::read_exact(&mut file, &mut head));
    match f.kind {
        FileKind::Resource { .. } => {
            read.is_ok() && crate::rpf::format::large_header_restorable(&head)
        }
        _ => true,
    }
}

fn builder_for(
    tree: &ModTree,
    entries: &[BuildEntry],
    prefix: &str,
) -> Result<crate::rpf::Builder, crate::rpf::Error> {
    let mut b = crate::rpf::Builder::new();
    let mut nested: BTreeMap<String, Vec<BuildEntry>> = BTreeMap::new();
    for e in entries {
        let Some(inner) = e.path.strip_prefix(prefix) else {
            continue;
        };
        let parts: Vec<&str> = inner.split('/').collect();
        if let Some(i) = parts[..parts.len() - 1]
            .iter()
            .position(|p| p.to_ascii_lowercase().ends_with(".rpf"))
        {
            nested
                .entry(parts[..=i].join("/"))
                .or_default()
                .push(e.clone());
        } else {
            b.add_file_from_path(inner, tree.path(&e.source))?;
        }
    }
    for (arc, list) in nested {
        let child = builder_for(tree, &list, &format!("{prefix}{arc}/"))?;
        b.add_nested(&arc, child)?;
    }
    Ok(b)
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

/// A `dlc.rpf` whose content GTAForge cannot read (A48).
pub fn is_unreadable_pack(f: &ModFile) -> bool {
    f.name().eq_ignore_ascii_case("dlc.rpf")
        && matches!(
            f.kind,
            FileKind::Rpf {
                encryption: RpfEncryption::Aes | RpfEncryption::Ng | RpfEncryption::Unknown
            }
        )
}

/// An encrypted pack, installed unchanged with a warning (A48).
fn unchecked_claim(tree: &ModTree, f: &ModFile) -> Claim {
    let title = f
        .dir()
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(&tree.name)
        .to_string();
    let d = MapDetail {
        rel: f.rel.clone(),
        archives: 1,
        unchecked: true,
        ..MapDetail::default()
    };
    Claim {
        handler: "map".into(),
        kind: PartKind::MapAddon,
        title: title.clone(),
        files: vec![f.rel.clone()],
        ignored: Vec::new(),
        score: SCORE_PACK,
        evidence: vec![Note::new("pack_encrypted_found", &[&f.rel])],
        warnings: vec![Note::new("pack_unchecked", &[&f.rel])],
        infos: vec![Note::new("map_own_pack", &[&title])],
        needs: vec!["lml".into()],
        answered: None,
        question: None,
        blocker: None,
        detail: PartDetail::Map(Box::new(d)),
    }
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

/// A ready add-on weapon pack: an OPEN `dlc.rpf` whose `content.xml`
/// lists a `WEAPONINFO_FILE` and no cars or map files. Its weapons are the
/// `CWeaponInfo` items of those files (M6).
pub fn weapon_facts(tree: &ModTree, f: &ModFile) -> Option<MapDetail> {
    if !is_pack_file(f) {
        return None;
    }
    let file = std::fs::File::open(tree.path(&f.rel)).ok()?;
    let mut a = Archive::open(file).ok()?;
    let mut d = MapDetail {
        rel: f.rel.clone(),
        archives: 1,
        ..MapDetail::default()
    };
    scan(&mut a, &mut d, 0);
    if d.ymaps > 0 || d.ytyps > 0 {
        return None;
    }
    let content = parse_in(&mut a, "content.xml")?;
    let mut infos = Vec::new();
    let mut refs = BTreeSet::new();
    if let Some(setup) = parse_in(&mut a, "setup2.xml") {
        d.dlc_name = setup.text_at("nameHash").map(|s| s.trim().to_string());
        d.device = setup
            .text_at("deviceName")
            .map(|s| s.trim().to_ascii_lowercase());
    }
    for item in content
        .child("dataFiles")
        .map(|df| df.children_named("Item").collect::<Vec<_>>())
        .unwrap_or_default()
    {
        let (Some(name), Some(kind)) = (item.text_at("filename"), item.text_at("fileType")) else {
            continue;
        };
        if let Some(other) = crate::handlers::vehicle::other_pack(name, d.device.as_deref()) {
            refs.insert(other);
        }
        if kind.eq_ignore_ascii_case("VEHICLE_METADATA_FILE") {
            return None;
        }
        if kind.eq_ignore_ascii_case("WEAPONINFO_FILE") {
            infos.push(
                slash(name.split_once(":/").map_or(name, |(_, p)| p)).replace("%PLATFORM%", "x64"),
            );
        }
    }
    if infos.is_empty() {
        return None;
    }
    for path in infos {
        let Some(doc) = parse_in(&mut a, &path) else {
            continue;
        };
        collect_weapons(&doc, &mut d.weapons);
    }
    d.pack_refs = refs.into_iter().collect();
    Some(d)
}

/// A ready add-on ped pack (field test 2026-12-22): an OPEN `dlc.rpf` whose
/// `content.xml` lists a `PED_METADATA_FILE` and no cars, weapons or map
/// files. Its peds are the `CPedModelInfo` names whose model is in the
/// pack; a `peds.meta` may name others (left-overs of the author).
pub fn ped_pack_facts(tree: &ModTree, f: &ModFile) -> Option<MapDetail> {
    if !is_pack_file(f) {
        return None;
    }
    let file = std::fs::File::open(tree.path(&f.rel)).ok()?;
    let mut a = Archive::open(file).ok()?;
    let content = parse_in(&mut a, "content.xml")?;
    let items: Vec<(String, String)> = content
        .child("dataFiles")
        .map(|df| {
            df.children_named("Item")
                .filter_map(|i| {
                    Some((
                        i.text_at("filename")?.trim().to_string(),
                        i.text_at("fileType")?.trim().to_ascii_uppercase(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    if !items.iter().any(|(_, k)| k == "PED_METADATA_FILE")
        || items
            .iter()
            .any(|(_, k)| k == "VEHICLE_METADATA_FILE" || k == "WEAPONINFO_FILE")
    {
        return None;
    }
    let mut d = MapDetail {
        rel: f.rel.clone(),
        archives: 1,
        ..MapDetail::default()
    };
    scan(&mut a, &mut d, 0);
    if d.ymaps > 0 || d.ytyps > 0 {
        return None;
    }
    if let Some(setup) = parse_in(&mut a, "setup2.xml") {
        d.dlc_name = setup.text_at("nameHash").map(|s| s.trim().to_string());
        d.device = setup
            .text_at("deviceName")
            .map(|s| s.trim().to_ascii_lowercase());
    }
    let mut models = BTreeSet::new();
    model_names(&mut a, &mut models, 0);
    for (name, kind) in &items {
        if kind != "PED_METADATA_FILE" {
            continue;
        }
        let path =
            slash(name.split_once(":/").map_or(name, |(_, p)| p)).replace("%PLATFORM%", "x64");
        let Some(doc) = parse_in(&mut a, &path) else {
            continue;
        };
        for item in doc
            .child("InitDatas")
            .map(|i| i.children_named("Item").collect::<Vec<_>>())
            .unwrap_or_default()
        {
            if let Some(n) = item.text_at("Name").map(str::trim)
                && models.contains(&n.to_ascii_lowercase())
                && !d.peds.iter().any(|p| p.eq_ignore_ascii_case(n))
            {
                d.peds.push(n.to_string());
            }
        }
    }
    let refs: BTreeSet<String> = items
        .iter()
        .filter_map(|(n, _)| crate::handlers::vehicle::other_pack(n, d.device.as_deref()))
        .collect();
    d.pack_refs = refs.into_iter().collect();
    Some(d)
}

/// Names (without `.yft`, lower case) of the models anywhere in the pack.
fn model_names<R: Read + Seek>(a: &mut Archive<R>, out: &mut BTreeSet<String>, nesting: u32) {
    let items: Vec<_> = a
        .list()
        .into_iter()
        .map(|(id, e)| (id, e.name.to_ascii_lowercase(), e.kind))
        .collect();
    for (id, name, kind) in items {
        if let Some(stem) = name.strip_suffix(".yft") {
            out.insert(stem.to_string());
        } else if name.ends_with(".rpf")
            && nesting < 4
            && matches!(kind, EntryKind::Binary { .. })
            && let Ok(mut n) = a.open_nested(id)
        {
            model_names(&mut n, out, nesting + 1);
        }
    }
}

/// `Item type="CWeaponInfo"` names anywhere below `e`.
fn collect_weapons(e: &xmldom::Element, out: &mut Vec<String>) {
    for c in &e.children {
        if c.name == "Item"
            && c.attr("type").is_some_and(|t| t == "CWeaponInfo")
            && let Some(n) = c.text_at("Name")
        {
            let n = n.trim().to_string();
            if !n.is_empty() && !out.contains(&n) {
                out.push(n);
            }
        }
        collect_weapons(c, out);
    }
}

fn scan<R: Read + Seek>(a: &mut Archive<R>, d: &mut MapDetail, nesting: u32) {
    let items: Vec<_> = a
        .list()
        .into_iter()
        .map(|(id, e)| (id, e.name.to_ascii_lowercase(), e.kind))
        .collect();
    for (id, name, kind) in items {
        if crate::map_names::is_online_variant(&name)
            && matches!(ext_of(&name).as_str(), "ymap" | "ybn")
        {
            d.online += 1;
        }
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
    // Online-map variants (A78): a warning that does not lower the score.
    if d.online > 0 {
        warnings.push(Note::new(
            "map_online_variant_count",
            &[&d.online.to_string()],
        ));
    }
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
        answered: None,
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

fn short_list<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let all: Vec<&str> = names.collect();
    let mut s = all.iter().take(5).copied().collect::<Vec<_>>().join(", ");
    if all.len() > 5 {
        s.push_str(&format!(" (+{})", all.len() - 5));
    }
    s
}

/// A ready add-on sound pack (A115): an OPEN `dlc.rpf` whose `content.xml`
/// lists only `AUDIO_…` data files, one of them `AUDIO_GAMEDATA`. Its sounds
/// are the names a car's `audioNameHash` can use.
pub fn sound_facts(tree: &ModTree, f: &ModFile) -> Option<MapDetail> {
    if !is_pack_file(f) {
        return None;
    }
    let mut d = sound_facts_at(&tree.path(&f.rel))?;
    d.rel = f.rel.clone();
    Some(d)
}

/// [`sound_facts`] of a pack file on disk (an OIV package's pack).
pub fn sound_facts_at(path: &std::path::Path) -> Option<MapDetail> {
    let file = std::fs::File::open(path).ok()?;
    let mut a = Archive::open(file).ok()?;
    let content = parse_in(&mut a, "content.xml")?;
    let mut d = MapDetail {
        archives: 1,
        ..MapDetail::default()
    };
    if let Some(setup) = parse_in(&mut a, "setup2.xml") {
        d.dlc_name = setup.text_at("nameHash").map(|s| s.trim().to_string());
        d.device = setup
            .text_at("deviceName")
            .map(|s| s.trim().to_ascii_lowercase());
    }
    let mut game_data = Vec::new();
    let mut any = false;
    for item in content
        .child("dataFiles")
        .map(|df| df.children_named("Item").collect::<Vec<_>>())
        .unwrap_or_default()
    {
        let (Some(name), Some(kind)) = (item.text_at("filename"), item.text_at("fileType")) else {
            continue;
        };
        let kind = kind.trim();
        if !kind.to_ascii_uppercase().starts_with("AUDIO_") {
            return None;
        }
        any = true;
        if kind.eq_ignore_ascii_case("AUDIO_GAMEDATA") {
            game_data.push(
                slash(name.split_once(":/").map_or(name, |(_, p)| p))
                    .trim()
                    .replace("%PLATFORM%", "x64"),
            );
        }
    }
    if !any || game_data.is_empty() {
        return None;
    }
    d.sounds = sound_names(&mut a, &game_data, d.dlc_name.as_deref());
    Some(d)
}

/// The sound names of a pack: the pack's `nameHash` and the stem of each
/// `<stem>_game.dat` file, kept only when its joaat hash is in that game
/// data file's bytes (A115: the name is not guessed from file names alone).
fn sound_names<R: Read + Seek>(
    a: &mut Archive<R>,
    game_data: &[String],
    dlc_name: Option<&str>,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for path in game_data {
        let (dir, base) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
        let Some(dir_id) = (if dir.is_empty() {
            Some(a.root())
        } else {
            a.find(dir)
        }) else {
            continue;
        };
        let prefix = base.to_ascii_lowercase();
        let rel = a.children(dir_id).into_iter().find(|&id| {
            a.entry(id).is_some_and(|e| {
                let n = e.name.to_ascii_lowercase();
                !e.kind.is_dir()
                    && n.starts_with(&prefix)
                    && n.ends_with(".rel")
                    && e.kind.size() <= MAX_META
            })
        });
        let Some(bytes) = rel.and_then(|id| a.read(id).ok()) else {
            continue;
        };
        let stem = base
            .strip_suffix("_game.dat")
            .or_else(|| base.strip_suffix("_GAME.DAT"))
            .map(str::to_string);
        for cand in [stem, dlc_name.map(str::to_string)].into_iter().flatten() {
            let cand = cand.trim().to_string();
            if !crate::vehicle_sound::valid_sound_name(&cand)
                || out.iter().any(|o| o.eq_ignore_ascii_case(&cand))
            {
                continue;
            }
            let h = crate::presentation::joaat(&cand.to_ascii_lowercase()).to_le_bytes();
            if bytes.windows(4).any(|w| w == h) {
                out.push(cand);
            }
        }
    }
    out
}
