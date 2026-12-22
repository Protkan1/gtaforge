//! Rules about where in the game folder GTAForge may write.
//!
//! Spec §8: never touch original game files. Writes are allowed only:
//! - under `mods/`, `lml/` or `scripts/`, or
//! - as `.asi` / `.dll` / `.ini` files directly in the game root, or
//! - under `plugins/` and `lspdfr/` (RAGE Plugin Hook, LSPDFR: A120), where
//!   an `.exe` is allowed only by its known name, as are RAGE Plugin
//!   Hook's own root files ([`RAGE_ROOT_FILES`]). GTAForge never runs them.
//!
//! Replacing a root file that already exists is allowed only when the caller
//! says it is expected (e.g. `dinput8.dll` for an ASI loader), and protected
//! game files can never be written.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PolicyError {
    #[error("invalid path {0:?}")]
    InvalidPath(String),
    #[error(
        "{0:?} is outside the folders GTAForge may change (mods/, lml/, scripts/, plugins/, lspdfr/, root .asi/.dll/.ini)"
    )]
    OutsideAllowedArea(String),
    #[error("{0:?} is an original game file and is never modified")]
    Protected(String),
    #[error("{0:?} already exists and was not expected to be replaced")]
    UnexpectedOverwrite(String),
}

impl PolicyError {
    pub fn code(&self) -> &'static str {
        match self {
            PolicyError::InvalidPath(_) => "E_POLICY_PATH",
            PolicyError::OutsideAllowedArea(_) => "E_POLICY_AREA",
            PolicyError::Protected(_) => "E_POLICY_PROTECTED",
            PolicyError::UnexpectedOverwrite(_) => "E_POLICY_OVERWRITE",
        }
    }
}

/// A validated, normalised path relative to the game root (`a/b/c`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RelPath(String);

impl RelPath {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn first_component(&self) -> &str {
        self.0.split('/').next().unwrap_or_default()
    }
    pub fn is_root_file(&self) -> bool {
        !self.0.contains('/')
    }
    pub fn file_name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or_default()
    }
}

impl fmt::Display for RelPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

const RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Parse and normalise an untrusted relative path. Rejects absolute paths,
/// drive letters, `..`, alternate data streams, control characters and
/// Windows reserved names.
pub fn rel_path(raw: &str) -> Result<RelPath, PolicyError> {
    let bad = || PolicyError::InvalidPath(raw.to_owned());
    let s = raw.replace('\\', "/");
    if s.is_empty() || s.starts_with('/') || s.contains(':') || s.len() > 400 {
        return Err(bad());
    }
    let mut parts = Vec::new();
    let count = s.split('/').count();
    for (i, part) in s.split('/').enumerate() {
        if part.is_empty() || part == "." || part == ".." {
            return Err(bad());
        }
        if part.ends_with('.') || part.ends_with(' ') {
            return Err(bad());
        }
        if part
            .chars()
            .any(|c| c.is_control() || "<>\"|?*".contains(c))
        {
            return Err(bad());
        }
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        // A129: a file name like `AUX.png` (ELS V2's siren controller
        // images) is an ordinary file on Windows 11; only the bare device
        // name, or one used as a folder, stays refused. Where Windows still
        // maps it to the device, the journal's sha256 check fails and the
        // install is rolled back.
        let file_with_extension = i + 1 == count && part.len() > stem.len() + 1;
        if RESERVED.contains(&stem.as_str()) && !file_with_extension {
            return Err(bad());
        }
        parts.push(part);
    }
    Ok(RelPath(parts.join("/")))
}

/// True when a path [`rel_path`] accepted ends in a device-named file with
/// an extension (`…/AUX.png`, A129). Archive readers that refuse such names
/// themselves are overruled for these only.
pub fn device_named_file(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    RESERVED.contains(&stem.as_str()) && name.len() > stem.len() + 1
}

/// Top-level folders GTAForge may write anything into.
const ALLOWED_DIRS: &[&str] = &["mods", "lml", "scripts"];
/// Folders of the game (and of known tools) that are never a script's data
/// folder (A34).
const NOT_DATA_FOLDERS: &[&str] = &[
    "update",
    "x64",
    "common",
    "mods",
    "lml",
    "scripts",
    "readme",
    "installers",
    "redistributables",
    "plugins",
    "lspdfr",
    "_commonredist",
    "bink",
    "launcher",
];

/// A34: may `name` be a script's data folder in the game folder (e.g.
/// `menyooStuff`)? Only a plain folder name that is not one of the game's
/// own or a known tool's folders. The caller also checks that it comes with
/// an `.asi` of the same archive whose name it starts with.
pub fn data_folder_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == ' ')
        && !NOT_DATA_FOLDERS.contains(&name.to_ascii_lowercase().as_str())
}
/// Extensions GTAForge may place directly in the game root.
const ALLOWED_ROOT_EXT: &[&str] = &["asi", "dll", "ini"];
/// A120: RAGE Plugin Hook's own root files that are not `.asi/.dll/.ini`
/// (its program and two UI images), allowed by name only.
pub const RAGE_ROOT_FILES: &[&str] = &["ragepluginhook.exe", "cursor_32_2.png", "defaultskin.png"];
/// Script Hook V's `args.txt` (turns BattlEye off; owner, 2026-12-22): the
/// only text file allowed in the game root, by name.
pub const SHV_ARGS: &str = "args.txt";
/// A120: folders of RAGE Plugin Hook and LSPDFR.
/// Also ELS's folder: vehicle light settings (VCF) of ELS cars (A127),
/// and ELS V2's, which reads the same files from `ELSV2/vehicles` (A130).
pub const RAGE_DIRS: &[&str] = &["plugins", "lspdfr", "els", "elsv2"];
/// A120: the only `.exe` files allowed below [`RAGE_DIRS`].
const RAGE_DIR_EXES: &[&str] = &["lspdfr/lspdfr configurator.exe"];

/// Original root files that are never written, even if a caller asks.
const PROTECTED_ROOT: &[&str] = &[
    "gta5.exe",
    "gta5_enhanced.exe",
    "playgtav.exe",
    "gtavlauncher.exe",
    "bink2w64.dll",
    "d3dcompiler_46.dll",
    "d3dcsx_46.dll",
    "gfsdk_shadowlib.win64.dll",
    "gfsdk_txaa.win64.dll",
    "gfsdk_txaa_alpharesolve.win64.dll",
    "gpuperfapidx11-x64.dll",
    "nvpmapi.core.win64.dll",
    "steam_api64.dll",
    "eossdk-win64-shipping.dll",
];

/// May GTAForge write to (create, replace or delete) `rel`?
/// `exists`: whether the target currently exists. `expected_replace`: the
/// caller declared this file as one it replaces.
pub fn check_write(rel: &RelPath, exists: bool, expected_replace: bool) -> Result<(), PolicyError> {
    let lower = rel.as_str().to_ascii_lowercase();
    if rel.is_root_file() {
        if PROTECTED_ROOT.contains(&lower.as_str()) {
            return Err(PolicyError::Protected(rel.to_string()));
        }
        let ext = lower.rsplit('.').next().unwrap_or_default();
        let by_name = RAGE_ROOT_FILES.contains(&lower.as_str()) || lower == SHV_ARGS;
        if !by_name && (!lower.contains('.') || !ALLOWED_ROOT_EXT.contains(&ext)) {
            return Err(PolicyError::OutsideAllowedArea(rel.to_string()));
        }
        if exists && !expected_replace {
            return Err(PolicyError::UnexpectedOverwrite(rel.to_string()));
        }
        return Ok(());
    }
    let first = rel.first_component().to_ascii_lowercase();
    if ALLOWED_DIRS.contains(&first.as_str()) {
        return Ok(());
    }
    if RAGE_DIRS.contains(&first.as_str()) {
        if lower.ends_with(".exe") && !RAGE_DIR_EXES.contains(&lower.as_str()) {
            return Err(PolicyError::OutsideAllowedArea(rel.to_string()));
        }
        return Ok(());
    }
    // A91: shader and texture files a ReShade preset brings, below
    // `reshade-shaders/Shaders/` or `reshade-shaders/Textures/`. The
    // user's own files are never replaced without intent.
    if crate::handlers::reshade_preset::shader_target(rel.as_str()).as_deref() == Some(rel.as_str())
    {
        if exists && !expected_replace {
            return Err(PolicyError::UnexpectedOverwrite(rel.to_string()));
        }
        return Ok(());
    }
    Err(PolicyError::OutsideAllowedArea(rel.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(p: &str) -> RelPath {
        rel_path(p).expect(p)
    }

    /// A129: a device name with an extension is a file name; the bare
    /// name, or one used as a folder, is not.
    #[test]
    fn device_names_only_as_file_names_with_an_extension() {
        for p in [
            "ELSV2/controllers/Generic/OFF/AUX.png",
            "scripts/con.ini",
            "a/NUL.txt",
        ] {
            assert!(rel_path(p).is_ok(), "{p}");
        }
        for p in ["AUX", "scripts/nul", "aux/a.png", "con.d/a.png", "a/COM1."] {
            assert!(rel_path(p).is_err(), "{p}");
        }
    }

    #[test]
    fn preset_shaders_may_go_below_reshade_shaders_only() {
        let ok_paths = [
            "reshade-shaders/Shaders/NVE_Bloom.fx",
            "reshade-shaders/Shaders/NVE/NVE.fxh",
            "reshade-shaders/Textures/NVE_PhotoMode/Frames/a.png",
        ];
        for p in ok_paths {
            assert!(check_write(&ok(p), false, false).is_ok(), "{p}");
            assert!(
                check_write(&ok(p), true, false).is_err(),
                "{p}: never replaced unasked"
            );
        }
        for p in [
            "reshade-shaders/Shaders/evil.dll",
            "reshade-shaders/other/a.fx",
            "reshade-shaders/a.fx",
            "nve-shaders/a.fx",
        ] {
            assert!(check_write(&ok(p), false, false).is_err(), "{p}");
        }
    }

    #[test]
    fn rage_plugin_hook_and_lspdfr_places() {
        for p in [
            "plugins/LSPD First Response.dll",
            "plugins/LSPDFR/CountyCalls.dll",
            "lspdfr/audio/scanner/CC/FOUR.wav",
            "lspdfr/LSPDFR Configurator.exe",
            "RAGEPluginHook.exe",
            "DefaultSkin.png",
        ] {
            assert!(check_write(&ok(p), false, false).is_ok(), "{p}");
        }
        assert!(check_write(&ok("RAGEPluginHook.exe"), true, false).is_err());
        for p in ["plugins/evil.exe", "lspdfr/x.exe", "Other.exe", "other.png"] {
            assert!(check_write(&ok(p), false, true).is_err(), "{p}");
        }
    }

    #[test]
    fn args_txt_is_the_only_root_text_file() {
        assert!(check_write(&ok("args.txt"), false, false).is_ok());
        assert!(check_write(&ok("args.txt"), true, false).is_err());
        for p in ["commandline.txt", "args.txt.txt", "x64/args.txt"] {
            assert!(check_write(&ok(p), false, true).is_err(), "{p}");
        }
    }

    #[test]
    fn normalises_separators() {
        assert_eq!(
            ok(r"mods\update\update.rpf").as_str(),
            "mods/update/update.rpf"
        );
    }

    #[test]
    fn rejects_traversal_absolute_and_odd_paths() {
        for bad in [
            "",
            "/abs",
            r"\abs",
            r"C:\x",
            "a/../b",
            "..",
            "./a",
            "a//b",
            "mods/x.asi:stream",
            "a/b.",
            "a/b ",
            "con",
            "mods/NUL",
            "a\u{0}b",
            "a/b?",
        ] {
            assert!(rel_path(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn mods_lml_scripts_are_writable() {
        for p in [
            "mods/update/update.rpf",
            "lml/car/install.xml",
            "scripts/x.dll",
            "MODS/x",
        ] {
            assert!(check_write(&ok(p), true, false).is_ok(), "{p}");
        }
    }

    #[test]
    fn root_plugins_allowed_but_existing_ones_need_consent() {
        assert!(check_write(&ok("HeapAdjuster.asi"), false, false).is_ok());
        assert!(check_write(&ok("dinput8.dll"), false, false).is_ok());
        assert_eq!(
            check_write(&ok("dinput8.dll"), true, false).map_err(|e| e.code()),
            Err("E_POLICY_OVERWRITE")
        );
        assert!(check_write(&ok("dinput8.dll"), true, true).is_ok());
    }

    #[test]
    fn original_files_and_other_areas_are_refused() {
        for p in ["GTA5.exe", "bink2w64.dll", "steam_api64.dll"] {
            assert_eq!(
                check_write(&ok(p), true, true).map_err(|e| e.code()),
                Err("E_POLICY_PROTECTED"),
                "{p}"
            );
        }
        for p in [
            "update/update.rpf",
            "x64a.rpf",
            "common.rpf",
            "readme.txt",
            "x64/audio/sfx/a.rpf",
            "noext",
        ] {
            assert_eq!(
                check_write(&ok(p), false, true).map_err(|e| e.code()),
                Err("E_POLICY_AREA"),
                "{p}"
            );
        }
    }
}
