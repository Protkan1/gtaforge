//! Add-on sound handler (M6, A115): a ready `dlc.rpf` whose `content.xml`
//! lists only `AUDIO_…` data files is an add-on sound pack (engine sounds:
//! `.awc` + `dat151` / `dat54` `.rel`). Like a weapon pack it is installed
//! unchanged as its own LML pack and never merged. Its sound names are what
//! a car's `audioNameHash` can use ("put this sound on that car",
//! `crate::vehicle_sound`).
//!
//! The same sound files outside the pack (a FiveM resource, documentation
//! copies) are the mod's copies for other uses: left out, with the reason.

use crate::engine::{Claim, Handler, Ignored, Note, PartDetail, PartKind};
use crate::handlers::map::sound_facts;
use crate::modtree::ModTree;

const SCORE: u8 = 95;
const SCORE_INCOMPLETE: u8 = 50;

#[derive(Debug, Default, Clone)]
pub struct SoundHandler;

/// Whether `f` is an add-on sound pack (the vehicle handler leaves it).
pub fn is_sound_pack(tree: &ModTree, f: &crate::modtree::ModFile) -> bool {
    sound_facts(tree, f).is_some()
}

/// Sound file extensions of the copies left out next to a sound pack.
const COPY_EXTS: [&str; 5] = [".awc", ".rel", ".nametable", ".rel.xml", ".lua"];

impl Handler for SoundHandler {
    fn id(&self) -> &'static str {
        "sound"
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        let excluded = crate::handlers::vehicle::variant_roots(tree);
        let in_variant = |rel: &str| {
            excluded
                .iter()
                .any(|(d, _)| d.is_empty() || rel.starts_with(&format!("{d}/")))
        };
        let mut claims = Vec::new();
        for f in &tree.files {
            // OIV packages install their own packs (the OIV handler).
            if in_variant(&f.rel) || f.rel.to_ascii_lowercase().contains(".oiv/") {
                continue;
            }
            let Some(d) = sound_facts(tree, f) else {
                continue;
            };
            let title = d.dlc_name.clone().unwrap_or_else(|| {
                f.dir()
                    .rsplit('/')
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("dlc")
                    .to_string()
            });
            let mut warnings = Vec::new();
            if d.dlc_name.is_none() || d.device.is_none() {
                warnings.push(Note::new("setup2_missing", &[&f.rel]));
            }
            if d.sounds.is_empty() {
                warnings.push(Note::new("sound_names_missing", &[&f.rel]));
            }
            let score = if warnings.is_empty() {
                SCORE
            } else {
                SCORE_INCOMPLETE
            };
            let names = d.sounds.join(", ");
            claims.push(Claim {
                handler: "sound".into(),
                kind: PartKind::SoundAddon,
                title,
                files: vec![f.rel.clone()],
                ignored: copies(tree, &d.sounds, &f.rel),
                score,
                evidence: vec![Note::new("sound_pack_found", &[&names])],
                warnings,
                infos: vec![Note::new("sound_name", &[&names])],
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

/// Other copies of the pack's sound files in the mod (FiveM resource,
/// documentation): files named after one of `sounds`, plus a FiveM
/// resource's manifest.
pub(crate) fn copies(tree: &ModTree, sounds: &[String], pack: &str) -> Vec<Ignored> {
    let excluded = crate::handlers::vehicle::variant_roots(tree);
    tree.files
        .iter()
        .filter(|f| f.rel != pack && !f.rel.to_ascii_lowercase().contains(".oiv/"))
        .filter(|f| {
            let n = f.name().to_ascii_lowercase();
            let named = sounds
                .iter()
                .any(|s| n.starts_with(&s.to_ascii_lowercase()));
            let manifest = (n == "fxmanifest.lua" || n == "__resource.lua")
                && excluded
                    .iter()
                    .any(|(d, _)| f.rel.starts_with(&format!("{d}/")));
            (named || manifest) && COPY_EXTS.iter().any(|e| n.ends_with(e))
        })
        .map(|f| Ignored {
            rel: f.rel.clone(),
            reason: Note::new("sound_copy_unused", &[]),
        })
        .collect()
}
