//! Detection engine: handlers claim the files of a [`ModTree`]; the resolver
//! finds overlaps and files nobody claimed.
//!
//! Rules (spec §4, `docs/milestones/M2.md`):
//! - Each handler knows one mod type and claims only files it can prove,
//!   with a confidence score (0–100) and the evidence for it.
//! - A file belongs to at most one claim. Files claimed twice are reported
//!   as overlaps and the user decides.
//! - Files nobody claims (except the author's notes and pictures) are
//!   **unclaimed**; they are never installed by guessing, only after the
//!   user maps them by hand.
//! - Evidence, warnings and questions are codes with arguments, so the UI
//!   can show them in Turkish and English.

use std::collections::BTreeMap;

use crate::modtree::{FileKind, ModTree};

/// Below this score a claim is shown as uncertain (yellow) and needs the
/// user's confirmation.
pub const CONFIDENT: u8 = 70;

/// Info note of a part the user switched off in the report (one tick box
/// per add-on ped, A105): analysed and shown, never installed.
pub const PART_OFF: &str = "part_off";

/// A message code with arguments, translated by the UI
/// (`report.<kind>.<code>`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub code: String,
    pub args: Vec<String>,
}

impl Note {
    pub fn new(code: &str, args: &[&str]) -> Self {
        Self {
            code: code.into(),
            args: args.iter().map(|a| (*a).to_string()).collect(),
        }
    }
}

/// A file a handler saw and deliberately leaves out (another variant, a
/// FiveM build, …), with the reason.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ignored {
    pub rel: String,
    pub reason: Note,
}

/// A choice the user must make before the claim can be planned.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    /// Stable id of what is asked, unique within the mod (stored with the
    /// answer, `crate::answers`).
    pub key: String,
    pub code: String,
    pub options: Vec<Choice>,
    /// Option id GTAForge suggests, if any.
    pub suggested: Option<String>,
}

/// A question and the option a remembered answer picked.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answered {
    pub question: Question,
    pub chosen: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub id: String,
    pub label: Note,
}

/// What kind of part a claim is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PartKind {
    VehicleAddon,
    /// `.asi` plugin or Script Hook V script (game folder).
    ScriptAsi,
    /// ScriptHookVDotNet script (`scripts\`).
    ScriptDotNet,
    /// Library shared by SHVDN scripts (`scripts\`), e.g. LemonUI.
    ScriptLibrary,
    /// Add-on map pack (M4): own LML pack, never merged.
    MapAddon,
    /// Add-on ped (A105): a pack GTAForge builds, own LML pack.
    PedAddon,
    /// Add-on weapon pack (M6): installed unchanged, own LML pack.
    WeaponAddon,
    /// Add-on sound pack (A115): installed unchanged, own LML pack.
    SoundAddon,
    /// Menyoo placement file (`menyooStuff/Spooner/`, A38).
    MenyooPlacement,
    /// Map Editor map (`scripts/AutoloadMaps/`, A38).
    MapEditorPlacement,
    /// Replacement of a base-game vehicle, weapon or ped (M5a, LML
    /// `<FileReplacement>`).
    Replace,
    ReShadePreset,
    /// An OIV install package installed as a whole (M6a): new packs via LML
    /// `<DlcRpf>`, replacements, game-root files, files set aside.
    OivPackage,
    /// RAGE Plugin Hook, LSPDFR, or one of their plugins / callout packs
    /// (M6.5, A120): game-folder files installed byte for byte.
    RagePlugin,
}

/// One handler's claim on part of a mod.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Claim {
    pub handler: String,
    pub kind: PartKind,
    /// Short name for the report (e.g. the pack or car name).
    pub title: String,
    /// Files this claim installs or reads, `ModFile::rel`.
    pub files: Vec<String>,
    pub ignored: Vec<Ignored>,
    /// 0–100; below [`CONFIDENT`] the user must confirm.
    pub score: u8,
    pub evidence: Vec<Note>,
    /// Real problems the user should look at (missing files, no name text,
    /// low confidence...).
    pub warnings: Vec<Note>,
    /// Neutral facts that need no action (e.g. a base-game engine sound).
    pub infos: Vec<Note>,
    /// Dependency ids from `data/dependencies.json`.
    pub needs: Vec<String>,
    pub question: Option<Question>,
    /// A question already answered by a remembered choice: shown on the
    /// card as the picked option, which the user can change (owner, A144).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered: Option<Answered>,
    /// Set when the part cannot be installed at all (e.g. an encrypted pack).
    pub blocker: Option<Note>,
    /// Handler-specific facts used for planning and the report.
    pub detail: PartDetail,
}

impl Claim {
    /// The user switched this part off ([`PART_OFF`]).
    pub fn is_off(&self) -> bool {
        self.infos.iter().any(|n| n.code == PART_OFF)
    }
}

/// Handler-specific facts of a claim.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum PartDetail {
    None,
    Vehicle(Box<crate::handlers::vehicle::VehicleDetail>),
    Script(Box<crate::handlers::script::ScriptDetail>),
    Map(Box<crate::handlers::map::MapDetail>),
    Placement(Box<crate::handlers::map::PlacementDetail>),
    Replace(Box<crate::handlers::replace::ReplaceDetail>),
    ReShade(Box<crate::handlers::reshade_preset::ReShadeDetail>),
    Oiv(Box<crate::oiv::Package>),
}

/// A mod type GTAForge can recognise.
pub trait Handler: Send + Sync {
    fn id(&self) -> &'static str;
    /// Claims for `tree`; empty if this handler finds nothing it can prove.
    fn detect(&self, tree: &ModTree) -> Vec<Claim>;
    /// Notes about the whole mod that belong to no claim (e.g. "LUA scripts
    /// are not supported"); the files stay unrecognised.
    fn notes(&self, _tree: &ModTree) -> Vec<Note> {
        Vec::new()
    }
}

/// A file claimed by more than one claim.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overlap {
    pub rel: String,
    /// Indexes into [`Analysis::claims`].
    pub claims: Vec<usize>,
}

/// The engine's view of one mod.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub mod_id: String,
    pub mod_name: String,
    /// Highest score first.
    pub claims: Vec<Claim>,
    pub overlaps: Vec<Overlap>,
    /// Files no claim uses or ignores (pictures and notes excluded).
    pub unclaimed: Vec<String>,
    /// The author's notes, shown in the report, never acted on.
    pub readmes: Vec<String>,
    /// Pictures, documents and other files that are only informative.
    pub extras: Vec<String>,
    /// Notes about the mod as a whole (`Handler::notes`).
    pub infos: Vec<Note>,
}

impl Analysis {
    /// True when the user has nothing to decide for this mod.
    pub fn is_clear(&self) -> bool {
        self.overlaps.is_empty()
            && self.unclaimed.is_empty()
            && !self.claims.is_empty()
            && self
                .claims
                .iter()
                .all(|c| c.score >= CONFIDENT && c.question.is_none() && c.blocker.is_none())
    }
}

/// The mod's "manual installation" copy of a pack an OIV package brings (Improved Seminole: `Manual Installation/sp_seminole/
/// dlc.rpf` next to the package's own copy): not a part of its own, a plain
/// line under the package (owner, 2026-12-18).
fn manual_copies_to_package(claims: &mut Vec<Claim>) {
    // (package folder, pack name) of every installable OIV package.
    let packs: Vec<(String, String)> = claims
        .iter()
        .filter_map(|c| match &c.detail {
            PartDetail::Oiv(p) => Some(
                p.packs
                    .iter()
                    .map(|k| (p.dir.clone(), k.name.to_ascii_lowercase()))
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .flatten()
        .collect();
    if packs.is_empty() {
        return;
    }
    // The pack folder of a `…/<pack>/dlc.rpf` file.
    let folder_of = |f: &str| {
        let mut parts = f.rsplit('/');
        let name = parts.next().unwrap_or_default();
        name.eq_ignore_ascii_case("dlc.rpf")
            .then(|| parts.next().unwrap_or_default().to_ascii_lowercase())
    };
    let mut moved: Vec<(String, Vec<String>, Vec<Ignored>)> = Vec::new();
    claims.retain(|c| {
        if c.kind == PartKind::OivPackage || c.files.is_empty() {
            return true;
        }
        let dirs: Vec<Option<&String>> = c
            .files
            .iter()
            .map(|f| {
                let n = folder_of(f)?;
                packs.iter().find(|(_, p)| *p == n).map(|(d, _)| d)
            })
            .collect();
        match dirs.first() {
            Some(Some(d)) if dirs.iter().all(|x| *x == Some(*d)) => {
                moved.push(((*d).clone(), c.files.clone(), c.ignored.clone()));
                false
            }
            _ => true,
        }
    });
    // Files a remaining part owns or already sets aside.
    let mut taken: std::collections::BTreeSet<String> = claims
        .iter()
        .flat_map(|c| c.files.iter().chain(c.ignored.iter().map(|i| &i.rel)))
        .cloned()
        .collect();
    for (dir, files, ignored) in moved {
        let files: Vec<String> = files
            .into_iter()
            .filter(|f| taken.insert(f.clone()))
            .collect();
        let ignored: Vec<Ignored> = ignored
            .into_iter()
            .filter(|i| taken.insert(i.rel.clone()))
            .collect();
        if let Some(pkg) = claims
            .iter_mut()
            .find(|c| matches!(&c.detail, PartDetail::Oiv(p) if p.dir == dir))
        {
            pkg.ignored.extend(files.into_iter().map(|rel| Ignored {
                rel,
                reason: Note::new("oiv_manual_copy", &[]),
            }));
            // What the copy's own reading set aside (the other edition's
            // copy) stays set aside, as the same mod's manual copy.
            pkg.ignored.extend(ignored.into_iter().map(|i| {
                if folder_of(&i.rel).is_some_and(|n| packs.iter().any(|(_, p)| *p == n)) {
                    Ignored {
                        rel: i.rel,
                        reason: Note::new("oiv_manual_copy", &[]),
                    }
                } else {
                    i
                }
            }));
        }
    }
}

/// The mod's manual-install and backup copies of the loose files an OIV
/// package installs or deliberately leaves out (LA Traffic: `Manual
/// installation/GTAV_PoolFix.asi`, `update-update.rpf/popcycle.dat`,
/// `Backup/…/gameconfig.xml` next to the package): a plain line under the
/// package, not a part of their own nor "unrecognised" (owner,
/// 2026-12-20). A claim moves only when every file of it has the name and
/// size of a file the package brings.
fn loose_copies_to_package(tree: &ModTree, claims: &mut Vec<Claim>) {
    let name_of = |f: &str| {
        f.rsplit('/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    let size_of = |f: &str| std::fs::metadata(tree.path(f)).map(|m| m.len()).ok();
    // (package folder, file name, size of the package's copy).
    let mut known: Vec<(String, String, Option<u64>)> = Vec::new();
    // (package folder, file name) of files it leaves out (any size).
    let mut left: Vec<(String, String)> = Vec::new();
    for c in claims.iter() {
        if let PartDetail::Oiv(p) = &c.detail {
            for s in p
                .root_files
                .iter()
                .map(|r| &r.source)
                .chain(p.replacements.iter().map(|r| &r.source))
            {
                known.push((p.dir.clone(), name_of(s), size_of(s)));
            }
            left.extend(p.skipped.iter().map(|s| (p.dir.clone(), name_of(&s.what))));
        }
    }
    if known.is_empty() && left.is_empty() {
        return;
    }
    let dir_of = |f: &str| {
        let n = name_of(f);
        let s = size_of(f);
        known
            .iter()
            .find(|(_, k, z)| *k == n && *z == s && s.is_some())
            .map(|(d, _, _)| d.clone())
    };
    let mut moved: Vec<(String, Vec<String>)> = Vec::new();
    claims.retain(|c| {
        if c.kind == PartKind::OivPackage || c.files.is_empty() || c.blocker.is_some() {
            return true;
        }
        let dirs: Vec<Option<String>> = c.files.iter().map(|f| dir_of(f)).collect();
        match dirs.first() {
            Some(Some(d)) if dirs.iter().all(|x| x.as_ref() == Some(d)) => {
                moved.push((d.clone(), c.files.clone()));
                false
            }
            _ => true,
        }
    });
    let mut taken: std::collections::BTreeSet<String> = claims
        .iter()
        .flat_map(|c| c.files.iter().chain(c.ignored.iter().map(|i| &i.rel)))
        .cloned()
        .collect();
    // Loose copies no claim took (the backup gameconfig, the manual
    // `popcycle.dat`): by name, outside every package folder.
    for f in &tree.files {
        if taken.contains(&f.rel) || f.rel.to_ascii_lowercase().contains(".oiv/") {
            continue;
        }
        let n = name_of(&f.rel);
        let d = known
            .iter()
            .map(|(d, k, _)| (d, k))
            .chain(left.iter().map(|(d, k)| (d, k)))
            .find(|(_, k)| **k == n)
            .map(|(d, _)| d.clone());
        if let Some(d) = d {
            moved.push((d, vec![f.rel.clone()]));
        }
    }
    for (dir, files) in moved {
        if let Some(pkg) = claims
            .iter_mut()
            .find(|c| matches!(&c.detail, PartDetail::Oiv(p) if p.dir == dir))
        {
            for rel in files {
                if taken.insert(rel.clone()) {
                    pkg.ignored.push(Ignored {
                        rel,
                        reason: Note::new("oiv_manual_copy", &[]),
                    });
                }
            }
        }
    }
}

/// Runs every handler on `tree` and resolves the claims.
pub fn analyze(handlers: &[&dyn Handler], tree: &ModTree) -> Analysis {
    let mut claims: Vec<Claim> = handlers.iter().flat_map(|h| h.detect(tree)).collect();
    keep_oiv_files_whole(tree, &mut claims);
    leave_package_files_to_it(&mut claims);
    let infos: Vec<Note> = handlers.iter().flat_map(|h| h.notes(tree)).collect();
    // A mod with an OIV install package GTAForge cannot install is not
    // installed in pieces either (NVE's own ReShade files and `dxgi.asi`
    // next to its packages make no sense alone; M6a, owner 2026-12-12).
    if infos.iter().any(|n| n.code == OIV_PACKAGE_UNSUPPORTED) {
        for c in &mut claims {
            if c.blocker.is_none() {
                c.blocker = Some(Note::new("oiv_package_part", &[]));
            }
        }
    } else if claims.iter().any(|c| c.kind == PartKind::OivPackage) {
        manual_copies_to_package(&mut claims);
        loose_copies_to_package(tree, &mut claims);
        // Files that come next to an installed OIV package are not
        // installed on their own in M6a, except its ReShade preset with its
        // shaders (A91). Its own ReShade build stays out when it is one
        // (A90 keeps the user's ReShade).
        for c in &mut claims {
            // An OIV package of its own read as replacements (A112: the
            // Superman props package next to its script package) is not a
            // companion file.
            let own_oiv = c.evidence.iter().any(|n| n.code == "oiv_replace_steps");
            if c.kind != PartKind::OivPackage
                && c.kind != PartKind::ReShadePreset
                && !own_oiv
                && c.blocker.is_none()
            {
                let reshade_build = c.files.iter().any(|f| {
                    let l = f.to_ascii_lowercase();
                    (l.ends_with(".asi") || l.ends_with(".dll"))
                        && std::fs::metadata(tree.path(f)).is_ok_and(|m| m.len() < 64 << 20)
                        && std::fs::read(tree.path(f)).is_ok_and(|b| crate::reshade::is_reshade(&b))
                });
                let code = if reshade_build {
                    "oiv_reshade_build"
                } else {
                    "oiv_companion_later"
                };
                c.blocker = Some(Note::new(code, &[]));
            }
        }
    }
    claims.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));

    let mut owners: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, c) in claims.iter().enumerate() {
        for f in &c.files {
            let e = owners.entry(f.as_str()).or_default();
            if !e.contains(&i) {
                e.push(i);
            }
        }
    }
    // Layouts of one mod share their files until the user picks one
    // (M4.5b): that is the question, not an overlap.
    let one_question = |v: &[usize]| {
        let key = claims[v[0]].question.as_ref().map(|q| &q.key);
        key.is_some()
            && v.iter()
                .all(|&i| claims[i].question.as_ref().map(|q| &q.key) == key)
    };
    let overlaps = owners
        .iter()
        .filter(|(_, v)| v.len() > 1 && !one_question(v))
        .map(|(rel, v)| Overlap {
            rel: (*rel).to_string(),
            claims: v.clone(),
        })
        .collect();

    let used = |rel: &str| {
        owners.contains_key(rel)
            || claims
                .iter()
                .any(|c| c.ignored.iter().any(|i| i.rel == rel))
    };
    let readmes: Vec<String> = tree.readmes().iter().map(|f| f.rel.clone()).collect();
    let mut unclaimed = Vec::new();
    let mut extras = Vec::new();
    for f in &tree.files {
        if used(&f.rel) || readmes.contains(&f.rel) {
            continue;
        }
        // macOS archive metadata (`__MACOSX/._name`, MEZKUI Surf): never
        // part of a mod.
        let mac = f.rel.to_ascii_lowercase().starts_with("__macosx/");
        if mac || f.kind == FileKind::Image || crate::modtree::is_document(f.name()) {
            extras.push(f.rel.clone());
        } else {
            unclaimed.push(f.rel.clone());
        }
    }
    Analysis {
        mod_id: tree.id.clone(),
        mod_name: tree.name.clone(),
        claims,
        overlaps,
        unclaimed,
        readmes,
        extras,
        infos,
    }
}

/// Note code of a mod's `.oiv` install package GTAForge cannot install.
pub const OIV_PACKAGE_UNSUPPORTED: &str = "oiv_package_unsupported";

/// An `.oiv` package is installed as a whole or not at all (M6a, owner
/// 2026-12-12): the NVE report offered 20 of its pieces as separate mods
/// (its `.asi` files, its DLC packs as add-on cars with renamed models, a
/// ReShade preset). Only claims built from the package's own
/// `assembly.xml` may take files inside its folder: the claim lists that
/// file, or its evidence is an `oiv_*` note. Every other claim that
/// touches the folder is dropped; the files stay with the package.
/// A claim of another handler whose files all belong to an OIV package
/// claim (installed or deliberately left out by it: a loose pack the
/// package registers, a file in the mod's add-on folders) is dropped
/// (M4.5b).
fn leave_package_files_to_it(claims: &mut Vec<Claim>) {
    let owned: std::collections::BTreeSet<String> = claims
        .iter()
        .filter(|c| c.kind == PartKind::OivPackage)
        .flat_map(|c| c.files.iter().chain(c.ignored.iter().map(|i| &i.rel)))
        .map(|f| f.to_ascii_lowercase())
        .collect();
    if owned.is_empty() {
        return;
    }
    claims.retain(|c| {
        c.kind == PartKind::OivPackage
            || c.files.is_empty()
            || !c
                .files
                .iter()
                .all(|f| owned.contains(&f.to_ascii_lowercase()))
    });
}

fn keep_oiv_files_whole(tree: &ModTree, claims: &mut Vec<Claim>) {
    let dirs = tree.oiv_dirs();
    if dirs.is_empty() {
        return;
    }
    let inside = |rel: &str| {
        let lower = rel.to_ascii_lowercase();
        dirs.iter().any(|d| {
            d.is_empty() || {
                let d = d.to_ascii_lowercase();
                lower.starts_with(&d) && lower[d.len()..].starts_with('/')
            }
        })
    };
    claims.retain(|c| {
        let from_package = c.evidence.iter().any(|n| n.code.starts_with("oiv_"))
            || c.files.iter().any(|f| {
                f.rsplit('/')
                    .next()
                    .is_some_and(|n| n.eq_ignore_ascii_case("assembly.xml"))
            });
        from_package || !c.files.iter().any(|f| inside(f))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modtree::ModFile;

    fn tree(files: &[(&str, FileKind)]) -> ModTree {
        let files = files
            .iter()
            .map(|(rel, kind)| ModFile {
                rel: (*rel).into(),
                size: 1,
                kind: kind.clone(),
            })
            .collect();
        ModTree::from_files("id", "mod", std::path::Path::new("."), files)
    }

    /// Claims every file under `prefix` with a fixed score.
    struct Prefix(&'static str, &'static str, u8);
    impl Handler for Prefix {
        fn id(&self) -> &'static str {
            self.0
        }
        fn detect(&self, t: &ModTree) -> Vec<Claim> {
            let files: Vec<String> = t
                .files
                .iter()
                .filter(|f| f.rel.starts_with(self.1))
                .map(|f| f.rel.clone())
                .collect();
            if files.is_empty() {
                return vec![];
            }
            vec![Claim {
                handler: self.0.into(),
                kind: PartKind::VehicleAddon,
                title: self.1.into(),
                files,
                ignored: vec![],
                score: self.2,
                evidence: vec![Note::new("test", &[self.1])],
                warnings: vec![],
                infos: vec![],
                needs: vec![],
                answered: None,
                question: None,
                blocker: None,
                detail: PartDetail::None,
            }]
        }
    }

    /// M6a (owner, 2026-12-12): files inside an `.oiv` package are never
    /// claimed piece by piece (NVE's `.asi`, DLC packs, presets).
    #[test]
    fn files_inside_an_oiv_package_are_not_claimed_piece_by_piece() {
        let xml = || FileKind::Xml {
            root: "package".into(),
        };
        let t = tree(&[
            ("Big.oiv/assembly.xml", xml()),
            ("Big.oiv/content/mod/Fake.asi", FileKind::Other),
            ("Big.oivx/content/x.asi", FileKind::Other),
            ("car/dlc.rpf", FileKind::Other),
        ]);
        let a = analyze(
            &[
                &Prefix("script", "Big.oiv/content/", 95),
                &Prefix("other", "Big.oivx/", 95),
                &Prefix("veh", "car/", 95),
            ],
            &t,
        );
        let titles: Vec<&str> = a.claims.iter().map(|c| c.handler.as_str()).collect();
        assert_eq!(titles, ["other", "veh"], "only the package's own claim may");
        assert!(
            a.unclaimed
                .contains(&"Big.oiv/content/mod/Fake.asi".to_string())
        );
        // A claim built from the package's assembly.xml keeps its files.
        let a = analyze(&[&Prefix("map", "Big.oiv/", 95)], &t);
        assert_eq!(a.claims.len(), 1);
    }

    /// A mod whose OIV package cannot be installed installs nothing else.
    #[test]
    fn an_unsupported_oiv_package_blocks_the_rest_of_the_mod() {
        struct Refuse;
        impl Handler for Refuse {
            fn id(&self) -> &'static str {
                "replace"
            }
            fn detect(&self, _t: &ModTree) -> Vec<Claim> {
                Vec::new()
            }
            fn notes(&self, _t: &ModTree) -> Vec<Note> {
                vec![Note::new(OIV_PACKAGE_UNSUPPORTED, &["1"])]
            }
        }
        let t = tree(&[("files/preset.ini", FileKind::Other)]);
        let a = analyze(&[&Prefix("reshade", "files/", 95), &Refuse], &t);
        assert_eq!(
            a.claims[0].blocker,
            Some(Note::new("oiv_package_part", &[]))
        );
        let a = analyze(&[&Prefix("reshade", "files/", 95)], &t);
        assert_eq!(a.claims[0].blocker, None);
    }

    #[test]
    fn unclaimed_files_readmes_and_extras_are_separated() {
        let t = tree(&[
            ("car/dlc.rpf", FileKind::Other),
            ("readme.txt", FileKind::Text),
            ("screenshot.jpg", FileKind::Image),
            ("weird.bin", FileKind::Other),
            ("__MACOSX/car/._dlc.rpf", FileKind::Other),
        ]);
        let a = analyze(&[&Prefix("veh", "car/", 95)], &t);
        assert_eq!(a.claims.len(), 1);
        assert_eq!(a.readmes, ["readme.txt"]);
        assert_eq!(a.extras, ["__MACOSX/car/._dlc.rpf", "screenshot.jpg"]);
        assert_eq!(a.unclaimed, ["weird.bin"]);
        assert!(!a.is_clear(), "an unclaimed file needs a decision");
    }

    #[test]
    fn overlapping_claims_are_reported_and_sorted_by_score() {
        let t = tree(&[("a/x", FileKind::Other), ("a/y", FileKind::Other)]);
        let a = analyze(&[&Prefix("low", "a/", 40), &Prefix("high", "a/x", 90)], &t);
        assert_eq!(a.claims[0].handler, "high");
        assert_eq!(
            a.overlaps,
            [Overlap {
                rel: "a/x".into(),
                claims: vec![0, 1]
            }]
        );
        assert!(a.unclaimed.is_empty());
        assert!(!a.is_clear());
    }

    #[test]
    fn a_single_confident_claim_is_clear_and_low_scores_are_not() {
        let t = tree(&[("car/dlc.rpf", FileKind::Other)]);
        assert!(analyze(&[&Prefix("veh", "car/", 95)], &t).is_clear());
        assert!(!analyze(&[&Prefix("veh", "car/", CONFIDENT - 1)], &t).is_clear());
        assert!(!analyze(&[], &t).is_clear(), "nothing recognised");
    }
}
