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
pub struct OivHandler;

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
            let Some(pkg) = oiv::read(tree, &dir) else {
                continue;
            };
            if pkg.is_empty() || !pkg.blocking().is_empty() {
                continue;
            }
            out.push(claim(tree, &dir, pkg));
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
            out.push(Note::new("oiv_optional_later", &[&optional.to_string()]));
        }
        if uninstall > 0 {
            out.push(Note::new("oiv_uninstall_unused", &[&uninstall.to_string()]));
        }
        out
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
    let mut warnings = Vec::new();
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
        let claims = OivHandler.detect(&tree);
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
        assert_eq!(c.ignored.len(), 1, "the launcher stays with the package");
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
            OivHandler.notes(&tree),
            [
                Note::new("oiv_optional_later", &["1"]),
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
        assert!(OivHandler.detect(&tree).is_empty());
        assert!(OivHandler.notes(&tree).is_empty());
    }
}
