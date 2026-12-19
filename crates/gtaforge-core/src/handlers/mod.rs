//! Mod-type handlers for the detection engine (`crate::engine`).
//!
//! Add-on vehicles (M2), scripts (M3), maps (M4), replacements of
//! base-game vehicles, weapons and peds (M5a), add-on peds (M6, A105).

pub mod map;
pub mod oiv;
pub mod ped;
pub mod rage;
pub mod replace;
pub mod reshade_preset;
pub mod script;
pub mod sound;
pub mod vehicle;
pub mod weapon;

use crate::engine::Handler;

/// Every handler of this build, in a fixed order.
pub fn all() -> Vec<Box<dyn Handler>> {
    with_answers(&std::collections::BTreeMap::new())
}

/// Every handler, configured with one mod's stored answers
/// (`crate::answers`).
pub fn with_answers(answers: &std::collections::BTreeMap<String, String>) -> Vec<Box<dyn Handler>> {
    let variants = crate::answers::with_prefix(answers, crate::answers::VARIANT);
    let scripts = variants
        .iter()
        .filter(|(k, _)| k.starts_with("script:"))
        .map(|(k, v)| (format!("{}{k}", crate::answers::VARIANT), v.clone()))
        .collect();
    vec![
        Box::new(vehicle::VehicleHandler {
            choices: variants.clone(),
        }),
        Box::new(script::ScriptHandler { choices: scripts }),
        Box::new(rage::RageHandler),
        Box::new(replace::ReplaceHandler {
            choices: variants
                .iter()
                .filter(|(k, _)| k.starts_with(replace::ANSWER_PREFIX))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        }),
        Box::new(map::MapHandler {
            choices: variants.clone(),
        }),
        Box::new(ped::PedHandler {
            choices: variants.clone(),
        }),
        Box::new(weapon::WeaponHandler),
        Box::new(sound::SoundHandler),
        Box::new(reshade_preset::ReShadeHandler),
        Box::new(oiv::OivHandler { choices: variants }),
    ]
}
