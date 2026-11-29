//! Names of the base game's vehicle models (`data/vanilla-vehicles.json`),
//! used to warn when an add-on car reuses one (spec §5). Names only; the
//! source is recorded in the file and in `docs/licenses.md`.

use std::collections::HashSet;
use std::sync::OnceLock;

const JSON: &str = include_str!("../../../data/vanilla-vehicles.json");

#[derive(serde::Deserialize)]
struct File {
    models: Vec<String>,
}

fn set() -> &'static HashSet<String> {
    static SET: OnceLock<HashSet<String>> = OnceLock::new();
    SET.get_or_init(|| {
        serde_json::from_str::<File>(JSON)
            .map(|f| {
                f.models
                    .into_iter()
                    .map(|m| m.to_ascii_lowercase())
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Is `model` the name of a base-game vehicle (ASCII case-insensitive)?
pub fn is_vanilla_vehicle(model: &str) -> bool {
    set().contains(&model.to_ascii_lowercase())
}

/// Number of known names (for diagnostics and tests).
pub fn count() -> usize {
    set().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_loads_and_answers() {
        assert!(count() > 800, "{}", count());
        assert!(is_vanilla_vehicle("Sentinel"));
        assert!(is_vanilla_vehicle("turismor"));
        assert!(!is_vanilla_vehicle("m3g80_custom"));
    }
}
