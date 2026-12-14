//! Known tool families (A90): a mod's copy of a tool the game folder
//! already has under another file name is not installed.
//!
//! Families are recognised by file name and, where the file itself says
//! what it is, by its contents (ReShade's version resource). Only
//! families whose two copies would patch the same thing twice are listed.
//! Of SHVDN only its loader `.asi` is (A99: `ScriptHookVDotNet.asi` and
//! the newer `ScriptHookVDotNet-Loader.asi` both load SHVDN); Script Hook
//! V and ASI loaders are not here: their file sets hold several files on
//! purpose, so a name rule alone would be wrong.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    HeapAdjuster,
    PackfileLimitAdjuster,
    ReShade,
    ShvdnLoader,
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
    if lower.ends_with(".asi") && lower.starts_with("scripthookvdotnet") {
        return Some(Family::ShvdnLoader);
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

/// Why a package's game-root file stays out (A90, A99).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// The game folder has a file of that name.
    SameName,
    /// The game folder has the same tool under another name.
    SameTool(String),
    /// A settings or documentation file of a program that stays out
    /// (`HeapAdjuster.ini` next to the user's `HeapAdjuster.asi`): the
    /// user's program keeps its own settings.
    WithKept,
}

/// The game-root files of a package that are not installed, by `dest`
/// (as the package names it): `files` is `(dest, source path)`.
pub fn kept_files(game_root: &Path, files: &[(String, std::path::PathBuf)]) -> Vec<(String, Kept)> {
    let mut out: Vec<(String, Kept)> = Vec::new();
    for (dest, source) in files {
        if game_root.join(dest).exists() {
            out.push((dest.clone(), Kept::SameName));
        } else if let Some(user) = kept_instead(game_root, dest, source) {
            out.push((dest.clone(), Kept::SameTool(user)));
        }
    }
    // `<dir>/<stem>` of the programs that stay out.
    let stem = |d: &str| {
        let l = d.to_ascii_lowercase();
        l.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or(l)
    };
    let programs: Vec<String> = out
        .iter()
        .filter(|(d, _)| {
            let l = d.to_ascii_lowercase();
            l.ends_with(".asi") || l.ends_with(".dll")
        })
        .map(|(d, _)| stem(d))
        .collect();
    for (dest, _) in files {
        let l = dest.to_ascii_lowercase();
        let program = l.ends_with(".asi") || l.ends_with(".dll");
        if !program && programs.contains(&stem(dest)) && !out.iter().any(|(d, _)| d == dest) {
            out.push((dest.clone(), Kept::WithKept));
        }
    }
    out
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
    fn the_settings_of_a_program_that_stays_out_stay_out_too() {
        let t = tempfile::tempdir().expect("tmp");
        let game = t.path().join("game");
        std::fs::create_dir_all(&game).expect("dir");
        std::fs::write(game.join("HeapAdjuster.asi"), b"MZ").expect("w");
        std::fs::write(game.join("ScriptHookVDotNet-Loader.asi"), b"MZ").expect("w");
        std::fs::write(game.join("ScriptHookVDotNet3.dll"), b"MZ").expect("w");
        let src = t.path().join("x");
        std::fs::write(&src, b"MZ").expect("w");
        let files: Vec<(String, std::path::PathBuf)> = [
            "HeapAdjuster.asi",
            "HeapAdjuster.ini",
            "ScriptHookVDotNet.asi",
            "ScriptHookVDotNet.ini",
            "ScriptHookVDotNet3.dll",
            "ScriptHookVDotNet3.xml",
            "Map.asi",
            "Map.ini",
        ]
        .iter()
        .map(|d| ((*d).to_string(), src.clone()))
        .collect();
        let kept = kept_files(&game, &files);
        let names: Vec<&str> = kept.iter().map(|(d, _)| d.as_str()).collect();
        assert_eq!(
            names,
            [
                "HeapAdjuster.asi",
                "ScriptHookVDotNet.asi",
                "ScriptHookVDotNet3.dll",
                "HeapAdjuster.ini",
                "ScriptHookVDotNet.ini",
                "ScriptHookVDotNet3.xml",
            ]
        );
        assert_eq!(
            kept[1].1,
            Kept::SameTool("ScriptHookVDotNet-Loader.asi".into())
        );
        assert_eq!(kept[3].1, Kept::WithKept);
    }

    #[test]
    fn an_older_shvdn_loader_stays_out_next_to_the_new_one() {
        let t = tempfile::tempdir().expect("tmp");
        let game = t.path().join("game");
        std::fs::create_dir_all(&game).expect("dir");
        std::fs::write(game.join("ScriptHookVDotNet-Loader.asi"), b"MZ new").expect("w");
        let src = t.path().join("ScriptHookVDotNet.asi");
        std::fs::write(&src, b"MZ old").expect("w");
        assert_eq!(
            kept_instead(&game, "ScriptHookVDotNet.asi", &src).as_deref(),
            Some("ScriptHookVDotNet-Loader.asi")
        );
        // SHVDN's libraries are not loaders.
        assert_eq!(kept_instead(&game, "ScriptHookVDotNet3.dll", &src), None);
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
