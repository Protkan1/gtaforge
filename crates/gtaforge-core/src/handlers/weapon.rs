//! Add-on weapon handler (M6): a ready `dlc.rpf` whose `content.xml` lists
//! a `WEAPONINFO_FILE` (and no cars or map files) is an add-on weapon pack.
//! Like a map pack it is installed unchanged as its own LML pack and never
//! merged; its spawn names are the `CWeaponInfo` names (`WEAPON_…`).

use crate::engine::{Claim, Handler, Note, PartDetail, PartKind};
use crate::handlers::map::weapon_facts;
use crate::modtree::ModTree;

const SCORE: u8 = 95;
const SCORE_INCOMPLETE: u8 = 50;

#[derive(Debug, Default, Clone)]
pub struct WeaponHandler;

/// Whether `f` is an add-on weapon pack (the vehicle handler leaves it).
pub fn is_weapon_pack(tree: &ModTree, f: &crate::modtree::ModFile) -> bool {
    weapon_facts(tree, f).is_some()
}

impl Handler for WeaponHandler {
    fn id(&self) -> &'static str {
        "weapon"
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        let excluded = crate::handlers::vehicle::variant_roots(tree);
        let mut claims = Vec::new();
        for f in &tree.files {
            if excluded
                .iter()
                .any(|(d, _)| d.is_empty() || f.rel.starts_with(&format!("{d}/")))
            {
                continue;
            }
            let Some(d) = weapon_facts(tree, f) else {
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
            if d.weapons.is_empty() {
                warnings.push(Note::new("weapon_names_missing", &[&f.rel]));
            }
            let score = if warnings.is_empty() {
                SCORE
            } else {
                SCORE_INCOMPLETE
            };
            let names = d.weapons.join(", ");
            claims.push(Claim {
                handler: "weapon".into(),
                kind: PartKind::WeaponAddon,
                title,
                files: vec![f.rel.clone()],
                ignored: Vec::new(),
                score,
                evidence: vec![Note::new("weapon_pack_found", &[&names])],
                warnings,
                infos: vec![Note::new("weapon_spawn_name", &[&names])],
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
