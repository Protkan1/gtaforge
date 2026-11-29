//! Mod-type handlers for the detection engine (`crate::engine`).
//!
//! M2 ships the add-on vehicle handler. Later milestones add script, map and
//! replace handlers (`docs/milestones/M2.md`).

pub mod vehicle;

use crate::engine::Handler;

/// Every handler of this build, in a fixed order.
pub fn all() -> Vec<Box<dyn Handler>> {
    with_answers(&std::collections::BTreeMap::new())
}

/// Every handler, configured with one mod's stored answers
/// (`crate::answers`).
pub fn with_answers(answers: &std::collections::BTreeMap<String, String>) -> Vec<Box<dyn Handler>> {
    vec![Box::new(vehicle::VehicleHandler {
        choices: crate::answers::with_prefix(answers, crate::answers::VARIANT),
    })]
}
