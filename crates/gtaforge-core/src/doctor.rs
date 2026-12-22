//! Doctor: checks the environment before anything is installed.
//!
//! Each check returns a severity, an i18n code with parameters, and an
//! optional fix the UI can offer. Probes for processes and disks are traits,
//! so tests do not depend on the machine.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

use crate::db::{Db, DbError, keys};
use crate::deps::{DepState, DepStatus};
use crate::game::{GameEdition, GameFs, GameInstall};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    Ok,
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Fix {
    CloseGame,
    OpenDependencies,
    PrepareModsFolder,
    AcknowledgeBuildChange,
    /// Delete empty left-over GTAForge folders (journal).
    CleanEmptyFolders,
    /// Remove GTAForge folders with files that no installed mod owns (journal, undoable).
    RemoveOrphanFolders,
    /// Choose another folder (disk) for the backups.
    ChangeBackupLocation,
    /// Move the mod store (A46).
    ChangeStoreLocation,
    /// Rename ReShade's proxy DLL to `ReShade.asi` (journal, undoable; A72).
    MoveReShadeToAsi,
    /// Take the Enhanced edition's ASI loader out of the Legacy folder
    /// (journal; it stays with the backups).
    PutEnhancedLoaderAside,
    /// Put it back.
    RestoreEnhancedLoader,
    /// Open Microsoft's download page ([`VC_REDIST_PAGE`]).
    OpenVcRedistPage,
    /// Open Microsoft's download page ([`DOTNET_48_PAGE`]).
    OpenDotnetPage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    /// Stable id; also the i18n key: `doctor.check.<id>.<code>`.
    pub id: &'static str,
    pub code: &'static str,
    pub severity: Severity,
    pub params: BTreeMap<&'static str, String>,
    pub fix: Option<Fix>,
}

fn check(id: &'static str, code: &'static str, severity: Severity) -> Check {
    Check {
        id,
        code,
        severity,
        params: BTreeMap::new(),
        fix: None,
    }
}

impl Check {
    #[must_use]
    fn param(mut self, k: &'static str, v: impl ToString) -> Self {
        self.params.insert(k, v.to_string());
        self
    }
    #[must_use]
    fn fix(mut self, f: Fix) -> Self {
        self.fix = Some(f);
        self
    }
}

/// Lists running processes.
pub trait ProcessProbe {
    /// The names (case-insensitive) from `names` that are currently running.
    fn running(&self, names: &[&str]) -> Vec<String>;
}

/// Free space on the volume that holds a path.
pub trait DiskProbe {
    fn free_bytes(&self, path: &Path) -> Option<u64>;
}

/// Real probes, using `sysinfo`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemProbes;

impl ProcessProbe for SystemProbes {
    fn running(&self, names: &[&str]) -> Vec<String> {
        let mut sys = sysinfo::System::new();
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        let mut out: Vec<String> = sys
            .processes()
            .values()
            .map(|p| p.name().to_string_lossy().into_owned())
            .filter(|n| names.iter().any(|w| w.eq_ignore_ascii_case(n)))
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

impl DiskProbe for SystemProbes {
    fn free_bytes(&self, path: &Path) -> Option<u64> {
        let disks = sysinfo::Disks::new_with_refreshed_list();
        let path = path.to_string_lossy().to_ascii_lowercase();
        disks
            .list()
            .iter()
            .filter(|d| path.starts_with(&d.mount_point().to_string_lossy().to_ascii_lowercase()))
            .max_by_key(|d| d.mount_point().as_os_str().len())
            .map(sysinfo::Disk::available_space)
    }
}

/// Processes that mean the game (or its launcher) is running.
pub const GAME_PROCESSES: &[&str] = &[
    "GTA5.exe",
    "GTA5_Enhanced.exe",
    "PlayGTAV.exe",
    "GTAVLauncher.exe",
    "RAGEPluginHook.exe",
];

const GB: u64 = 1024 * 1024 * 1024;
pub const DISK_ERROR_BELOW: u64 = 2 * GB;
pub const DISK_WARN_BELOW: u64 = 10 * GB;

/// Record the game build and report whether it changed since the last run.
/// The change stays flagged until [`acknowledge_build_change`] is called.
pub fn track_build(db: &Db, build: u32) -> Result<Option<(u32, u32)>, DbError> {
    let last = db
        .get_meta(keys::LAST_SEEN_BUILD)?
        .and_then(|s| s.parse::<u32>().ok());
    if let Some(old) = last
        && old != build
    {
        db.set_meta(keys::BUILD_CHANGED_FROM, &old.to_string())?;
    }
    db.set_meta(keys::LAST_SEEN_BUILD, &build.to_string())?;
    let from = db
        .get_meta(keys::BUILD_CHANGED_FROM)?
        .and_then(|s| s.parse::<u32>().ok());
    Ok(from.filter(|f| *f != build).map(|f| (f, build)))
}

pub fn acknowledge_build_change(db: &Db) -> Result<(), DbError> {
    db.delete_meta(keys::BUILD_CHANGED_FROM)
}

#[derive(Debug)]
pub struct DoctorInput<'a> {
    pub game: &'a GameInstall,
    pub fs: &'a dyn GameFs,
    pub deps: &'a [DepStatus],
    pub build_change: Option<(u32, u32)>,
    /// GTAForge folders in `lml/` that no installed mod owns.
    pub orphans: &'a [crate::mod_install::OrphanFolder],
    /// Limit advisor for the installed add-ons.
    pub limits: Option<&'a crate::limits::Advice>,
    /// GTAForge's own gameconfig, if installed.
    pub gameconfig: Option<&'a crate::gameconfig::Installed>,
    /// GTAForge manages the gameconfig (Settings → Advanced, A32).
    pub limits_managed: bool,
    /// The pinned community gameconfig is available to build GTAForge's from.
    pub gameconfig_source: bool,
    /// Installed mods that look risky on this game build (M3.5).
    pub risky_mods: usize,
    /// Disabled mods and the size of their stored copies (M3.5).
    pub disabled_mods: (usize, u64),
    /// Installed whole data files, "file (mod)" (M5b, A63): listed after a
    /// game update, since they may be made for the old build.
    pub data_files: &'a [String],
    /// GTAForge moves ReShade by itself (A75); the button is shown only
    /// when this is off.
    pub reshade_auto: bool,
}

impl std::fmt::Debug for dyn GameFs + '_ {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GameFs({})", self.root().display())
    }
}

/// Microsoft's "Latest supported Visual C++ Redistributable downloads".
pub const VC_REDIST_PAGE: &str =
    "https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist";
/// Microsoft's .NET Framework 4.8 download page.
pub const DOTNET_48_PAGE: &str =
    "https://dotnet.microsoft.com/en-us/download/dotnet-framework/net48";
/// Smallest `Release` value of .NET Framework 4.8 (Microsoft docs).
const DOTNET_48_RELEASE: u32 = 528_040;

/// What script mods need from Windows and next to each other
/// (release-blockers 36). Registry keys: `docs/dependencies.md`.
pub fn runtime_checks(fs: &dyn GameFs, reg: &dyn crate::game::Registry) -> Vec<Check> {
    use crate::game::Hive::LocalMachine;
    // Microsoft documents the first key; 64-bit installs write both.
    let vc = [
        r"SOFTWARE\WOW6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\x64",
        r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64",
    ]
    .iter()
    .find_map(|k| reg.read_string(LocalMachine, k, "Version"));
    let dotnet = reg
        .read_u32(
            LocalMachine,
            r"SOFTWARE\Microsoft\NET Framework Setup\NDP\v4\Full",
            "Release",
        )
        .is_some_and(|r| r >= DOTNET_48_RELEASE);
    let mut out = vec![
        match vc {
            Some(v) => check("vcRedist", "ok", Severity::Ok)
                .param("version", v.trim_start_matches(['v', 'V'])),
            None => check("vcRedist", "missing", Severity::Warning).fix(Fix::OpenVcRedistPage),
        },
        if dotnet {
            check("dotnet48", "ok", Severity::Ok)
        } else {
            check("dotnet48", "missing", Severity::Warning).fix(Fix::OpenDotnetPage)
        },
    ];
    // SHVDN's loader needs ScriptHookV.dll: without it Windows reports error
    // 126 for the loader, which looks like a missing Visual C++ (field test).
    let shvdn = ["ScriptHookVDotNet.asi", "ScriptHookVDotNet-Loader.asi"]
        .into_iter()
        .find(|f| fs.is_file(f));
    if let Some(file) = shvdn
        && !fs.is_file("ScriptHookV.dll")
    {
        out.push(
            check("scriptHookV", "missingForShvdn", Severity::Error)
                .param("file", file)
                .fix(Fix::OpenDependencies),
        );
    }
    out
}

/// Run all checks. Order = display order.
pub fn run(input: &DoctorInput<'_>, procs: &dyn ProcessProbe, disks: &dyn DiskProbe) -> Vec<Check> {
    let mut out = Vec::new();
    let g = input.game;

    out.push(match (g.edition, g.build) {
        (GameEdition::Enhanced, _) => check("game", "enhanced", Severity::Error),
        (GameEdition::Legacy, Some(b)) => check("game", "legacy", Severity::Ok).param("build", b),
        (GameEdition::Legacy, None) => check("game", "noBuild", Severity::Warning),
    });

    if let Some((from, to)) = input.build_change {
        out.push(
            check("buildChange", "changed", Severity::Warning)
                .param("from", from)
                .param("to", to)
                .fix(Fix::AcknowledgeBuildChange),
        );
    }

    let running = procs.running(GAME_PROCESSES);
    out.push(if running.is_empty() {
        check("gameRunning", "no", Severity::Ok)
    } else {
        check("gameRunning", "yes", Severity::Error)
            .param("processes", running.join(", "))
            .fix(Fix::CloseGame)
    });

    out.push(match disks.free_bytes(&g.root) {
        Some(free) if free < DISK_ERROR_BELOW => {
            check("disk", "low", Severity::Error).param("freeGb", free / GB)
        }
        Some(free) if free < DISK_WARN_BELOW => {
            check("disk", "tight", Severity::Warning).param("freeGb", free / GB)
        }
        Some(free) => check("disk", "ok", Severity::Ok).param("freeGb", free / GB),
        None => check("disk", "unknown", Severity::Info),
    });

    let missing_required = input
        .deps
        .iter()
        .filter(|d| {
            d.requirement == crate::deps::Requirement::Required
                && matches!(d.state, DepState::Missing | DepState::Incompatible)
        })
        .map(|d| d.name.clone())
        .collect::<Vec<_>>();
    out.push(if missing_required.is_empty() {
        check("dependencies", "ok", Severity::Ok)
    } else {
        check("dependencies", "missing", Severity::Error)
            .param("names", missing_required.join(", "))
            .fix(Fix::OpenDependencies)
    });

    let with_files: Vec<&str> = input
        .orphans
        .iter()
        .filter(|o| !o.empty)
        .map(|o| o.folder.as_str())
        .collect();
    let empty: Vec<&str> = input
        .orphans
        .iter()
        .filter(|o| o.empty)
        .map(|o| o.folder.as_str())
        .collect();
    out.push(if with_files.is_empty() {
        check("gtaforgeFolders", "ok", Severity::Ok)
    } else {
        check("gtaforgeFolders", "orphans", Severity::Warning)
            .param("folders", with_files.join(", "))
            .fix(Fix::RemoveOrphanFolders)
    });
    if !empty.is_empty() {
        out.push(
            check("gtaforgeLeftovers", "emptyLeftovers", Severity::Info)
                .param("folders", empty.join(", "))
                .fix(Fix::CleanEmptyFolders),
        );
    }

    if let Some(a) = input.limits {
        use crate::limits::{ArchiveStatus, HandlingStatus};
        let can_manage = input.limits_managed
            && a.handling_status != HandlingStatus::UnknownBuild
            && (input.gameconfig.is_some() || input.gameconfig_source);
        if can_manage {
            // One plain line; the details are in its tooltip (owner, A32).
            let disabled: Vec<String> = input
                .gameconfig
                .map(|g| {
                    g.disabled
                        .iter()
                        .map(|d| d.name.clone().unwrap_or_else(|| d.folder.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let value = input
                .gameconfig
                .map(|g| g.chandlingobject)
                .or(a.chandlingobject);
            out.push(
                check(
                    "limits",
                    if input.gameconfig.is_some() {
                        "managed"
                    } else {
                        "managedPending"
                    },
                    Severity::Info,
                )
                .param("value", value.map_or("—".into(), |v| v.to_string()))
                .param("items", a.handling_installed)
                .param("disabled", disabled.join(", ")),
            );
        } else {
            let c = match a.handling_status {
                HandlingStatus::Ok => check("limits", "ok", Severity::Ok),
                HandlingStatus::RaiseAdvised => check("limits", "advised", Severity::Info),
                HandlingStatus::RaiseNeeded => check("limits", "needed", Severity::Warning),
                HandlingStatus::NoGameconfig => {
                    check("limits", "noGameconfig", Severity::Warning).fix(Fix::OpenDependencies)
                }
                HandlingStatus::UnknownBuild => check("limits", "unknownBuild", Severity::Info),
            };
            out.push(
                c.param(
                    "current",
                    a.chandlingobject.map_or("—".into(), |v| v.to_string()),
                )
                .param(
                    "needed",
                    a.chandlingobject_needed
                        .map_or("—".into(), |v| v.to_string()),
                )
                .param("items", a.handling_installed),
            );
        }
        let arch = |code| {
            check("archives", code, Severity::Warning)
                .param("estimate", a.archives_estimate.unwrap_or(0))
                .param("limit", a.archive_limit.unwrap_or(0))
        };
        match a.archive_status {
            ArchiveStatus::Near => out.push(arch("near")),
            ArchiveStatus::Over => out.push(arch("over")),
            ArchiveStatus::Ok | ArchiveStatus::Unknown => {}
        }
    }

    if input.risky_mods > 0 {
        let c = check("modRisks", "risky", Severity::Warning).param("count", input.risky_mods);
        out.push(match input.build_change {
            Some((from, to)) => c.param("from", from).param("to", to),
            None => c,
        });
    }
    if let Some((from, to)) = input.build_change
        && !input.data_files.is_empty()
    {
        out.push(
            check("dataFiles", "afterUpdate", Severity::Warning)
                .param("count", input.data_files.len())
                .param("files", input.data_files.join(", "))
                .param("from", from)
                .param("to", to),
        );
    }
    if input.disabled_mods.0 > 0 {
        out.push(
            check("disabledMods", "stored", Severity::Info)
                .param("count", input.disabled_mods.0)
                .param("size", human_bytes(input.disabled_mods.1)),
        );
    }

    if g.edition == GameEdition::Legacy {
        let found = enhanced_asi_loaders(input.fs);
        if !found.is_empty() {
            out.push(
                check("enhancedAsiLoader", "found", Severity::Warning)
                    .param("files", found.join(", "))
                    .fix(Fix::PutEnhancedLoaderAside),
            );
        }
    }

    if g.edition == GameEdition::Legacy {
        let rs = crate::reshade::state(input.fs);
        if !rs.proxies.is_empty() {
            let c = check("reshade", "proxyIgnored", Severity::Warning)
                .param("files", rs.proxies.join(", "));
            // One-click move only when it can be done and is not automatic
            // (A72, A75).
            out.push(if crate::reshade::can_move(&rs) && !input.reshade_auto {
                c.fix(Fix::MoveReShadeToAsi)
            } else {
                c
            });
        }
        if rs.installed() && !rs.loader {
            out.push(check("reshade", "noAsiLoader", Severity::Warning).fix(Fix::OpenDependencies));
        }
    }

    if SHOW_OPENIV_BACKEND {
        out.push(openiv_backend_check(input, g));
    }

    out
}

/// Proxy-DLL names an ASI loader uses in the game root.
const ASI_LOADER_NAMES: [&str; 6] = [
    "xinput1_4.dll",
    "dinput8.dll",
    "version.dll",
    "winmm.dll",
    "dsound.dll",
    "xinput1_3.dll",
];

/// Root DLLs that are the ASI loader for the **Enhanced** edition (its
/// version resource says "GTA V ENHANCED Asi loader", seen on the test
/// machine, A71). Legacy does not need it; it runs next to the Legacy
/// loader `dinput8.dll`.
pub fn enhanced_asi_loaders(fs: &dyn GameFs) -> Vec<String> {
    let needle: Vec<u8> = "GTA V ENHANCED Asi loader"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    ASI_LOADER_NAMES
        .iter()
        .filter(|n| fs.len(n).is_ok_and(|l| l < 4 << 20))
        .filter(|n| {
            fs.read(n)
                .is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle.as_slice()))
        })
        .map(|n| (*n).to_string())
        .collect()
}

/// The Enhanced ASI loader was put aside; it can be put back.
pub fn enhanced_loader_aside() -> Check {
    check("enhancedAsiLoader", "aside", Severity::Info).fix(Fix::RestoreEnhancedLoader)
}

/// "1.2 GB", "340 MB", "12 KB".
pub fn human_bytes(n: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

/// LML is the default backend (owner, 2026-11-29); the OpenIV mods-folder
/// check confused users, so it is hidden until an OpenIV backend exists.
pub const SHOW_OPENIV_BACKEND: bool = false;

/// OpenIV mods-folder backend (optional; LML does not need it).
pub fn openiv_backend_check(input: &DoctorInput<'_>, g: &GameInstall) -> Check {
    let layout = g.edition.layout();
    let has_openiv = input.fs.is_file("OpenIV.asi");
    let has_mods_rpf = input.fs.is_file(layout.mods_update_rpf);
    match (has_openiv, has_mods_rpf) {
        (true, true) => check("openivBackend", "ready", Severity::Ok),
        (true, false) => {
            check("openivBackend", "noModsCopy", Severity::Info).fix(Fix::PrepareModsFolder)
        }
        (false, _) => check("openivBackend", "notInstalled", Severity::Info),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deps::{InstalledMap, Manifest, statuses};
    use crate::game::{FakeVersionReader, FileVersion, InstallSource, MemGameFs};

    struct Procs(Vec<&'static str>);
    impl ProcessProbe for Procs {
        fn running(&self, names: &[&str]) -> Vec<String> {
            self.0
                .iter()
                .filter(|p| names.iter().any(|n| n.eq_ignore_ascii_case(p)))
                .map(|s| (*s).to_owned())
                .collect()
        }
    }
    struct Disk(Option<u64>);
    impl DiskProbe for Disk {
        fn free_bytes(&self, _: &Path) -> Option<u64> {
            self.0
        }
    }

    fn game(edition: GameEdition, build: Option<u32>) -> GameInstall {
        GameInstall {
            root: r"C:\FakeGame".into(),
            edition,
            sources: vec![InstallSource::Manual],
            exe_version: build.map(|b| FileVersion::new(1, 0, u16::try_from(b).unwrap_or(0), 0)),
            build,
        }
    }

    fn by_id<'a>(c: &'a [Check], id: &str) -> &'a Check {
        c.iter().find(|x| x.id == id).expect(id)
    }

    fn run_with(
        fs: &MemGameFs,
        g: &GameInstall,
        procs: Vec<&'static str>,
        free: Option<u64>,
    ) -> Vec<Check> {
        let deps = statuses(
            &Manifest::embedded().expect("m"),
            fs,
            &FakeVersionReader::default(),
            g.build,
            &InstalledMap::new(),
        );
        run(
            &DoctorInput {
                game: g,
                fs,
                deps: &deps,
                build_change: None,
                orphans: &[],
                limits: None,
                gameconfig: None,
                limits_managed: false,
                gameconfig_source: false,
                risky_mods: 0,
                disabled_mods: (0, 0),
                data_files: &[],
                reshade_auto: false,
            },
            &Procs(procs),
            &Disk(free),
        )
    }

    #[test]
    fn orphaned_gtaforge_folders_are_reported() {
        use crate::mod_install::OrphanFolder;
        let fs = MemGameFs::new().with_file("GTA5.exe", b"x");
        let g = game(GameEdition::Legacy, Some(3889));
        let deps = statuses(
            &Manifest::embedded().expect("m"),
            &fs,
            &FakeVersionReader::default(),
            g.build,
            &InstalledMap::new(),
        );
        let go = |orphans: &[OrphanFolder]| {
            run(
                &DoctorInput {
                    game: &g,
                    fs: &fs,
                    deps: &deps,
                    build_change: None,
                    orphans,
                    limits: None,
                    gameconfig: None,
                    limits_managed: false,
                    gameconfig_source: false,
                    risky_mods: 0,
                    disabled_mods: (0, 0),
                    data_files: &[],
                    reshade_auto: false,
                },
                &Procs(vec![]),
                &Disk(Some(100 * GB)),
            )
        };
        let c = go(&[]);
        assert_eq!(by_id(&c, "gtaforgeFolders").severity, Severity::Ok);
        assert!(!c.iter().any(|x| x.id == "gtaforgeLeftovers"));
        let empty = OrphanFolder {
            folder: "lml/gtaforge_gfveh001".into(),
            empty: true,
            files: 0,
            bytes: 0,
        };
        let full = OrphanFolder {
            folder: "lml/gtaforge_gfveh002".into(),
            empty: false,
            files: 2,
            bytes: 10,
        };
        let c = go(std::slice::from_ref(&empty));
        let l = by_id(&c, "gtaforgeLeftovers");
        assert_eq!(
            (l.code, l.severity, l.fix),
            (
                "emptyLeftovers",
                Severity::Info,
                Some(Fix::CleanEmptyFolders)
            )
        );
        assert_eq!(by_id(&c, "gtaforgeFolders").severity, Severity::Ok);
        let c = go(&[empty, full]);
        let f = by_id(&c, "gtaforgeFolders");
        assert_eq!(
            (f.code, f.severity, f.fix),
            ("orphans", Severity::Warning, Some(Fix::RemoveOrphanFolders))
        );
        assert_eq!(f.params["folders"], "lml/gtaforge_gfveh002");
        assert_eq!(
            by_id(&c, "gtaforgeLeftovers").params["folders"],
            "lml/gtaforge_gfveh001"
        );
    }

    #[test]
    fn risky_and_disabled_mods_are_shown() {
        let fs = MemGameFs::new().with_file("GTA5.exe", b"x");
        let g = game(GameEdition::Legacy, Some(3889));
        let c = run(
            &DoctorInput {
                game: &g,
                fs: &fs,
                deps: &[],
                build_change: Some((3586, 3889)),
                orphans: &[],
                limits: None,
                gameconfig: None,
                limits_managed: false,
                gameconfig_source: false,
                risky_mods: 2,
                disabled_mods: (3, 3 * 1024 * 1024 * 1024 / 2),
                data_files: &["weapons.meta (Realistic weapons)".to_string()],
                reshade_auto: false,
            },
            &Procs(vec![]),
            &Disk(Some(100 * GB)),
        );
        let r = by_id(&c, "modRisks");
        assert_eq!((r.code, r.severity), ("risky", Severity::Warning));
        assert_eq!(r.params["count"], "2");
        assert_eq!(r.params["to"], "3889");
        let d = by_id(&c, "disabledMods");
        assert_eq!(d.params["size"], "1.5 GB");
        // Whole data files are listed after a game update (A63).
        let f = by_id(&c, "dataFiles");
        assert_eq!((f.code, f.severity), ("afterUpdate", Severity::Warning));
        assert_eq!(f.params["files"], "weapons.meta (Realistic weapons)");
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(1536), "1.5 KB");
    }

    #[test]
    fn limit_advice_becomes_checks() {
        use crate::limits::{Advice, ArchiveStatus, HandlingStatus};
        let fs = MemGameFs::new().with_file("GTA5.exe", b"x");
        let g = game(GameEdition::Legacy, Some(3889));
        let deps = statuses(
            &Manifest::embedded().expect("m"),
            &fs,
            &FakeVersionReader::default(),
            g.build,
            &InstalledMap::new(),
        );
        let advice = |h, a| Advice {
            build: Some(3889),
            handling_installed: 900,
            handling_new: 0,
            handling_status: h,
            chandlingobject: Some(2500),
            chandlingobject_needed: Some(4000),
            gameconfig_file: None,
            gameconfig_known: true,
            archives_estimate: Some(5800),
            archive_limit: Some(6024),
            archive_status: a,
        };
        let go = |a: &Advice| {
            run(
                &DoctorInput {
                    game: &g,
                    fs: &fs,
                    deps: &deps,
                    build_change: None,
                    orphans: &[],
                    limits: Some(a),
                    gameconfig: None,
                    limits_managed: false,
                    gameconfig_source: false,
                    risky_mods: 0,
                    disabled_mods: (0, 0),
                    data_files: &[],
                    reshade_auto: false,
                },
                &Procs(vec![]),
                &Disk(Some(100 * GB)),
            )
        };
        let c = go(&advice(HandlingStatus::RaiseNeeded, ArchiveStatus::Near));
        let l = by_id(&c, "limits");
        assert_eq!((l.code, l.severity), ("needed", Severity::Warning));
        assert_eq!(
            (l.params["current"].as_str(), l.params["needed"].as_str()),
            ("2500", "4000")
        );
        assert_eq!(by_id(&c, "archives").code, "near");
        let c = go(&advice(HandlingStatus::Ok, ArchiveStatus::Ok));
        assert_eq!(by_id(&c, "limits").severity, Severity::Ok);
        assert!(!c.iter().any(|x| x.id == "archives"));
        let c = go(&advice(
            HandlingStatus::NoGameconfig,
            ArchiveStatus::Unknown,
        ));
        assert_eq!(by_id(&c, "limits").fix, Some(Fix::OpenDependencies));

        // A32: managed → one plain info line, details as parameters.
        let installed = crate::gameconfig::Installed {
            tx: "t".into(),
            chandlingobject: 4000,
            disabled: vec![crate::gameconfig::Disabled {
                folder: "lml/gameconfig".into(),
                name: Some("Gameconfig 3889".into()),
                tx: "t".into(),
            }],
        };
        let managed = |a: &Advice, gc: Option<&crate::gameconfig::Installed>, source| {
            run(
                &DoctorInput {
                    game: &g,
                    fs: &fs,
                    deps: &deps,
                    build_change: None,
                    orphans: &[],
                    limits: Some(a),
                    gameconfig: gc,
                    limits_managed: true,
                    gameconfig_source: source,
                    risky_mods: 0,
                    disabled_mods: (0, 0),
                    data_files: &[],
                    reshade_auto: false,
                },
                &Procs(vec![]),
                &Disk(Some(100 * GB)),
            )
        };
        let a = advice(HandlingStatus::RaiseNeeded, ArchiveStatus::Ok);
        let c = managed(&a, Some(&installed), true);
        let l = by_id(&c, "limits");
        assert_eq!(
            (l.code, l.severity, l.fix),
            ("managed", Severity::Info, None)
        );
        assert_eq!(
            (l.params["value"].as_str(), l.params["disabled"].as_str()),
            ("4000", "Gameconfig 3889")
        );
        let c = managed(&a, None, true);
        assert_eq!(by_id(&c, "limits").code, "managedPending");
        // Nothing to build it from: the real state is shown.
        let c = managed(&a, None, false);
        assert_eq!(by_id(&c, "limits").code, "needed");
    }

    #[test]
    fn runtimes_are_checked_with_microsofts_keys() {
        use crate::game::{FakeRegistry, Hive::LocalMachine};
        const VC: &str = r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64";
        const VC_WOW: &str = r"SOFTWARE\WOW6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\x64";
        const NET: &str = r"SOFTWARE\Microsoft\NET Framework Setup\NDP\v4\Full";
        let fs = MemGameFs::new().with_file("GTA5.exe", b"x");
        let c = runtime_checks(&fs, &FakeRegistry::default());
        assert_eq!(by_id(&c, "vcRedist").fix, Some(Fix::OpenVcRedistPage));
        assert_eq!(by_id(&c, "dotnet48").fix, Some(Fix::OpenDotnetPage));
        for (key, release, ok) in [(VC, "528040", true), (VC_WOW, "528039", false)] {
            let reg = FakeRegistry::default()
                .with(LocalMachine, key, "Version", "v14.40.1.00")
                .with(LocalMachine, NET, "Release", release);
            let c = runtime_checks(&fs, &reg);
            assert_eq!(by_id(&c, "vcRedist").params["version"], "14.40.1.00");
            assert_eq!(by_id(&c, "dotnet48").severity == Severity::Ok, ok);
        }
    }

    #[test]
    fn shvdn_without_script_hook_v_is_named() {
        let reg = crate::game::FakeRegistry::default();
        for loader in ["ScriptHookVDotNet.asi", "ScriptHookVDotNet-Loader.asi"] {
            let fs = MemGameFs::new().with_file(loader, b"x");
            let c = runtime_checks(&fs, &reg);
            assert_eq!(by_id(&c, "scriptHookV").params["file"], loader);
            let fs = fs.with_file("ScriptHookV.dll", b"x");
            let c = runtime_checks(&fs, &reg);
            assert!(!c.iter().any(|x| x.id == "scriptHookV"));
        }
    }

    #[test]
    fn healthy_setup() {
        let fs = MemGameFs::new()
            .with_file("GTA5.exe", b"x")
            .with_file("dinput8.dll", b"x")
            .with_file("vfs.dll", b"x")
            .with_file("lml/gameconfig/install.xml", b"x")
            .with_file("HeapAdjuster.asi", b"x")
            .with_file("PackfileLimitAdjuster.asi", b"x");
        let c = run_with(
            &fs,
            &game(GameEdition::Legacy, Some(3889)),
            vec![],
            Some(100 * GB),
        );
        assert_eq!(by_id(&c, "game").params["build"], "3889");
        for id in ["game", "gameRunning", "disk", "dependencies"] {
            assert_eq!(by_id(&c, id).severity, Severity::Ok, "{id}");
        }
        assert!(
            !c.iter().any(|x| x.id == "openivBackend"),
            "hidden while LML is the backend"
        );
    }

    #[test]
    fn problems_are_reported_with_fixes() {
        let fs = MemGameFs::new()
            .with_file("GTA5.exe", b"x")
            .with_file("OpenIV.asi", b"x");
        let c = run_with(
            &fs,
            &game(GameEdition::Legacy, Some(3889)),
            vec!["PlayGTAV.exe"],
            Some(GB),
        );
        assert_eq!(by_id(&c, "gameRunning").severity, Severity::Error);
        assert_eq!(by_id(&c, "gameRunning").fix, Some(Fix::CloseGame));
        assert_eq!(by_id(&c, "disk").code, "low");
        assert_eq!(by_id(&c, "dependencies").fix, Some(Fix::OpenDependencies));
        assert!(by_id(&c, "dependencies").params["names"].contains("Lenny"));
        assert!(!c.iter().any(|x| x.id == "openivBackend"));
    }

    #[test]
    fn hidden_openiv_check_still_works() {
        let g = game(GameEdition::Legacy, Some(3889));
        let input = |fs: &MemGameFs| {
            openiv_backend_check(
                &DoctorInput {
                    game: &g,
                    fs,
                    deps: &[],
                    build_change: None,
                    orphans: &[],
                    limits: None,
                    gameconfig: None,
                    limits_managed: false,
                    gameconfig_source: false,
                    risky_mods: 0,
                    disabled_mods: (0, 0),
                    data_files: &[],
                    reshade_auto: false,
                },
                &g,
            )
            .code
        };
        assert_eq!(input(&MemGameFs::new()), "notInstalled");
        assert_eq!(
            input(&MemGameFs::new().with_file("OpenIV.asi", b"x")),
            "noModsCopy"
        );
    }

    #[test]
    fn enhanced_is_an_error() {
        let c = run_with(
            &MemGameFs::new(),
            &game(GameEdition::Enhanced, Some(1158)),
            vec![],
            Some(5 * GB),
        );
        assert_eq!(by_id(&c, "game").severity, Severity::Error);
        assert_eq!(by_id(&c, "disk").code, "tight");
    }

    #[test]
    fn build_change_is_tracked_until_acknowledged() {
        let db = Db::open_in_memory().expect("db");
        assert_eq!(track_build(&db, 3788).expect("t"), None, "first run");
        assert_eq!(track_build(&db, 3788).expect("t"), None);
        assert_eq!(track_build(&db, 3889).expect("t"), Some((3788, 3889)));
        assert_eq!(
            track_build(&db, 3889).expect("t"),
            Some((3788, 3889)),
            "persists"
        );
        acknowledge_build_change(&db).expect("ack");
        assert_eq!(track_build(&db, 3889).expect("t"), None);
    }

    #[test]
    fn system_probes_do_not_panic() {
        let _ = SystemProbes.running(GAME_PROCESSES);
        let _ = SystemProbes.free_bytes(Path::new(r"C:\"));
    }

    #[test]
    fn reshade_placement_is_checked_on_legacy() {
        let mut dll = b"MZ".to_vec();
        dll.extend(
            "crosire's ReShade"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        let g = game(GameEdition::Legacy, Some(3889));
        let go = |fs: &MemGameFs| {
            run(
                &DoctorInput {
                    game: &g,
                    fs,
                    deps: &[],
                    build_change: None,
                    orphans: &[],
                    limits: None,
                    gameconfig: None,
                    limits_managed: false,
                    gameconfig_source: false,
                    risky_mods: 0,
                    disabled_mods: (0, 0),
                    data_files: &[],
                    reshade_auto: false,
                },
                &Procs(vec![]),
                &Disk(Some(100 * GB)),
            )
        };
        let c = go(&MemGameFs::new()
            .with_file("dxgi.dll", &dll)
            .with_file("dinput8.dll", b"MZ"));
        let r = by_id(&c, "reshade");
        assert_eq!(
            (r.code, r.severity, r.fix),
            (
                "proxyIgnored",
                Severity::Warning,
                Some(Fix::MoveReShadeToAsi)
            )
        );
        assert_eq!(r.params["files"], "dxgi.dll");
        let c = go(&MemGameFs::new().with_file("ReShade.asi", &dll));
        assert_eq!(by_id(&c, "reshade").code, "noAsiLoader");
        let c = go(&MemGameFs::new()
            .with_file("ReShade.asi", &dll)
            .with_file("dinput8.dll", b"MZ"));
        assert!(!c.iter().any(|x| x.id == "reshade"));
        let c = go(&MemGameFs::new().with_file("dxgi.dll", b"MZ other tool"));
        assert!(!c.iter().any(|x| x.id == "reshade"));
    }

    #[test]
    fn an_enhanced_asi_loader_in_a_legacy_folder_is_a_warning() {
        let mut dll = b"MZ....".to_vec();
        dll.extend(
            "GTA V ENHANCED Asi loader"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        let fs = MemGameFs::new()
            .with_file("GTA5.exe", b"x")
            .with_file("xinput1_4.dll", &dll)
            .with_file("dinput8.dll", b"MZ legacy loader");
        assert_eq!(enhanced_asi_loaders(&fs), ["xinput1_4.dll"]);
        let g = game(GameEdition::Legacy, Some(3889));
        let c = run(
            &DoctorInput {
                game: &g,
                fs: &fs,
                deps: &[],
                build_change: None,
                orphans: &[],
                limits: None,
                gameconfig: None,
                limits_managed: false,
                gameconfig_source: false,
                risky_mods: 0,
                disabled_mods: (0, 0),
                data_files: &[],
                reshade_auto: false,
            },
            &Procs(vec![]),
            &Disk(Some(100 * GB)),
        );
        let w = by_id(&c, "enhancedAsiLoader");
        assert_eq!((w.code, w.severity), ("found", Severity::Warning));
        assert_eq!(w.fix, Some(Fix::PutEnhancedLoaderAside));
        assert_eq!(w.params["files"], "xinput1_4.dll");
    }

    #[test]
    fn reshade_button_only_when_not_automatic_and_safe() {
        let mut dll = b"MZ".to_vec();
        dll.extend(
            "crosire's ReShade"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        let g = game(GameEdition::Legacy, Some(3889));
        let go = |fs: &MemGameFs, auto: bool| {
            run(
                &DoctorInput {
                    game: &g,
                    fs,
                    deps: &[],
                    build_change: None,
                    orphans: &[],
                    limits: None,
                    gameconfig: None,
                    limits_managed: false,
                    gameconfig_source: false,
                    risky_mods: 0,
                    disabled_mods: (0, 0),
                    data_files: &[],
                    reshade_auto: auto,
                },
                &Procs(vec![]),
                &Disk(Some(100 * GB)),
            )
        };
        let with_loader = MemGameFs::new()
            .with_file("dxgi.dll", &dll)
            .with_file("dinput8.dll", b"MZ");
        assert_eq!(
            by_id(&go(&with_loader, true), "reshade").fix,
            None,
            "automatic"
        );
        assert_eq!(
            by_id(&go(&with_loader, false), "reshade").fix,
            Some(Fix::MoveReShadeToAsi)
        );
        // No ASI loader: never moved, the warnings stay.
        let c = go(&MemGameFs::new().with_file("dxgi.dll", &dll), false);
        let codes: Vec<(&str, Option<Fix>)> = c
            .iter()
            .filter(|x| x.id == "reshade")
            .map(|x| (x.code, x.fix))
            .collect();
        assert_eq!(
            codes,
            [
                ("proxyIgnored", None),
                ("noAsiLoader", Some(Fix::OpenDependencies))
            ]
        );
        let st = crate::reshade::state(&with_loader);
        assert!(crate::reshade::can_move(&st));
        let st = crate::reshade::state(&MemGameFs::new().with_file("dxgi.dll", b"MZ other"));
        assert!(
            !crate::reshade::can_move(&st),
            "never another tool's dxgi.dll"
        );
    }
}
