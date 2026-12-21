//! ReShade presets (M5c, A72, A74).
//!
//! A preset is an `.ini` with a `Techniques=` line. It goes to the game root
//! under its own name; ReShade lists every preset there in its menu. ReShade
//! itself, its DLLs and its shaders are never installed (A54, A70): a DLL the
//! archive ships is left out, and the report lists the `.fx` files missing
//! from the user's shader folders.

use std::path::Path;

use serde::Serialize;

use crate::engine::{Claim, Handler, Ignored, Note, PartDetail, PartKind};
use crate::mod_install::BatchMod;
use crate::modtree::ModTree;

pub const ID: &str = "reshade";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReShadeDetail {
    /// The preset in the mod.
    pub rel: String,
    /// Its place in the game root (its file name).
    pub target: String,
    /// `technique@file.fx` entries of the preset.
    pub techniques: Vec<String>,
    /// Effects of the preset known to cost a lot of frame time (A74).
    pub heavy: Vec<String>,
    /// `.fx` files not in the user's shader folders (`annotate`).
    #[serde(default)]
    pub missing: Vec<String>,
    /// ReShade's own DLL in the archive (`dxgi.dll` / `d3d11.dll` whose
    /// version resource says ReShade); installed as `ReShade.asi` when the
    /// game has no ReShade yet and has the ASI loader (owner, A75).
    #[serde(default)]
    pub binary: Option<String>,
    /// Shader and texture files the archive ships for its preset, as
    /// `(file in the mod, path below the game folder)`: always below
    /// `reshade-shaders/Shaders/` or `reshade-shaders/Textures/` (A91).
    #[serde(default)]
    pub shaders: Vec<(String, String)>,
}

/// Extensions of the files a preset may bring into `reshade-shaders/`.
pub const SHADER_EXT: &[&str] = &[
    "fx", "fxh", "pfx", "png", "dds", "jpg", "jpeg", "bmp", "tga",
];

/// `reshade-shaders/Shaders/...` or `.../Textures/...` part of a mod path,
/// when the file is one a preset may bring (A91).
pub fn shader_target(rel: &str) -> Option<String> {
    let lower = rel.to_ascii_lowercase();
    let at = if lower.starts_with("reshade-shaders/") {
        0
    } else {
        lower.find("/reshade-shaders/")? + 1
    };
    let target = &rel[at..];
    let mut parts = target.split('/');
    let (_, second) = (parts.next()?, parts.next()?);
    let ext = lower.rsplit('.').next().unwrap_or_default();
    (["shaders", "textures"].contains(&second.to_ascii_lowercase().as_str())
        && parts.next().is_some()
        && SHADER_EXT.contains(&ext))
    .then(|| target.to_string())
}

/// Whether the archive's ReShade DLL goes in: no ReShade in the root yet
/// and the ASI loader is there.
pub fn installs_binary(d: &ReShadeDetail, state: &crate::reshade::State) -> bool {
    d.binary.is_some() && !state.installed() && state.loader
}

/// Shader file-name parts of effects that trace rays or sample the depth
/// buffer many times per pixel (global illumination, ambient occlusion,
/// screen-space reflections). A74: inference from the effects' own names
/// and descriptions; no frame times were measured.
const HEAVY: &[&str] = &[
    "rtgi",
    "turbogi",
    "radiantgi",
    "_gi.fx",
    "depth_gi",
    "rtao",
    "mxao",
    "ssao",
    "gtao",
    "miao",
    "lsao",
    "lsgi",
    "quantao",
    "nglighting",
    "ssr",
    "sssr",
];

pub fn heavy_effects(techniques: &[(String, String)]) -> Vec<String> {
    let mut out: Vec<String> = techniques
        .iter()
        .filter(|(_, f)| {
            let l = f.to_ascii_lowercase();
            HEAVY.iter().any(|h| l.contains(h))
        })
        .map(|(_, f)| f.clone())
        .collect();
    out.sort_by_key(|f| f.to_ascii_lowercase());
    out.dedup();
    out
}

/// Root DLL names a preset archive may bring along with ReShade or ENB.
const BUNDLED_DLLS: &[&str] = &[
    "dxgi.dll",
    "d3d11.dll",
    "d3d12.dll",
    "opengl32.dll",
    "reshade.asi",
];

#[derive(Debug, Default)]
pub struct ReShadeHandler;

impl Handler for ReShadeHandler {
    fn id(&self) -> &'static str {
        ID
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        let presets: Vec<&crate::modtree::ModFile> = tree
            .files
            .iter()
            .filter(|f| f.ext() == "ini" && f.size < 4 << 20)
            .filter(|f| !f.name().eq_ignore_ascii_case(crate::reshade::INI_NAME))
            .filter(|f| {
                tree.read_text(&f.rel, 4 << 20)
                    .is_ok_and(|t| crate::reshade::is_preset(&t))
            })
            .collect();
        if presets.is_empty() {
            return Vec::new();
        }
        // ReShade's own DLL (by its version resource, never by name alone).
        let binary = tree
            .files
            .iter()
            .filter(|f| {
                crate::reshade::PROXY_NAMES
                    .iter()
                    .any(|d| f.name().eq_ignore_ascii_case(d))
                    && f.size < 64 << 20
            })
            .find(|f| {
                std::fs::read(tree.path(&f.rel)).is_ok_and(|b| crate::reshade::is_reshade(&b))
            })
            .map(|f| f.rel.clone());
        let shaders: Vec<(String, String)> = tree
            .files
            .iter()
            .filter_map(|f| shader_target(&f.rel).map(|t| (f.rel.clone(), t)))
            .collect();
        let ignored: Vec<Ignored> = tree
            .files
            .iter()
            .filter(|f| {
                BUNDLED_DLLS
                    .iter()
                    .any(|d| f.name().eq_ignore_ascii_case(d))
                    && binary.as_deref() != Some(f.rel.as_str())
            })
            .map(|f| Ignored {
                rel: f.rel.clone(),
                reason: Note::new("reshade_binary", &[f.name()]),
            })
            .collect();
        presets
            .into_iter()
            .enumerate()
            .map(|(i, f)| {
                // The DLL and the shaders go with the first preset only.
                let binary = if i == 0 { binary.clone() } else { None };
                let shaders = if i == 0 { shaders.clone() } else { Vec::new() };
                let text = tree.read_text(&f.rel, 4 << 20).unwrap_or_default();
                let techniques = crate::reshade::techniques(&text);
                let heavy = heavy_effects(&techniques);
                let title = f
                    .name()
                    .strip_suffix(".ini")
                    .or_else(|| f.name().strip_suffix(".INI"))
                    .unwrap_or(f.name())
                    .to_string();
                let mut warnings = Vec::new();
                if !heavy.is_empty() {
                    warnings.push(Note::new("reshade_heavy", &[&heavy.join(", ")]));
                }
                Claim {
                    handler: ID.into(),
                    kind: PartKind::ReShadePreset,
                    title,
                    files: std::iter::once(f.rel.clone())
                        .chain(binary.clone())
                        .chain(shaders.iter().map(|(r, _)| r.clone()))
                        .collect(),
                    ignored: ignored.clone(),
                    score: 90,
                    evidence: vec![Note::new(
                        "reshade_techniques",
                        &[&techniques.len().to_string()],
                    )],
                    warnings,
                    infos: Vec::new(),
                    needs: Vec::new(),
                    answered: None,
                    question: None,
                    blocker: None,
                    detail: PartDetail::ReShade(Box::new(ReShadeDetail {
                        rel: f.rel.clone(),
                        target: f.name().to_string(),
                        techniques: techniques.iter().map(|(t, x)| format!("{t}@{x}")).collect(),
                        heavy,
                        missing: Vec::new(),
                        binary,
                        shaders,
                    })),
                }
            })
            .collect()
    }
}

const OURS: &[&str] = &[
    "reshade_missing_shaders",
    "reshade_not_installed",
    "reshade_preset_exists",
    "reshade_auto_asi",
    "reshade_no_loader",
    "reshade_binary_kept",
];

/// Compares the presets of the batch with the game root: missing shaders,
/// ReShade not installed, a preset of the same name already there.
pub fn annotate(game_root: &Path, batch: &mut [BatchMod]) {
    let fs = crate::game::RealGameFs::new(game_root);
    let state = crate::reshade::state(&fs);
    let ini = std::fs::read(game_root.join(crate::reshade::INI_NAME))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let available = crate::reshade::available_shaders(game_root, &ini);
    for m in batch.iter_mut() {
        for c in &mut m.analysis.claims {
            let PartDetail::ReShade(d) = &mut c.detail else {
                continue;
            };
            c.warnings.retain(|n| !OURS.contains(&n.code.as_str()));
            c.infos.retain(|n| !OURS.contains(&n.code.as_str()));
            if c.blocker
                .as_ref()
                .is_some_and(|b| OURS.contains(&b.code.as_str()))
            {
                c.blocker = None;
            }
            let preset = d
                .techniques
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(",");
            d.missing =
                crate::reshade::missing_shaders(&format!("Techniques={preset}"), &available);
            // Shaders the archive brings are not missing (A91).
            d.missing.retain(|m| {
                !d.shaders.iter().any(|(_, t)| {
                    t.rsplit('/')
                        .next()
                        .is_some_and(|n| n.eq_ignore_ascii_case(m))
                })
            });
            // A missing effect never runs, so it is not "heavy" (owner, M5c).
            let pairs: Vec<(String, String)> = d
                .techniques
                .iter()
                .filter_map(|t| t.split_once('@'))
                .map(|(t, f)| (t.to_string(), f.to_string()))
                .collect();
            d.heavy = heavy_effects(&pairs);
            d.heavy
                .retain(|h| !d.missing.iter().any(|m| m.eq_ignore_ascii_case(h)));
            c.warnings.retain(|n| n.code != "reshade_heavy");
            if !d.heavy.is_empty() {
                c.warnings
                    .push(Note::new("reshade_heavy", &[&d.heavy.join(", ")]));
            }
            if !d.missing.is_empty() {
                c.warnings.push(Note::new(
                    "reshade_missing_shaders",
                    &[&d.missing.join(", ")],
                ));
            }
            if installs_binary(d, &state) {
                c.infos.push(Note::new("reshade_auto_asi", &[]));
            } else if d.binary.is_some() && state.installed() {
                c.infos.push(Note::new("reshade_binary_kept", &[]));
            } else if d.binary.is_some() {
                c.warnings.push(Note::new("reshade_no_loader", &[]));
            } else if !state.installed() {
                c.warnings.push(Note::new("reshade_not_installed", &[]));
            }
            if game_root.join(&d.target).exists() {
                c.blocker = Some(Note::new("reshade_preset_exists", &[&d.target]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[(&str, &[u8])]) -> (tempfile::TempDir, ModTree) {
        let t = tempfile::tempdir().expect("t");
        for (rel, b) in files {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("p")).expect("d");
            std::fs::write(p, b).expect("w");
        }
        let tr = ModTree::from_dir("m1", "Chromatix", t.path()).expect("tree");
        (t, tr)
    }

    #[test]
    fn a_preset_is_claimed_and_dlls_are_left_out() {
        let (_t, tr) = tree(&[
            (
                "Chromatix 2.0.ini",
                b"Techniques=ZenTurboGI@Zenteon_TurboGI.fx,ZenLC@Zenteon_LocalContrast.fx\n\n[x.fx]\nA=1\n",
            ),
            ("ReShade.ini", b"[GENERAL]\nTechniques=x@y.fx\n"),
            ("dxgi.dll", b"MZ"),
            ("readme.txt", b"hi"),
        ]);
        let c = ReShadeHandler.detect(&tr);
        assert_eq!(c.len(), 1);
        assert_eq!(
            (c[0].kind, c[0].title.as_str()),
            (PartKind::ReShadePreset, "Chromatix 2.0")
        );
        assert_eq!(c[0].ignored[0].reason.code, "reshade_binary");
        assert_eq!(c[0].warnings[0].code, "reshade_heavy");
        assert_eq!(c[0].warnings[0].args[0], "Zenteon_TurboGI.fx");
        let PartDetail::ReShade(d) = &c[0].detail else {
            panic!()
        };
        assert_eq!(d.target, "Chromatix 2.0.ini");
        assert!(
            ReShadeHandler
                .detect(&tree(&[("Settings.ini", b"[A]\nB=1\n")]).1)
                .is_empty()
        );
    }

    #[test]
    fn heavy_effects_by_file_name() {
        let t = |f: &str| (String::from("T"), f.to_string());
        assert_eq!(
            heavy_effects(&[
                t("qUINT_mxao.fx"),
                t("PD80_03_Filmic_Adaptation.fx"),
                t("lumenite_RTAO.fx")
            ]),
            ["lumenite_RTAO.fx", "qUINT_mxao.fx"]
        );
    }
}
