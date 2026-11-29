//! Mod-type handlers for the detection engine (`crate::engine`).
//!
//! M2 ships the add-on vehicle handler. Later milestones add script, map and
//! replace handlers (`docs/milestones/M2.md`).

pub mod vehicle;

use crate::engine::Handler;

/// Every handler of this build, in a fixed order.
pub fn all() -> Vec<Box<dyn Handler>> {
    vec![Box::new(vehicle::VehicleHandler::default())]
}
