//! Replace mods (M5a): loose model and texture files that take the place of
//! a base-game vehicle, weapon or ped, installed as LML `<FileReplacement>`s
//! (A50).
//!
//! Proof, not guesses (A51): a file is claimed only when its name is the
//! name of a base-game model on the name lists (`crate::vanilla`), or that
//! name with a known suffix:
//! - vehicle `<model>.yft/.ytd`, `<model>_hi.yft`, `<model>+hi.ytd`;
//! - weapon `<model>.ydr/.ytd`, `<model>_hi.ydr`, attachments
//!   `<model>_<part>.ydr/.ytd` (e.g. `w_sb_smgmk2_mag1`);
//! - ped `<model>.yft/.ydd/.ytd/.ymt`, props `<model>_p.ydd/.ytd`.
//!
//! Verified in game (A58, R1/R2): a name-only `<FileReplacement>` replaces
//! the file of that name in whichever archive the game uses.
//!
//! Left alone: vehicle files when the mod also has an add-on car (its
//! `[Replace]` folder is an alternative the vehicle handler leaves out),
//! FiveM / Enhanced folders, ped component files inside a folder named like
//! a ped (`s_m_y_swat_01/jbib_000_u.ydd`: the name alone does not say which
//! ped's file it replaces in the game; note `ped_components_unsupported`).

use std::collections::{BTreeMap, BTreeSet};

use crate::engine::{Choice, Claim, Handler, Ignored, Note, PartDetail, PartKind, Question};
use crate::modtree::{FileKind, ModFile, ModTree};
use crate::vanilla::{is_vanilla_ped, is_vanilla_vehicle, is_vanilla_weapon};

/// What a replace mod replaces.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "camelCase")]
pub enum ReplaceCategory {
    Vehicle,
    Weapon,
    Ped,
}

impl ReplaceCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vehicle => "vehicle",
            Self::Weapon => "weapon",
            Self::Ped => "ped",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "vehicle" => Some(Self::Vehicle),
            "weapon" => Some(Self::Weapon),
            "ped" => Some(Self::Ped),
            _ => None,
        }
    }
}

/// One file of a replace part: where it is in the mod and the game file
/// name it replaces (lower case).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceFile {
    pub rel: String,
    pub target: String,
}

/// Facts of a replace claim.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceDetail {
    pub category: ReplaceCategory,
    /// Base-game model name, lower case.
    pub model: String,
    pub files: Vec<ReplaceFile>,
    /// The user keeps the installed mod's version of this model where this
    /// one conflicts with it (answer `replace:<model>:winner` = `keep`).
    #[serde(default)]
    pub keep_installed: bool,
}

/// Answer key (after `variant:`) of the conflict choice for `model`.
pub fn winner_key(model: &str) -> String {
    format!("{ANSWER_PREFIX}{model}:winner")
}

impl ReplaceDetail {
    /// Game file names this part replaces.
    pub fn targets(&self) -> BTreeSet<String> {
        self.files.iter().map(|f| f.target.clone()).collect()
    }
}

/// Answer prefix (after `variant:`) for the copy to use when a mod ships
/// one model's files twice: `replace:<model>` = folder.
pub const ANSWER_PREFIX: &str = "replace:";

#[derive(Debug, Default)]
pub struct ReplaceHandler {
    /// `replace:<model>` → chosen folder (from the stored answers).
    pub choices: BTreeMap<String, String>,
}

const EXTS: &[&str] = &["yft", "ytd", "ydr", "ydd", "ymt"];

/// The (category, model) a file name replaces, if the name proves it.
pub fn match_name(name: &str) -> Option<(ReplaceCategory, String)> {
    let lower = name.to_ascii_lowercase();
    let (stem, ext) = lower.rsplit_once('.')?;
    if !EXTS.contains(&ext) {
        return None;
    }
    let vehicle =
        |m: &str| is_vanilla_vehicle(m).then(|| (ReplaceCategory::Vehicle, m.to_string()));
    let ped = |m: &str| is_vanilla_ped(m).then(|| (ReplaceCategory::Ped, m.to_string()));
    let weapon = |m: &str| is_vanilla_weapon(m).then(|| (ReplaceCategory::Weapon, m.to_string()));
    match ext {
        "yft" | "ytd" => {
            if let Some(m) = vehicle(stem)
                .or_else(|| stem.strip_suffix("_hi").and_then(vehicle))
                .or_else(|| stem.strip_suffix("+hi").and_then(vehicle))
            {
                return Some(m);
            }
        }
        _ => {}
    }
    if matches!(ext, "yft" | "ydd" | "ytd" | "ymt")
        && let Some(m) = ped(stem)
    {
        return Some(m);
    }
    if matches!(ext, "ydd" | "ytd")
        && let Some(m) = stem.strip_suffix("_p").and_then(ped)
    {
        return Some(m);
    }
    if matches!(ext, "ydr" | "ytd") {
        if let Some(m) = weapon(stem).or_else(|| stem.strip_suffix("_hi").and_then(weapon)) {
            return Some(m);
        }
        // Attachments: the longest weapon name followed by `_<part>`.
        let mut cut = stem.len();
        while let Some(i) = stem[..cut].rfind('_') {
            if let Some(m) = weapon(&stem[..i]) {
                return Some(m);
            }
            cut = i;
        }
    }
    None
}

fn is_resource(f: &ModFile) -> bool {
    matches!(f.kind, FileKind::Resource { .. })
}

fn under(rel: &str, dir: &str) -> bool {
    dir.is_empty()
        || rel.len() > dir.len() && rel.starts_with(dir) && rel.as_bytes()[dir.len()] == b'/'
}

/// The mod also has an add-on car (its `Replace` folder is the other
/// variant, left out by the vehicle handler).
fn has_addon_car(tree: &ModTree, excluded: &[(String, &'static str)]) -> bool {
    tree.files.iter().any(|f| {
        let n = f.name().to_ascii_lowercase();
        (n == "vehicles.meta" || n == "dlc.rpf")
            && !excluded
                .iter()
                .any(|(d, code)| *code != "variant_replace" && under(&f.rel, d))
            && !f.rel.split('/').any(|p| p.eq_ignore_ascii_case("replace"))
    })
}

/// Folders named like a base-game ped that hold files not named after it
/// (ped component files).
fn ped_component_dirs(tree: &ModTree) -> BTreeSet<String> {
    tree.files
        .iter()
        .filter(|f| match_name(f.name()).is_none())
        .filter(|f| {
            let ext = f.ext();
            EXTS.contains(&ext.as_str())
        })
        .filter_map(|f| {
            let dir = f.dir();
            let last = dir.rsplit('/').next().unwrap_or(dir);
            is_vanilla_ped(last).then(|| last.to_ascii_lowercase())
        })
        .collect()
}

impl Handler for ReplaceHandler {
    fn id(&self) -> &'static str {
        "replace"
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        let excluded: Vec<(String, &'static str)> = crate::handlers::vehicle::variant_roots(tree)
            .into_iter()
            .filter(|(_, code)| *code != "variant_replace")
            .collect();
        let addon = has_addon_car(tree, &excluded);
        // (category, model) → target → candidate files.
        let mut groups: BTreeMap<(ReplaceCategory, String), BTreeMap<String, Vec<&ModFile>>> =
            BTreeMap::new();
        for f in &tree.files {
            if excluded.iter().any(|(d, _)| under(&f.rel, d)) || !is_resource(f) {
                continue;
            }
            let Some((cat, model)) = match_name(f.name()) else {
                continue;
            };
            if cat == ReplaceCategory::Vehicle && addon {
                continue;
            }
            groups
                .entry((cat, model))
                .or_default()
                .entry(f.name().to_ascii_lowercase())
                .or_default()
                .push(f);
        }
        let mut claims = Vec::new();
        for ((cat, model), targets) in groups {
            // Folders and how many of the model's files each one has.
            let mut per_dir: BTreeMap<&str, usize> = BTreeMap::new();
            for files in targets.values() {
                for f in files {
                    *per_dir.entry(f.dir()).or_default() += 1;
                }
            }
            let answer = self.choices.get(&format!("{ANSWER_PREFIX}{model}"));
            let mut files = Vec::new();
            let mut ignored = Vec::new();
            let mut question = None;
            for (target, cands) in &targets {
                let pick: Option<&ModFile> = if cands.len() == 1 {
                    Some(cands[0])
                } else if let Some(dir) = answer
                    && let Some(f) = cands.iter().find(|f| f.dir() == dir.as_str())
                {
                    Some(f)
                } else {
                    let best = cands.iter().map(|f| per_dir[f.dir()]).max().unwrap_or(0);
                    let top: Vec<&&ModFile> =
                        cands.iter().filter(|f| per_dir[f.dir()] == best).collect();
                    if top.len() == 1 {
                        Some(*top[0])
                    } else {
                        let mut dirs: Vec<&str> = cands.iter().map(|f| f.dir()).collect();
                        dirs.sort_unstable();
                        dirs.dedup();
                        question = Some(Question {
                            key: format!("{}{ANSWER_PREFIX}{model}", crate::answers::VARIANT),
                            code: "choose_replace_copy".into(),
                            options: dirs
                                .iter()
                                .map(|d| Choice {
                                    id: (*d).to_string(),
                                    label: Note::new(
                                        "variant_folder",
                                        &[if d.is_empty() { "/" } else { d }],
                                    ),
                                })
                                .collect(),
                            suggested: None,
                        });
                        None
                    }
                };
                for f in cands {
                    if pick.is_some_and(|p| p.rel == f.rel) {
                        files.push(ReplaceFile {
                            rel: f.rel.clone(),
                            target: target.clone(),
                        });
                    } else {
                        ignored.push(Ignored {
                            rel: f.rel.clone(),
                            reason: Note::new("variant_other_copy", &[f.dir()]),
                        });
                    }
                }
            }
            if question.is_some() {
                // Nothing is installed until the user picks the copy.
                files.clear();
                ignored.clear();
            }
            let all_rels: Vec<String> = if question.is_some() {
                targets
                    .values()
                    .flat_map(|c| c.iter().map(|f| f.rel.clone()))
                    .collect()
            } else {
                files.iter().map(|f| f.rel.clone()).collect()
            };
            claims.push(Claim {
                handler: self.id().into(),
                kind: PartKind::Replace,
                title: model.clone(),
                files: all_rels,
                ignored,
                score: 90,
                evidence: vec![Note::new("replace_name", &[cat.as_str(), &model])],
                warnings: vec![],
                infos: vec![],
                needs: vec!["lml".into()],
                question,
                blocker: None,
                detail: PartDetail::Replace(Box::new(ReplaceDetail {
                    category: cat,
                    keep_installed: self
                        .choices
                        .get(&winner_key(&model))
                        .is_some_and(|v| v == "keep"),
                    model,
                    files,
                })),
            });
        }
        claims
    }

    fn notes(&self, tree: &ModTree) -> Vec<Note> {
        ped_component_dirs(tree)
            .iter()
            .map(|p| Note::new("ped_components_unsupported", &[p]))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn res(rel: &str) -> ModFile {
        ModFile {
            rel: rel.into(),
            size: 10,
            kind: FileKind::Resource { version: 162 },
        }
    }

    fn tree(files: Vec<ModFile>) -> ModTree {
        ModTree::from_files("id", "mod", std::path::Path::new("."), files)
    }

    fn handler() -> ReplaceHandler {
        ReplaceHandler {
            choices: BTreeMap::new(),
        }
    }

    fn detail(c: &Claim) -> &ReplaceDetail {
        match &c.detail {
            PartDetail::Replace(d) => d,
            _ => panic!("not a replace claim"),
        }
    }

    #[test]
    fn names_are_matched_with_their_suffixes_only() {
        use ReplaceCategory::*;
        let m = |n: &str| match_name(n);
        assert_eq!(m("pony2.yft"), Some((Vehicle, "pony2".into())));
        assert_eq!(m("Pony2_hi.yft"), Some((Vehicle, "pony2".into())));
        assert_eq!(m("pony2+hi.ytd"), Some((Vehicle, "pony2".into())));
        assert_eq!(m("w_sb_smgmk2.ydr"), Some((Weapon, "w_sb_smgmk2".into())));
        assert_eq!(
            m("w_sb_smgmk2_hi.ydr"),
            Some((Weapon, "w_sb_smgmk2".into()))
        );
        assert_eq!(
            m("w_sb_smgmk2_mag1.ytd"),
            Some((Weapon, "w_sb_smgmk2".into()))
        );
        assert_eq!(m("s_m_y_swat_01.ymt"), Some((Ped, "s_m_y_swat_01".into())));
        assert_eq!(
            m("s_m_y_swat_01_p.ydd"),
            Some((Ped, "s_m_y_swat_01".into()))
        );
        assert_eq!(m("my_car.yft"), None);
        assert_eq!(m("pony2.meta"), None);
        assert_eq!(m("jbib_000_u.ydd"), None);
        assert_eq!(m("w_sb_smgmk2_mag1.yft"), None, "weapons are .ydr");
    }

    #[test]
    fn one_claim_per_model_with_the_target_names() {
        let t = tree(vec![
            res("Pony/vehicule/pony2.yft"),
            res("Pony/vehicule/pony2_hi.yft"),
            res("Pony/vehicule/pony2.ytd"),
            res("MPX/w_sb_smgmk2.ydr"),
            res("MPX/w_sb_smgmk2_mag1.ytd"),
        ]);
        let claims = handler().detect(&t);
        assert_eq!(claims.len(), 2);
        let pony = claims.iter().find(|c| c.title == "pony2").expect("pony2");
        assert_eq!(pony.kind, PartKind::Replace);
        assert_eq!(detail(pony).category, ReplaceCategory::Vehicle);
        assert_eq!(
            detail(pony).targets().into_iter().collect::<Vec<_>>(),
            ["pony2.yft", "pony2.ytd", "pony2_hi.yft"]
        );
        assert!(pony.question.is_none() && pony.score >= crate::engine::CONFIDENT);
        let mpx = claims
            .iter()
            .find(|c| c.title == "w_sb_smgmk2")
            .expect("mpx");
        assert_eq!(detail(mpx).files.len(), 2);
    }

    #[test]
    fn the_folder_with_more_of_the_models_files_wins_and_a_tie_asks() {
        // The real Pony2 mod: `vehicule/` has 3 files, `screenshots/` 2 copies.
        let t = tree(vec![
            res("p/vehicule/pony2.yft"),
            res("p/vehicule/pony2_hi.yft"),
            res("p/vehicule/pony2.ytd"),
            res("p/screenshots/pony2_hi.yft"),
            res("p/screenshots/pony2.ytd"),
        ]);
        let c = &handler().detect(&t)[0];
        assert!(c.question.is_none());
        assert!(
            detail(c)
                .files
                .iter()
                .all(|f| f.rel.starts_with("p/vehicule/"))
        );
        assert_eq!(c.ignored.len(), 2);
        assert_eq!(c.ignored[0].reason.code, "variant_other_copy");

        let tie = tree(vec![res("a/pony2.yft"), res("b/pony2.yft")]);
        let c = &handler().detect(&tie)[0];
        let q = c.question.as_ref().expect("question");
        assert_eq!(q.key, "variant:replace:pony2");
        assert_eq!(q.options.len(), 2);
        assert!(detail(c).files.is_empty(), "nothing until answered");
        let answered = ReplaceHandler {
            choices: [("replace:pony2".to_string(), "b".to_string())].into(),
        };
        let c = &answered.detect(&tie)[0];
        assert!(c.question.is_none());
        assert_eq!(detail(c).files[0].rel, "b/pony2.yft");
    }

    #[test]
    fn add_on_cars_fivem_folders_non_resources_and_ped_components_are_left_out() {
        // An [Add-On | Replace] car: the add-on wins, the Replace folder stays out.
        let t = tree(vec![
            res("Add-On/stream/pony2.yft"),
            ModFile {
                rel: "Add-On/data/vehicles.meta".into(),
                size: 1,
                kind: FileKind::Xml {
                    root: "CVehicleModelInfo__InitDataList".into(),
                },
            },
            res("Replace/pony2.yft"),
            res("FiveM/stream/w_sb_smgmk2.ydr"),
            ModFile {
                rel: "fake/w_pi_pistol.ydr".into(),
                size: 1,
                kind: FileKind::Other,
            },
        ]);
        assert!(handler().detect(&t).is_empty());
        let peds = tree(vec![res("s_m_y_swat_01/jbib_000_u.ydd")]);
        assert!(handler().detect(&peds).is_empty());
        assert_eq!(
            handler().notes(&peds),
            [Note::new("ped_components_unsupported", &["s_m_y_swat_01"])]
        );
    }
}
