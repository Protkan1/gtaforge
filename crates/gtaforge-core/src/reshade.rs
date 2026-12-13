//! ReShade on GTA V Legacy (M5c, A71, A72).
//!
//! - The game loads `dxgi.dll` / `d3d11.dll` only from System32 (R6a), so
//!   ReShade's `dxgi.dll` in the root does nothing; as `ReShade.asi` it is
//!   loaded by the ASI loader (R6b).
//! - Home opens the Rockstar menu, so the overlay key becomes End (35) when it
//!   is still ReShade's default Home (36); a key the user chose is kept (R11).
//! - A preset's `Techniques=` line names `technique@file.fx`; files missing
//!   from the shader folders are skipped by ReShade (R11), so they are listed.
//!
//! GTAForge never downloads, ships or installs ReShade or its shaders (A54).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::game::GameFs;
use crate::journal::{Op, Plan};

/// Root names ReShade's own setup uses for its DLL.
pub const PROXY_NAMES: [&str; 2] = ["dxgi.dll", "d3d11.dll"];
/// The name GTAForge gives ReShade so the ASI loader loads it (R6b).
pub const ASI_NAME: &str = "ReShade.asi";
pub const INI_NAME: &str = "ReShade.ini";
/// Legacy ASI loader (Ultimate ASI Loader as `dinput8.dll`).
pub const LOADER_NAME: &str = "dinput8.dll";
/// Virtual-key codes for `[INPUT] KeyOverlay`.
pub const KEY_HOME: u32 = 36;
pub const KEY_END: u32 = 35;

/// Whether a DLL is ReShade: its version resource has the UTF-16 string
/// "crosire's ReShade" (FileDescription, read from 6.8.0 on the test machine).
pub fn is_reshade(bytes: &[u8]) -> bool {
    // Stock builds name the company "crosire's ReShade"; builds made for
    // a mod (NVE's "ReShade NVE") keep the original file name instead.
    ["crosire's ReShade", "ReShade64.dll", "ReShade32.dll"]
        .iter()
        .any(|text| {
            let needle: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
            bytes.windows(needle.len()).any(|w| w == needle.as_slice())
        })
}

#[cfg(test)]
mod is_reshade_tests {
    #[test]
    fn a_mod_s_own_build_is_known_by_its_original_file_name() {
        let utf16 = |t: &str| -> Vec<u8> { t.encode_utf16().flat_map(u16::to_le_bytes).collect() };
        let mut nve = b"MZ".to_vec();
        nve.extend(utf16("OriginalFilename"));
        nve.extend(utf16("ReShade64.dll"));
        assert!(super::is_reshade(&nve));
        assert!(super::is_reshade(&utf16("crosire's ReShade")));
        assert!(
            !super::is_reshade(b"ReShade64.dll"),
            "UTF-16 only, as in a version resource"
        );
        assert!(!super::is_reshade(&utf16("Some other DLL")));
    }
}

fn is_reshade_file(fs: &dyn GameFs, rel: &str) -> bool {
    fs.is_file(rel)
        && fs.len(rel).is_ok_and(|l| l < 64 << 20)
        && fs.read(rel).is_ok_and(|b| is_reshade(&b))
}

/// What the game root holds of ReShade.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// ReShade DLLs under a proxy name the game ignores on Legacy.
    pub proxies: Vec<String>,
    /// `ReShade.asi` is there and is ReShade.
    pub asi: bool,
    /// The Legacy ASI loader is there.
    pub loader: bool,
}

impl State {
    pub fn installed(&self) -> bool {
        self.asi || !self.proxies.is_empty()
    }
}

pub fn state(fs: &dyn GameFs) -> State {
    State {
        proxies: PROXY_NAMES
            .iter()
            .filter(|n| is_reshade_file(fs, n))
            .map(|n| (*n).to_string())
            .collect(),
        asi: is_reshade_file(fs, ASI_NAME),
        loader: fs.is_file(LOADER_NAME),
    }
}

/// `[INPUT] KeyOverlay` set to End when it is missing or still Home.
/// `None`: the user chose another key, or End is already set.
pub fn overlay_key_to_end(ini: &str) -> Option<String> {
    let nl = if ini.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = ini.lines().map(str::to_string).collect();
    let mut section = String::new();
    let mut input_end = None;
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim();
        if t.starts_with('[') && t.ends_with(']') {
            if section.eq_ignore_ascii_case("[INPUT]") && input_end.is_none() {
                input_end = Some(i);
            }
            section = t.to_string();
            continue;
        }
        if section.eq_ignore_ascii_case("[INPUT]")
            && let Some((k, v)) = t.split_once('=')
            && k.trim().eq_ignore_ascii_case("KeyOverlay")
        {
            let first = v.split(',').next().unwrap_or("").trim().parse::<u32>().ok();
            if first != Some(KEY_HOME) {
                return None;
            }
            let rest: Vec<&str> = v.split(',').skip(1).collect();
            let rest = if rest.len() == 3 {
                rest.join(",")
            } else {
                "0,0,0".into()
            };
            lines[i] = format!("KeyOverlay={KEY_END},{rest}");
            return Some(lines.join(nl) + nl);
        }
    }
    let line = format!("KeyOverlay={KEY_END},0,0,0");
    if section.eq_ignore_ascii_case("[INPUT]") && input_end.is_none() {
        lines.push(line);
    } else if let Some(i) = input_end {
        lines.insert(i, line);
    } else {
        if lines.last().is_some_and(|l| !l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push("[INPUT]".into());
        lines.push(line);
    }
    Some(lines.join(nl) + nl)
}

/// A preset's techniques: `(technique, file.fx)` from its `Techniques=` line.
pub fn techniques(preset: &str) -> Vec<(String, String)> {
    preset
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once('=')?;
            k.trim().eq_ignore_ascii_case("Techniques").then_some(v)
        })
        .map(|v| {
            v.split(',')
                .filter_map(|t| t.trim().split_once('@'))
                .map(|(t, f)| (t.trim().to_string(), f.trim().to_string()))
                .filter(|(t, f)| !t.is_empty() && !f.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Whether an `.ini` is a ReShade preset (it has a `Techniques=` line).
pub fn is_preset(text: &str) -> bool {
    text.lines().any(|l| {
        l.split_once('=')
            .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("Techniques"))
    })
}

/// `.fx` files a preset needs that are not in `available` (lower-case file
/// names), sorted, without duplicates.
pub fn missing_shaders(preset: &str, available: &BTreeSet<String>) -> Vec<String> {
    let mut out: Vec<String> = techniques(preset)
        .into_iter()
        .map(|(_, f)| f)
        .filter(|f| !available.contains(&f.to_ascii_lowercase()))
        .collect();
    out.sort_by_key(|f| f.to_ascii_lowercase());
    out.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    out
}

/// `[GENERAL] PresetPath`: the preset ReShade starts with.
pub fn preset_path(ini: &str) -> Option<String> {
    let mut section = String::new();
    for l in ini.lines() {
        let t = l.trim();
        if t.starts_with('[') && t.ends_with(']') {
            section = t.to_string();
        } else if section.eq_ignore_ascii_case("[GENERAL]")
            && let Some((k, v)) = t.split_once('=')
            && k.trim().eq_ignore_ascii_case("PresetPath")
        {
            return Some(v.trim().to_string());
        }
    }
    None
}

/// `ini` with `[GENERAL] PresetPath=value` (line replaced or added).
/// `[section] key` of a ReShade ini, when it is there.
pub fn ini_get(ini: &str, section: &str, key: &str) -> Option<String> {
    let want = format!("[{section}]");
    let mut inside = false;
    for l in ini.lines() {
        let t = l.trim();
        if t.starts_with('[') && t.ends_with(']') {
            inside = t.eq_ignore_ascii_case(&want);
        } else if inside
            && let Some((k, v)) = t.split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            return Some(v.trim().to_string());
        }
    }
    None
}

/// The ini with `[section] key=value` set (the line replaced, or added at
/// the end of the section, or a new section at the end).
pub fn ini_set(ini: &str, section: &str, key: &str, value: &str) -> String {
    let nl = if ini.contains("\r\n") { "\r\n" } else { "\n" };
    let want = format!("[{section}]");
    let line = format!("{key}={value}");
    let mut lines: Vec<String> = ini.lines().map(str::to_string).collect();
    let mut inside = false;
    let mut end_of_section = None;
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim();
        if t.starts_with('[') && t.ends_with(']') {
            inside = t.eq_ignore_ascii_case(&want);
            if inside {
                end_of_section = Some(i + 1);
            }
        } else if inside {
            if t.split_once('=')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
            {
                lines[i] = line;
                return lines.join(nl) + nl;
            }
            if !t.is_empty() {
                end_of_section = Some(i + 1);
            }
        }
    }
    match end_of_section {
        Some(i) => lines.insert(i, line),
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(want);
            lines.push(line);
        }
    }
    lines.join(nl) + nl
}

/// Comma lists joined without repeats (ReShade's `DisabledAddons`).
pub fn merge_list(a: &str, b: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for item in a.split(',').chain(b.split(',')) {
        let item = item.trim();
        if !item.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(item)) {
            out.push(item.to_string());
        }
    }
    out.join(",")
}

#[cfg(test)]
mod ini_tests {
    use super::*;

    #[test]
    fn sets_and_reads_a_key_in_its_section() {
        let ini =
            "[ADDON]\r\nAddonPath=\r\nDisabledAddons=\r\n\r\n[GENERAL]\r\nPresetPath=.\\a.ini\r\n";
        let out = ini_set(ini, "ADDON", "DisabledAddons", "Generic Depth");
        assert_eq!(
            ini_get(&out, "ADDON", "DisabledAddons").as_deref(),
            Some("Generic Depth")
        );
        assert_eq!(
            ini_get(&out, "GENERAL", "PresetPath").as_deref(),
            Some(".\\a.ini")
        );
        assert!(out.contains("\r\n"));
        let added = ini_set("[GENERAL]\nPresetPath=x\n", "ADDON", "DisabledAddons", "A");
        assert_eq!(
            added,
            "[GENERAL]\nPresetPath=x\n\n[ADDON]\nDisabledAddons=A\n"
        );
        let in_section = ini_set(
            "[ADDON]\nAddonPath=\n\n[X]\n",
            "ADDON",
            "DisabledAddons",
            "A",
        );
        assert_eq!(in_section, "[ADDON]\nAddonPath=\nDisabledAddons=A\n\n[X]\n");
        assert_eq!(merge_list("A, B", "b,C"), "A,B,C");
        assert_eq!(merge_list("", ""), "");
    }
}

pub fn set_preset_path(ini: &str, value: &str) -> String {
    let nl = if ini.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = ini.lines().map(str::to_string).collect();
    let line = format!("PresetPath={value}");
    let mut section = String::new();
    let mut general = None;
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim();
        if t.starts_with('[') && t.ends_with(']') {
            section = t.to_string();
            if section.eq_ignore_ascii_case("[GENERAL]") {
                general = Some(i);
            }
        } else if section.eq_ignore_ascii_case("[GENERAL]")
            && t.split_once('=')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("PresetPath"))
        {
            lines[i] = line;
            return lines.join(nl) + nl;
        }
    }
    match general {
        Some(i) => lines.insert(i + 1, line),
        None => {
            let had = !lines.is_empty();
            lines.insert(0, "[GENERAL]".into());
            lines.insert(1, line);
            if had {
                lines.insert(2, String::new());
            }
        }
    }
    lines.join(nl) + nl
}

/// The file name a `PresetPath` value points to (`.\a\b.ini`, `D:\x\b.ini`).
pub fn preset_file_name(value: &str) -> &str {
    value.rsplit(['\\', '/']).next().unwrap_or(value)
}

/// `AppliedChange` kind of a preset install: `from` is the `PresetPath`
/// before, `to` the one GTAForge set.
pub const PRESET_CHANGE: &str = "reshadePresetPath";

/// The preset ReShade uses when nothing else is set.
pub const DEFAULT_PRESET: &str = r".\ReShadePreset.ini";

/// The folders of `[GENERAL] EffectSearchPaths` (relative to the root, `\`
/// as written by ReShade), each with whether it is searched recursively
/// (`\**`). Without the line: `reshade-shaders\Shaders`, recursive.
pub fn effect_search_paths(ini: &str) -> Vec<(String, bool)> {
    let v = ini.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        k.trim()
            .eq_ignore_ascii_case("EffectSearchPaths")
            .then_some(v.trim())
    });
    let Some(v) = v else {
        return vec![(r".\reshade-shaders\Shaders".into(), true)];
    };
    v.split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(
            |p| match p.strip_suffix(r"\**").or_else(|| p.strip_suffix("/**")) {
                Some(base) => (base.to_string(), true),
                None => (p.to_string(), false),
            },
        )
        .collect()
}

/// Lower-case `.fx` file names in the search paths below `root` (on disk).
/// Paths that leave the root are ignored.
pub fn available_shaders(root: &Path, ini: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (p, deep) in effect_search_paths(ini) {
        let rel = p.trim_start_matches(".\\").trim_start_matches("./");
        let rel = if rel == "." { "" } else { rel };
        if rel.contains("..") || Path::new(rel).is_absolute() || rel.contains(':') {
            continue;
        }
        collect_fx(&root.join(rel.replace('\\', "/")), deep, 0, &mut out);
    }
    out
}

fn collect_fx(dir: &Path, deep: bool, depth: u32, out: &mut BTreeSet<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        let name = e.file_name().to_string_lossy().to_ascii_lowercase();
        if ft.is_file() && name.ends_with(".fx") {
            out.insert(name);
        } else if ft.is_dir() && deep && depth < 8 {
            collect_fx(&e.path(), deep, depth + 1, out);
        }
    }
}

/// Journal plan that moves ReShade from `proxy` to `ReShade.asi` and sets the
/// overlay key to End when it is still Home. `staged` holds copies the plan
/// reads from (`proxy` bytes and the new `ReShade.ini`), written by the
/// caller into a staging folder; the journal backs up what it removes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovePlan {
    pub plan: Plan,
    pub key_changed: bool,
    /// Files to write into the staging folder before applying the plan.
    pub files: Vec<(PathBuf, Vec<u8>)>,
}

/// Errors before a move plan is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError {
    NotReShade(String),
    AsiExists,
}

/// Settings key: GTAForge moves ReShade to an ASI by itself (owner, M5c,
/// A75). On unless the user turned it off.
const AUTO_KEY: &str = "reshade_auto_fix";

pub fn auto_fix(db: &crate::db::Db) -> bool {
    !matches!(db.get_meta(AUTO_KEY), Ok(Some(v)) if v == "0")
}

pub fn set_auto_fix(db: &crate::db::Db, on: bool) -> Result<(), crate::db::DbError> {
    db.set_meta(AUTO_KEY, if on { "1" } else { "0" })
}

/// The root has a ReShade proxy DLL that can be moved: the ASI loader is
/// there and `ReShade.asi` is free. Only files whose version resource says
/// ReShade count (`state`).
pub fn can_move(s: &State) -> bool {
    !s.proxies.is_empty() && s.loader && !s.asi
}

pub fn move_to_asi(fs: &dyn GameFs, proxy: &str, staging: &Path) -> Result<MovePlan, MoveError> {
    if !PROXY_NAMES.contains(&proxy) || !is_reshade_file(fs, proxy) {
        return Err(MoveError::NotReShade(proxy.to_string()));
    }
    if fs.is_file(ASI_NAME) {
        return Err(MoveError::AsiExists);
    }
    let bytes = fs
        .read(proxy)
        .map_err(|_| MoveError::NotReShade(proxy.to_string()))?;
    let dll_src = staging.join(ASI_NAME);
    let mut files = vec![(dll_src.clone(), bytes)];
    let mut ops = vec![
        Op::Put {
            rel: ASI_NAME.into(),
            source: dll_src,
            expected_replace: false,
        },
        Op::Remove { rel: proxy.into() },
    ];
    let old_ini = fs
        .read(INI_NAME)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned());
    let new_ini = overlay_key_to_end(old_ini.as_deref().unwrap_or(""));
    let key_changed = new_ini.is_some();
    if let Some(ini) = new_ini {
        let src = staging.join(INI_NAME);
        files.push((src.clone(), ini.into_bytes()));
        ops.push(Op::Put {
            rel: INI_NAME.into(),
            source: src,
            expected_replace: old_ini.is_some(),
        });
    }
    Ok(MovePlan {
        plan: Plan {
            kind: "reshadeAsi".into(),
            label: format!("ReShade: {proxy} → {ASI_NAME}"),
            ops,
            data_folders: Vec::new(),
        },
        key_changed,
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::MemGameFs;

    fn reshade_dll() -> Vec<u8> {
        let mut b = b"MZ....".to_vec();
        b.extend(
            "crosire's ReShade post-processing injector for 64-bit"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        b
    }

    #[test]
    fn finds_reshade_under_proxy_and_asi_names() {
        let fs = MemGameFs::new()
            .with_file("dxgi.dll", &reshade_dll())
            .with_file("d3d11.dll", b"MZ other")
            .with_file("dinput8.dll", b"MZ");
        let s = state(&fs);
        assert_eq!(s.proxies, ["dxgi.dll"]);
        assert!(!s.asi && s.loader && s.installed());
        let s = state(&MemGameFs::new().with_file(ASI_NAME, &reshade_dll()));
        assert!(s.asi && !s.loader && s.proxies.is_empty());
        assert!(!state(&MemGameFs::new()).installed());
    }

    #[test]
    fn overlay_key_becomes_end_only_from_home() {
        let ini = "[GENERAL]\r\nA=1\r\n\r\n[INPUT]\r\nKeyOverlay=36,0,0,0\r\nX=1\r\n";
        assert_eq!(
            overlay_key_to_end(ini).expect("changed"),
            "[GENERAL]\r\nA=1\r\n\r\n[INPUT]\r\nKeyOverlay=35,0,0,0\r\nX=1\r\n"
        );
        assert_eq!(overlay_key_to_end("[INPUT]\nKeyOverlay=35,0,0,0\n"), None);
        assert_eq!(
            overlay_key_to_end("[INPUT]\nKeyOverlay=113,1,0,0\n"),
            None,
            "user's key"
        );
        assert_eq!(
            overlay_key_to_end("[INPUT]\nX=1\n[OTHER]\nY=2\n").expect("added"),
            "[INPUT]\nX=1\nKeyOverlay=35,0,0,0\n[OTHER]\nY=2\n"
        );
        assert_eq!(
            overlay_key_to_end("[GENERAL]\nA=1\n").expect("added"),
            "[GENERAL]\nA=1\n\n[INPUT]\nKeyOverlay=35,0,0,0\n"
        );
        assert_eq!(
            overlay_key_to_end("").expect("new"),
            "[INPUT]\nKeyOverlay=35,0,0,0\n"
        );
        // KeyOverlay in another section is not the overlay key.
        assert!(
            overlay_key_to_end("[OTHER]\nKeyOverlay=36,0,0,0\n")
                .expect("added")
                .ends_with("[INPUT]\nKeyOverlay=35,0,0,0\n")
        );
    }

    #[test]
    fn preset_techniques_and_missing_shaders() {
        let p = "Techniques=Colourfulness@Colourfulness.fx,ZenLC@Zenteon_LocalContrast.fx,B@Colourfulness.fx\nTechniqueSorting=X@Y.fx\n\n[Colourfulness.fx]\nA=1\n";
        assert!(is_preset(p) && !is_preset("[GENERAL]\nA=1\n"));
        assert_eq!(
            techniques(p)[1],
            ("ZenLC".into(), "Zenteon_LocalContrast.fx".into())
        );
        let have: BTreeSet<String> = ["zenteon_localcontrast.fx".to_string()].into();
        assert_eq!(missing_shaders(p, &have), ["Colourfulness.fx"]);
    }

    #[test]
    fn search_paths_and_shaders_on_disk() {
        let ini = r"[GENERAL]
EffectSearchPaths=.\,.\reshade-shaders\Shaders,.\reshade-shaders\Shaders\PD80,.\deep\**,..\outside,C:\abs";
        assert_eq!(
            effect_search_paths(ini),
            [
                (r".\".into(), false),
                (r".\reshade-shaders\Shaders".into(), false),
                (r".\reshade-shaders\Shaders\PD80".into(), false),
                (r".\deep".into(), true),
                (r"..\outside".into(), false),
                (r"C:\abs".into(), false),
            ]
        );
        assert_eq!(effect_search_paths("").len(), 1);
        let t = tempfile::tempdir().expect("t");
        let r = t.path();
        for f in [
            "reshade-shaders/Shaders/A.fx",
            "reshade-shaders/Shaders/PD80/B.fx",
            "reshade-shaders/Shaders/SweetFX/C.fx",
            "deep/x/y/D.fx",
            "deep/x/notes.txt",
        ] {
            let p = r.join(f);
            std::fs::create_dir_all(p.parent().expect("p")).expect("d");
            std::fs::write(p, b"x").expect("w");
        }
        let got = available_shaders(r, ini);
        let want: BTreeSet<String> = ["a.fx", "b.fx", "d.fx"].map(String::from).into();
        assert_eq!(got, want, "SweetFX is not in the search paths");
    }

    #[test]
    fn move_plan_renames_and_sets_the_key() {
        let fs = MemGameFs::new()
            .with_file("dxgi.dll", &reshade_dll())
            .with_file(INI_NAME, b"[INPUT]\nKeyOverlay=36,0,0,0\n");
        let st = Path::new("stage");
        let m = move_to_asi(&fs, "dxgi.dll", st).expect("plan");
        let files = &m.files;
        assert!(m.key_changed);
        assert_eq!(m.plan.ops.len(), 3);
        assert_eq!(
            m.plan.ops[1],
            Op::Remove {
                rel: "dxgi.dll".into()
            }
        );
        assert!(
            matches!(&m.plan.ops[2], Op::Put { rel, expected_replace: true, .. } if rel == INI_NAME)
        );
        assert_eq!(files[0].1, reshade_dll());
        assert_eq!(files[1].1, b"[INPUT]\nKeyOverlay=35,0,0,0\n");

        let other = MemGameFs::new().with_file("dxgi.dll", b"MZ not reshade");
        assert_eq!(
            move_to_asi(&other, "dxgi.dll", st).err(),
            Some(MoveError::NotReShade("dxgi.dll".into()))
        );
        let both = MemGameFs::new()
            .with_file("dxgi.dll", &reshade_dll())
            .with_file(ASI_NAME, &reshade_dll());
        assert_eq!(
            move_to_asi(&both, "dxgi.dll", st).err(),
            Some(MoveError::AsiExists)
        );
        let user_key = MemGameFs::new()
            .with_file("dxgi.dll", &reshade_dll())
            .with_file(INI_NAME, b"[INPUT]\nKeyOverlay=113,0,0,0\n");
        let m = move_to_asi(&user_key, "dxgi.dll", st).expect("plan");
        assert!(!m.key_changed && m.plan.ops.len() == 2);
    }

    #[test]
    fn move_applies_and_reverts_through_the_journal() {
        use crate::db::Db;
        use crate::game::RealGameFs;
        use crate::journal::Journal;
        let t = tempfile::tempdir().expect("t");
        let root = t.path().join("game");
        std::fs::create_dir_all(&root).expect("d");
        std::fs::write(root.join("dxgi.dll"), reshade_dll()).expect("w");
        std::fs::write(
            root.join(INI_NAME),
            b"[INPUT]
KeyOverlay=36,0,0,0
",
        )
        .expect("w");
        let stage = t.path().join("stage");
        let m = move_to_asi(&RealGameFs::new(&root), "dxgi.dll", &stage).expect("plan");
        std::fs::create_dir_all(&stage).expect("d");
        for (p, b) in &m.files {
            std::fs::write(p, b).expect("w");
        }
        let db = Db::open_in_memory().expect("db");
        let j = Journal::new(&db, t.path().join("backups"));
        let tx = j.apply(&root, &m.plan).expect("apply");
        assert!(!root.join("dxgi.dll").exists());
        assert_eq!(
            std::fs::read(root.join(ASI_NAME)).expect("r"),
            reshade_dll()
        );
        assert!(
            std::fs::read_to_string(root.join(INI_NAME))
                .expect("r")
                .contains("KeyOverlay=35")
        );
        j.revert(&tx, false).expect("revert");
        assert!(root.join("dxgi.dll").exists() && !root.join(ASI_NAME).exists());
        assert!(
            std::fs::read_to_string(root.join(INI_NAME))
                .expect("r")
                .contains("KeyOverlay=36")
        );
    }

    #[test]
    fn preset_path_is_read_and_set() {
        let ini = "[GENERAL]\r\nPresetPath=.\\Old.ini\r\nX=1\r\n[INPUT]\r\nPresetPath=no\r\n";
        assert_eq!(preset_path(ini).as_deref(), Some(r".\Old.ini"));
        let new = set_preset_path(ini, r".\New.ini");
        assert_eq!(preset_path(&new).as_deref(), Some(r".\New.ini"));
        assert!(new.contains("[INPUT]\r\nPresetPath=no"));
        assert_eq!(
            set_preset_path("[GENERAL]\nX=1\n", "a.ini"),
            "[GENERAL]\nPresetPath=a.ini\nX=1\n"
        );
        assert_eq!(
            set_preset_path("", "a.ini"),
            "[GENERAL]\nPresetPath=a.ini\n"
        );
        assert_eq!(
            preset_file_name(r"D:\Games\GTA\CHromatix 2.0.ini"),
            "CHromatix 2.0.ini"
        );
        assert_eq!(preset_file_name("x.ini"), "x.ini");
    }
}
