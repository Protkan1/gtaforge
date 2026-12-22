//! Add-on ped handler (M6, A105): loose ped models (`.yft`, `.ydd`, `.ytd`
//! and `.ymt` with one name, not named after a base-game ped) become a
//! small pack GTAForge builds, one pack per model:
//!
//! - `x64/models/cdimages/<pack>.rpf` holds the four files and is
//!   registered as `PEDSTREAM_FILE`;
//! - `common/data/peds.meta` (`PED_METADATA_FILE`) holds one
//!   `CPedModelInfo` entry per model; its values are the female,
//!   not-streamed entry of a released ped pack (A105);
//! - `setup2.xml` is the one of loose map packs (M5d).
//!
//! The model name is the spawn name. Whether a ped is female and streamed
//! comes from the mod's ReadMe (add-on ped mods name the AddonPeds editor
//! settings there, e.g. "Set it Female and False (Is Streamed)"); when the
//! ReadMe does not say, the user is asked. Not-streamed female (A105) and
//! male (A106) peds have a template; streamed peds are blocked, not guessed.
//! A model's alternative texture in a sub-folder of its own folder
//! (`Homecoming/Closed Eyes/<model>.ytd`) is offered as a tick box.
//!
//! A ready add-on ped pack (a `dlc.rpf` with its own `peds.meta`, A146) is
//! installed unchanged as its own LML pack.

use std::collections::{BTreeMap, BTreeSet};

use crate::engine::{Choice, Claim, Handler, Ignored, Note, PartDetail, PartKind, Question};
use crate::handlers::map::{BuildEntry, MapDetail};
use crate::modtree::{FileKind, ModFile, ModTree};

const SCORE: u8 = 95;
const SCORE_INCOMPLETE: u8 = 50;
/// Largest ReadMe read for the ped settings.
const MAX_README: u64 = 256 << 10;
/// The four files of a ped model.
pub const PED_EXTS: [&str; 4] = ["yft", "ydd", "ytd", "ymt"];
/// Where the generated `peds.meta` sits in the pack.
pub const META_PATH: &str = "common/data/peds.meta";
/// Answer key prefix (under `variant:`): `ped:<model>` → `female` / `male`.
pub const ANSWER_PREFIX: &str = "ped:";
/// Answer key prefix (under `variant:`): `ped-off:<model>` → `skip` leaves
/// that outfit out (its tick box in the report).
pub const OFF_PREFIX: &str = "ped-off:";
/// Answer key prefix (under `variant:`): `ped-alt:<model>` → `on` installs
/// the model's alternative texture instead of its own.
pub const ALT_PREFIX: &str = "ped-alt:";
/// Answer key prefix (under `variant:`): `ped-part:<model>:<key>` → `on`
/// installs that set of alternative component files (A114).
pub const PART_PREFIX: &str = "ped-part:";
/// Folder of Menyoo's saved outfits (Lara's presets, A114).
pub const MENYOO_OUTFIT_DIR: &str = "menyooStuff/Outfit";
/// Answer key (under `variant:`): `ped-gender` → `female` / `male` for
/// every outfit of the mod; an outfit's own `ped:<model>` answer wins.
pub const GENDER_KEY: &str = "ped-gender";

/// The ped settings a mod's ReadMe names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReadmeFacts {
    /// `Some(true)` female, `Some(false)` male.
    pub female: Option<bool>,
    pub streamed: Option<bool>,
}

#[derive(Debug, Default, Clone)]
pub struct PedHandler {
    /// The user's answers, `variant:` removed.
    pub choices: BTreeMap<String, String>,
}

/// Loose add-on ped models: (folder, model name, the four files), sorted.
pub fn addon_peds(tree: &ModTree) -> Vec<(String, String, Vec<&ModFile>)> {
    let mut by: BTreeMap<(String, String), Vec<&ModFile>> = BTreeMap::new();
    for f in &tree.files {
        if !PED_EXTS.contains(&f.ext().as_str())
            || !matches!(f.kind, FileKind::Resource { .. })
            || crate::handlers::replace::match_name(f.name()).is_some()
        {
            continue;
        }
        let name = f.name();
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        by.entry((f.dir().to_string(), stem.to_string()))
            .or_default()
            .push(f);
    }
    by.into_iter()
        .filter(|(_, files)| {
            let exts: BTreeSet<String> = files.iter().map(|f| f.ext()).collect();
            exts.len() == PED_EXTS.len() && files.len() == PED_EXTS.len()
        })
        .map(|((dir, stem), mut files)| {
            files.sort_by(|a, b| a.rel.cmp(&b.rel));
            (dir, stem, files)
        })
        .collect()
}

/// An alternative texture of a model: `<dir>/<sub>/<model>.ytd`, the only
/// file of that name in one sub-folder of the model's own folder.
fn alt_texture<'a>(tree: &'a ModTree, dir: &str, model: &str) -> Option<(String, &'a ModFile)> {
    let want = format!("{}.ytd", model.to_ascii_lowercase());
    let mut found = tree.files.iter().filter(|f| {
        f.name().to_ascii_lowercase() == want
            && matches!(f.kind, FileKind::Resource { .. })
            && f.dir()
                .rsplit_once('/')
                .map_or(dir.is_empty() && !f.dir().is_empty(), |(parent, _)| {
                    parent == dir
                })
    });
    let f = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let sub = f
        .dir()
        .rsplit('/')
        .next()
        .unwrap_or(f.dir())
        .trim()
        .to_string();
    Some((sub, f))
}

/// The name of a model's folder when it is the only model there and not
/// the mod's top folder (each outfit in its own folder).
fn own_folder(peds: &[(String, String, Vec<&ModFile>)], dir: &str) -> Option<String> {
    if dir.is_empty() || peds.iter().filter(|(d, _, _)| d == dir).count() != 1 {
        return None;
    }
    let last = |d: &str| d.rsplit('/').next().unwrap_or(d).trim().to_string();
    let name = last(dir);
    if name.is_empty() {
        return None;
    }
    // Two outfits in folders of the same name (Spider-Man's "Homecoming"
    // and "Unmasked/Homecoming"): the whole path tells them apart.
    if peds.iter().any(|(d, _, _)| d != dir && last(d) == name) {
        return Some(
            dir.split('/')
                .map(str::trim)
                .collect::<Vec<_>>()
                .join(" / "),
        );
    }
    Some(name)
}

/// The first picture (by name) in a model's own folder.
fn picture_in(
    tree: &ModTree,
    peds: &[(String, String, Vec<&ModFile>)],
    dir: &str,
) -> Option<String> {
    own_folder(peds, dir)?;
    tree.files
        .iter()
        .filter(|f| f.dir() == dir && f.kind == FileKind::Image)
        .map(|f| f.rel.clone())
        .min()
}

/// Reads the ped settings from text: a line that names "streamed" and
/// says female / male and true / false (the AddonPeds editor's fields).
pub fn readme_facts(text: &str) -> ReadmeFacts {
    let mut out = ReadmeFacts::default();
    for line in text.lines() {
        let l = line.to_ascii_lowercase();
        // "Ped Type: Female" on its own line (Lara Style II's ReadMe).
        if l.contains("ped type") && !l.contains("streamed") {
            if out.female.is_none() {
                let words: Vec<&str> = l.split(|c: char| !c.is_ascii_alphanumeric()).collect();
                if words.contains(&"female") {
                    out.female = Some(true);
                } else if words.contains(&"male") {
                    out.female = Some(false);
                }
            }
            continue;
        }
        if !l.contains("streamed") {
            continue;
        }
        let words: Vec<&str> = l
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        let has = |w: &str| words.contains(&w);
        if out.female.is_none() {
            if has("female") {
                out.female = Some(true);
            } else if has("male") {
                out.female = Some(false);
            }
        }
        if out.streamed.is_none() {
            match (has("true"), has("false")) {
                (true, false) => out.streamed = Some(true),
                (false, true) => out.streamed = Some(false),
                _ => {}
            }
        }
    }
    out
}

/// The facts of every small text file of the mod, merged (first wins).
fn mod_readme(tree: &ModTree) -> ReadmeFacts {
    let mut out = ReadmeFacts::default();
    // Any readme-like or `.txt` file: ReadMes in a Windows code page are
    // not `FileKind::Text` (Mai Shiranui's), so the kind is not asked.
    for f in tree.files.iter().filter(|f| {
        f.size <= MAX_README
            && (f.kind == FileKind::Text || crate::modtree::is_readme(f.name()) || f.ext() == "txt")
    }) {
        let Ok(bytes) = std::fs::read(tree.path(&f.rel)) else {
            continue;
        };
        if bytes.contains(&0) {
            continue;
        }
        let r = readme_facts(&String::from_utf8_lossy(&bytes));
        out.female = out.female.or(r.female);
        out.streamed = out.streamed.or(r.streamed);
    }
    out
}

/// A streamed add-on ped (A111, A114): `<model>.yft` and `<model>.ymt`
/// with a folder `<model>/` beside them holding the component files.
#[derive(Debug)]
pub struct StreamedPed<'a> {
    pub dir: String,
    pub model: String,
    /// The `.yft` and the `.ymt`.
    pub main: Vec<&'a ModFile>,
    /// The component files (`.ydd` / `.ytd`) of `<model>/`.
    pub components: Vec<&'a ModFile>,
}

fn is_component(f: &ModFile) -> bool {
    matches!(f.ext().as_str(), "ydd" | "ytd") && matches!(f.kind, FileKind::Resource { .. })
}

/// The streamed add-on peds of `tree`, sorted.
pub fn streamed_peds(tree: &ModTree) -> Vec<StreamedPed<'_>> {
    let mut out = Vec::new();
    for yft in tree.files.iter().filter(|f| {
        f.ext() == "yft"
            && matches!(f.kind, FileKind::Resource { .. })
            && crate::handlers::replace::match_name(f.name()).is_none()
    }) {
        let name = yft.name();
        let model = name.rsplit_once('.').map_or(name, |(s, _)| s);
        let dir = yft.dir();
        let same = |f: &ModFile, ext: &str| {
            f.dir() == dir && f.name().eq_ignore_ascii_case(&format!("{model}.{ext}"))
        };
        let Some(ymt) = tree.files.iter().find(|f| same(f, "ymt")) else {
            continue;
        };
        // A model with its own `.ydd` is a not-streamed ped.
        if tree.files.iter().any(|f| same(f, "ydd")) {
            continue;
        }
        let folder = if dir.is_empty() {
            model.to_ascii_lowercase()
        } else {
            format!("{dir}/{model}").to_ascii_lowercase()
        };
        let mut components: Vec<&ModFile> = tree
            .files
            .iter()
            .filter(|f| f.dir().to_ascii_lowercase() == folder && is_component(f))
            .collect();
        if components.is_empty() {
            continue;
        }
        components.sort_by(|a, b| a.rel.cmp(&b.rel));
        out.push(StreamedPed {
            dir: dir.to_string(),
            model: model.to_string(),
            main: vec![yft, ymt],
            components,
        });
    }
    out.sort_by(|a, b| (&a.dir, &a.model).cmp(&(&b.dir, &b.model)));
    out
}

/// One set of alternative component files: its key, label, whether it only
/// has textures, and its files (later ones win: "Part 02" after "Part 01").
struct PartSet<'a> {
    key: String,
    label: String,
    texture: bool,
    files: Vec<&'a ModFile>,
}

/// Sets of alternative component files of a streamed ped (A114): a folder
/// outside the ped's own folder whose `.ydd` / `.ytd` files all carry the
/// name of one of the ped's component files. `Part 01`, `Part 02` folders
/// are one set under their parent's name.
fn part_sets<'a>(tree: &'a ModTree, ped: &StreamedPed<'_>) -> Vec<PartSet<'a>> {
    let own: BTreeSet<String> = ped
        .components
        .iter()
        .map(|f| f.name().to_ascii_lowercase())
        .collect();
    let own_dir = ped.components[0].dir().to_ascii_lowercase();
    let mut by_dir: BTreeMap<String, Vec<&ModFile>> = BTreeMap::new();
    for f in tree.files.iter().filter(|f| is_component(f)) {
        if f.dir().to_ascii_lowercase() != own_dir {
            by_dir.entry(f.dir().to_string()).or_default().push(f);
        }
    }
    let is_part = |d: &str| {
        let last = d
            .rsplit('/')
            .next()
            .unwrap_or(d)
            .trim()
            .to_ascii_lowercase();
        last.strip_prefix("part")
            .is_some_and(|n| !n.trim().is_empty() && n.trim().chars().all(|c| c.is_ascii_digit()))
    };
    let mut sets: BTreeMap<String, Vec<&ModFile>> = BTreeMap::new();
    for (dir, files) in by_dir {
        if !files
            .iter()
            .all(|f| own.contains(&f.name().to_ascii_lowercase()))
        {
            continue;
        }
        let set = if is_part(&dir) {
            dir.rsplit_once('/')
                .map_or(String::new(), |(p, _)| p.to_string())
        } else {
            dir
        };
        if set.is_empty() {
            continue;
        }
        sets.entry(set).or_default().extend(files);
    }
    sets.into_iter()
        .map(|(dir, mut files)| {
            files.sort_by(|a, b| a.rel.cmp(&b.rel));
            let last = dir.rsplit('/').next().unwrap_or(&dir).trim();
            let label = last
                .strip_prefix("Alternative ")
                .or_else(|| last.strip_prefix("alternative "))
                .unwrap_or(last)
                .to_string();
            PartSet {
                key: slug(&dir),
                label,
                texture: files.iter().all(|f| f.ext() == "ytd"),
                files,
            }
        })
        .collect()
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_string()
}

/// Menyoo saved outfits of the mod (`<OutfitPedData>` files), for
/// `menyooStuff/Outfit/` (A114).
pub fn menyoo_outfits(tree: &ModTree) -> Vec<&ModFile> {
    tree.files
        .iter()
        .filter(|f| f.ext() == "xml" && f.size <= 1 << 20)
        .filter(|f| {
            tree.read_text(&f.rel, 1 << 20)
                .is_ok_and(|t| t.contains("<OutfitPedData>"))
        })
        .collect()
}

/// Pack name of a ped: `gfped_<model>` (lower case, `_` for other
/// characters).
pub fn pack_name(model: &str) -> String {
    let stem: String = model
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(32)
        .collect();
    format!("gfped_{stem}")
}

impl Handler for PedHandler {
    fn id(&self) -> &'static str {
        "ped"
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        let packs = self.pack_claims(tree);
        // The same model loose next to its ready pack (for the AddonPeds
        // editor) is the same ped: the pack is used.
        let packed: BTreeSet<String> = packs
            .iter()
            .filter_map(|c| match &c.detail {
                PartDetail::Map(d) => Some(d.peds.iter().map(|p| p.to_ascii_lowercase())),
                _ => None,
            })
            .flatten()
            .collect();
        let mut claims = self.loose_claims(tree, &packed);
        claims.extend(packs);
        claims
    }
}

impl PedHandler {
    fn loose_claims(&self, tree: &ModTree, packed: &BTreeSet<String>) -> Vec<Claim> {
        let mut peds = addon_peds(tree);
        peds.retain(|(_, model, _)| !packed.contains(&model.to_ascii_lowercase()));
        let streamed = streamed_peds(tree);
        if peds.is_empty() && streamed.is_empty() {
            return Vec::new();
        }
        let readme = mod_readme(tree);
        let mut claims = self.streamed_claims(tree, &streamed, readme);
        if !streamed.is_empty() {
            claims.extend(outfits_claim(tree));
        }
        if peds.is_empty() {
            return claims;
        }
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        for (dir, model, files) in &peds {
            let name = pack_name(model);
            let alt = alt_texture(tree, dir, model);
            let alt_key = format!("{ALT_PREFIX}{}", model.to_ascii_lowercase());
            let alt_on = alt.is_some() && self.choices.get(&alt_key).is_some_and(|v| v == "on");
            let inner = format!("x64/models/cdimages/{name}.rpf");
            let d = MapDetail {
                rel: files[0].rel.clone(),
                dlc_name: Some(name.clone()),
                device: Some(format!("dlc_{name}")),
                archives: 2,
                models: 3,
                textures: 1,
                generated: true,
                build: files
                    .iter()
                    .map(|f| BuildEntry {
                        path: format!("{inner}/{}", f.name()),
                        source: match &alt {
                            Some((_, a)) if alt_on && f.ext() == "ytd" => a.rel.clone(),
                            _ => f.rel.clone(),
                        },
                    })
                    .collect(),
                peds: vec![model.clone()],
                ped_label: own_folder(&peds, dir),
                ped_picture: picture_in(tree, &peds, dir),
                ped_alt: alt.as_ref().map(|(s, _)| s.clone()),
                ..MapDetail::default()
            };
            let key = format!("{ANSWER_PREFIX}{}", model.to_ascii_lowercase());
            let answer = |k: &str| match self.choices.get(k) {
                Some(v) if v == "female" => Some(true),
                Some(v) if v == "male" => Some(false),
                _ => None,
            };
            let female = readme
                .female
                .or_else(|| answer(&key))
                .or_else(|| answer(GENDER_KEY));
            let question = female.is_none().then(|| Question {
                key: format!("{}{key}", crate::answers::VARIANT),
                code: "ped_gender".into(),
                options: ["female", "male"]
                    .iter()
                    .map(|o| Choice {
                        id: (*o).to_string(),
                        label: Note::new(&format!("ped_gender_{o}"), &[model]),
                    })
                    .collect(),
                suggested: None,
            });
            let blocker = if let Some(other) = seen.insert(model.to_ascii_lowercase(), dir.clone())
            {
                Some(Note::new("ped_duplicate", &[model, &other, dir]))
            } else if let Some(f) = files
                .iter()
                .find(|f| !crate::handlers::map::can_store(tree, f))
            {
                Some(Note::new("oiv_large_resource", &[f.name()]))
            } else if readme.streamed == Some(true) {
                Some(Note::new("ped_streamed_unsupported", &[model]))
            } else {
                None
            };
            let mut d = d;
            d.ped_male = female == Some(false);
            let mut infos = vec![Note::new("ped_spawn_name", &[model])];
            if let Some((sub, _)) = &alt {
                infos.push(Note::new(
                    if alt_on { "ped_alt_on" } else { "ped_alt_off" },
                    &[sub],
                ));
            }
            let off_key = format!("{OFF_PREFIX}{}", model.to_ascii_lowercase());
            if self.choices.get(&off_key).is_some_and(|v| v == "skip") {
                infos.push(Note::new(crate::engine::PART_OFF, &[model]));
            }
            let mut evidence = vec![Note::new("ped_files_found", &[model])];
            if readme.female.is_some() {
                evidence.push(Note::new("ped_readme_settings", &[]));
            }
            claims.push(Claim {
                handler: "ped".into(),
                kind: PartKind::PedAddon,
                title: model.clone(),
                files: files
                    .iter()
                    .map(|f| f.rel.clone())
                    .chain(alt.iter().map(|(_, a)| a.rel.clone()))
                    .collect(),
                ignored: Vec::new(),
                score: SCORE,
                evidence,
                warnings: Vec::new(),
                infos,
                needs: vec!["lml".into()],
                answered: None,
                question,
                blocker,
                detail: PartDetail::Map(Box::new(d)),
            });
        }
        claims
    }

    /// Ready add-on ped packs (`dlc.rpf` with its own `peds.meta`):
    /// installed unchanged as their own LML pack, like weapon packs.
    fn pack_claims(&self, tree: &ModTree) -> Vec<Claim> {
        let excluded = crate::handlers::vehicle::variant_roots(tree);
        let mut claims: Vec<Claim> = Vec::new();
        for f in &tree.files {
            if excluded
                .iter()
                .any(|(d, _)| d.is_empty() || f.rel.starts_with(&format!("{d}/")))
            {
                continue;
            }
            let Some(d) = crate::handlers::map::ped_pack_facts(tree, f) else {
                continue;
            };
            // The report's tick box is named after the model.
            let title = d.peds.first().or(d.dlc_name.as_ref()).cloned();
            let title = title.unwrap_or_else(|| "dlc".into());
            if let Some(first) = claims.iter_mut().find(|c| c.title == title) {
                let reason = Note::new("variant_alternative", &[f.dir(), &first.files[0]]);
                first.ignored.push(Ignored {
                    rel: f.rel.clone(),
                    reason,
                });
                continue;
            }
            let mut warnings = Vec::new();
            if d.dlc_name.is_none() || d.device.is_none() {
                warnings.push(Note::new("setup2_missing", &[&f.rel]));
            }
            if d.peds.is_empty() {
                warnings.push(Note::new("ped_names_missing", &[&f.rel]));
            }
            let names = d.peds.join(", ");
            let mut infos = vec![Note::new("ped_pack_spawn_name", &[&names])];
            let off_key = format!("{OFF_PREFIX}{}", title.to_ascii_lowercase());
            if self.choices.get(&off_key).is_some_and(|v| v == "skip") {
                infos.push(Note::new(crate::engine::PART_OFF, &[&title]));
            }
            claims.push(Claim {
                handler: "ped".into(),
                kind: PartKind::PedAddon,
                title,
                files: vec![f.rel.clone()],
                ignored: Vec::new(),
                score: if warnings.is_empty() {
                    SCORE
                } else {
                    SCORE_INCOMPLETE
                },
                evidence: vec![Note::new("ped_pack_found", &[&names])],
                warnings,
                infos,
                needs: vec!["lml".into()],
                answered: None,
                question: None,
                blocker: None,
                detail: PartDetail::Map(Box::new(d)),
            });
        }
        claims
    }
}

impl PedHandler {
    fn gender(&self, model: &str, readme: ReadmeFacts) -> (Option<bool>, Option<Question>) {
        let key = format!("{ANSWER_PREFIX}{}", model.to_ascii_lowercase());
        let answer = |k: &str| match self.choices.get(k) {
            Some(v) if v == "female" => Some(true),
            Some(v) if v == "male" => Some(false),
            _ => None,
        };
        let female = readme
            .female
            .or_else(|| answer(&key))
            .or_else(|| answer(GENDER_KEY));
        let question = female.is_none().then(|| Question {
            key: format!("{}{key}", crate::answers::VARIANT),
            code: "ped_gender".into(),
            options: ["female", "male"]
                .iter()
                .map(|o| Choice {
                    id: (*o).to_string(),
                    label: Note::new(&format!("ped_gender_{o}"), &[model]),
                })
                .collect(),
            suggested: None,
        });
        (female, question)
    }

    /// Claims of streamed peds (A111, A114): the pack holds `<model>.yft`,
    /// `<model>.ymt` and the folder `<model>/` in the ped archive; the
    /// ticked alternative files take the place of the mod's own.
    fn streamed_claims(
        &self,
        tree: &ModTree,
        streamed: &[StreamedPed<'_>],
        readme: ReadmeFacts,
    ) -> Vec<Claim> {
        let mut out = Vec::new();
        for ped in streamed {
            let model = &ped.model;
            let name = pack_name(model);
            let inner = format!("x64/models/cdimages/{name}.rpf");
            let m = model.to_ascii_lowercase();
            let sets = part_sets(tree, ped);
            let asked = |k: &str| {
                self.choices
                    .get(&format!("{PART_PREFIX}{m}:{k}"))
                    .is_some_and(|v| v == "on")
            };
            // Sets that share a file exclude each other; of two ticked, the
            // first (by name) wins.
            let names = |s: &PartSet<'_>| -> BTreeSet<String> {
                s.files
                    .iter()
                    .map(|f| f.name().to_ascii_lowercase())
                    .collect()
            };
            let mut taken: BTreeSet<String> = BTreeSet::new();
            let mut parts = Vec::new();
            let mut swap: BTreeMap<String, &ModFile> = BTreeMap::new();
            for s in &sets {
                let mine = names(s);
                let excludes: Vec<String> = sets
                    .iter()
                    .filter(|o| o.key != s.key && !names(o).is_disjoint(&mine))
                    .map(|o| o.key.clone())
                    .collect();
                let on = asked(&s.key) && taken.is_disjoint(&mine);
                if on {
                    taken.extend(mine);
                    for f in &s.files {
                        swap.insert(f.name().to_ascii_lowercase(), f);
                    }
                }
                parts.push(crate::handlers::map::PedPart {
                    key: s.key.clone(),
                    label: s.label.clone(),
                    texture: s.texture,
                    on,
                    excludes,
                });
            }
            let mut build: Vec<BuildEntry> = ped
                .main
                .iter()
                .map(|f| BuildEntry {
                    path: format!("{inner}/{}", f.name()),
                    source: f.rel.clone(),
                })
                .collect();
            build.extend(ped.components.iter().map(|f| {
                BuildEntry {
                    path: format!("{inner}/{model}/{}", f.name()),
                    source: swap
                        .get(&f.name().to_ascii_lowercase())
                        .map_or_else(|| f.rel.clone(), |a| a.rel.clone()),
                }
            }));
            let (female, question) = self.gender(model, readme);
            let all: Vec<&ModFile> = ped
                .main
                .iter()
                .chain(&ped.components)
                .copied()
                .chain(sets.iter().flat_map(|s| s.files.iter().copied()))
                .collect();
            let blocker = all
                .iter()
                .find(|f| !crate::handlers::map::can_store(tree, f))
                .map(|f| Note::new("oiv_large_resource", &[f.name()]));
            let mut infos = vec![Note::new("ped_spawn_name", &[model])];
            let off_key = format!("{OFF_PREFIX}{m}");
            if self.choices.get(&off_key).is_some_and(|v| v == "skip") {
                infos.push(Note::new(crate::engine::PART_OFF, &[model]));
            }
            let mut evidence = vec![Note::new(
                "ped_streamed_found",
                &[model, &ped.components.len().to_string()],
            )];
            if readme.female.is_some() {
                evidence.push(Note::new("ped_readme_settings", &[]));
            }
            let d = MapDetail {
                rel: ped.main[0].rel.clone(),
                dlc_name: Some(name.clone()),
                device: Some(format!("dlc_{name}")),
                archives: 2,
                models: u32::try_from(ped.components.len() + 1).unwrap_or(u32::MAX),
                textures: 1,
                generated: true,
                build,
                peds: vec![model.clone()],
                ped_male: female == Some(false),
                ped_streamed: true,
                ped_parts: parts,
                ..MapDetail::default()
            };
            out.push(Claim {
                handler: "ped".into(),
                kind: PartKind::PedAddon,
                title: model.clone(),
                files: all.iter().map(|f| f.rel.clone()).collect(),
                ignored: Vec::new(),
                score: SCORE,
                evidence,
                // A114 closed: the streamed female entry works in the game.
                warnings: Vec::new(),
                infos,
                needs: vec!["lml".into()],
                answered: None,
                question,
                blocker,
                detail: PartDetail::Map(Box::new(d)),
            });
        }
        out
    }
}

/// The mod's Menyoo saved outfits as one part for `menyooStuff/Outfit/`
/// (A114), ticked by default.
fn outfits_claim(tree: &ModTree) -> Option<Claim> {
    let files = menyoo_outfits(tree);
    let first = files.first()?;
    let more = files[1..]
        .iter()
        .map(|f| crate::handlers::map::PlacementFile {
            rel: f.rel.clone(),
            target: format!("{MENYOO_OUTFIT_DIR}/{}", f.name()),
        })
        .collect();
    Some(Claim {
        handler: "ped".into(),
        kind: PartKind::MenyooPlacement,
        title: "Menyoo outfits".into(),
        files: files.iter().map(|f| f.rel.clone()).collect(),
        ignored: Vec::new(),
        score: SCORE,
        evidence: vec![Note::new("menyoo_outfits", &[&files.len().to_string()])],
        warnings: Vec::new(),
        infos: Vec::new(),
        needs: vec!["menyoo".into()],
        answered: None,
        question: None,
        blocker: None,
        detail: PartDetail::Placement(Box::new(crate::handlers::map::PlacementDetail {
            rel: first.rel.clone(),
            target: format!("{MENYOO_OUTFIT_DIR}/{}", first.name()),
            placements: u32::try_from(files.len()).unwrap_or(u32::MAX),
            tool: "menyooOutfit".into(),
            more,
        })),
    })
}

/// `content.xml` of an add-on ped pack: its `peds.meta` and its model
/// archive, enabled at startup (layout of the template pack, A105).
pub fn content_xml(name: &str) -> String {
    let meta = format!("dlc_{name}:/{META_PATH}");
    let rpf = format!("dlc_{name}:/%PLATFORM%/models/cdimages/{name}.rpf");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CDataFileMgr__ContentsOfDataFileXml>\n  <disabledFiles />\n  <includedXmlFiles />\n  <includedDataFiles />\n  <dataFiles>\n    <Item>\n      <filename>{meta}</filename>\n      <fileType>PED_METADATA_FILE</fileType>\n      <overlay value=\"false\" />\n      <disabled value=\"true\" />\n      <persistent value=\"false\" />\n    </Item>\n    <Item>\n      <filename>{rpf}</filename>\n      <fileType>PEDSTREAM_FILE</fileType>\n      <overlay value=\"true\" />\n      <disabled value=\"true\" />\n      <persistent value=\"true\" />\n    </Item>\n  </dataFiles>\n  <contentChangeSets>\n    <Item>\n      <changeSetName>{name}_AUTOGEN</changeSetName>\n      <filesToDisable />\n      <filesToEnable>\n        <Item>{meta}</Item>\n        <Item>{rpf}</Item>\n      </filesToEnable>\n      <txdToLoad />\n      <txdToUnload />\n      <residentResources />\n      <unregisterResources />\n    </Item>\n  </contentChangeSets>\n  <patchFiles />\n</CDataFileMgr__ContentsOfDataFileXml>\n"
    )
}

/// `peds.meta` with one not-streamed entry per model, female (A105) or
/// male (A106). The values are the template's entry, only `Name` changes.
pub fn peds_meta(models: &[String], male: bool, streamed: bool) -> String {
    let item = if male { MALE_ITEM } else { FEMALE_ITEM };
    // A111 / A114: a streamed ped differs in this one value.
    let item = if streamed {
        item.replace(
            "<IsStreamedGfx value=\"false\" />",
            "<IsStreamedGfx value=\"true\" />",
        )
    } else {
        item.to_string()
    };
    let mut items = String::new();
    for m in models {
        items.push_str(&item.replace("{NAME}", &xml_escape(m)));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<CPedModelInfo__InitDataList>\n  <residentTxd>comp_peds_generic</residentTxd>\n  <residentAnims />\n  <InitDatas>\n{items}  </InitDatas>\n</CPedModelInfo__InitDataList>\n"
    )
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The male, not-streamed `CPedModelInfo` entry (A106): a "NORMAL MALES"
/// entry of the ReNNie addonpeds dlcpack template (2019), field for field
/// with its 36 fields; the one change the owner approved: `MovementClipSet`
/// `move_m@generic` (the entry's own `ClipDictionaryName`) instead of
/// `move_m@business@c`. Missing fields are not filled in.
const MALE_ITEM: &str = r#"    <Item>
      <Name>{NAME}</Name>
      <ClipDictionaryName>move_m@generic</ClipDictionaryName>
      <ExpressionSetName>expr_set_ambient_male</ExpressionSetName>
      <Pedtype>CIVMALE</Pedtype>
      <MovementClipSet>move_m@generic</MovementClipSet>
      <StrafeClipSet>move_ped_strafing</StrafeClipSet>
      <MovementToStrafeClipSet>move_ped_to_strafe</MovementToStrafeClipSet>
      <InjuredStrafeClipSet>move_strafe_injured</InjuredStrafeClipSet>
      <FullBodyDamageClipSet>dam_ko</FullBodyDamageClipSet>
      <AdditiveDamageClipSet>dam_ad</AdditiveDamageClipSet>
      <DefaultGestureClipSet>ANIM_GROUP_GESTURE_M_GENERIC</DefaultGestureClipSet>
      <FacialClipsetGroupName>facial_clipset_group_gen_male</FacialClipsetGroupName>
      <DefaultVisemeClipSet>ANIM_GROUP_VISEMES_M_LO</DefaultVisemeClipSet>
      <PoseMatcherName>Male</PoseMatcherName>
      <PoseMatcherProneName>Male_prone</PoseMatcherProneName>
      <GetupSetHash>NMBS_SLOW_GETUPS</GetupSetHash>
      <CreatureMetadataName>ambientPed_upperWrinkles</CreatureMetadataName>
      <DecisionMakerName>DEFAULT</DecisionMakerName>
      <MotionTaskDataSetName>STANDARD_PED</MotionTaskDataSetName>
      <DefaultTaskDataSetName>STANDARD_PED</DefaultTaskDataSetName>
      <PedCapsuleName>STANDARD_MALE</PedCapsuleName>
      <RelationshipGroup>CIVMALE</RelationshipGroup>
      <NavCapabilitiesName>STANDARD_PED</NavCapabilitiesName>
      <PerceptionInfo>DEFAULT_PERCEPTION</PerceptionInfo>
      <DefaultBrawlingStyle>BS_AI</DefaultBrawlingStyle>
      <DefaultUnarmedWeapon>WEAPON_UNARMED</DefaultUnarmedWeapon>
      <Personality>SERVICEMALES</Personality>
      <CombatInfo>DEFAULT</CombatInfo>
      <VfxInfoName>VFXPEDINFO_HUMAN_GENERIC</VfxInfoName>
      <AmbientClipsForFlee>FLEE</AmbientClipsForFlee>
      <AbilityType>SAT_NONE</AbilityType>
      <ThermalBehaviour>TB_WARM</ThermalBehaviour>
      <SuperlodType>SLOD_HUMAN</SuperlodType>
      <ScenarioPopStreamingSlot>SCENARIO_POP_STREAMING_NORMAL</ScenarioPopStreamingSlot>
      <DefaultSpawningPreference>DSP_NORMAL</DefaultSpawningPreference>
      <IsStreamedGfx value="false" />
    </Item>
"#;

/// The female, not-streamed `CPedModelInfo` entry of the template pack
/// (A105), field for field.
const FEMALE_ITEM: &str = r#"    <Item>
      <Name>{NAME}</Name>
      <PropsName>null</PropsName>
      <ClipDictionaryName>move_f@generic</ClipDictionaryName>
      <BlendShapeFileName>null</BlendShapeFileName>
      <ExpressionSetName>expr_set_ambient_female</ExpressionSetName>
      <ExpressionDictionaryName>null</ExpressionDictionaryName>
      <ExpressionName>null</ExpressionName>
      <Pedtype>CIVFEMALE</Pedtype>
      <MovementClipSet>MOVE_F@GENERIC</MovementClipSet>
      <StrafeClipSet>move_ped_strafing</StrafeClipSet>
      <MovementToStrafeClipSet>move_ped_to_strafe</MovementToStrafeClipSet>
      <InjuredStrafeClipSet>move_strafe_injured</InjuredStrafeClipSet>
      <FullBodyDamageClipSet>dam_ko</FullBodyDamageClipSet>
      <AdditiveDamageClipSet>dam_ad</AdditiveDamageClipSet>
      <DefaultGestureClipSet>ANIM_GROUP_GESTURE_F_GENERIC</DefaultGestureClipSet>
      <FacialClipsetGroupName>facial_clipset_group_gen_female</FacialClipsetGroupName>
      <DefaultVisemeClipSet>ANIM_GROUP_VISEMES_F_LO</DefaultVisemeClipSet>
      <SidestepClipSet>CLIP_SET_ID_INVALID</SidestepClipSet>
      <PoseMatcherName>Male</PoseMatcherName>
      <PoseMatcherProneName>Male_prone</PoseMatcherProneName>
      <GetupSetHash>NMBS_SLOW_GETUPS</GetupSetHash>
      <CreatureMetadataName>null</CreatureMetadataName>
      <DecisionMakerName>DEFAULT</DecisionMakerName>
      <MotionTaskDataSetName>STANDARD_PED</MotionTaskDataSetName>
      <DefaultTaskDataSetName>STANDARD_PED</DefaultTaskDataSetName>
      <PedCapsuleName>STANDARD_FEMALE</PedCapsuleName>
      <PedLayoutName />
      <PedComponentSetName />
      <PedComponentClothName />
      <PedIKSettingsName />
      <TaskDataName />
      <IsStreamedGfx value="false" />
      <AmbulanceShouldRespondTo value="true" />
      <CanRideBikeWithNoHelmet value="false" />
      <CanSpawnInCar value="true" />
      <IsHeadBlendPed value="false" />
      <bOnlyBulkyItemVariations value="false" />
      <RelationshipGroup>CIVFEMALE</RelationshipGroup>
      <NavCapabilitiesName>STANDARD_PED</NavCapabilitiesName>
      <PerceptionInfo>DEFAULT_PERCEPTION</PerceptionInfo>
      <DefaultBrawlingStyle>BS_AI</DefaultBrawlingStyle>
      <DefaultUnarmedWeapon>WEAPON_UNARMED</DefaultUnarmedWeapon>
      <Personality>Streamed_Female</Personality>
      <CombatInfo>DEFAULT</CombatInfo>
      <VfxInfoName>VFXPEDINFO_HUMAN_GENERIC</VfxInfoName>
      <AmbientClipsForFlee>FLEE</AmbientClipsForFlee>
      <Radio1>RADIO_GENRE_CLASSIC_ROCK</Radio1>
      <Radio2>RADIO_GENRE_RIGHT_WING_TALK</Radio2>
      <FUpOffset value="0.000000" />
      <RUpOffset value="0.000000" />
      <FFrontOffset value="0.000000" />
      <RFrontOffset value="0.147000" />
      <MinActivationImpulse value="20.000000" />
      <Stubble value="0.000000" />
      <HDDist value="3.000000" />
      <TargetingThreatModifier value="1.000000" />
      <KilledPerceptionRangeModifer value="-1.000000" />
      <Sexiness>SF_HOT_PERSON</Sexiness>
      <Age value="0" />
      <MaxPassengersInCar value="0" />
      <ExternallyDrivenDOFs />
      <PedVoiceGroup>SILENT_PVG</PedVoiceGroup>
      <AnimalAudioObject />
      <AbilityType>SAT_NONE</AbilityType>
      <ThermalBehaviour>TB_WARM</ThermalBehaviour>
      <SuperlodType>SLOD_HUMAN</SuperlodType>
      <ScenarioPopStreamingSlot>SCENARIO_POP_STREAMING_NORMAL</ScenarioPopStreamingSlot>
      <DefaultSpawningPreference>DSP_NORMAL</DefaultSpawningPreference>
      <DefaultRemoveRangeMultiplier value="1.000000" />
      <AllowCloseSpawning value="false" />
    </Item>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_readme_line_of_the_addonpeds_editor_is_read() {
        let r = readme_facts("2. Add new peds. Set it Female and False (Is Streamed)\n");
        assert_eq!(
            r,
            ReadmeFacts {
                female: Some(true),
                streamed: Some(false)
            }
        );
        let r = readme_facts("Ped Type: male, Is streamed: True");
        assert_eq!(r.female, Some(false));
        assert_eq!(r.streamed, Some(true));
        assert_eq!(
            readme_facts("a female ped, have fun"),
            ReadmeFacts::default()
        );
    }

    #[test]
    fn pack_names_are_plain() {
        assert_eq!(pack_name("MaiS"), "gfped_mais");
        assert_eq!(pack_name("my ped-1"), "gfped_my_ped_1");
    }

    #[test]
    fn peds_meta_names_each_model_and_parses() {
        let m = peds_meta(&["Mai".into(), "MaiS".into()], false, false);
        let doc = crate::xmldom::parse(&m).expect("xml");
        let items: Vec<_> = doc
            .child("InitDatas")
            .expect("list")
            .children_named("Item")
            .map(|i| i.text_at("Name").unwrap_or_default().to_string())
            .collect();
        assert_eq!(items, ["Mai", "MaiS"]);
        assert!(m.contains("<Pedtype>CIVFEMALE</Pedtype>"));
        assert!(m.contains("<IsStreamedGfx value=\"false\" />"));
    }
}
