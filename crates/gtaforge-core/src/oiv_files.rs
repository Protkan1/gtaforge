//! Groups of an installed OIV package's LML replacements, switched off and
//! on in the Garage without a re-install (M4.5b).
//!
//! An OIV package's replacements live in one LML folder whose
//! `install.xml` lists each file (`<FileReplacement>`). LML uses only the
//! files listed there, so switching a group off rewrites `install.xml`
//! without its entries; the files stay in the folder and the entries are
//! kept with the installed part to be put back.

use serde::{Deserialize, Serialize};

/// Change kind of an installed part: `from` = the LML folder name, `to` =
/// JSON list of the [`Entry`]s switched off there.
pub const FILES_OFF: &str = "oivFilesOff";

/// Group of the files GTAForge no longer installs this way (the package
/// was installed with an older rule).
pub const OUTDATED: &str = "outdated";

/// Change kind of an installed part: `to` = JSON list of the part's
/// script files (game-root paths) that are switched off, i.e. not in the
/// game folder now (journal backup); `from` is empty.
pub const SCRIPTS_OFF: &str = "oivScriptsOff";

/// Group of a package's scripts: root `.asi` files and SHVDN scripts in
/// `scripts/`. Its `folder` is empty (the game folder, not an LML folder).
pub const SCRIPTS: &str = "scripts";

/// The single group of a replace package installed next to other packages
/// of the same archive (A112): the whole package on or off.
pub const PACKAGE: &str = "package";

/// Change kind: the known problem a replace package was installed off for
/// (A113); `to` is the text.
pub const PACKAGE_ISSUE: &str = "packageIssue";

/// Warning code on a claim: the package installs switched off (A113).
pub const PACKAGE_KNOWN_ISSUE: &str = "package_known_issue";

/// Is `rel`, a game-root path a package installed, one of its scripts
/// (an `.asi` in the game folder, or a `.dll` / `.cs` / `.vb` in
/// `scripts/`)?
pub fn is_script(rel: &str) -> bool {
    let l = rel.replace('\\', "/").to_ascii_lowercase();
    match l.split_once('/') {
        None => l.ends_with(".asi"),
        Some(("scripts", rest)) => {
            !rest.contains('/') && [".dll", ".cs", ".vb"].iter().any(|e| rest.ends_with(e))
        }
        Some(_) => false,
    }
}

/// Group of a package's ReShade looks: preset `.ini` files in the game
/// folder and their `reshade-shaders/` files. Switched like [`SCRIPTS`]
/// (its files are listed in [`SCRIPTS_OFF`] while off).
pub const RESHADE: &str = "reshade";

/// Groups by meaning, used instead of one group per game folder when a
/// package has many folders (GTA 5 Redux: about 190).
pub const VISUALS: &str = "visuals";
pub const GAMEPLAY: &str = "gameplay";
pub const MODELS: &str = "models";
/// The game's shader files (`.fxc`): one group of their own.
pub const SHADERS: &str = "shaders";

/// More folder groups than this and the Garage groups by meaning.
pub const MANY_GROUPS: usize = 12;

/// Is `rel`, one of a part's installed files (`files`), a ReShade look:
/// a `reshade-shaders/` file, or a root `.ini` that no `.asi` of the part
/// owns, when the part brings shaders?
pub fn is_reshade(rel: &str, files: &[String]) -> bool {
    let l = rel.replace('\\', "/").to_ascii_lowercase();
    if l.starts_with("reshade-shaders/") {
        return true;
    }
    let Some(stem) = l.strip_suffix(".ini").filter(|s| !s.contains('/')) else {
        return false;
    };
    let shaders = files
        .iter()
        .any(|f| f.to_ascii_lowercase().starts_with("reshade-shaders/"));
    shaders
        && !files
            .iter()
            .any(|f| f.eq_ignore_ascii_case(&format!("{stem}.asi")))
}

/// What an entry is for, by its game path or file name: models and
/// textures, gameplay data (AI, handling, weapons, police, population) or
/// visuals (weather, light, effects; everything else).
pub fn meaning_of(e: &Entry) -> &'static str {
    let path = e
        .game_path
        .as_deref()
        .unwrap_or(&e.file)
        .to_ascii_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    let ext = name.rsplit('.').next().unwrap_or_default();
    if ext == "fxc" {
        return SHADERS;
    }
    if ["ytd", "ydr", "yft", "ydd", "ytyp", "ybn", "ymap"].contains(&ext) {
        return MODELS;
    }
    const GAMEPLAY_NAMES: [&str; 18] = [
        "handling.meta",
        "vehicles.meta",
        "weapons.meta",
        "weaponcomponents.meta",
        "loadouts.meta",
        "dispatch.meta",
        "pedhealth.meta",
        "pedperception.meta",
        "pickups.meta",
        "popcycle.dat",
        "popgroups.ymt",
        "explosion.ymt",
        "behaviours.xml",
        "fragment.xml",
        "object.dat",
        "traintracks.xml",
        "materials.dat",
        "procedural.meta",
    ];
    if path.contains("/ai/") || path.contains("/tune/") || GAMEPLAY_NAMES.contains(&name) {
        return GAMEPLAY;
    }
    VISUALS
}

/// One `<FileReplacement>` of an `install.xml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// `replace/…`, relative to the LML folder.
    pub file: String,
    /// LML `<GamePath>`; `None` when LML matches the file by name.
    pub game_path: Option<String>,
}

/// One group of an installed package's replacements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileGroup {
    /// Index of the installed part.
    pub part: usize,
    /// Title of the part (the package).
    pub title: String,
    /// LML folder name (`gtaforge_…`).
    pub folder: String,
    /// Where the files go: a game folder (`update:/dlc_patch`), the game
    /// archive the package names (`x64a.rpf`), or [`OUTDATED`].
    pub key: String,
    /// The group's files (`replace/…`).
    pub files: Vec<String>,
    /// LML uses them now.
    pub on: bool,
    /// A known problem of the group (A113), shown under its name.
    pub note: Option<String>,
}

fn tag(block: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&format!("</{name}>"))? + start;
    Some(unescape(&block[start..end]))
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `(start, end)` of each `<FileReplacement>` block, the end after the
/// closing tag and its line break.
fn blocks(xml: &str) -> Vec<(usize, usize)> {
    const OPEN: &str = "<FileReplacement>";
    const CLOSE: &str = "</FileReplacement>";
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = xml[at..].find(OPEN) {
        let open = at + i;
        let Some(j) = xml[open..].find(CLOSE) else {
            break;
        };
        let mut end = open + j + CLOSE.len();
        if xml[end..].starts_with("\r\n") {
            end += 2;
        } else if xml[end..].starts_with('\n') {
            end += 1;
        }
        let start = xml[..open]
            .rfind('\n')
            .map(|n| n + 1)
            .filter(|s| xml[*s..open].trim().is_empty())
            .unwrap_or(open);
        out.push((start, end));
        at = end;
    }
    out
}

/// The replacements an `install.xml` lists, in order.
pub fn entries(xml: &str) -> Vec<Entry> {
    blocks(xml)
        .into_iter()
        .filter_map(|(s, e)| {
            let b = &xml[s..e];
            Some(Entry {
                file: tag(b, "FilePath")?,
                game_path: tag(b, "GamePath"),
            })
        })
        .collect()
}

/// `xml` without the entries of `files`.
pub fn without(xml: &str, files: &[String]) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut at = 0;
    for (s, e) in blocks(xml) {
        let gone = tag(&xml[s..e], "FilePath").is_some_and(|f| files.contains(&f));
        if gone {
            out.push_str(&xml[at..s]);
            at = e;
        }
    }
    out.push_str(&xml[at..]);
    out
}

/// `xml` with `add` listed again (after the last entry, or before the end
/// of the first `<Resource>`).
pub fn with(xml: &str, add: &[Entry]) -> String {
    if add.is_empty() {
        return xml.to_string();
    }
    let mut text = String::new();
    for e in add {
        let gp = e
            .game_path
            .as_deref()
            .map(|g| format!("        <GamePath>{}</GamePath>\n", escape(g)))
            .unwrap_or_default();
        text.push_str(&format!(
            "      <FileReplacement>\n{gp}        <FilePath>{}</FilePath>\n      </FileReplacement>\n",
            escape(&e.file)
        ));
    }
    let at = blocks(xml).last().map(|(_, e)| *e).or_else(|| {
        let i = xml.find("</Resource>")?;
        Some(xml[..i].rfind('\n').map_or(i, |n| n + 1))
    });
    match at {
        Some(i) => format!("{}{text}{}", &xml[..i], &xml[i..]),
        None => xml.to_string(),
    }
}

/// The group of one entry. `shown` gives, for a file LML matches by name,
/// where the package puts it (`common.rpf/data/…/water.xml`); `None` when
/// the package's current reading does not install it.
pub fn group_of(e: &Entry, shown: &dyn Fn(&str) -> Option<String>) -> String {
    if crate::oiv::is_shader(&e.file) {
        return SHADERS.to_string();
    }
    if let Some(gp) = &e.game_path {
        let lower = gp.to_ascii_lowercase();
        if let Some((device, rest)) = lower.split_once(":/")
            && rest.starts_with("dlc_patch/")
        {
            return format!("{device}:/dlc_patch");
        }
        return gp
            .rsplit_once('/')
            .map_or(gp.clone(), |(d, _)| d.to_string());
    }
    let name = e.file.rsplit('/').next().unwrap_or(&e.file);
    let Some(shown) = shown(name) else {
        return OUTDATED.to_string();
    };
    // Up to the last archive on the way (`…/x64a.rpf`).
    let parts: Vec<&str> = shown.split('/').collect();
    match parts
        .iter()
        .rposition(|p| p.to_ascii_lowercase().ends_with(".rpf"))
    {
        Some(i) => parts[..=i].join("/"),
        None => shown
            .rsplit_once('/')
            .map_or(shown.clone(), |(d, _)| d.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_groups_go_by_meaning() {
        let e = |gp: Option<&str>, file: &str| Entry {
            file: file.into(),
            game_path: gp.map(str::to_string),
        };
        for (entry, want) in [
            (
                e(Some("update:/common/data/ai/weapons.meta"), "replace/a"),
                GAMEPLAY,
            ),
            (
                e(Some("update:/x64/data/tune/wantedtuning.ymt"), "replace/b"),
                GAMEPLAY,
            ),
            (
                e(Some("update:/common/data/handling.meta"), "replace/c"),
                GAMEPLAY,
            ),
            (
                e(
                    Some("update:/common/data/timecycle/w_rain.xml"),
                    "replace/d",
                ),
                VISUALS,
            ),
            (
                e(Some("update:/common/data/visualsettings.dat"), "replace/e"),
                VISUALS,
            ),
            (e(None, "replace/x64j/hw1_01.ytd"), MODELS),
            (e(None, "replace/x64i/prop_tree.ydr"), MODELS),
        ] {
            assert_eq!(meaning_of(&entry), want, "{entry:?}");
        }
        let files: Vec<String> = [
            "HeapAdjuster.asi",
            "HeapAdjuster.ini",
            "Redux Light.ini",
            "reshade-shaders/Shaders/Vibrance.fx",
        ]
        .map(String::from)
        .to_vec();
        assert!(is_reshade("Redux Light.ini", &files));
        assert!(is_reshade("reshade-shaders/Shaders/Vibrance.fx", &files));
        assert!(
            !is_reshade("HeapAdjuster.ini", &files),
            "the tool's own settings"
        );
        assert!(!is_reshade("Other.ini", &files[..2]), "no shaders, no look");
    }

    #[test]
    fn scripts_are_root_asi_files_and_shvdn_scripts() {
        for yes in [
            "LibertyCity3.asi",
            "Scripts/LCMapdisabler.dll",
            "scripts\\a.cs",
        ] {
            assert!(is_script(yes), "{yes}");
        }
        for no in [
            "TrainSpawner.ini",
            "NativeUI.dll",
            "menyooStuff/x.asi",
            "scripts/MapEditor/x.dll",
            "lml/gtaforge_ny/dlc.rpf",
        ] {
            assert!(!is_script(no), "{no}");
        }
    }

    fn xml() -> String {
        crate::replace_install::install_xml(
            "LC",
            &[
                (
                    "update/dlc_patch/mpheist/content.xml".into(),
                    Some("update:/dlc_patch/mpheist/content.xml".into()),
                ),
                (
                    "update/common/data/levels/gta5/gta5.meta".into(),
                    Some("update:/common/data/levels/gta5/gta5.meta".into()),
                ),
                ("water.xml".into(), None),
                ("_manifest.ymf".into(), None),
            ],
        )
    }

    #[test]
    fn entries_are_read_back() {
        let e = entries(&xml());
        assert_eq!(e.len(), 4);
        assert_eq!(e[2].file, "replace/water.xml");
        assert_eq!(e[2].game_path, None);
        assert_eq!(
            e[1].game_path.as_deref(),
            Some("update:/common/data/levels/gta5/gta5.meta")
        );
    }

    #[test]
    fn a_group_goes_and_comes_back() {
        let x = xml();
        let all = entries(&x);
        let gone = vec![all[0].clone(), all[3].clone()];
        let files: Vec<String> = gone.iter().map(|e| e.file.clone()).collect();
        let off = without(&x, &files);
        assert_eq!(entries(&off), vec![all[1].clone(), all[2].clone()]);
        assert!(off.contains("</Resource>"));
        let back = with(&off, &gone);
        let mut got = entries(&back);
        got.sort_by(|a, b| a.file.cmp(&b.file));
        let mut want = all;
        want.sort_by(|a, b| a.file.cmp(&b.file));
        assert_eq!(got, want);
    }

    #[test]
    fn the_last_entry_can_go_and_come_back() {
        let x = xml();
        let all = entries(&x);
        let files: Vec<String> = all.iter().map(|e| e.file.clone()).collect();
        let none = without(&x, &files);
        assert!(entries(&none).is_empty());
        assert_eq!(entries(&with(&none, &all)), all);
    }

    #[test]
    fn groups_follow_where_the_files_go() {
        let shown = |name: &str| match name {
            "water.xml" => Some("common.rpf/data/levels/gta5/water.xml".to_string()),
            _ => None,
        };
        let e = entries(&xml());
        let keys: Vec<String> = e.iter().map(|e| group_of(e, &shown)).collect();
        assert_eq!(
            keys,
            vec![
                "update:/dlc_patch",
                "update:/common/data/levels/gta5",
                "common.rpf",
                OUTDATED
            ]
        );
    }
}
