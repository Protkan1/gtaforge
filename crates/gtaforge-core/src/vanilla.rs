//! Names of the base game's vehicle, ped and weapon models
//! (`data/vanilla-*.json`): clash warnings for add-on cars (spec §5) and
//! recognising replace mods (M5a, A51). Names only; the sources are
//! recorded in the files and in `docs/licenses.md`.

use std::collections::HashSet;
use std::sync::OnceLock;

const JSON: &str = include_str!("../../../data/vanilla-vehicles.json");
const PEDS: &str = include_str!("../../../data/vanilla-peds.json");
const WEAPONS: &str = include_str!("../../../data/vanilla-weapons.json");
const SOUNDS: &str = include_str!("../../../data/vanilla-sounds.json");

/// One class of base-game road vehicles (`data/vanilla-sounds.json`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SoundClass {
    pub name: String,
    pub models: Vec<String>,
}

/// The base-game sounds the sound picker offers, by vehicle class: a base
/// car's model name is accepted as a sound name (A118).
pub fn base_sounds() -> Vec<SoundClass> {
    #[derive(serde::Deserialize)]
    struct F {
        classes: Vec<SoundClass>,
    }
    serde_json::from_str::<F>(SOUNDS)
        .map(|f| f.classes)
        .unwrap_or_default()
}

#[derive(serde::Deserialize)]
struct File {
    models: Vec<String>,
}

fn parse(json: &str) -> HashSet<String> {
    serde_json::from_str::<File>(json)
        .map(|f| {
            f.models
                .into_iter()
                .map(|m| m.to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default()
}

fn set() -> &'static HashSet<String> {
    static SET: OnceLock<HashSet<String>> = OnceLock::new();
    SET.get_or_init(|| parse(JSON))
}

fn peds() -> &'static HashSet<String> {
    static SET: OnceLock<HashSet<String>> = OnceLock::new();
    SET.get_or_init(|| parse(PEDS))
}

fn weapons() -> &'static HashSet<String> {
    static SET: OnceLock<HashSet<String>> = OnceLock::new();
    SET.get_or_init(|| parse(WEAPONS))
}

/// Is `model` a base-game ped model (ASCII case-insensitive)?
pub fn is_vanilla_ped(model: &str) -> bool {
    peds().contains(&model.to_ascii_lowercase())
}

/// Is `model` a base-game weapon model (ASCII case-insensitive)?
pub fn is_vanilla_weapon(model: &str) -> bool {
    weapons().contains(&model.to_ascii_lowercase())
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
    fn base_sounds_are_base_game_road_cars() {
        let classes = base_sounds();
        assert_eq!(classes.len(), 11);
        let all: Vec<&String> = classes.iter().flat_map(|c| &c.models).collect();
        assert!(all.len() > 500, "{}", all.len());
        assert!(
            all.iter().all(|m| is_vanilla_vehicle(m)),
            "accepted by the core"
        );
        assert!(all.iter().any(|m| *m == "adder"));
        assert!(!all.iter().any(|m| *m == "blimp"), "no aircraft");
    }

    #[test]
    fn list_loads_and_answers() {
        assert!(count() > 800, "{}", count());
        assert!(is_vanilla_vehicle("Sentinel"));
        assert!(is_vanilla_vehicle("turismor"));
        assert!(!is_vanilla_vehicle("m3g80_custom"));
    }

    #[test]
    fn ped_and_weapon_lists_load() {
        assert!(peds().len() > 600, "{}", peds().len());
        assert!(weapons().len() > 90, "{}", weapons().len());
        assert!(is_vanilla_ped("S_M_Y_Swat_01"));
        assert!(is_vanilla_weapon("w_sb_smgmk2"));
        assert!(!is_vanilla_weapon("w_sb_smgmk2_mag1"));
        assert!(!is_vanilla_ped("my_custom_ped"));
    }
}
