//! Merged add-on vehicle packs (M2 2.6, owner decision: GTAForge-installed
//! cars always go into merged packs).
//!
//! A car is first loaded into a neutral form ([`CarFiles`]) from a ready
//! `dlc.rpf` or from loose files, then several cars are written into one
//! OPEN `dlc.rpf`:
//! - each car's `.meta` files go to `common/data/<car>/`;
//! - all resources share `x64/levels/gta5/vehicles/vehicles.rpf`;
//! - other files keep their paths (tuning `*_mods.rpf`, language packs);
//! - `content.xml` is generated; a file keeps the `fileType` its own pack
//!   gave it, loose metas get the type of their root element (A26);
//! - compression follows A18 (`.meta`/`.xml` deflate, resources and nested
//!   `.rpf` stored).
//!
//! This is the layout verified with 500 cars in T8 (A23).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};

use crate::modtree::ModTree;
use crate::rpf::{Archive, Builder, Compression};
use crate::xmldom;

/// Folder of the shared vehicles archive inside a merged pack.
pub const VEHICLES_RPF: &str = "x64/levels/gta5/vehicles/vehicles.rpf";

#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error("cannot read {0}: {1}")]
    Read(String, String),
    #[error("two cars use the same file {0} and cannot share a pack")]
    Clash(String),
    #[error("RPF: {0}")]
    Rpf(#[from] crate::rpf::Error),
}

/// One file of a car with its `content.xml` type, if it is listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarFile {
    pub path: String,
    pub file_type: Option<String>,
    pub data: Vec<u8>,
}

/// A car in neutral form. `key` is a unique folder-safe name (normally the
/// first model name).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarFiles {
    pub key: String,
    /// `.meta` / `.xml` data files (paths are only used for their file name).
    pub metas: Vec<CarFile>,
    /// Resources for the shared `vehicles.rpf`: (file name, bytes).
    pub resources: Vec<(String, Vec<u8>)>,
    /// Everything else, at its path inside the pack.
    pub extras: Vec<CarFile>,
}

impl CarFiles {
    /// Paths this car needs to itself in a pack (used to keep clashing cars
    /// apart, e.g. two cars with `x64/data/lang/americandlc.rpf`).
    pub fn exclusive_paths(&self) -> BTreeSet<String> {
        let mut s: BTreeSet<String> = self
            .extras
            .iter()
            .map(|e| e.path.to_ascii_lowercase())
            .collect();
        s.extend(
            self.resources
                .iter()
                .map(|(n, _)| format!("{VEHICLES_RPF}/{n}").to_ascii_lowercase()),
        );
        s
    }
}

/// Types for loose metas, by root element, as seen in real packs' own
/// `content.xml` files (A26).
pub fn type_for_root(root: &str) -> Option<&'static str> {
    Some(match root {
        "CVehicleModelInfo__InitDataList" => "VEHICLE_METADATA_FILE",
        "CHandlingDataMgr" => "HANDLING_FILE",
        "CVehicleModelInfoVariation" => "VEHICLE_VARIATION_FILE",
        "CVehicleModelInfoVarGlobal" => "CARCOLS_FILE",
        "CVehicleMetadataMgr" => "VEHICLE_LAYOUTS_FILE",
        "CExtraTextMetaFile" => "TEXTFILE_METAFILE",
        "ShopVehicleDataArray" => "VEHICLE_SHOP_DLC_FILE",
        _ => return None,
    })
}

const META_TYPES: &[&str] = &[
    "VEHICLE_METADATA_FILE",
    "HANDLING_FILE",
    "VEHICLE_VARIATION_FILE",
    "CARCOLS_FILE",
    "VEHICLE_LAYOUTS_FILE",
    "TEXTFILE_METAFILE",
    "VEHICLE_SHOP_DLC_FILE",
];

// ------------------------------------------------------------------ loading

/// Reads an archive into `path -> bytes`; nested archives become folders
/// named `*.rpf`, empty ones are kept as keys ending in `/`.
pub fn read_tree<R: Read + Seek>(
    a: &mut Archive<R>,
    prefix: &str,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), PackError> {
    let items: Vec<_> = a
        .list()
        .into_iter()
        .map(|(id, e)| (id, e.path.clone(), e.kind))
        .collect();
    let full = |p: &str| {
        if prefix.is_empty() {
            p.to_string()
        } else {
            format!("{prefix}/{p}")
        }
    };
    for (id, path, kind) in items {
        if kind.is_dir() {
            if a.children(id).is_empty() {
                out.insert(format!("{}/", full(&path)), Vec::new());
            }
        } else if path.to_ascii_lowercase().ends_with(".rpf") {
            // A `.rpf` that does not open as an OPEN RPF7 archive is copied
            // byte for byte (A27).
            let nested = match a.open_nested(id) {
                Ok(mut n) => {
                    let mut inner = BTreeMap::new();
                    if n.list().is_empty() {
                        inner.insert(format!("{}/", full(&path)), Vec::new());
                    }
                    read_tree(&mut n, &full(&path), &mut inner)?;
                    Some(inner)
                }
                Err(_) => None,
            };
            match nested {
                Some(inner) => out.extend(inner),
                None => {
                    out.insert(full(&path), a.read(id)?);
                }
            }
        } else {
            out.insert(full(&path), a.read(id)?);
        }
    }
    Ok(())
}

/// Path in a pack for a `content.xml` file name (`dlc_x:/%PLATFORM%/a` → `x64/a`).
fn content_path(filename: &str) -> String {
    let p = filename.split_once(":/").map_or(filename, |(_, p)| p);
    p.replace("%PLATFORM%", "x64")
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_string()
}

/// `(path, fileType)` of a pack's `content.xml`.
fn content_entries(files: &BTreeMap<String, Vec<u8>>) -> Vec<(String, String)> {
    let Some((_, data)) = files
        .iter()
        .find(|(p, _)| p.eq_ignore_ascii_case("content.xml"))
    else {
        return Vec::new();
    };
    let Ok(doc) = xmldom::parse(&String::from_utf8_lossy(data)) else {
        return Vec::new();
    };
    let Some(df) = doc.child("dataFiles") else {
        return Vec::new();
    };
    df.children_named("Item")
        .filter_map(|i| {
            Some((
                content_path(i.text_at("filename")?),
                i.text_at("fileType")?.to_string(),
            ))
        })
        .collect()
}

/// A language archive (`x64/data/lang/*.rpf`) that did not open as an
/// OPEN RPF7 archive ([`read_tree`] keeps it as one file): encrypted or
/// broken in the mod itself. LML skips it in the game; GTAForge leaves it
/// out of its merged packs (owner, 2026-12-19; gfveh002 / gfveh003).
pub fn is_opaque_language_archive(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower
        .strip_prefix("x64/data/lang/")
        .is_some_and(|n| !n.contains('/') && n.ends_with(".rpf"))
}

/// Loads a car from the flat file map of a ready pack (see [`read_tree`]).
pub fn car_from_pack(key: &str, files: &BTreeMap<String, Vec<u8>>) -> CarFiles {
    let entries = content_entries(files);
    let type_of = |path: &str| {
        entries
            .iter()
            .find(|(p, _)| p.eq_ignore_ascii_case(path))
            .map(|(_, t)| t.clone())
    };
    // Nested archives listed in content.xml that hold the car's resources.
    let resource_archives: BTreeSet<String> = entries
        .iter()
        .filter(|(p, t)| t == "RPF_FILE" && files.keys().any(|k| is_resource_in(k, p)))
        .filter(|(p, _)| !p.to_ascii_lowercase().contains("vehiclemods"))
        .map(|(p, _)| p.to_ascii_lowercase())
        .collect();
    let mut car = CarFiles {
        key: key.into(),
        metas: Vec::new(),
        resources: Vec::new(),
        extras: Vec::new(),
    };
    for (path, data) in files {
        let lower = path.to_ascii_lowercase();
        if lower == "content.xml" || lower == "setup2.xml" || is_opaque_language_archive(path) {
            continue;
        }
        if let Some(arc) = resource_archives
            .iter()
            .find(|a| lower.starts_with(&format!("{a}/")))
        {
            let name = &path[arc.len() + 1..];
            if !name.contains('/') && !name.is_empty() {
                car.resources.push((name.to_string(), data.clone()));
                continue;
            }
        }
        let ty = type_of(path);
        if ty.as_deref().is_some_and(|t| META_TYPES.contains(&t)) {
            car.metas.push(CarFile {
                path: path.clone(),
                file_type: ty,
                data: data.clone(),
            });
        } else {
            // Nested archives listed in content.xml keep their type via their folder.
            let listed = entries
                .iter()
                .find(|(p, t)| {
                    t == "RPF_FILE" && lower.starts_with(&format!("{}/", p.to_ascii_lowercase()))
                        || lower == format!("{}/", p.to_ascii_lowercase())
                })
                .map(|(p, t)| (p.clone(), t.clone()));
            let file_type = if lower.ends_with('/') || listed.is_none() {
                ty
            } else {
                None
            };
            car.extras.push(CarFile {
                path: path.clone(),
                file_type,
                data: data.clone(),
            });
            if let Some((p, t)) = listed
                && !car
                    .extras
                    .iter()
                    .any(|e| e.path.eq_ignore_ascii_case(&p) && e.data.is_empty())
                && !car.extras.iter().any(|e| e.path == format!("{p}/@type"))
            {
                // Remember the listed archive once (marker entry).
                car.extras.push(CarFile {
                    path: format!("{p}/@type"),
                    file_type: Some(t),
                    data: Vec::new(),
                });
            }
        }
    }
    car
}

fn is_resource_in(key: &str, archive: &str) -> bool {
    let k = key.to_ascii_lowercase();
    let a = archive.to_ascii_lowercase();
    k.starts_with(&format!("{a}/"))
        && (k.ends_with(".yft")
            || k.ends_with(".ytd")
            || k.ends_with(".ydr")
            || k.ends_with(".ydd")
            || k.ends_with(".ycd"))
}

/// Loads a loose car: every RSC7 resource under `dir` goes into the shared
/// `vehicles.rpf`, every known `.meta` becomes a data file (A26). Other
/// files are left out and returned as `skipped`.
pub fn car_from_loose(
    key: &str,
    tree: &ModTree,
    dir: &str,
) -> Result<(CarFiles, Vec<String>), PackError> {
    use crate::modtree::FileKind;
    let mut car = CarFiles {
        key: key.into(),
        metas: Vec::new(),
        resources: Vec::new(),
        extras: Vec::new(),
    };
    let mut skipped = Vec::new();
    for f in &tree.files {
        if !(dir.is_empty() || f.rel.starts_with(&format!("{dir}/"))) {
            continue;
        }
        let read = || {
            std::fs::read(tree.path(&f.rel))
                .map_err(|e| PackError::Read(f.rel.clone(), e.to_string()))
        };
        match &f.kind {
            FileKind::Resource { .. } => car.resources.push((f.name().to_string(), read()?)),
            FileKind::Xml { root } if type_for_root(root).is_some() => {
                car.metas.push(CarFile {
                    path: f.rel.clone(),
                    file_type: type_for_root(root).map(str::to_string),
                    data: read()?,
                });
            }
            FileKind::Text | FileKind::Image => {}
            _ => skipped.push(f.rel.clone()),
        }
    }
    Ok((car, skipped))
}

/// Loads a loose car from `rel -> bytes` (paths relative to the car's
/// folder): RSC7 resources go into the shared `vehicles.rpf`, known metas
/// become data files (A26). Returns the files that were left out.
pub fn car_from_loose_map(key: &str, files: &BTreeMap<String, Vec<u8>>) -> (CarFiles, Vec<String>) {
    let mut car = CarFiles {
        key: key.into(),
        metas: Vec::new(),
        resources: Vec::new(),
        extras: Vec::new(),
    };
    let mut skipped = Vec::new();
    for (rel, data) in files {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        if data.starts_with(b"RSC7") {
            car.resources.push((name.to_string(), data.clone()));
            continue;
        }
        let head = &data[..data.len().min(4096)];
        if let Some(t) = crate::modtree::xml_root(head)
            .as_deref()
            .and_then(type_for_root)
        {
            car.metas.push(CarFile {
                path: rel.clone(),
                file_type: Some(t.to_string()),
                data: data.clone(),
            });
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if !(lower.ends_with(".txt")
            || lower.ends_with(".md")
            || lower.ends_with(".png")
            || lower.ends_with(".jpg"))
        {
            skipped.push(rel.clone());
        }
    }
    (car, skipped)
}

// ------------------------------------------------------------------ packing

/// Splits cars into packs of at most `per_pack`, keeping cars whose
/// exclusive paths clash in different packs. Returns indexes into `cars`.
pub fn assign(cars: &[CarFiles], per_pack: usize) -> Vec<Vec<usize>> {
    let per_pack = per_pack.max(1);
    let mut packs: Vec<(Vec<usize>, BTreeSet<String>)> = Vec::new();
    for (i, car) in cars.iter().enumerate() {
        let paths = car.exclusive_paths();
        let slot = packs
            .iter_mut()
            .find(|(m, used)| m.len() < per_pack && used.is_disjoint(&paths));
        match slot {
            Some((m, used)) => {
                m.push(i);
                used.extend(paths);
            }
            None => packs.push((vec![i], paths)),
        }
    }
    packs.into_iter().map(|(m, _)| m).collect()
}

/// `setup2.xml` `order` of GTAForge's merged packs.
pub const DEFAULT_ORDER: u32 = 9;

/// Writes one merged pack named `pack` (also its `dlc_<pack>` device).
pub fn build_pack(pack: &str, cars: &[&CarFiles]) -> Result<Builder, PackError> {
    build_pack_ordered(pack, cars, DEFAULT_ORDER)
}

/// [`build_pack`] with the pack's `setup2.xml` `order`.
pub fn build_pack_ordered(
    pack: &str,
    cars: &[&CarFiles],
    order: u32,
) -> Result<Builder, PackError> {
    let mut b = Builder::new().with_compression(Compression::Deflate);
    let mut items: Vec<(String, String)> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut claim = |p: &str| -> Result<(), PackError> {
        if !seen.insert(p.to_ascii_lowercase()) {
            return Err(PackError::Clash(p.to_string()));
        }
        Ok(())
    };
    let mut vehicles = Builder::new();
    let mut nested: BTreeMap<String, Builder> = BTreeMap::new();
    let mut empty_nested: BTreeSet<String> = BTreeSet::new();
    let mut has_resources = false;
    // One text definition per pack: the car that ships language packs, or
    // the first one (A26).
    let has_lang = |c: &CarFiles| {
        c.extras
            .iter()
            .any(|e| e.path.to_ascii_lowercase().contains("/lang/"))
    };
    let text_owner = cars.iter().position(|c| has_lang(c)).unwrap_or(0);
    for (ci, car) in cars.iter().enumerate() {
        for m in &car.metas {
            if m.file_type.as_deref() == Some("TEXTFILE_METAFILE") && ci != text_owner {
                continue;
            }
            let base = m.path.rsplit('/').next().unwrap_or(&m.path);
            let path = format!("common/data/{}/{base}", car.key);
            claim(&path)?;
            b.add_file(&path, m.data.clone())?;
            if let Some(t) = &m.file_type {
                items.push((path, t.clone()));
            }
        }
        for (name, data) in &car.resources {
            claim(&format!("{VEHICLES_RPF}/{name}"))?;
            vehicles.add_file(name, data.clone())?;
            has_resources = true;
        }
        for e in &car.extras {
            if let Some(arc) = e.path.strip_suffix("/@type") {
                items.push((
                    arc.to_string(),
                    e.file_type.clone().unwrap_or_else(|| "RPF_FILE".into()),
                ));
                continue;
            }
            if let Some(arc) = e.path.strip_suffix('/') {
                claim(&e.path)?;
                empty_nested.insert(arc.to_string());
                continue;
            }
            claim(&e.path)?;
            // Files inside a nested archive (`a/b.rpf/c`) go into that archive.
            let parts: Vec<&str> = e.path.split('/').collect();
            if let Some(i) = parts[..parts.len() - 1]
                .iter()
                .position(|p| p.to_ascii_lowercase().ends_with(".rpf"))
            {
                let arc = parts[..=i].join("/");
                nested
                    .entry(arc)
                    .or_default()
                    .add_file(&parts[i + 1..].join("/"), e.data.clone())?;
            } else {
                b.add_file(&e.path, e.data.clone())?;
                if let Some(t) = &e.file_type {
                    items.push((e.path.clone(), t.clone()));
                }
            }
        }
    }
    if has_resources {
        b.add_nested(VEHICLES_RPF, vehicles)?;
        items.push((VEHICLES_RPF.to_string(), "RPF_FILE".into()));
    }
    for arc in empty_nested {
        if !nested.contains_key(&arc) {
            b.add_nested(&arc, Builder::new())?;
        }
    }
    for (arc, nb) in nested {
        b.add_nested(&arc, nb)?;
    }
    items.sort_by(|a, b| {
        type_rank(&a.1)
            .cmp(&type_rank(&b.1))
            .then_with(|| a.0.cmp(&b.0))
    });
    items.dedup();
    b.add_file("content.xml", content_xml(pack, &items).into_bytes())?;
    b.add_file("setup2.xml", setup2_xml_ordered(pack, order).into_bytes())?;
    Ok(b)
}

fn type_rank(t: &str) -> usize {
    META_TYPES
        .iter()
        .position(|m| *m == t)
        .unwrap_or(META_TYPES.len())
}

fn platform(path: &str) -> String {
    path.strip_prefix("x64/")
        .map_or_else(|| path.to_string(), |r| format!("%PLATFORM%/{r}"))
}

/// `content.xml` in the form real packs use.
pub fn content_xml(pack: &str, items: &[(String, String)]) -> String {
    let mut x = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<CDataFileMgr__ContentsOfDataFileXml>\n\t<disabledFiles />\n\t<includedXmlFiles />\n\t<includedDataFiles />\n\t<dataFiles>\n",
    );
    for (p, t) in items {
        x.push_str(&format!(
            "\t\t<Item>\n\t\t\t<filename>dlc_{pack}:/{}</filename>\n\t\t\t<fileType>{t}</fileType>\n\t\t\t<locked value=\"false\" />\n\t\t\t<disabled value=\"true\" />\n\t\t\t<persistent value=\"true\" />\n\t\t\t<overlay value=\"true\" />\n\t\t</Item>\n",
            platform(p)
        ));
    }
    x.push_str(&format!("\t</dataFiles>\n\t<contentChangeSets>\n\t\t<Item>\n\t\t\t<changeSetName>{pack}_AUTOGEN</changeSetName>\n\t\t\t<filesToEnable>\n"));
    for (p, _) in items {
        x.push_str(&format!(
            "\t\t\t\t<Item>dlc_{pack}:/{}</Item>\n",
            platform(p)
        ));
    }
    x.push_str("\t\t\t</filesToEnable>\n\t\t</Item>\n\t</contentChangeSets>\n\t<patchFiles />\n</CDataFileMgr__ContentsOfDataFileXml>\n");
    x
}

/// `setup2.xml` in the form real packs use.
pub fn setup2_xml(pack: &str) -> String {
    setup2_xml_ordered(pack, DEFAULT_ORDER)
}

/// [`setup2_xml`] with its `order` value.
pub fn setup2_xml_ordered(pack: &str, order: u32) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<SSetupData>\n\t<deviceName>dlc_{pack}</deviceName>\n\t<datFile>content.xml</datFile>\n\t<timeStamp>00/00/0000 00:00:00</timeStamp>\n\t<nameHash>{pack}</nameHash>\n\t<contentChangeSetGroups>\n\t\t<Item>\n\t\t\t<NameHash>GROUP_STARTUP</NameHash>\n\t\t\t<ContentChangeSets>\n\t\t\t\t<Item>{pack}_AUTOGEN</Item>\n\t\t\t</ContentChangeSets>\n\t\t</Item>\n\t</contentChangeSetGroups>\n\t<type>EXTRACONTENT_COMPAT_PACK</type>\n\t<order value=\"{order}\" />\n</SSetupData>\n"
    )
}

/// LML `install.xml` for a pack folder (`<DlcRpf>`, T2).
pub fn lml_install_xml(name: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<EasyInstall>\n  <Name>{name} (GTAForge)</Name>\n  <Author>GTAForge</Author>\n  <Version>1</Version>\n  <Addons>\n    <Addon name=\"{name}\">\n      <DlcRpf>dlc.rpf</DlcRpf>\n    </Addon>\n  </Addons>\n</EasyInstall>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rsc(tag: &[u8]) -> Vec<u8> {
        let mut v = b"RSC7".to_vec();
        v.extend_from_slice(&[162, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        v.extend_from_slice(tag);
        v
    }

    fn pack_files(model: &str, lang: bool) -> BTreeMap<String, Vec<u8>> {
        let mut m = BTreeMap::new();
        let mut put = |p: &str, d: Vec<u8>| {
            m.insert(p.to_string(), d);
        };
        put(
            "setup2.xml",
            format!("<SSetupData><nameHash>{model}</nameHash></SSetupData>").into_bytes(),
        );
        put(
            "content.xml",
            format!(
                "<CDataFileMgr__ContentsOfDataFileXml><dataFiles>\
                 <Item><filename>dlc_{model}:/data/vehicles.meta</filename><fileType>VEHICLE_METADATA_FILE</fileType></Item>\
                 <Item><filename>dlc_{model}:/data/dlctext.meta</filename><fileType>TEXTFILE_METAFILE</fileType></Item>\
                 <Item><filename>dlc_{model}:/%PLATFORM%/vehicles.rpf</filename><fileType>RPF_FILE</fileType></Item>\
                 <Item><filename>dlc_{model}:/%PLATFORM%/vehiclemods/{model}_mods.rpf</filename><fileType>RPF_FILE</fileType></Item>\
                 </dataFiles></CDataFileMgr__ContentsOfDataFileXml>"
            )
            .into_bytes(),
        );
        put("data/vehicles.meta", format!("<CVehicleModelInfo__InitDataList><modelName>{model}</modelName></CVehicleModelInfo__InitDataList>").into_bytes());
        put("data/dlctext.meta", b"<CExtraTextMetaFile/>".to_vec());
        put(
            &format!("x64/vehicles.rpf/{model}.yft"),
            rsc(model.as_bytes()),
        );
        put(&format!("x64/vehicles.rpf/{model}.ytd"), rsc(b"t"));
        put(
            &format!("x64/vehiclemods/{model}_mods.rpf/{model}_bonnet.yft"),
            rsc(b"b"),
        );
        if lang {
            put(
                "x64/data/lang/americandlc.rpf/global.gxt2",
                b"2TXG".to_vec(),
            );
        }
        m
    }

    #[test]
    fn pack_car_is_split_into_metas_resources_and_extras() {
        let car = car_from_pack("m3car", &pack_files("m3car", true));
        let metas: Vec<_> = car
            .metas
            .iter()
            .map(|m| (m.path.as_str(), m.file_type.as_deref()))
            .collect();
        assert_eq!(
            metas,
            [
                ("data/dlctext.meta", Some("TEXTFILE_METAFILE")),
                ("data/vehicles.meta", Some("VEHICLE_METADATA_FILE"))
            ]
        );
        let res: Vec<_> = car.resources.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(res, ["m3car.yft", "m3car.ytd"]);
        let extras: Vec<_> = car.extras.iter().map(|e| e.path.as_str()).collect();
        assert!(extras.contains(&"x64/vehiclemods/m3car_mods.rpf/m3car_bonnet.yft"));
        assert!(extras.contains(&"x64/data/lang/americandlc.rpf/global.gxt2"));
    }

    #[test]
    fn cars_with_language_packs_go_to_different_packs() {
        let cars = vec![
            car_from_pack("a", &pack_files("a", true)),
            car_from_pack("b", &pack_files("b", false)),
            car_from_pack("c", &pack_files("c", true)),
        ];
        assert_eq!(assign(&cars, 10), [vec![0, 1], vec![2]]);
        assert_eq!(assign(&cars, 1), [vec![0], vec![1], vec![2]]);
    }

    #[test]
    fn merged_pack_round_trips_with_generated_content_xml() {
        let a = car_from_pack("cara", &pack_files("cara", true));
        let b = car_from_pack("carb", &pack_files("carb", false));
        let bytes = build_pack("gfveh001", &[&a, &b])
            .expect("build")
            .to_bytes()
            .expect("bytes");
        let mut arc = Archive::from_bytes(bytes).expect("open");
        let mut files = BTreeMap::new();
        read_tree(&mut arc, "", &mut files).expect("tree");
        for p in [
            "common/data/cara/vehicles.meta",
            "common/data/carb/vehicles.meta",
            "x64/levels/gta5/vehicles/vehicles.rpf/cara.yft",
            "x64/levels/gta5/vehicles/vehicles.rpf/carb.ytd",
            "x64/vehiclemods/cara_mods.rpf/cara_bonnet.yft",
            "x64/data/lang/americandlc.rpf/global.gxt2",
        ] {
            assert!(
                files.contains_key(p),
                "missing {p}: {:?}",
                files.keys().collect::<Vec<_>>()
            );
        }
        let content = String::from_utf8(files["content.xml"].clone()).expect("utf8");
        for line in [
            "<filename>dlc_gfveh001:/common/data/cara/vehicles.meta</filename>",
            "<filename>dlc_gfveh001:/%PLATFORM%/levels/gta5/vehicles/vehicles.rpf</filename>",
            "<filename>dlc_gfveh001:/%PLATFORM%/vehiclemods/carb_mods.rpf</filename>",
            "<changeSetName>gfveh001_AUTOGEN</changeSetName>",
        ] {
            assert!(content.contains(line), "{line}\n{content}");
        }
        assert!(
            !content.contains("x64/vehicles.rpf"),
            "old per-car archive is not listed"
        );
        assert!(
            !content.contains("americandlc"),
            "language packs are not listed (text via dlctext.meta)"
        );
        let setup = String::from_utf8(files["setup2.xml"].clone()).expect("utf8");
        assert!(setup.contains("<deviceName>dlc_gfveh001</deviceName>"));
        // The merged content.xml parses and lists each entry once.
        let entries = content_entries(&files);
        let unique: BTreeSet<_> = entries.iter().collect();
        assert_eq!(unique.len(), entries.len());
    }

    #[test]
    fn an_rpf_that_does_not_open_is_kept_byte_for_byte() {
        // Build a pack whose language "rpf" is opaque bytes (seen in real packs).
        let mut b = Builder::new();
        b.add_file(
            "setup2.xml",
            b"<SSetupData><nameHash>opq</nameHash></SSetupData>".to_vec(),
        )
        .expect("add");
        b.add_file("content.xml", b"<CDataFileMgr__ContentsOfDataFileXml><dataFiles/></CDataFileMgr__ContentsOfDataFileXml>".to_vec()).expect("add");
        let opaque: Vec<u8> = vec![0x7d, 0x91, 0x51, 0x6b, 0x6e, 0x6f, 0x74];
        b.add_file("x64/data/lang/americandlc.rpf", opaque.clone())
            .expect("add");
        b.add_file("x64/data/other.rpf", opaque.clone())
            .expect("add");
        let mut a = Archive::from_bytes(b.to_bytes().expect("build")).expect("open");
        let mut files = BTreeMap::new();
        read_tree(&mut a, "", &mut files).expect("tree");
        assert_eq!(files["x64/data/lang/americandlc.rpf"], opaque);
        let car = car_from_pack("opq", &files);
        let out = build_pack("p", &[&car])
            .expect("pack")
            .to_bytes()
            .expect("bytes");
        let mut a = Archive::from_bytes(out).expect("open");
        let mut back = BTreeMap::new();
        read_tree(&mut a, "", &mut back).expect("tree");
        assert_eq!(back["x64/data/other.rpf"], opaque);
        // A language archive that does not open is left out (gfveh002).
        assert!(!back.contains_key("x64/data/lang/americandlc.rpf"));
    }

    #[test]
    fn clashing_cars_cannot_be_forced_into_one_pack() {
        let a = car_from_pack("a", &pack_files("a", true));
        let c = car_from_pack("c", &pack_files("c", true));
        assert!(matches!(
            build_pack("p", &[&a, &c]),
            Err(PackError::Clash(_))
        ));
    }

    #[test]
    fn loose_meta_types_come_from_root_elements() {
        assert_eq!(type_for_root("CHandlingDataMgr"), Some("HANDLING_FILE"));
        assert_eq!(
            type_for_root("CVehicleModelInfoVarGlobal"),
            Some("CARCOLS_FILE")
        );
        assert_eq!(type_for_root("SomethingElse"), None);
    }
}
