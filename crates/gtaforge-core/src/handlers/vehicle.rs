//! Add-on vehicle handler: ready `dlc.rpf` packs and loose cars.
//!
//! What it reads (all verified on real packs on the test machine, see
//! `docs/manual-tests/`):
//! - `setup2.xml` (`deviceName`, `nameHash`) and `content.xml` (`dataFiles`:
//!   `dlc_<name>:/path`, `%PLATFORM%` = `x64`, `fileType`). Meta files are
//!   found through `content.xml`, because packs put them in different
//!   folders (`common/data/…` or `data/…`).
//! - `vehicles.meta` `InitDatas/Item` (`modelName`, `txdName`, `handlingId`,
//!   `gameName`, `vehicleMakeName`, `audioNameHash`, `vehicleClass`).
//! - `handling.meta` items for the limit advisor (A24).
//! - `carcols.meta` modkit, siren and light ids for conflict checks (§5).
//! - Language packs `x64/data/lang/*.rpf` with `.gxt2` text.
//!
//! Variants (task 2.4a): folders named `FiveM` (or holding `fxmanifest.lua` /
//! `__resource.lua`), `Replace` and `Enhanced` are left out with a reason.
//! When the same pack appears several times (e.g. `Add-On/` and
//! `debadged/Add-On/`), the one nearest to the mod root wins; if two are
//! equally near, the user is asked.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};

use crate::engine::{Choice, Claim, Handler, Ignored, Note, PartDetail, PartKind, Question};
use crate::modtree::{FileKind, ModFile, ModTree, RpfEncryption};
use crate::rpf::format::SIZE24_MAX;
use crate::rpf::{Archive, EntryKind};
use crate::xmldom::{self, Element};

/// Largest meta file read from a pack.
const MAX_META: u64 = 16 << 20;
/// Score of a complete pack / complete loose car.
const SCORE_PACK: u8 = 95;
const SCORE_LOOSE: u8 = 85;
const SCORE_INCOMPLETE: u8 = 50;

/// One vehicle model of a part.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VehicleModel {
    pub model_name: String,
    pub txd_name: String,
    pub handling_id: String,
    pub game_name: String,
    pub make_name: String,
    pub audio_name: String,
    pub vehicle_class: String,
}

/// Where the part comes from.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum VehicleSource {
    /// A ready `dlc.rpf` (`rel` in the mod tree).
    Pack { rel: String },
    /// Loose files below `dir` (`""` = mod root).
    Loose { dir: String },
}

/// Facts about one vehicle part.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VehicleDetail {
    pub source: VehicleSource,
    /// `setup2.xml` `nameHash` (packs only).
    pub dlc_name: Option<String>,
    pub models: Vec<VehicleModel>,
    /// `CHandlingData` + non-NULL `SubHandlingData` items (A24).
    pub handling_items: u32,
    pub modkit_ids: Vec<u32>,
    pub siren_ids: Vec<u32>,
    pub light_ids: Vec<u32>,
    /// RPF archives the game opens for this part as shipped (dlc + nested).
    pub archives: u32,
    /// Resources of 16 MiB or more (A19 rule: never merged, no RPF written).
    pub large_resources: Vec<String>,
    /// Language packs with text are present.
    pub has_name_text: bool,
    /// Other DLC packs this pack's `content.xml` reads from (`dlc_<name>:/`
    /// paths on another device; names without `dlc_`, lower case; A35).
    #[serde(default)]
    pub pack_refs: Vec<String>,
    /// Installed as shipped under its own pack name (map packs, A35
    /// exception); its `dlc_name` must then be unique (conflicts).
    #[serde(default)]
    pub own_pack: bool,
    /// Why the pack cannot be merged without changing how the game loads
    /// it (A36 safety rule): `layouts_first` (its `content.xml` loads its
    /// own `vehiclelayouts.meta` before `vehicles.meta`; a merged pack
    /// orders by type), `type:<fileType>` (a listed file of a type the merge
    /// does not handle). Such a car is installed as shipped.
    #[serde(default)]
    pub keep_apart: Vec<String>,
    /// Spawn names of the add-on peds in a pack GTAForge builds (A105);
    /// empty for every other part.
    #[serde(default)]
    pub peds: Vec<String>,
    /// What the add-on ped is (its outfit folder's name), if known.
    #[serde(default)]
    pub ped_label: Option<String>,
    /// Spawn names of an add-on weapon pack (M6).
    #[serde(default)]
    pub weapons: Vec<String>,
}

/// The add-on vehicle handler. `choices` holds the user's answers to
/// variant questions: group key → chosen candidate root.
#[derive(Debug, Default, Clone)]
pub struct VehicleHandler {
    pub choices: BTreeMap<String, String>,
}

impl VehicleHandler {
    pub fn with_choice(mut self, group: &str, root: &str) -> Self {
        self.choices.insert(group.into(), root.into());
        self
    }
}

/// A place where a car could come from, before variants are resolved.
#[derive(Debug, Clone)]
struct Candidate {
    /// Folder that holds the part (pack's folder, or the loose root).
    root: String,
    files: Vec<String>,
    key: String,
    title: String,
    score: u8,
    evidence: Vec<Note>,
    warnings: Vec<Note>,
    infos: Vec<Note>,
    blocker: Option<Note>,
    detail: VehicleDetail,
}

fn depth(path: &str) -> usize {
    if path.is_empty() {
        0
    } else {
        path.split('/').count()
    }
}

fn under(rel: &str, dir: &str) -> bool {
    dir.is_empty()
        || rel.len() > dir.len() && rel.starts_with(dir) && rel.as_bytes()[dir.len()] == b'/'
}

/// Variant folders that are never installed as add-ons, with the reason.
pub(crate) fn variant_roots(tree: &ModTree) -> Vec<(String, &'static str)> {
    let mut out: Vec<(String, &'static str)> = Vec::new();
    let mut add = |dir: String, code: &'static str| {
        if !out.iter().any(|(d, _)| under(&dir, d) || *d == dir) {
            out.retain(|(d, _)| !under(d, &dir));
            out.push((dir, code));
        }
    };
    for f in &tree.files {
        let parts: Vec<&str> = f.rel.split('/').collect();
        for (i, p) in parts[..parts.len() - 1].iter().enumerate() {
            let code = match p.to_ascii_lowercase().as_str() {
                "fivem" => "variant_fivem",
                "replace" => "variant_replace",
                "enhanced" => "variant_enhanced",
                "altv" | "alt-v" | "alt_v" | "ragemp" | "rage mp" | "rage-mp" => "variant_server",
                _ => continue,
            };
            add(parts[..=i].join("/"), code);
        }
        let n = f.name().to_ascii_lowercase();
        if n == "fxmanifest.lua" || n == "__resource.lua" {
            add(f.dir().to_string(), "variant_fivem");
        }
        // alt:V resources (`resource.cfg`, `stream.cfg`).
        if n == "resource.cfg" || n == "stream.cfg" {
            add(f.dir().to_string(), "variant_server");
        }
    }
    out
}

impl Handler for VehicleHandler {
    fn id(&self) -> &'static str {
        "vehicle-addon"
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        let excluded = variant_roots(tree);
        let excluded_by = |rel: &str| excluded.iter().find(|(d, _)| under(rel, d) || d.is_empty());

        let mut cands: Vec<Candidate> = Vec::new();
        let mut map_dirs: Vec<String> = Vec::new();
        for f in &tree.files {
            if excluded_by(&f.rel).is_some() {
                continue;
            }
            if f.name().eq_ignore_ascii_case("dlc.rpf") && matches!(f.kind, FileKind::Rpf { .. }) {
                // A pack with map files belongs to the map handler (M4), and
                // so does a pack GTAForge cannot read (A48).
                // An add-on weapon pack is the weapon handler's (M6).
                if crate::handlers::map::is_map_pack(tree, f)
                    || crate::handlers::map::is_unreadable_pack(f)
                    || crate::handlers::weapon::is_weapon_pack(tree, f)
                    || crate::handlers::sound::is_sound_pack(tree, f)
                    || crate::handlers::map::ped_pack_facts(tree, f).is_some()
                {
                    map_dirs.push(f.dir().to_string());
                    continue;
                }
                cands.push(pack_candidate(tree, f));
            }
        }
        let pack_dirs: Vec<String> = cands
            .iter()
            .map(|c| c.root.clone())
            .chain(map_dirs)
            .collect();
        for c in loose_candidates(tree, &|rel| {
            excluded_by(rel).is_some() || pack_dirs.iter().any(|d| under(rel, d))
        }) {
            cands.push(c);
        }

        // Group equal packs / cars and pick one variant per group.
        let mut groups: BTreeMap<String, Vec<Candidate>> = BTreeMap::new();
        for c in cands {
            groups.entry(c.key.clone()).or_default().push(c);
        }
        let mut claims = Vec::new();
        let mut ignored_all: Vec<Ignored> = excluded_files(tree, &excluded);
        for (key, mut group) in groups {
            group.sort_by(|a, b| {
                depth(&a.root)
                    .cmp(&depth(&b.root))
                    .then_with(|| a.root.cmp(&b.root))
            });
            let chosen_root = self.choices.get(&key).cloned();
            let (pick, question) = match chosen_root {
                Some(r) if group.iter().any(|c| c.root == r) => {
                    (group.iter().position(|c| c.root == r).unwrap_or(0), None)
                }
                _ if group.len() == 1 => (0, None),
                _ if depth(&group[0].root) < depth(&group[1].root) => (0, None),
                _ => (
                    0,
                    Some(Question {
                        key: format!("{}{key}", crate::answers::VARIANT),
                        code: "choose_variant".into(),
                        options: group
                            .iter()
                            .map(|c| Choice {
                                id: c.root.clone(),
                                label: Note::new("variant_folder", &[&c.root]),
                            })
                            .collect(),
                        suggested: None,
                    }),
                ),
            };
            let chosen = group.remove(pick);
            for other in &group {
                for rel in &other.files {
                    ignored_all.push(Ignored {
                        rel: rel.clone(),
                        reason: Note::new("variant_alternative", &[&other.root, &chosen.root]),
                    });
                }
            }
            let mut evidence = chosen.evidence.clone();
            if !group.is_empty() && question.is_none() {
                evidence.push(Note::new("variant_chosen", &[&chosen.root]));
            }
            claims.push(Claim {
                handler: self.id().into(),
                kind: PartKind::VehicleAddon,
                title: chosen.title.clone(),
                files: chosen.files.clone(),
                ignored: Vec::new(),
                score: chosen.score,
                evidence,
                warnings: chosen.warnings.clone(),
                infos: chosen.infos.clone(),
                needs: vec!["lml".into()],
                answered: None,
                question,
                blocker: chosen.blocker.clone(),
                detail: PartDetail::Vehicle(Box::new(chosen.detail.clone())),
            });
        }
        // Ignored files are reported once, on the first claim.
        if let Some(first) = claims.first_mut() {
            first.ignored = ignored_all;
        }
        claims
    }
}

fn excluded_files(tree: &ModTree, excluded: &[(String, &'static str)]) -> Vec<Ignored> {
    let mut out = Vec::new();
    for f in &tree.files {
        if let Some((dir, code)) = excluded.iter().find(|(d, _)| under(&f.rel, d)) {
            out.push(Ignored {
                rel: f.rel.clone(),
                reason: Note::new(code, &[dir]),
            });
        }
    }
    out
}

// ------------------------------------------------------------------ packs

fn pack_candidate(tree: &ModTree, f: &ModFile) -> Candidate {
    let root = f.dir().to_string();
    let mut c = Candidate {
        root: root.clone(),
        files: vec![f.rel.clone()],
        key: format!("pack:{}", f.rel),
        title: root.rsplit('/').next().unwrap_or("dlc").to_string(),
        score: SCORE_INCOMPLETE,
        evidence: vec![Note::new("dlc_rpf_found", &[&f.rel])],
        warnings: Vec::new(),
        infos: Vec::new(),
        blocker: None,
        detail: VehicleDetail {
            source: VehicleSource::Pack { rel: f.rel.clone() },
            dlc_name: None,
            models: Vec::new(),
            handling_items: 0,
            modkit_ids: Vec::new(),
            siren_ids: Vec::new(),
            light_ids: Vec::new(),
            archives: 1,
            large_resources: Vec::new(),
            has_name_text: false,
            pack_refs: Vec::new(),
            own_pack: false,
            keep_apart: Vec::new(),
            peds: Vec::new(),
            ped_label: None,
            weapons: Vec::new(),
        },
    };
    if let FileKind::Rpf { encryption } = f.kind
        && !matches!(encryption, RpfEncryption::Open | RpfEncryption::None)
    {
        c.blocker = Some(Note::new("pack_encrypted", &[&f.rel]));
        return c;
    }
    let file = match std::fs::File::open(tree.path(&f.rel)) {
        Ok(file) => file,
        Err(e) => {
            c.blocker = Some(Note::new("pack_unreadable", &[&f.rel, &e.to_string()]));
            return c;
        }
    };
    match Archive::open(file) {
        Ok(mut a) => read_pack(&mut a, &f.rel, &mut c),
        Err(e) => c.blocker = Some(Note::new("pack_unreadable", &[&f.rel, &e.to_string()])),
    }
    c
}

fn read_text<R: Read + Seek>(a: &mut Archive<R>, path: &str) -> Option<Result<String, String>> {
    let id = a.find(path)?;
    if a.entry(id).is_some_and(|e| e.kind.size() > MAX_META) {
        return Some(Err("file too large".into()));
    }
    Some(
        a.read(id)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .map_err(|e| e.to_string()),
    )
}

fn parse_in<R: Read + Seek>(
    a: &mut Archive<R>,
    path: &str,
    warnings: &mut Vec<Note>,
) -> Option<Element> {
    match read_text(a, path)? {
        Ok(t) => match xmldom::parse(&t) {
            Ok(e) => Some(e),
            Err(err) => {
                warnings.push(Note::new("xml_broken", &[path, &err]));
                None
            }
        },
        Err(err) => {
            warnings.push(Note::new("xml_broken", &[path, &err]));
            None
        }
    }
}

/// `dlc_name:/%PLATFORM%/x/y` → `x64/x/y`.
fn content_path(filename: &str) -> String {
    let p = filename.split_once(":/").map_or(filename, |(_, p)| p);
    p.replace("%PLATFORM%", "x64")
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_string()
}

/// The pack's own device (`setup2.xml` `deviceName`, lower case).
fn setup_device<R: Read + Seek>(a: &mut Archive<R>) -> Option<String> {
    let mut ignored = Vec::new();
    parse_in(a, "setup2.xml", &mut ignored).and_then(|s| {
        s.text_at("deviceName")
            .map(|d| d.trim().to_ascii_lowercase())
    })
}

/// `content.xml` file types a merged pack carries (`vehicle_pack`).
const MERGEABLE_TYPES: [&str; 8] = [
    "VEHICLE_METADATA_FILE",
    "HANDLING_FILE",
    "VEHICLE_VARIATION_FILE",
    "CARCOLS_FILE",
    "VEHICLE_LAYOUTS_FILE",
    "TEXTFILE_METAFILE",
    "VEHICLE_SHOP_DLC_FILE",
    "RPF_FILE",
];

/// What a merged pack could not keep of this pack (A36 safety rule, see
/// [`VehicleDetail::keep_apart`]). Only files that exist count.
fn keep_apart<R: Read + Seek>(a: &mut Archive<R>, data_files: &[(String, String)]) -> Vec<String> {
    let present: Vec<&(String, String)> = data_files
        .iter()
        .filter(|(p, _)| a.find(p).is_some())
        .collect();
    let pos = |t: &str| present.iter().position(|(_, ty)| ty == t);
    let mut out = Vec::new();
    if let (Some(l), Some(v)) = (pos("VEHICLE_LAYOUTS_FILE"), pos("VEHICLE_METADATA_FILE"))
        && l < v
    {
        out.push("layouts_first".to_string());
    }
    for (_, ty) in &present {
        let key = format!("type:{ty}");
        if !MERGEABLE_TYPES.contains(&ty.as_str()) && !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

/// `dlc_other:/x` on a pack whose own device is `dlc_mine` → `other` (A35).
/// Base game devices (`platform:`, `common:`, `update:` …) are not packs.
pub fn other_pack(filename: &str, own_device: Option<&str>) -> Option<String> {
    let (device, _) = filename.trim().split_once(":/")?;
    let device = device.to_ascii_lowercase();
    let name = device.strip_prefix("dlc_")?;
    // `dlc_<name>CRC:` is the pack's own second device (A146).
    let own = own_device.is_some_and(|o| o == device || device.strip_suffix("crc") == Some(o));
    if name.is_empty() || own {
        return None;
    }
    Some(name.to_string())
}

fn read_pack<R: Read + Seek>(a: &mut Archive<R>, rel: &str, c: &mut Candidate) {
    let mut warnings = Vec::new();
    if let Some(setup) = parse_in(a, "setup2.xml", &mut warnings) {
        c.detail.dlc_name = setup.text_at("nameHash").map(str::to_string);
        if let Some(n) = &c.detail.dlc_name {
            c.key = format!("dlc:{}", n.to_ascii_lowercase());
            c.title = n.clone();
        }
    } else {
        warnings.push(Note::new("setup2_missing", &[rel]));
    }
    let own_device = setup_device(a);
    let mut refs: Vec<SelfRef> = Vec::new();
    let mut defined: BTreeSet<String> = BTreeSet::new();
    let mut data_files: Vec<(String, String)> = Vec::new();
    if let Some(content) = parse_in(a, "content.xml", &mut warnings) {
        if let Some(df) = content.child("dataFiles") {
            for item in df.children_named("Item") {
                if let Some(f) = item.text_at("filename")
                    && let Some(other) = other_pack(f, own_device.as_deref())
                {
                    if !c.detail.pack_refs.contains(&other) {
                        c.detail.pack_refs.push(other);
                    }
                    // A file of another pack: not in this archive.
                    continue;
                }
                if let (Some(f), Some(t)) = (item.text_at("filename"), item.text_at("fileType")) {
                    data_files.push((content_path(f), t.to_string()));
                }
            }
        }
    } else {
        warnings.push(Note::new("content_missing", &[rel]));
    }

    // Archive-wide facts: nested archives, resources, language packs.
    let mut yfts: BTreeSet<String> = BTreeSet::new();
    let mut audio = false;
    let mut opaque_lang = Vec::new();
    scan_archive(
        a,
        "",
        &mut c.detail,
        &mut yfts,
        &mut audio,
        &mut opaque_lang,
        0,
    );
    if !opaque_lang.is_empty() {
        c.infos.push(Note::new(
            "lang_archive_left_out",
            &[&opaque_lang.join(", ")],
        ));
    }

    c.detail.keep_apart = keep_apart(a, &data_files);
    if !c.detail.keep_apart.is_empty() {
        c.infos.push(Note::new(
            "merge_kept_apart",
            &[&c.detail.keep_apart.join(", ")],
        ));
    }
    for (path, ty) in &data_files {
        let exists = a.find(path).is_some();
        if !exists {
            warnings.push(Note::new("content_file_missing", &[path, ty]));
            continue;
        }
        match ty.as_str() {
            "VEHICLE_METADATA_FILE" => {
                if let Some(doc) = parse_in(a, path, &mut warnings) {
                    c.detail.models.extend(models_of(&doc));
                    refs.extend(self_refs(&doc));
                }
            }
            "VEHICLE_LAYOUTS_FILE" => {
                if let Some(doc) = parse_in(a, path, &mut warnings) {
                    defined_names(&doc, &mut defined);
                }
            }
            "HANDLING_FILE" => {
                if let Some(doc) = parse_in(a, path, &mut warnings) {
                    c.detail.handling_items += handling_items(&doc);
                }
            }
            "CARCOLS_FILE" => {
                if let Some(doc) = parse_in(a, path, &mut warnings) {
                    carcols_ids(&doc, &mut c.detail);
                }
            }
            _ => {}
        }
    }
    undefined_refs(&refs, &defined, &mut warnings);
    finish(c, &yfts, audio, warnings, SCORE_PACK);
}

fn scan_archive<R: Read + Seek>(
    a: &mut Archive<R>,
    prefix: &str,
    d: &mut VehicleDetail,
    yfts: &mut BTreeSet<String>,
    audio: &mut bool,
    opaque_lang: &mut Vec<String>,
    nesting: u32,
) {
    let items: Vec<_> = a
        .list()
        .into_iter()
        .map(|(id, e)| (id, e.path.clone(), e.name.to_ascii_lowercase(), e.kind))
        .collect();
    for (id, path, name, kind) in items {
        let full = if prefix.is_empty() {
            path.clone()
        } else {
            format!("{prefix}/{path}")
        };
        let in_lang = full.to_ascii_lowercase().contains("/lang/");
        if in_lang && (name.ends_with(".gxt2") || name.ends_with(".rpf")) {
            // A language pack, even one we cannot open (A27), carries text.
            d.has_name_text = true;
        }
        if name.ends_with(".awc") || name.ends_with(".rel") {
            *audio = true;
        }
        match kind {
            EntryKind::Resource { size, .. } => {
                if size >= SIZE24_MAX {
                    d.large_resources.push(full.clone());
                }
                if let Some(stem) = name.strip_suffix(".yft") {
                    yfts.insert(stem.to_string());
                }
            }
            EntryKind::Binary { .. } if name.ends_with(".rpf") && nesting < 4 => {
                d.archives += 1;
                match a.open_nested(id) {
                    Ok(mut n) => {
                        scan_archive(&mut n, &full, d, yfts, audio, opaque_lang, nesting + 1);
                    }
                    Err(_) if crate::vehicle_pack::is_opaque_language_archive(&full) => {
                        opaque_lang.push(name.clone());
                    }
                    Err(_) => {}
                }
            }
            _ => {}
        }
    }
}

fn finish(
    c: &mut Candidate,
    yfts: &BTreeSet<String>,
    audio: bool,
    mut warnings: Vec<Note>,
    full_score: u8,
) {
    if c.detail.models.is_empty() {
        warnings.push(Note::new("no_vehicle_models", &[&c.root]));
        c.score = SCORE_INCOMPLETE;
    } else {
        let names: Vec<&str> = c
            .detail
            .models
            .iter()
            .map(|m| m.model_name.as_str())
            .collect();
        c.evidence
            .push(Note::new("models_found", &[&names.join(", ")]));
        c.score = full_score;
        if c.title.is_empty() || c.title == "dlc" {
            c.title = names.join(", ");
        }
    }
    for m in &c.detail.models {
        let lower = m.model_name.to_ascii_lowercase();
        if !yfts.contains(&lower) {
            warnings.push(Note::new("model_file_missing", &[&m.model_name]));
            c.score = c.score.min(SCORE_INCOMPLETE);
        } else if !yfts.contains(&format!("{lower}_hi")) {
            warnings.push(Note::new("lod_hi_missing", &[&m.model_name]));
        }
        if !c.detail.has_name_text && !m.game_name.is_empty() {
            warnings.push(Note::new(
                "name_text_missing",
                &[&m.model_name, &m.game_name],
            ));
        }
        if !audio && !m.audio_name.is_empty() && !m.audio_name.eq_ignore_ascii_case(&m.model_name) {
            // A base-game sound is normal for add-on cars: information only.
            // A sound that is neither in the mod nor a base-game car may be
            // missing, so that one stays a warning (A29).
            if crate::vanilla::is_vanilla_vehicle(&m.audio_name) {
                c.infos
                    .push(Note::new("audio_reused", &[&m.model_name, &m.audio_name]));
            } else {
                warnings.push(Note::new("audio_unknown", &[&m.model_name, &m.audio_name]));
            }
        }
    }
    if !c.detail.large_resources.is_empty() {
        c.infos.push(Note::new(
            "large_resource_separate",
            &[&c.detail.large_resources.join(", ")],
        ));
    }
    c.warnings = warnings;
}

// ------------------------------------------------------------------ meta

/// A name in `vehicles.meta` that carries the car's own model name (so it
/// is not one of the game's): model, field, name.
type SelfRef = (String, String, String);

/// Fields of `vehicles.meta` that name entries of `vehiclelayouts.meta`.
const LAYOUT_FIELDS: [&str; 4] = [
    "layout",
    "coverBoundOffsets",
    "POVTuningInfo",
    "explosionInfo",
];

/// References a car makes to layout entries named after itself (A36): the
/// game's own entries never carry an add-on's model name, so such a name
/// must be defined in the mod's own `vehiclelayouts.meta`.
pub fn self_refs(doc: &Element) -> Vec<SelfRef> {
    let Some(datas) = doc.child("InitDatas") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for it in datas.children_named("Item") {
        let Some(model) = it.text_at("modelName").map(str::trim) else {
            continue;
        };
        if model.len() < 3 {
            continue;
        }
        let lower = model.to_ascii_lowercase();
        let mut push = |field: &str, name: &str| {
            let name = name.trim();
            if name.to_ascii_lowercase().contains(&lower) {
                out.push((model.to_string(), field.to_string(), name.to_string()));
            }
        };
        for field in LAYOUT_FIELDS {
            if let Some(v) = it.text_at(field) {
                push(field, v);
            }
        }
        if let Some(fp) = it.child("firstPersonDrivebyData") {
            for i in fp.children_named("Item") {
                push("firstPersonDrivebyData", &i.text);
            }
        }
    }
    out
}

/// Every `<Name>` defined in a `vehiclelayouts.meta`, lower case.
pub fn defined_names(doc: &Element, out: &mut BTreeSet<String>) {
    if doc.name == "Name" && !doc.text.trim().is_empty() {
        out.insert(doc.text.trim().to_ascii_lowercase());
    }
    for c in &doc.children {
        defined_names(c, out);
    }
}

fn undefined_refs(refs: &[SelfRef], defined: &BTreeSet<String>, warnings: &mut Vec<Note>) {
    for (model, field, name) in refs {
        if !defined.contains(&name.to_ascii_lowercase()) {
            warnings.push(Note::new("layout_ref_undefined", &[model, field, name]));
        }
    }
}

fn models_of(doc: &Element) -> Vec<VehicleModel> {
    let Some(datas) = doc.child("InitDatas") else {
        return Vec::new();
    };
    datas
        .children_named("Item")
        .filter_map(|it| {
            let model_name = it.text_at("modelName")?.to_string();
            let t = |k: &str| it.text_at(k).unwrap_or_default().to_string();
            Some(VehicleModel {
                txd_name: t("txdName"),
                handling_id: t("handlingId"),
                game_name: t("gameName"),
                make_name: t("vehicleMakeName"),
                audio_name: t("audioNameHash"),
                vehicle_class: t("vehicleClass"),
                model_name,
            })
        })
        .collect()
}

fn handling_items(doc: &Element) -> u32 {
    let Some(data) = doc.child("HandlingData") else {
        return 0;
    };
    let mut n = 0;
    for item in data.children_named("Item") {
        n += 1;
        if let Some(sub) = item.child("SubHandlingData") {
            n += sub
                .children_named("Item")
                .filter(|s| {
                    s.attr("type")
                        .is_some_and(|t| !t.eq_ignore_ascii_case("NULL"))
                })
                .count() as u32;
        }
    }
    n
}

fn carcols_ids(doc: &Element, d: &mut VehicleDetail) {
    let ids = |section: &str| -> Vec<u32> {
        doc.child(section)
            .map(|s| {
                s.children_named("Item")
                    .filter_map(|i| i.child("id")?.attr("value")?.trim().parse().ok())
                    .collect()
            })
            .unwrap_or_default()
    };
    d.modkit_ids.extend(ids("Kits"));
    d.siren_ids.extend(ids("Sirens"));
    d.light_ids.extend(ids("Lights"));
}

// ------------------------------------------------------------------ loose

/// Loose cars: a folder with a `vehicles.meta` (`CVehicleModelInfo__InitDataList`)
/// whose models have `.yft` files under the same root. A meta in a folder
/// named `data` (LML / FiveM layout) uses the parent folder as the root.
fn loose_candidates(tree: &ModTree, skip: &dyn Fn(&str) -> bool) -> Vec<Candidate> {
    let mut roots: BTreeMap<String, Vec<&ModFile>> = BTreeMap::new();
    for f in &tree.files {
        if skip(&f.rel) {
            continue;
        }
        if let FileKind::Xml { root } = &f.kind
            && root.eq_ignore_ascii_case("CVehicleModelInfo__InitDataList")
        {
            let dir = f.dir();
            let r = match dir.rsplit_once('/') {
                Some((parent, last)) if last.eq_ignore_ascii_case("data") => parent.to_string(),
                None if dir.eq_ignore_ascii_case("data") => String::new(),
                _ => dir.to_string(),
            };
            roots.entry(r).or_default().push(f);
        }
    }
    let mut out = Vec::new();
    for (root, metas) in roots {
        let files: Vec<String> = tree
            .files
            .iter()
            .filter(|f| under(&f.rel, &root) && !skip(&f.rel))
            .map(|f| f.rel.clone())
            .collect();
        let mut warnings = Vec::new();
        let mut detail = VehicleDetail {
            source: VehicleSource::Loose { dir: root.clone() },
            dlc_name: None,
            models: Vec::new(),
            handling_items: 0,
            modkit_ids: Vec::new(),
            siren_ids: Vec::new(),
            light_ids: Vec::new(),
            archives: 0,
            large_resources: Vec::new(),
            has_name_text: false,
            pack_refs: Vec::new(),
            own_pack: false,
            keep_apart: Vec::new(),
            peds: Vec::new(),
            ped_label: None,
            weapons: Vec::new(),
        };
        let parse_file = |f: &ModFile, warnings: &mut Vec<Note>| -> Option<Element> {
            let text = tree.read_text(&f.rel, MAX_META).ok()?;
            match xmldom::parse(&text) {
                Ok(e) => Some(e),
                Err(err) => {
                    warnings.push(Note::new("xml_broken", &[&f.rel, &err]));
                    None
                }
            }
        };
        let mut refs: Vec<SelfRef> = Vec::new();
        let mut defined: BTreeSet<String> = BTreeSet::new();
        for m in &metas {
            if let Some(doc) = parse_file(m, &mut warnings) {
                detail.models.extend(models_of(&doc));
                refs.extend(self_refs(&doc));
            }
        }
        let mut yfts = BTreeSet::new();
        let mut audio = false;
        for rel in &files {
            let Some(f) = tree.get(rel) else { continue };
            let name = f.name().to_ascii_lowercase();
            match &f.kind {
                FileKind::Xml { root } if root.eq_ignore_ascii_case("CHandlingDataMgr") => {
                    if let Some(doc) = parse_file(f, &mut warnings) {
                        detail.handling_items += handling_items(&doc);
                    }
                }
                FileKind::Xml { root } if root.eq_ignore_ascii_case("CVehicleMetadataMgr") => {
                    if let Some(doc) = parse_file(f, &mut warnings) {
                        defined_names(&doc, &mut defined);
                    }
                }
                FileKind::Xml { root }
                    if root.eq_ignore_ascii_case("CVehicleModelInfoVarGlobal") =>
                {
                    if let Some(doc) = parse_file(f, &mut warnings) {
                        carcols_ids(&doc, &mut detail);
                    }
                }
                FileKind::Resource { .. } => {
                    if f.size >= u64::from(SIZE24_MAX) {
                        detail.large_resources.push(rel.clone());
                    }
                    if let Some(stem) = name.strip_suffix(".yft") {
                        yfts.insert(stem.to_string());
                    }
                }
                FileKind::Rpf { .. } => {
                    detail.archives += 1;
                    if name.ends_with(".rpf") && f.rel.to_ascii_lowercase().contains("/lang/") {
                        detail.has_name_text = true;
                    }
                }
                _ => {}
            }
            if name.ends_with(".awc") || name.ends_with(".rel") {
                audio = true;
            }
            if name.ends_with(".gxt2") {
                detail.has_name_text = true;
            }
        }
        undefined_refs(&refs, &defined, &mut warnings);
        let mut names: Vec<String> = detail
            .models
            .iter()
            .map(|m| m.model_name.to_ascii_lowercase())
            .collect();
        names.sort();
        let mut c = Candidate {
            root: root.clone(),
            files,
            key: format!("loose:{}", names.join(",")),
            title: String::new(),
            score: SCORE_LOOSE,
            evidence: vec![Note::new("vehicles_meta_found", &[&metas[0].rel])],
            warnings: Vec::new(),
            infos: Vec::new(),
            blocker: None,
            detail,
        };
        finish(&mut c, &yfts, audio, warnings, SCORE_LOOSE);
        out.push(c);
    }
    out
}
