//! Known tool families (A90): a mod's copy of a tool the game folder
//! already has under another file name is not installed.
//!
//! Families are recognised by file name and, where the file itself says
//! what it is, by its contents (ReShade's version resource). Only
//! families whose two copies would patch the same thing twice are listed.
//! Script Hook V, SHVDN and ASI loaders are not here yet: their file sets
//! hold several files on purpose, so a name rule alone would be wrong.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    HeapAdjuster,
    PackfileLimitAdjuster,
    ReShade,
}

/// The family of the game-root file `name`; `path` is read only for
/// families recognised by contents.
pub fn of(name: &str, path: &Path) -> Option<Family> {
    let lower = name.to_ascii_lowercase();
    if lower.contains('/') {
        return None;
    }
    if lower.ends_with(".asi") && lower.contains("heapadjuster") {
        return Some(Family::HeapAdjuster);
    }
    if lower.ends_with(".asi") && lower.contains("packfilelimitadjuster") {
        return Some(Family::PackfileLimitAdjuster);
    }
    let maybe_reshade = lower.ends_with(".asi")
        || crate::reshade::PROXY_NAMES
            .iter()
            .any(|p| lower.eq_ignore_ascii_case(p));
    if maybe_reshade
        && std::fs::metadata(path).is_ok_and(|m| m.len() < 64 << 20)
        && std::fs::read(path).is_ok_and(|b| crate::reshade::is_reshade(&b))
    {
        return Some(Family::ReShade);
    }
    None
}

/// The game-root file of `family` the user already has, if any, other
/// than `except` (the mod's own file name).
pub fn present(game_root: &Path, family: Family, except: &str) -> Option<String> {
    let rd = std::fs::read_dir(game_root).ok()?;
    let mut names: Vec<String> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.eq_ignore_ascii_case(except))
        .collect();
    names.sort();
    names
        .into_iter()
        .find(|n| of(n, &game_root.join(n)) == Some(family))
}

/// A mod's root file that stays out because the user has the same tool
/// (A90): `(the user's file, the mod's file)`.
pub fn kept_instead(game_root: &Path, dest: &str, source: &Path) -> Option<String> {
    let family = of(dest, source)?;
    present(game_root, family, dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_heap_adjuster_under_another_name_is_found() {
        let t = tempfile::tempdir().expect("tmp");
        let game = t.path().join("game");
        std::fs::create_dir_all(&game).expect("dir");
        std::fs::write(game.join("HeapAdjuster.asi"), b"MZ heap").expect("w");
        std::fs::write(game.join("Other.asi"), b"MZ other").expect("w");
        let src = t.path().join("GTAV.HeapAdjuster.asi");
        std::fs::write(&src, b"MZ heap 2").expect("w");
        assert_eq!(
            kept_instead(&game, "GTAV.HeapAdjuster.asi", &src).as_deref(),
            Some("HeapAdjuster.asi")
        );
        // The same name is the overwrite rule's business, not this one.
        assert_eq!(kept_instead(&game, "HeapAdjuster.asi", &src), None);
        // Not a known family.
        assert_eq!(kept_instead(&game, "NVE.asi", &src), None);
    }

    #[test]
    fn reshade_is_known_by_its_contents_not_its_name() {
        let t = tempfile::tempdir().expect("tmp");
        let game = t.path().join("game");
        std::fs::create_dir_all(&game).expect("dir");
        let marker: Vec<u8> = "crosire's ReShade"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        std::fs::write(game.join("ReShade.asi"), &marker).expect("w");
        let mods = t.path().join("dxgi.asi");
        std::fs::write(&mods, &marker).expect("w");
        assert_eq!(
            kept_instead(&game, "dxgi.asi", &mods).as_deref(),
            Some("ReShade.asi")
        );
        let plain = t.path().join("plain.asi");
        std::fs::write(&plain, b"MZ").expect("w");
        assert_eq!(kept_instead(&game, "plain.asi", &plain), None);
    }
}
