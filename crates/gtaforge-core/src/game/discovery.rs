//! Finds GTA V installs: Steam, Epic, Rockstar Launcher, or a folder the user
//! picks. See docs/game-detection.md.

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::GameError;
use super::edition::{ENHANCED, GameEdition, LEGACY, detect_edition};
use super::fs::{GameFs, RealGameFs};
use super::registry::{Hive, Registry};
use super::vdf;
use super::version::{FileVersion, VersionReader};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallSource {
    Steam,
    Epic,
    Rockstar,
    /// Found on a disk; no launcher record names it.
    Disk,
    Manual,
}

/// A verified game folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInstall {
    pub root: PathBuf,
    pub edition: GameEdition,
    pub sources: Vec<InstallSource>,
    pub exe_version: Option<FileVersion>,
    /// Game build (e.g. 3889), if the exe version could be read.
    pub build: Option<u32>,
}

impl GameInstall {
    /// Fails for anything that is not Legacy.
    pub fn require_legacy(&self) -> Result<(), GameError> {
        match self.edition {
            GameEdition::Legacy => Ok(()),
            GameEdition::Enhanced => Err(GameError::NotLegacy),
        }
    }
}

/// Check a folder and describe the game in it.
pub fn inspect(
    root: &Path,
    versions: &dyn VersionReader,
    source: InstallSource,
) -> Result<GameInstall, GameError> {
    let fs = RealGameFs::new(root);
    let edition =
        detect_edition(&fs).ok_or_else(|| GameError::NotFound(root.display().to_string()))?;
    let exe = fs.abs(edition.layout().exe);
    let exe_version = versions.file_version(&exe).map_err(GameError::Version)?;
    Ok(GameInstall {
        root: root.to_path_buf(),
        edition,
        sources: vec![source],
        build: exe_version.map(|v| v.game_build()),
        exe_version,
    })
}

pub(super) fn path_key(p: &Path) -> String {
    p.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

/// Untrusted launcher files are read only up to this size.
const MAX_LAUNCHER_FILE: u64 = 4 * 1024 * 1024;

fn read_small(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_LAUNCHER_FILE {
        return None;
    }
    decode(&std::fs::read(path).ok()?)
}

/// Launchers write UTF-8, with or without a byte order mark, or UTF-16.
fn decode(bytes: &[u8]) -> Option<String> {
    let wide = |b: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| read(*c)).collect();
        String::from_utf16(&units).ok()
    };
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => String::from_utf8(bytes.to_vec()).ok(),
    }
}

/// Steam's library folders. They may lie on several disks, so what is in
/// them is read separately ([`steam_library`]).
pub(super) fn steam_libraries(reg: &dyn Registry) -> Vec<PathBuf> {
    let roots = [
        reg.read_string(Hive::CurrentUser, r"Software\Valve\Steam", "SteamPath"),
        reg.read_string(
            Hive::LocalMachine,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
    ];
    let mut libraries: Vec<PathBuf> = Vec::new();
    for root in roots.into_iter().flatten().map(PathBuf::from) {
        if let Some(text) = read_small(&root.join("steamapps").join("libraryfolders.vdf"))
            && let Ok(doc) = vdf::parse(&text)
        {
            libraries.extend(vdf::library_paths(&doc).into_iter().map(PathBuf::from));
        }
        libraries.push(root);
    }
    libraries
}

/// The game folders one Steam library names.
pub(super) fn steam_library(lib: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for app_id in [LEGACY.steam_app_id, ENHANCED.steam_app_id] {
        let manifest = lib
            .join("steamapps")
            .join(format!("appmanifest_{app_id}.acf"));
        let Some(text) = read_small(&manifest) else {
            continue;
        };
        let Ok(doc) = vdf::parse(&text) else { continue };
        let Some(dir) = doc
            .get("AppState")
            .and_then(|s| s.get("installdir"))
            .and_then(vdf::Node::as_str)
        else {
            continue;
        };
        // `installdir` is a folder name; reject anything that could escape
        // `steamapps/common`.
        if dir.is_empty() || dir.contains(['/', '\\', ':']) || dir == ".." {
            continue;
        }
        out.push(lib.join("steamapps").join("common").join(dir));
    }
    out
}

/// A folder a launcher names. `named` is true when the record itself says it
/// is GTA V; otherwise only the exe in the folder can tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Record {
    pub path: PathBuf,
    pub source: InstallSource,
    pub named: bool,
}

/// Every install folder the Epic launcher knows: one `.item` per game, and
/// the list in `LauncherInstalled.dat`.
pub(super) fn epic_records(program_data: &Path) -> Vec<Record> {
    let epic = program_data.join("Epic");
    let manifests = epic
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Manifests");
    let mut out = Vec::new();
    let mut add = |v: &serde_json::Value| {
        let field = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or_default();
        let location = field("InstallLocation");
        if !location.is_empty() {
            let exe = field("LaunchExecutable").to_ascii_lowercase();
            out.push(Record {
                path: PathBuf::from(location.replace('/', "\\")),
                source: InstallSource::Epic,
                named: field("DisplayName").contains("Grand Theft Auto V")
                    || ["gta5.exe", "playgtav.exe", "gta5_enhanced.exe"]
                        .iter()
                        .any(|e| exe.ends_with(e)),
            });
        }
    };
    let json = |p: &Path| serde_json::from_str::<serde_json::Value>(&read_small(p)?).ok();
    for entry in std::fs::read_dir(&manifests)
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("item"))
            && let Some(v) = json(&path)
        {
            add(&v);
        }
    }
    let list = epic
        .join("UnrealEngineLauncher")
        .join("LauncherInstalled.dat");
    if let Some(v) = json(&list) {
        for e in v
            .get("InstallationList")
            .and_then(|l| l.as_array())
            .into_iter()
            .flatten()
        {
            add(e);
        }
    }
    out
}

/// The folders under Rockstar's own keys. The value's name depends on the
/// store (`InstallFolder`, `InstallFolderSteam` seen), so every value that
/// starts with `InstallFolder` counts; the exe decides in the end.
pub(super) fn rockstar_records(reg: &dyn Registry) -> Vec<Record> {
    [
        r"SOFTWARE\WOW6432Node\Rockstar Games\Grand Theft Auto V",
        r"SOFTWARE\WOW6432Node\Rockstar Games\GTA V Enhanced",
        r"SOFTWARE\WOW6432Node\Rockstar Games\GTAV Enhanced",
    ]
    .into_iter()
    .flat_map(|key| reg.strings(Hive::LocalMachine, key))
    .filter_map(|(name, data)| {
        let store = name.to_ascii_lowercase();
        let store = store.strip_prefix("installfolder")?;
        Some(Record {
            path: PathBuf::from(data.trim_end_matches(['\\', '/'])),
            source: match store {
                "steam" => InstallSource::Steam,
                "epic" => InstallSource::Epic,
                _ => InstallSource::Rockstar,
            },
            named: true,
        })
    })
    .filter(|r| !r.path.as_os_str().is_empty())
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::version::FakeVersionReader;

    fn make_game(dir: &Path, exe: &str) {
        std::fs::create_dir_all(dir).expect("mkdir");
        std::fs::write(dir.join(exe), b"MZ").expect("write exe");
    }

    fn versions() -> FakeVersionReader {
        FakeVersionReader::default()
            .with("GTA5.exe", FileVersion::new(1, 0, 3889, 0))
            .with("GTA5_Enhanced.exe", FileVersion::new(1, 0, 1158, 13))
    }

    #[test]
    fn enhanced_is_found_but_not_legacy() {
        let tmp = tempfile::tempdir().expect("tmp");
        make_game(tmp.path(), "GTA5_Enhanced.exe");
        let g = inspect(tmp.path(), &versions(), InstallSource::Manual).expect("inspect");
        assert_eq!(g.edition, GameEdition::Enhanced);
        assert!(matches!(g.require_legacy(), Err(GameError::NotLegacy)));
    }

    #[test]
    fn manual_folder_without_exe_is_rejected() {
        let tmp = tempfile::tempdir().expect("tmp");
        let e = inspect(tmp.path(), &versions(), InstallSource::Manual).expect_err("no exe");
        assert_eq!(e.code(), "E_GAME_NOT_FOUND");
    }

    #[test]
    fn launcher_files_are_read_in_every_encoding() {
        let text = "{\"a\":\"ü\"}";
        let mut le = vec![0xFF, 0xFE];
        let mut be = vec![0xFE, 0xFF];
        for u in text.encode_utf16() {
            le.extend(u.to_le_bytes());
            be.extend(u.to_be_bytes());
        }
        let bom = [&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat();
        for b in [text.as_bytes().to_vec(), bom, le, be] {
            assert_eq!(decode(&b).as_deref(), Some(text));
        }
        assert_eq!(decode(&[0xC3, 0x28]), None);
    }
}
