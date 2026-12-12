//! Names of the base game's own map files (M5d, A79).
//!
//! The game keeps its world in map blocks named `<area>_<n>…`
//! (`hw1_09.rpf`, `id2_21_g.rpf`, …). The area prefixes below are the ones
//! the game opened on the test machine under `levels/gta5/_citye`,
//! `_cityw` and `_hills` (LML's own log of archive opens, M5d rounds A–C);
//! nothing was read from a game archive (rule 4). A loose map file whose
//! name starts with one of them is taken as a replacement of a game file;
//! any other name is a new file.
//!
//! `hei_*` files are the online-map variants of those blocks (A78); `hi@`
//! marks the vehicle collision of a block (`hi@hw1_16_0.ybn`). Both keep
//! the block name after the marker.

/// Area prefixes of the base map blocks (lower case, without `_`).
pub const BLOCK_PREFIXES: &[&str] = &[
    "ap1", "bh1", "bt1", "ch1", "ch2", "ch3", "cs1", "cs2", "cs3", "cs4", "cs5", "cs6", "dt1",
    "hw1", "id1", "id2", "kt1", "po1", "sc1", "sm", "sp1", "ss1", "vb",
];

/// The online-map marker (A78).
pub const ONLINE_PREFIX: &str = "hei_";

/// `name` without its online / vehicle-collision marker, lower case.
fn block_part(name: &str) -> String {
    let n = name.to_ascii_lowercase();
    let n = n.strip_prefix(ONLINE_PREFIX).unwrap_or(&n);
    n.strip_prefix("hi@").unwrap_or(n).to_string()
}

/// The file name (with extension) is a base-game map block file.
pub fn is_game_map_name(name: &str) -> bool {
    let b = block_part(name);
    BLOCK_PREFIXES.iter().any(|p| {
        b.strip_prefix(p)
            .is_some_and(|rest| rest.starts_with('_') && rest.len() > 1)
    })
}

/// The file is an online-map variant (`hei_*`, A78).
pub fn is_online_variant(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with(ONLINE_PREFIX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_names() {
        for n in [
            "hw1_09_0.ybn",
            "id2_21_g_strm_0.ymap",
            "HEI_id2_21_g.ymap",
            "hi@hw1_16_0.ybn",
            "hei_hw1_rd_critical_0.ymap",
            "vb_03_0.ybn",
            "sm_14_strm_0.ymap",
        ] {
            assert!(is_game_map_name(n), "{n}");
        }
        for n in [
            "policevw.ymap",
            "pk_no_pool.ymap",
            "smallhouse.ymap",
            "vbx_01.ymap",
            "hw1_",
            "hw1.ybn",
            "desertos_pinkcage_ground.ytyp",
        ] {
            assert!(!is_game_map_name(n), "{n}");
        }
    }

    #[test]
    fn online_variants() {
        assert!(is_online_variant("hei_id2_21_g.ymap"));
        assert!(is_online_variant("HEI_vb_03.ymap"));
        assert!(!is_online_variant("id2_21_g.ymap"));
        assert!(!is_online_variant("theirs.ymap"));
    }
}
