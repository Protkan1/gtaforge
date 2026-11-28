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

/// Machine-specific inputs for discovery (fakeable in tests).
pub struct DiscoveryEnv<'a> {
    pub registry: &'a dyn Registry,
    pub versions: &'a dyn VersionReader,
    /// `%ProgramData%`, where the Epic launcher keeps its manifests.
    pub program_data: Option<PathBuf>,
}

impl std::fmt::Debug for DiscoveryEnv<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiscoveryEnv")
            .field("program_data", &self.program_data)
            .finish_non_exhaustive()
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

/// Find every install the launchers know about. Each result is a verified game
/// folder (Legacy or Enhanced); duplicates found by several sources are merged.
pub fn discover(env: &DiscoveryEnv<'_>) -> Vec<GameInstall> {
    let mut candidates: Vec<(PathBuf, InstallSource)> = Vec::new();
    candidates.extend(
        steam_candidates(env.registry)
            .into_iter()
            .map(|p| (p, InstallSource::Steam)),
    );
    if let Some(pd) = &env.program_data {
        candidates.extend(
            epic_candidates(pd)
                .into_iter()
                .map(|p| (p, InstallSource::Epic)),
        );
    }
    candidates.extend(
        rockstar_candidates(env.registry)
            .into_iter()
            .map(|p| (p, InstallSource::Rockstar)),
    );

    let mut found: Vec<GameInstall> = Vec::new();
    for (root, source) in candidates {
        let key = path_key(&root);
        if let Some(existing) = found.iter_mut().find(|g| path_key(&g.root) == key) {
            if !existing.sources.contains(&source) {
                existing.sources.push(source);
            }
            continue;
        }
        match inspect(&root, env.versions, source) {
            Ok(g) => found.push(g),
            Err(e) => tracing::debug!(root = %root.display(), error = %e, "candidate rejected"),
        }
    }
    found
}

fn path_key(p: &Path) -> String {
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
    std::fs::read_to_string(path).ok()
}

fn steam_candidates(reg: &dyn Registry) -> Vec<PathBuf> {
    let steam_roots: Vec<String> = [
        reg.read_string(Hive::CurrentUser, r"Software\Valve\Steam", "SteamPath"),
        reg.read_string(
            Hive::LocalMachine,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
    ]
    .into_iter()
    .flatten()
    .collect();

    let mut libraries: Vec<PathBuf> = Vec::new();
    for root in &steam_roots {
        let root = PathBuf::from(root);
        libraries.push(root.clone());
        if let Some(text) = read_small(&root.join("steamapps").join("libraryfolders.vdf"))
            && let Ok(doc) = vdf::parse(&text)
        {
            libraries.extend(vdf::library_paths(&doc).into_iter().map(PathBuf::from));
        }
    }

    let mut out = Vec::new();
    for lib in libraries {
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
    }
    out
}

fn epic_candidates(program_data: &Path) -> Vec<PathBuf> {
    let dir = program_data
        .join("Epic")
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Manifests");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("item"))
        {
            continue;
        }
        let Some(text) = read_small(&path) else {
            continue;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let field = |k: &str| json.get(k).and_then(|v| v.as_str()).unwrap_or_default();
        let exe = field("LaunchExecutable").to_ascii_lowercase();
        let is_gta = field("DisplayName").contains("Grand Theft Auto V")
            || ["gta5.exe", "playgtav.exe", "gta5_enhanced.exe"]
                .iter()
                .any(|e| exe.ends_with(e));
        let location = field("InstallLocation");
        if is_gta && !location.is_empty() {
            out.push(PathBuf::from(location));
        }
    }
    out
}

fn rockstar_candidates(reg: &dyn Registry) -> Vec<PathBuf> {
    [
        r"SOFTWARE\WOW6432Node\Rockstar Games\Grand Theft Auto V",
        r"SOFTWARE\WOW6432Node\Rockstar Games\GTAV Enhanced",
    ]
    .into_iter()
    .filter_map(|key| reg.read_string(Hive::LocalMachine, key, "InstallFolder"))
    .map(PathBuf::from)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::registry::FakeRegistry;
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

    fn s(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn finds_steam_install_in_secondary_library() {
        let tmp = tempfile::tempdir().expect("tmp");
        let steam = tmp.path().join("Steam");
        let lib = tmp.path().join("Lib2");
        std::fs::create_dir_all(steam.join("steamapps")).expect("mkdir");
        std::fs::create_dir_all(lib.join("steamapps")).expect("mkdir");
        std::fs::write(
            steam.join("steamapps").join("libraryfolders.vdf"),
            format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"{}\" }} }}",
                s(&steam).replace('\\', "\\\\"),
                s(&lib).replace('\\', "\\\\")
            ),
        )
        .expect("vdf");
        std::fs::write(
            lib.join("steamapps").join("appmanifest_271590.acf"),
            "\"AppState\" { \"appid\" \"271590\" \"installdir\" \"Grand Theft Auto V\" }",
        )
        .expect("acf");
        let game = lib
            .join("steamapps")
            .join("common")
            .join("Grand Theft Auto V");
        make_game(&game, "GTA5.exe");

        let reg = FakeRegistry::default().with(
            Hive::CurrentUser,
            r"Software\Valve\Steam",
            "SteamPath",
            &s(&steam),
        );
        let v = versions();
        let found = discover(&DiscoveryEnv {
            registry: &reg,
            versions: &v,
            program_data: None,
        });
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].root, game);
        assert_eq!(found[0].edition, GameEdition::Legacy);
        assert_eq!(found[0].build, Some(3889));
        assert_eq!(found[0].sources, vec![InstallSource::Steam]);
    }

    #[test]
    fn steam_installdir_cannot_escape_common() {
        let tmp = tempfile::tempdir().expect("tmp");
        let steam = tmp.path().join("Steam");
        std::fs::create_dir_all(steam.join("steamapps")).expect("mkdir");
        std::fs::write(
            steam.join("steamapps").join("appmanifest_271590.acf"),
            "\"AppState\" { \"installdir\" \"..\\\\..\\\\Evil\" }",
        )
        .expect("acf");
        make_game(&tmp.path().join("Evil"), "GTA5.exe");
        let reg = FakeRegistry::default().with(
            Hive::CurrentUser,
            r"Software\Valve\Steam",
            "SteamPath",
            &s(&steam),
        );
        let v = versions();
        assert!(
            discover(&DiscoveryEnv {
                registry: &reg,
                versions: &v,
                program_data: None
            })
            .is_empty()
        );
    }

    #[test]
    fn finds_epic_install_and_merges_duplicate_rockstar_entry() {
        let tmp = tempfile::tempdir().expect("tmp");
        let game = tmp.path().join("Epic Games").join("GTAV");
        make_game(&game, "GTA5.exe");
        let manifests = tmp
            .path()
            .join("Epic")
            .join("EpicGamesLauncher")
            .join("Data")
            .join("Manifests");
        std::fs::create_dir_all(&manifests).expect("mkdir");
        std::fs::write(
            manifests.join("abc.item"),
            serde_json::json!({
                "DisplayName": "Grand Theft Auto V",
                "InstallLocation": s(&game),
                "LaunchExecutable": "PlayGTAV.exe"
            })
            .to_string(),
        )
        .expect("item");
        std::fs::write(
            manifests.join("other.item"),
            r#"{"DisplayName":"Fortnite","InstallLocation":"C:\\x"}"#,
        )
        .expect("item");
        std::fs::write(manifests.join("broken.item"), "{not json").expect("item");

        let reg = FakeRegistry::default().with(
            Hive::LocalMachine,
            r"SOFTWARE\WOW6432Node\Rockstar Games\Grand Theft Auto V",
            "InstallFolder",
            &format!("{}\\", s(&game)),
        );
        let v = versions();
        let found = discover(&DiscoveryEnv {
            registry: &reg,
            versions: &v,
            program_data: Some(tmp.path().to_path_buf()),
        });
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(
            found[0].sources,
            vec![InstallSource::Epic, InstallSource::Rockstar]
        );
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
    fn missing_registry_and_folders_find_nothing() {
        let reg = FakeRegistry::default();
        let v = versions();
        let found = discover(&DiscoveryEnv {
            registry: &reg,
            versions: &v,
            program_data: Some(PathBuf::from(r"Z:\does\not\exist")),
        });
        assert!(found.is_empty());
    }
}
