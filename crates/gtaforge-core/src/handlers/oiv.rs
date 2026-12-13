//! OIV install packages (M6a, NaturalVision Evolved).
//!
//! A package GTAForge can install as a whole (`crate::oiv::installable`)
//! becomes one part. Packages the map handler builds as a pack (A39) and
//! packages of model replacements (M5) stay with those handlers. Optional
//! add-ons are listed for now (made selectable in a later M6a step); the
//! author's uninstallers are never used, because Geri Al undoes an install.

use crate::engine::{Claim, Handler, Note, PartDetail, PartKind};
use crate::modtree::ModTree;
use crate::oiv::{self, Role};

/// Score of an installable package: every step is mapped from its own
/// `assembly.xml`.
const SCORE: u8 = 90;

#[derive(Debug, Default)]
pub struct OivHandler {
    /// The mod's stored answers below `answers::VARIANT` (A89 movies).
    pub choices: std::collections::BTreeMap<String, String>,
}

/// A ReShade build in the mod outside its OIV packages (NVE's `dxgi.asi`).
pub fn reshade_build(tree: &ModTree) -> Option<String> {
    let dirs: Vec<String> = tree
        .oiv_dirs()
        .iter()
        .map(|d| format!("{}/", d.to_ascii_lowercase()))
        .collect();
    tree.files
        .iter()
        .filter(|f| {
            let l = f.rel.to_ascii_lowercase();
            (l.ends_with(".asi") || l.ends_with(".dll"))
                && !dirs.iter().any(|d| l.starts_with(d.as_str()))
                && f.size < 64 << 20
        })
        .find(|f| std::fs::read(tree.path(&f.rel)).is_ok_and(|b| crate::reshade::is_reshade(&b)))
        .map(|f| f.rel.clone())
}

/// `11. White Street Lights` → `white_street_lights`.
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

/// `INSTALL - Darker Nights.oiv` → `Darker Nights`.
fn install_name(name: &str) -> String {
    let stem = name
        .strip_suffix(".oiv")
        .or_else(|| name.strip_suffix(".OIV"))
        .unwrap_or(name);
    let lower = stem.to_ascii_lowercase();
    match lower.strip_prefix("install") {
        Some(rest) => stem[stem.len() - rest.len()..]
            .trim_start_matches([' ', '-', '_'])
            .to_string(),
        None => stem.to_string(),
    }
}

/// `12. Spring Season Pack` → `Spring Season Pack`.
fn without_number(name: &str) -> &str {
    let t = name.trim_start_matches(|c: char| c.is_ascii_digit());
    if t.len() == name.len() {
        return name;
    }
    t.trim_start_matches(['.', ' ', '-', ')'])
}

/// The optional add-ons of the mod, with the user's ticks (M6a).
pub fn addons(
    tree: &ModTree,
    choices: &std::collections::BTreeMap<String, String>,
) -> Vec<oiv::Addon> {
    let mut list: Vec<(oiv::Addon, std::collections::BTreeSet<String>)> = Vec::new();
    for dir in tree.oiv_dirs() {
        if oiv::role(&dir) != Role::Optional {
            continue;
        }
        let parts: Vec<&str> = dir.split('/').collect();
        let Some(at) = parts
            .iter()
            .position(|p| p.to_ascii_lowercase().contains("optional"))
        else {
            continue;
        };
        let group = parts.get(at + 1).copied().unwrap_or_default().to_string();
        let file = parts.last().copied().unwrap_or_default();
        let parent = parts[parts.len().saturating_sub(2)];
        let name = install_name(file);
        // A variant in its own folder named like the group's package
        // (`… - Vanilla Sirens/INSTALL - … Sounds Pack.oiv`) goes by its folder.
        let title = if parent != group && name.eq_ignore_ascii_case(without_number(&group)) {
            parent.to_string()
        } else {
            name
        };
        let pkg = oiv::read(tree, &dir);
        let blocked = match &pkg {
            None => Some("oiv_addon_unreadable"),
            Some(_) if taken_elsewhere(tree, &dir) => Some("oiv_addon_blocked"),
            Some(p) if p.is_empty() => Some("oiv_addon_empty"),
            Some(p) if !p.blocking().is_empty() => Some("oiv_addon_blocked"),
            // GTAForge manages the gameconfig itself (A32).
            Some(p)
                if p.replacements
                    .iter()
                    .any(|r| r.target.file_name().eq_ignore_ascii_case("gameconfig.xml")) =>
            {
                Some("oiv_addon_gameconfig")
            }
            Some(_) => None,
        };
        let touches = pkg.as_ref().map(oiv::touches).unwrap_or_default();
        list.push((
            oiv::Addon {
                slug: slug(&title),
                title,
                group: group.clone(),
                selected: blocked.is_none()
                    && choices
                        .get(&oiv::addon_key(&dir))
                        .is_some_and(|v| v == "on"),
                conflicts: Vec::new(),
                blocked: blocked.map(str::to_string),
                dir,
            },
            touches,
        ));
    }
    let n = list.len();
    for i in 0..n {
        for j in 0..n {
            if i == j {
                continue;
            }
            let (a, ta) = &list[i];
            let (b, tb) = &list[j];
            if a.group == b.group || !ta.is_disjoint(tb) {
                let d = b.dir.clone();
                list[i].0.conflicts.push(d);
            }
        }
    }
    // Two ticked add-ons that cannot go together: the first one stays.
    let mut chosen: Vec<String> = Vec::new();
    for (a, _) in &mut list {
        if a.selected && a.conflicts.iter().any(|c| chosen.contains(c)) {
            a.selected = false;
        }
        if a.selected {
            chosen.push(a.dir.clone());
        }
    }
    list.into_iter().map(|(a, _)| a).collect()
}

/// Whether another handler installs the package in `dir`.
fn taken_elsewhere(tree: &ModTree, dir: &str) -> bool {
    crate::handlers::replace::replace_package(tree, dir)
        || crate::handlers::map::map_package(tree, dir)
}

impl Handler for OivHandler {
    fn id(&self) -> &'static str {
        "oiv"
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        let mut out = Vec::new();
        for dir in tree.oiv_dirs() {
            if oiv::role(&dir) != Role::Main || taken_elsewhere(tree, &dir) {
                continue;
            }
            // Answers come without the `variant:` prefix (`with_prefix`).
            let movies = self
                .choices
                .get(&oiv::movies_key(&dir))
                .is_some_and(|v| v == "install");
            let Some(mut pkg) = oiv::read_with(tree, &dir, movies) else {
                continue;
            };
            if pkg.is_empty() || !pkg.blocking().is_empty() {
                continue;
            }
            // A92: the mod's own ReShade build goes with the first package.
            if out.is_empty()
                && let Some(source) = reshade_build(tree)
            {
                let used = self
                    .choices
                    .get(&oiv::reshade_build_key(&dir))
                    .is_some_and(|v| v == "use");
                pkg.reshade_build = Some(oiv::ReShadeBuild { source, used });
            }
            // A95: a game-root program that names the game's settings file.
            pkg.settings_fields = pkg
                .root_files
                .iter()
                .filter(|f| {
                    let l = f.dest.to_ascii_lowercase();
                    l.ends_with(".asi") || l.ends_with(".dll")
                })
                .filter_map(|f| std::fs::read(tree.path(&f.source)).ok())
                .filter_map(|b| crate::game_settings::fields_named(&b))
                .reduce(|mut a, b| {
                    for f in b {
                        if !a.contains(&f) {
                            a.push(f);
                        }
                    }
                    a
                });
            // The mod's optional add-ons, ticked one by one (M6a).
            if out.is_empty() {
                pkg.addons = addons(tree, &self.choices);
            }
            // A94: the mod's documents ask for in-game MSAA off.
            if out.is_empty()
                && let Some(document) = crate::game_settings::asks_msaa_off(tree)
            {
                let turn_off = self
                    .choices
                    .get(&oiv::msaa_key(&dir))
                    .is_none_or(|v| v != crate::game_settings::KEEP);
                pkg.msaa_off = Some(oiv::MsaaOff { document, turn_off });
            }
            out.push(claim(tree, &dir, pkg));
        }
        // The files of the optional add-ons and of the author's
        // uninstallers belong to the mod, not to "unrecognised" (T1).
        if let Some(first) = out.first_mut() {
            for d in tree.oiv_dirs() {
                let code = match oiv::role(&d) {
                    Role::Optional => "oiv_optional_file",
                    Role::Uninstall => "oiv_uninstall_file",
                    Role::Main => continue,
                };
                let prefix = format!("{}/", d.to_ascii_lowercase());
                first.ignored.extend(
                    tree.files
                        .iter()
                        .filter(|f| f.rel.to_ascii_lowercase().starts_with(&prefix))
                        .map(|f| crate::engine::Ignored {
                            rel: f.rel.clone(),
                            reason: Note::new(code, &[]),
                        }),
                );
            }
        }
        out
    }

    fn notes(&self, tree: &ModTree) -> Vec<Note> {
        let dirs = tree.oiv_dirs();
        let main_taken = dirs.iter().any(|d| {
            oiv::role(d) == Role::Main && !taken_elsewhere(tree, d) && oiv::installable(tree, d)
        });
        if !main_taken {
            return Vec::new();
        }
        let optional = dirs
            .iter()
            .filter(|d| oiv::role(d) == Role::Optional)
            .count();
        let uninstall = dirs
            .iter()
            .filter(|d| oiv::role(d) == Role::Uninstall)
            .count();
        let mut out = Vec::new();
        if optional > 0 {
            out.push(Note::new("oiv_optional_listed", &[&optional.to_string()]));
        }
        if uninstall > 0 {
            out.push(Note::new("oiv_uninstall_unused", &[&uninstall.to_string()]));
        }
        out
    }
}

/// Codes [`annotate`] owns (recomputed on every call).
const GAME_NOTES: &[&str] = &["oiv_root_kept", "oiv_tool_kept"];

/// Compares the package's game-root files with the game folder: files the
/// user already has are kept, also the same tool under another name (A90).
pub fn annotate(game_root: &std::path::Path, batch: &mut [crate::mod_install::BatchMod]) {
    for m in batch.iter_mut() {
        let tree = &m.tree;
        for c in &mut m.analysis.claims {
            let PartDetail::Oiv(pkg) = &c.detail else {
                continue;
            };
            c.infos.retain(|n| !GAME_NOTES.contains(&n.code.as_str()));
            let mut same = Vec::new();
            let mut notes = Vec::new();
            for f in &pkg.root_files {
                if game_root.join(&f.dest).exists() {
                    same.push(f.dest.clone());
                } else if let Some(user) =
                    crate::tool_family::kept_instead(game_root, &f.dest, &tree.path(&f.source))
                {
                    notes.push(Note::new("oiv_tool_kept", &[&user, &f.dest]));
                }
            }
            if !same.is_empty() {
                c.infos
                    .push(Note::new("oiv_root_kept", &[&same.join(", ")]));
            }
            c.infos.extend(notes);
        }
    }
}

fn claim(tree: &ModTree, dir: &str, pkg: oiv::Package) -> Claim {
    let assembly = if dir.is_empty() {
        "assembly.xml".to_string()
    } else {
        format!("{dir}/assembly.xml")
    };
    let mut files: Vec<String> = pkg
        .packs
        .iter()
        .map(|p| p.source.clone())
        .chain(pkg.replacements.iter().map(|r| r.source.clone()))
        .chain(pkg.root_files.iter().map(|r| r.source.clone()))
        .collect();
    files.push(assembly);
    files.sort();
    files.dedup();
    // Files of the package nothing installs (launchers, skipped steps):
    // the package still owns them, so nothing else claims them.
    let inside = |rel: &str| {
        dir.is_empty()
            || rel
                .to_ascii_lowercase()
                .starts_with(&format!("{}/", dir.to_ascii_lowercase()))
    };
    let ignored = tree
        .files
        .iter()
        .filter(|f| inside(&f.rel) && files.binary_search(&f.rel).is_err())
        .map(|f| crate::engine::Ignored {
            rel: f.rel.clone(),
            reason: Note::new("oiv_file_unused", &[]),
        })
        .collect();
    let by_path = pkg
        .replacements
        .iter()
        .filter(|r| matches!(r.target, oiv::Target::GamePath(_)))
        .count();
    let evidence = vec![Note::new(
        "oiv_package_plan",
        &[
            &pkg.packs.len().to_string(),
            &pkg.replacements.len().to_string(),
            &by_path.to_string(),
            &pkg.root_files.len().to_string(),
        ],
    )];
    let mut infos = Vec::new();
    let unregistered: Vec<&str> = pkg
        .registered
        .iter()
        .filter(|r| !pkg.packs.iter().any(|p| p.name.eq_ignore_ascii_case(r)))
        .map(String::as_str)
        .collect();
    if !pkg.registered.is_empty() {
        infos.push(Note::new(
            "oiv_dlclist_as_lml",
            &[&pkg.registered.len().to_string()],
        ));
    }
    if !unregistered.is_empty() {
        infos.push(Note::new(
            "oiv_registered_elsewhere",
            &[&unregistered.join(", ")],
        ));
    }
    for l in &pkg.launchers {
        infos.push(Note::new("oiv_launcher_unused", &[l]));
    }
    if !pkg.deletes.is_empty() {
        infos.push(Note::new(
            "oiv_deletes_set_aside",
            &[&pkg.deletes.join(", ")],
        ));
    }
    // A heavy graphics mod: it replaces the game's shaders. When it also
    // brings DLSS / FSR libraries, the note says where to turn them on.
    let shaders = pkg
        .replacements
        .iter()
        .any(|r| r.target.file_name().to_ascii_lowercase().ends_with(".fxc"));
    let upscaler = pkg.root_files.iter().any(|f| {
        let n = f
            .dest
            .rsplit('/')
            .next()
            .unwrap_or(&f.dest)
            .to_ascii_lowercase();
        n.starts_with("nvngx_dlss") || n.starts_with("amd_fidelityfx") || n.starts_with("libxess")
    });
    if shaders {
        infos.push(Note::new(
            if upscaler {
                "oiv_heavy_graphics_upscaler"
            } else {
                "oiv_heavy_graphics"
            },
            &[],
        ));
    }
    if pkg.settings_fields.is_some() {
        infos.push(Note::new("oiv_changes_game_settings", &[]));
    }
    let mut warnings = Vec::new();
    if !pkg.movies.is_empty() {
        let list: Vec<&str> = pkg.movies.iter().map(|m| m.shown.as_str()).collect();
        let code = if pkg.movies.iter().all(|m| m.installed) {
            "oiv_movie_installed"
        } else {
            "oiv_movie_left_out"
        };
        warnings.push(Note::new(code, &[&list.join(", ")]));
    }
    let mut skipped: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
    for s in &pkg.skipped {
        skipped.entry(&s.code).or_default().push(&s.what);
    }
    for (code, what) in skipped {
        let list = if what.len() > 3 {
            format!("{} … (+{})", what[..3].join(", "), what.len() - 3)
        } else {
            what.join(", ")
        };
        warnings.push(Note::new(code, &[&what.len().to_string(), &list]));
    }
    Claim {
        handler: "oiv".into(),
        kind: PartKind::OivPackage,
        title: pkg.title.clone(),
        files,
        ignored,
        score: SCORE,
        evidence,
        warnings,
        infos,
        needs: vec!["lml".into()],
        question: None,
        blocker: None,
        detail: PartDetail::Oiv(Box::new(pkg)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modtree::{FileKind, ModFile};

    fn tree(files: &[(&str, &str)]) -> (tempfile::TempDir, ModTree) {
        let t = tempfile::tempdir().expect("tmp");
        let mut list = Vec::new();
        for (rel, body) in files {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(&p, body).expect("file");
            let kind = if rel.ends_with("assembly.xml") {
                FileKind::Xml {
                    root: "package".into(),
                }
            } else {
                FileKind::Other
            };
            list.push(ModFile {
                rel: (*rel).into(),
                size: body.len() as u64,
                kind,
            });
        }
        let tree = ModTree::from_files("id", "mod", t.path(), list);
        (t, tree)
    }

    const MAIN: &str = r#"<package><metadata><name>Fake Visual Pack</name></metadata><content>
  <archive path="update\update.rpf" type="RPF7">
    <add source="mod\clouds.xml">\common\data\clouds.xml</add>
    <text path="common\data\dlclist.xml"><insert where="Before" line="*x*">&lt;Item&gt;dlcpacks:/fake_one/&lt;/Item&gt;</insert></text>
  </archive>
  <add source="mod\fake_one\dlc.rpf">update\x64\dlcpacks\fake_one\dlc.rpf</add>
  <add source="mod\Fake.asi">Fake.asi</add>
  <add source="mod\go.bat">Start Fake.bat</add>
  <delete>d3d11.dll</delete>
</content></package>"#;

    #[test]
    fn a_main_package_is_one_part_and_add_ons_wait() {
        let (_t, tree) = tree(&[
            ("files/1. Main.oiv/assembly.xml", MAIN),
            ("files/1. Main.oiv/content/mod/clouds.xml", "c"),
            ("files/1. Main.oiv/content/mod/fake_one/dlc.rpf", "p"),
            ("files/1. Main.oiv/content/mod/Fake.asi", "a"),
            ("files/1. Main.oiv/content/mod/go.bat", "b"),
            (
                "files/Optional Add-Ons/1. X/INSTALL - X.oiv/assembly.xml",
                MAIN,
            ),
            (
                "files/Optional Add-Ons/1. X/UNINSTALL - X.oiv/assembly.xml",
                MAIN,
            ),
        ]);
        let claims = OivHandler::default().detect(&tree);
        assert_eq!(claims.len(), 1);
        let c = &claims[0];
        assert_eq!(c.kind, PartKind::OivPackage);
        assert_eq!(c.title, "Fake Visual Pack");
        assert_eq!(
            c.evidence,
            [Note::new("oiv_package_plan", &["1", "1", "1", "1"])]
        );
        assert!(
            c.files
                .contains(&"files/1. Main.oiv/assembly.xml".to_string())
        );
        let unused = c
            .ignored
            .iter()
            .filter(|i| i.reason.code == "oiv_file_unused")
            .count();
        assert_eq!(unused, 1, "the launcher stays with the package");
        assert!(
            c.ignored
                .iter()
                .any(|i| i.reason.code == "oiv_optional_file"),
            "add-on files belong to the mod"
        );
        let codes: Vec<&str> = c.infos.iter().map(|n| n.code.as_str()).collect();
        assert_eq!(
            codes,
            [
                "oiv_dlclist_as_lml",
                "oiv_launcher_unused",
                "oiv_deletes_set_aside"
            ]
        );
        assert_eq!(
            OivHandler::default().notes(&tree),
            [
                Note::new("oiv_optional_listed", &["1"]),
                Note::new("oiv_uninstall_unused", &["1"]),
            ]
        );
    }

    #[test]
    fn a_package_with_xml_edits_is_not_taken() {
        let asm = r#"<package><content>
  <archive path="update\update.rpf" type="RPF7">
    <add source="mod\a.xml">\common\data\a.xml</add>
    <xml path="common\data\gameconfig.xml"><replace xpath="/x">y</replace></xml>
  </archive>
</content></package>"#;
        let (_t, tree) = tree(&[
            ("Edit.oiv/assembly.xml", asm),
            ("Edit.oiv/content/mod/a.xml", "a"),
        ]);
        assert!(OivHandler::default().detect(&tree).is_empty());
        assert!(OivHandler::default().notes(&tree).is_empty());
    }
}
