//! RAGE Plugin Hook, LSPDFR and their plugins / callout packs (M6.5,
//! A120–A125).
//!
//! An archive is laid out like the game folder below some folder of its
//! own (the archive root, `Grand Theft Auto V/`, or a folder named after
//! the mod). That folder is found by an anchor: `RAGEPluginHook.exe`, or a
//! `.dll` below `plugins/`. Everything below it that GTAForge may write
//! (`crate::policy`: `plugins/`, `lspdfr/`, root `.asi/.dll/.ini` and RAGE
//! Plugin Hook's own root files) is installed byte for byte, as a script
//! part (journal, backups, Garage). Nothing is ever run (A125).
//!
//! Parts of one archive:
//! - the package itself (`RagePlugin`): RAGE Plugin Hook + LSPDFR, or a
//!   plugin / callout pack;
//! - `RAGENativeUI.dll` in the game root: a library several callout packs
//!   bring (A122), shared like the scripts' libraries (newest copy, kept
//!   while a mod uses it);
//! - `XInput1_4.dll` in the game root (A120): its own part, so that an
//!   existing copy can be kept without leaving the rest out. An existing
//!   copy is asked about (`script_check`: keep / replace); replaced, it is
//!   backed up and comes back when the mod goes.

use crate::engine::{Claim, Handler, Ignored, Note, PartDetail, PartKind};
use crate::handlers::script::{ScriptDetail, ScriptFile, ScriptRuntime};
use crate::modtree::ModTree;

/// RAGE Plugin Hook's program, the anchor of its package.
const RPH_EXE: &str = "ragepluginhook.exe";
/// LSPDFR itself, below `plugins/`.
const LSPDFR_DLL: &str = "plugins/lspd first response.dll";
/// The UI library callout packs bring (A122).
pub const RAGE_NATIVE_UI: &str = "ragenativeui.dll";
/// Asked about before an existing copy is replaced (A120).
const XINPUT: &str = "xinput1_4.dll";

#[derive(Debug, Default)]
pub struct RageHandler;

/// The folders (`""` or `a/b/`) that hold a game-folder layout with RAGE
/// Plugin Hook or a plugin, in file order.
fn roots(tree: &ModTree) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in &tree.files {
        let lower = f.rel.to_ascii_lowercase();
        let root = if lower == RPH_EXE || lower.ends_with(&format!("/{RPH_EXE}")) {
            Some(&f.rel[..f.rel.len() - RPH_EXE.len()])
        } else if lower.ends_with(".dll") {
            match lower.find("plugins/") {
                Some(0) => Some(""),
                Some(i) if lower.as_bytes()[i - 1] == b'/' => Some(&f.rel[..i]),
                _ => None,
            }
        } else {
            None
        };
        if let Some(r) = root
            && !out.iter().any(|o| o.eq_ignore_ascii_case(r))
        {
            out.push(r.to_string());
        }
    }
    // A root inside another one (a plugin folder of the package) is that one.
    let all = out.clone();
    out.retain(|r| {
        !all.iter().any(|o| {
            o.len() < r.len() && r.to_ascii_lowercase().starts_with(&o.to_ascii_lowercase())
        })
    });
    out
}

/// Where a file of the layout goes, or `None` when GTAForge leaves it out
/// (readme, licences, screenshots, links).
fn target(dest: &str) -> Option<String> {
    let rel = crate::policy::rel_path(dest).ok()?;
    crate::policy::check_write(&rel, false, false).ok()?;
    let first = rel.first_component().to_ascii_lowercase();
    (rel.is_root_file() || crate::policy::RAGE_DIRS.contains(&first.as_str()))
        .then(|| rel.as_str().to_string())
}

fn detail(files: Vec<ScriptFile>, assembly: Option<crate::pe_facts::AssemblyName>) -> ScriptDetail {
    ScriptDetail {
        runtime: ScriptRuntime::RagePluginHook,
        shvdn_version: None,
        assembly,
        libraries: Vec::new(),
        imports: Vec::new(),
        files,
        data_folders: Vec::new(),
        compat_patch: Vec::new(),
    }
}

fn claim(kind: PartKind, title: String, files: Vec<ScriptFile>, needs: Vec<String>) -> Claim {
    Claim {
        handler: "rage".into(),
        kind,
        title,
        // One archive file may go to two places (an ELS car's VCF, A130);
        // it is still one file of the mod.
        files: files.iter().fold(Vec::new(), |mut v, f| {
            if !v.contains(&f.rel) {
                v.push(f.rel.clone());
            }
            v
        }),
        ignored: Vec::new(),
        score: 95,
        evidence: Vec::new(),
        warnings: Vec::new(),
        infos: Vec::new(),
        needs,
        answered: None,
        question: None,
        blocker: None,
        detail: PartDetail::Script(Box::new(detail(files, None))),
    }
}

fn assembly(tree: &ModTree, rel: &str) -> Option<crate::pe_facts::AssemblyName> {
    crate::pe_facts::read(&tree.path(rel))
        .ok()?
        .dotnet?
        .assembly
}

impl Handler for RageHandler {
    fn id(&self) -> &'static str {
        "rage"
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        let mut out = Vec::new();
        for root in roots(tree) {
            let lower_root = root.to_ascii_lowercase();
            let mut main = Vec::new();
            let mut ignored = Vec::new();
            let mut library = None;
            let mut xinput = None;
            for f in tree
                .files
                .iter()
                .filter(|f| f.rel.to_ascii_lowercase().starts_with(&lower_root))
            {
                let dest = &f.rel[root.len()..];
                let Some(t) = target(dest) else {
                    ignored.push(Ignored {
                        rel: f.rel.clone(),
                        reason: Note::new("rage_file_unused", &[]),
                    });
                    continue;
                };
                let file = ScriptFile {
                    rel: f.rel.clone(),
                    target: t.clone(),
                };
                match t.to_ascii_lowercase().as_str() {
                    RAGE_NATIVE_UI => library = Some(file),
                    XINPUT => xinput = Some(file),
                    _ => main.push(file),
                }
            }
            let lower: Vec<String> = main.iter().map(|f| f.target.to_ascii_lowercase()).collect();
            let has_rph = lower.iter().any(|t| t == RPH_EXE);
            let has_lspdfr = lower.iter().any(|t| t == LSPDFR_DLL);
            let lspdfr_version = main
                .iter()
                .find(|f| f.target.eq_ignore_ascii_case(LSPDFR_DLL))
                .and_then(|f| assembly(tree, &f.rel))
                .map(|a| a.version_string());
            let plugins: Vec<&ScriptFile> = main
                .iter()
                .filter(|f| {
                    let l = f.target.to_ascii_lowercase();
                    l.starts_with("plugins/") && l.ends_with(".dll") && l != LSPDFR_DLL
                })
                .collect();
            let title = match (has_rph, has_lspdfr) {
                (true, true) => match &lspdfr_version {
                    Some(v) => format!("LSPD First Response {v} + RAGE Plugin Hook"),
                    None => "LSPD First Response + RAGE Plugin Hook".to_string(),
                },
                (true, false) => "RAGE Plugin Hook".to_string(),
                _ => {
                    let names: Vec<&str> = plugins
                        .iter()
                        .filter(|f| f.target.matches('/').count() <= 2)
                        .map(|f| {
                            let n = f.target.rsplit('/').next().unwrap_or(&f.target);
                            n.strip_suffix(".dll").unwrap_or(n)
                        })
                        .collect();
                    if names.is_empty() {
                        continue;
                    }
                    names.join(", ")
                }
            };
            // A plugin below `plugins/lspdfr/` runs on LSPDFR; any other on
            // RAGE Plugin Hook (A122).
            let on_lspdfr = plugins
                .iter()
                .any(|f| f.target.to_ascii_lowercase().starts_with("plugins/lspdfr/"));
            let needs: Vec<String> = if has_rph {
                Vec::new()
            } else if on_lspdfr {
                vec!["ragepluginhook".into(), "lspdfr".into()]
            } else {
                vec!["ragepluginhook".into()]
            };
            let mut c = claim(PartKind::RagePlugin, title, main, needs.clone());
            c.ignored = ignored;
            c.evidence.push(Note::new(
                if has_rph {
                    "rage_package"
                } else {
                    "rage_plugin"
                },
                &[],
            ));
            // A124: plain note, no check.
            c.infos.push(Note::new("rage_battleye", &[]));
            if has_rph {
                c.infos.push(Note::new("rage_start", &[]));
                // A128: said before the install, not only in the Garage.
                c.warnings.push(Note::new("rage_known_issues", &[]));
            }
            out.push(c);
            if let Some(f) = library {
                let mut l = claim(
                    PartKind::ScriptLibrary,
                    "RAGENativeUI".into(),
                    vec![f.clone()],
                    Vec::new(),
                );
                if let PartDetail::Script(d) = &mut l.detail {
                    d.assembly = assembly(tree, &f.rel);
                }
                out.push(l);
            }
            if let Some(f) = xinput {
                let mut x = claim(
                    PartKind::RagePlugin,
                    "XInput1_4.dll".into(),
                    vec![f],
                    Vec::new(),
                );
                x.infos.push(Note::new("rage_xinput", &[]));
                out.push(x);
            }
        }
        out.extend(els_vcfs(tree));
        out
    }
}

/// A127: ELS vehicle configuration files (VCF, root `<vcfroot>`) of an
/// ELS police car, named after the car's model: one part to
/// `ELS/pack_default/<model>.xml`, the pack ELS uses by default, and to
/// `ELSV2/vehicles/<model>.xml`, where ELS V2 reads the same files (A130;
/// each reads only its own folder, so the two copies never meet). Not for
/// ELS or ELS V2 itself (their archives keep their own layout).
fn els_vcfs(tree: &ModTree) -> Vec<Claim> {
    if tree.files.iter().any(|f| {
        f.name().eq_ignore_ascii_case("els.asi") || f.name().eq_ignore_ascii_case("elsv2.asi")
    }) {
        return Vec::new();
    }
    let mut files: Vec<ScriptFile> = Vec::new();
    for f in &tree.files {
        if !f.rel.to_ascii_lowercase().ends_with(".xml") {
            continue;
        }
        let Ok(text) = tree.read_text(&f.rel, 64 * 1024) else {
            continue;
        };
        if !text.to_ascii_lowercase().contains("<vcfroot") {
            continue;
        }
        let target = format!("ELS/pack_default/{}", f.name());
        if crate::policy::rel_path(&target).is_err()
            || files.iter().any(|g| g.target.eq_ignore_ascii_case(&target))
        {
            continue;
        }
        files.push(ScriptFile {
            rel: f.rel.clone(),
            target,
        });
        files.push(ScriptFile {
            rel: f.rel.clone(),
            target: format!("ELSV2/vehicles/{}", f.name()),
        });
    }
    if files.is_empty() {
        return Vec::new();
    }
    let models: Vec<&str> = files
        .iter()
        .filter(|f| f.target.starts_with("ELS/"))
        .map(|f| {
            let n = f.target.rsplit('/').next().unwrap_or(&f.target);
            n.get(..n.len() - 4).unwrap_or(n)
        })
        .collect();
    let list = models.join(", ");
    let mut c = claim(
        PartKind::RagePlugin,
        format!("ELS: {list}"),
        files,
        vec!["els".into()],
    );
    c.evidence.push(Note::new("els_vcf", &[&list]));
    c.infos.push(Note::new("els_vcf_place", &[]));
    c.warnings.push(Note::new("els_no_lights", &[]));
    vec![c]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[&str]) -> (tempfile::TempDir, ModTree) {
        let t = tempfile::tempdir().expect("tmp");
        for rel in files {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
            std::fs::write(p, b"x").expect("write");
        }
        let tree = ModTree::from_dir("x", "x", t.path()).expect("tree");
        (t, tree)
    }

    fn targets(c: &Claim) -> Vec<String> {
        match &c.detail {
            PartDetail::Script(d) => d.files.iter().map(|f| f.target.clone()).collect(),
            _ => Vec::new(),
        }
    }

    /// The shape of LSPDFR 0.4.9's manual-install archive (A120).
    #[test]
    fn lspdfr_with_rage_plugin_hook_at_the_archive_root() {
        let (_t, tree) = tree(&[
            "RAGEPluginHook.exe",
            "EasyHook64.dll",
            "XInput1_4.dll",
            "DefaultSkin.png",
            "RPH_Readme.txt",
            "licenses/SlimDX.license",
            "plugins/LSPD First Response.dll",
            "plugins/LSPD First Response.pdb",
            "lspdfr/lspdfr.ini",
            "lspdfr/LSPDFR Configurator.exe",
            "lspdfr/audio/scanner/AREAS/A.wav",
        ]);
        let claims = RageHandler.detect(&tree);
        assert_eq!(claims.len(), 2, "{claims:?}");
        let main = &claims[0];
        assert_eq!(main.kind, PartKind::RagePlugin);
        assert_eq!(main.title, "LSPD First Response + RAGE Plugin Hook");
        assert!(main.needs.is_empty());
        let t = targets(main);
        for p in [
            "RAGEPluginHook.exe",
            "EasyHook64.dll",
            "DefaultSkin.png",
            "plugins/LSPD First Response.dll",
            "lspdfr/LSPDFR Configurator.exe",
            "lspdfr/audio/scanner/AREAS/A.wav",
        ] {
            assert!(t.iter().any(|x| x == p), "{p}: {t:?}");
        }
        assert!(
            !t.iter()
                .any(|x| x.ends_with(".txt") || x.contains("license"))
        );
        assert_eq!(main.ignored.len(), 2);
        assert!(main.infos.iter().any(|n| n.code == "rage_battleye"));
        assert!(main.warnings.iter().any(|n| n.code == "rage_known_issues"));
        // XInput is its own part.
        assert_eq!(targets(&claims[1]), ["XInput1_4.dll"]);
        assert!(claims[1].infos.iter().any(|n| n.code == "rage_xinput"));
    }

    /// The shapes of DefinitiveCallouts and County Callouts (A122).
    #[test]
    fn callout_packs_below_a_folder_with_their_library() {
        for (wrap, plugin) in [
            (
                "Grand Theft Auto V/",
                "plugins/lspdfr/DefinitiveCallouts.dll",
            ),
            (
                "County Callouts [1.0.0 public]/",
                "plugins/LSPDFR/CountyCalls.dll",
            ),
        ] {
            let files = [
                format!("{wrap}RAGENativeUI.dll"),
                format!("{wrap}{plugin}"),
                format!("{wrap}plugins/LSPDFR/DModding/a.ini"),
                format!("{wrap}lspdfr/audio/scanner/CC/FOUR.wav"),
                format!("{wrap}screens/1.jpg"),
                "README.txt".to_string(),
            ];
            let refs: Vec<&str> = files.iter().map(String::as_str).collect();
            let (_t, tree) = tree(&refs);
            let claims = RageHandler.detect(&tree);
            assert_eq!(claims.len(), 2, "{claims:?}");
            let main = &claims[0];
            assert_eq!(main.needs, ["ragepluginhook", "lspdfr"]);
            assert!(targets(main).iter().any(|t| t == plugin));
            assert!(
                targets(main)
                    .iter()
                    .any(|t| t == "lspdfr/audio/scanner/CC/FOUR.wav")
            );
            assert!(main.ignored.iter().any(|i| i.rel.ends_with("1.jpg")));
            assert_eq!(claims[1].kind, PartKind::ScriptLibrary);
            assert_eq!(targets(&claims[1]), ["RAGENativeUI.dll"]);
        }
    }

    /// The SFPD Pack's layout (A127): loose VCFs next to the car's DLC.
    #[test]
    fn els_vcfs_of_a_car_go_to_the_default_pack() {
        let t = tempfile::tempdir().expect("tmp");
        let vcf = "<?xml version=\"1.0\"?>\n<!-- ELS VEHICLE CONFIGURATION FILE -->\n<vcfroot Description=\"x\"/>";
        for (rel, data) in [
            ("Pack/ELS/sfpd23chgr.xml", vcf),
            ("Pack/ELS/sfpd20fpiu.xml", vcf),
            (
                "Pack/DLC/sfpd/content.xml",
                "<CDataFileMgr__ContentsOfDataFileXml/>",
            ),
            ("Pack/Read Me.txt", "x"),
        ] {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("p")).expect("mkdir");
            std::fs::write(p, data).expect("w");
        }
        let tree = ModTree::from_dir("x", "x", t.path()).expect("tree");
        let claims = RageHandler.detect(&tree);
        assert_eq!(claims.len(), 1, "{claims:?}");
        assert_eq!(claims[0].needs, ["els"]);
        assert_eq!(
            claims[0].files.len(),
            2,
            "one file per car, two places each"
        );
        let mut t = targets(&claims[0]);
        t.sort();
        assert_eq!(
            t,
            [
                "ELS/pack_default/sfpd20fpiu.xml",
                "ELS/pack_default/sfpd23chgr.xml",
                "ELSV2/vehicles/sfpd20fpiu.xml",
                "ELSV2/vehicles/sfpd23chgr.xml"
            ]
        );
    }

    #[test]
    fn other_mods_are_not_claimed() {
        let (_t, tree) = tree(&["ELS.asi", "ELS/pack_default/POLICE.xml", "scripts/a.dll"]);
        assert!(RageHandler.detect(&tree).is_empty());
        let (_t2, v2) = self::tree(&[
            "ELSV2.asi",
            "ELSV2/vehicles/POLICE.xml",
            "scripts/ELSV2.dll",
        ]);
        assert!(RageHandler.detect(&v2).is_empty());
    }
}
