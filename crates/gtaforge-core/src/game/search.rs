//! Looks for the game: launcher records first, then well-known folders on
//! every local disk (docs/game-detection.md).
//!
//! A sleeping or broken disk can block a file call for a long time. Every
//! disk is therefore read by a thread of its own; the caller waits for all of
//! them up to a time limit, or until it is cancelled. A thread left behind
//! only reads, and ends when its disk answers.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::discovery::{
    GameInstall, InstallSource, Record, epic_records, inspect, path_key, rockstar_records,
    steam_libraries, steam_library,
};
use super::edition::GameEdition;
use super::registry::Registry;
use super::version::VersionReader;

/// The mount points of the local disks (no network drives).
pub type DiskList = Arc<dyn Fn() -> Vec<PathBuf> + Send + Sync>;

/// Machine-specific inputs of the search (fakeable in tests).
#[derive(Clone)]
pub struct SearchEnv {
    pub registry: Arc<dyn Registry>,
    pub versions: Arc<dyn VersionReader>,
    /// `%ProgramData%`, where the Epic launcher keeps its records.
    pub program_data: Option<PathBuf>,
    pub disks: DiskList,
    /// Longest wait for each of the two stages.
    pub limit: Duration,
}

impl std::fmt::Debug for SearchEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchEnv").finish_non_exhaustive()
    }
}

impl SearchEnv {
    pub fn system() -> Self {
        Self {
            registry: Arc::new(super::SystemRegistry),
            versions: Arc::new(super::PeVersionReader),
            program_data: std::env::var_os("ProgramData").map(PathBuf::from),
            disks: Arc::new(local_disks),
            limit: Duration::from_secs(20),
        }
    }
}

/// Fixed and removable disks; `sysinfo` leaves network drives out.
fn local_disks() -> Vec<PathBuf> {
    sysinfo::Disks::new_with_refreshed_list_specifics(sysinfo::DiskRefreshKind::nothing())
        .list()
        .iter()
        .map(|d| d.mount_point().to_path_buf())
        .collect()
}

/// A game a launcher names on a disk that is not there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineGame {
    pub root: PathBuf,
    pub source: InstallSource,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub games: Vec<GameInstall>,
    pub offline: Vec<OfflineGame>,
    /// Disks that did not answer in time.
    pub slow: Vec<PathBuf>,
    pub cancelled: bool,
}

/// Is the disk of `path` attached?
pub fn disk_present(path: &Path) -> bool {
    path.ancestors().last().is_none_or(Path::exists)
}

const NAMES: [&str; 7] = [
    "Grand Theft Auto V",
    "Grand Theft Auto V Legacy",
    "Grand Theft Auto V Enhanced",
    "GTAV",
    "GTA V",
    "GTA5",
    "GTAVEnhanced",
];

/// Where launchers and people put games, below a disk or a folder on it.
const PARENTS: [&str; 5] = [
    "",
    "Epic Games",
    "Rockstar Games",
    r"steamapps\common",
    r"SteamLibrary\steamapps\common",
];

/// Folders at the top of a disk that are looked into, one level deep.
const MAX_TOP_FOLDERS: usize = 300;

enum Job {
    Folder(Record),
    SteamLibrary(PathBuf),
    /// Known folder names on this disk.
    Disk(PathBuf),
}

impl Job {
    fn path(&self) -> &Path {
        match self {
            Job::Folder(r) => &r.path,
            Job::SteamLibrary(p) | Job::Disk(p) => p,
        }
    }
}

/// Which store a folder belongs to, by its own contents: Steam's library
/// layout, or the `.egstore` folder of the Epic launcher.
fn store_hint(root: &Path) -> Option<InstallSource> {
    if path_key(root).contains(r"\steamapps\common\") {
        Some(InstallSource::Steam)
    } else if root.join(".egstore").is_dir() {
        Some(InstallSource::Epic)
    } else {
        None
    }
}

fn known_folders(disk: &Path) -> Vec<PathBuf> {
    let mut bases = vec![disk.to_path_buf()];
    bases.extend(
        std::fs::read_dir(disk)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .take(MAX_TOP_FOLDERS),
    );
    bases
        .iter()
        .flat_map(|b| PARENTS.iter().map(move |p| b.join(p)))
        .filter(|p| p.is_dir())
        .flat_map(|p| NAMES.iter().map(move |n| p.join(n)))
        .filter(|p| p.is_dir())
        .collect()
}

/// Runs `f` on a thread of its own; `None` after the limit or a cancel.
fn within<T: Send + 'static>(
    limit: Duration,
    cancel: &AtomicBool,
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    let until = Instant::now() + limit;
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(v) => return Some(v),
            Err(mpsc::RecvTimeoutError::Timeout)
                if Instant::now() < until && !cancel.load(Ordering::Relaxed) => {}
            Err(_) => return None,
        }
    }
}

/// Runs the jobs, one thread per disk.
fn run(env: &SearchEnv, jobs: Vec<Job>, cancel: &AtomicBool, out: &mut SearchResult) {
    let mut by_disk: BTreeMap<PathBuf, Vec<Job>> = BTreeMap::new();
    for j in jobs {
        let disk = j.path().ancestors().last().unwrap_or(Path::new(""));
        let disk = PathBuf::from(disk.to_string_lossy().to_uppercase());
        by_disk.entry(disk).or_default().push(j);
    }
    let (tx, rx) = mpsc::channel();
    let mut open: Vec<PathBuf> = by_disk.keys().cloned().collect();
    for (disk, jobs) in by_disk {
        let (tx, versions) = (tx.clone(), Arc::clone(&env.versions));
        std::thread::spawn(move || {
            let mut found = Found::default();
            let there = disk_present(&disk);
            for job in jobs {
                found.job(job, there, versions.as_ref());
            }
            // The receiver is gone after a time-out; nothing to do then.
            let _ = tx.send((disk, found));
        });
    }
    let until = Instant::now() + env.limit;
    while !open.is_empty() {
        if cancel.load(Ordering::Relaxed) {
            out.cancelled = true;
            return;
        }
        if Instant::now() >= until {
            tracing::info!(disks = open.len(), "disks did not answer in time");
            out.slow.extend(open);
            return;
        }
        if let Ok((disk, found)) = rx.recv_timeout(Duration::from_millis(50)) {
            open.retain(|d| *d != disk);
            found
                .games
                .into_iter()
                .for_each(|g| merge(&mut out.games, g));
            out.offline.extend(found.offline);
        }
    }
}

#[derive(Default)]
struct Found {
    games: Vec<GameInstall>,
    offline: Vec<OfflineGame>,
}

impl Found {
    fn job(&mut self, job: Job, disk_there: bool, versions: &dyn VersionReader) {
        match job {
            Job::Folder(r) if disk_there => self.folder(&r.path, r.source, versions),
            Job::Folder(r) if r.named => self.offline.push(OfflineGame {
                root: r.path,
                source: r.source,
            }),
            Job::Folder(_) => {}
            Job::SteamLibrary(lib) => {
                for p in steam_library(&lib) {
                    self.folder(&p, InstallSource::Steam, versions);
                }
            }
            Job::Disk(disk) => {
                for p in known_folders(&disk) {
                    let source = store_hint(&p).unwrap_or(InstallSource::Disk);
                    self.folder(&p, source, versions);
                }
            }
        }
    }

    fn folder(&mut self, root: &Path, source: InstallSource, versions: &dyn VersionReader) {
        match inspect(root, versions, source) {
            Ok(g) => merge(&mut self.games, g),
            Err(e) => tracing::debug!(?source, code = e.code(), "candidate rejected"),
        }
    }
}

/// The same folder found twice is one game with both sources.
fn merge(list: &mut Vec<GameInstall>, g: GameInstall) {
    let key = path_key(&g.root);
    if let Some(have) = list.iter_mut().find(|x| path_key(&x.root) == key) {
        for s in g.sources {
            if !have.sources.contains(&s) {
                have.sources.push(s);
            }
        }
    } else {
        list.push(g);
    }
}

/// Finds the installs: what Steam, Epic and Rockstar name, and when no Legacy
/// is among them, known folder names on every local disk.
pub fn search(env: &SearchEnv, cancel: &AtomicBool) -> SearchResult {
    let mut out = SearchResult::default();
    let (registry, program_data) = (Arc::clone(&env.registry), env.program_data.clone());
    let records = within(env.limit, cancel, move || {
        let epic = program_data.as_deref().map(epic_records);
        (
            steam_libraries(registry.as_ref()),
            epic.unwrap_or_default(),
            rockstar_records(registry.as_ref()),
        )
    });
    let (steam, epic, rockstar) = records.unwrap_or_default();
    // Counts only, never a path: enough to see which record was missing.
    tracing::info!(
        steam_libraries = steam.len(),
        epic = epic.len(),
        epic_named = epic.iter().filter(|r| r.named).count(),
        rockstar = rockstar.len(),
        "launcher records"
    );
    let mut jobs: Vec<Job> = steam.into_iter().map(Job::SteamLibrary).collect();
    jobs.extend(epic.into_iter().chain(rockstar).map(Job::Folder));
    run(env, jobs, cancel, &mut out);

    let legacy = |r: &SearchResult| r.games.iter().any(|g| g.edition == GameEdition::Legacy);
    if !out.cancelled && !legacy(&out) {
        // Listing the disks can block as well.
        let list = Arc::clone(&env.disks);
        let disks = within(env.limit, cancel, move || list()).unwrap_or_default();
        out.cancelled = cancel.load(Ordering::Relaxed);
        run(
            env,
            disks.into_iter().map(Job::Disk).collect(),
            cancel,
            &mut out,
        );
    }
    // One line per missing game, and none for a game that was found.
    let mut seen: Vec<String> = Vec::new();
    out.offline.retain(|o| {
        let k = path_key(&o.root);
        let new = !seen.contains(&k);
        seen.push(k);
        new
    });
    out.slow.sort();
    out.slow.dedup();
    out.games.sort_by_key(|g| g.edition != GameEdition::Legacy);
    tracing::info!(
        found = out.games.len(),
        offline = out.offline.len(),
        slow = out.slow.len(),
        cancelled = out.cancelled,
        "game search done"
    );
    out
}

/// [`inspect`] with a time limit, for a game disk that may be asleep.
pub fn inspect_within(root: &Path, limit: Duration) -> Option<GameInstall> {
    let root = root.to_path_buf();
    within(limit, &AtomicBool::new(false), move || {
        inspect(&root, &super::PeVersionReader, InstallSource::Manual).ok()
    })?
}

/// Which store a chosen folder belongs to, from the launcher records and the
/// folder itself.
pub fn store_of(root: &Path, env: &SearchEnv) -> Option<InstallSource> {
    let key = path_key(root);
    let epic = env.program_data.as_deref().map(epic_records);
    store_hint(root).or_else(|| {
        epic.unwrap_or_default()
            .into_iter()
            .chain(rockstar_records(env.registry.as_ref()))
            .find(|r| path_key(&r.path) == key)
            .map(|r| r.source)
    })
}

#[cfg(test)]
mod tests {
    use super::super::{FakeRegistry, FakeVersionReader, FileVersion, Hive};
    use super::*;

    const LEGACY_KEY: &str = r"SOFTWARE\WOW6432Node\Rockstar Games\Grand Theft Auto V";
    const ENHANCED_KEY: &str = r"SOFTWARE\WOW6432Node\Rockstar Games\GTA V Enhanced";

    fn game(dir: &Path, exe: &str) {
        std::fs::create_dir_all(dir).expect("mkdir");
        std::fs::write(dir.join(exe), b"MZ").expect("exe");
    }

    fn versions() -> FakeVersionReader {
        FakeVersionReader::default()
            .with("GTA5.exe", FileVersion::new(1, 0, 3889, 0))
            .with("GTA5_Enhanced.exe", FileVersion::new(1, 0, 1158, 13))
    }

    fn s(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    fn env(reg: FakeRegistry, program_data: Option<PathBuf>, disks: Vec<PathBuf>) -> SearchEnv {
        SearchEnv {
            registry: Arc::new(reg),
            versions: Arc::new(versions()),
            program_data,
            disks: Arc::new(move || disks.clone()),
            limit: Duration::from_secs(20),
        }
    }

    fn go(e: &SearchEnv) -> SearchResult {
        search(e, &AtomicBool::new(false))
    }

    /// A drive letter nothing is mounted on.
    fn no_disk() -> PathBuf {
        ('A'..='Z')
            .rev()
            .map(|c| PathBuf::from(format!("{c}:\\")))
            .find(|p| !p.exists())
            .expect("a free letter")
    }

    fn steam(tmp: &Path, libs: &[(&Path, &str, &str)]) -> FakeRegistry {
        let steam = tmp.join("Steam");
        std::fs::create_dir_all(steam.join("steamapps")).expect("mkdir");
        let mut vdf = String::from("\"libraryfolders\" {");
        for (i, (lib, app, dir)) in libs.iter().enumerate() {
            let p = s(lib).replace('\\', "\\\\");
            vdf += &format!(" \"{i}\" {{ \"path\" \"{p}\" }}");
            std::fs::create_dir_all(lib.join("steamapps")).expect("mkdir");
            std::fs::write(
                lib.join("steamapps").join(format!("appmanifest_{app}.acf")),
                format!("\"AppState\" {{ \"installdir\" \"{dir}\" }}"),
            )
            .expect("acf");
        }
        std::fs::write(steam.join(r"steamapps\libraryfolders.vdf"), vdf + " }").expect("vdf");
        FakeRegistry::default().with(
            Hive::CurrentUser,
            r"Software\Valve\Steam",
            "SteamPath",
            &s(&steam),
        )
    }

    fn epic_item(program_data: &Path, name: &str, json: &serde_json::Value) {
        let d = program_data.join(r"Epic\EpicGamesLauncher\Data\Manifests");
        std::fs::create_dir_all(&d).expect("mkdir");
        std::fs::write(d.join(name), json.to_string()).expect("item");
    }

    #[test]
    fn every_steam_library_is_read_and_editions_stay_apart() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (a, b) = (tmp.path().join("LibA"), tmp.path().join("LibB"));
        let reg = steam(
            tmp.path(),
            &[
                (&a, "3240220", "Grand Theft Auto V Enhanced"),
                (&b, "271590", "Grand Theft Auto V"),
            ],
        );
        let enhanced = a.join(r"steamapps\common\Grand Theft Auto V Enhanced");
        let legacy = b.join(r"steamapps\common\Grand Theft Auto V");
        game(&enhanced, "GTA5_Enhanced.exe");
        game(&legacy, "GTA5.exe");
        // Rockstar's own key names the same folder, as seen on a real PC.
        let reg = reg.with(
            Hive::LocalMachine,
            LEGACY_KEY,
            "InstallFolderSteam",
            &format!("{}\\", s(&legacy)),
        );
        let r = go(&env(reg, None, vec![]));
        let got: Vec<_> = r
            .games
            .iter()
            .map(|g| (g.root.clone(), g.edition, g.sources.clone(), g.build))
            .collect();
        assert_eq!(
            got,
            [
                (
                    legacy,
                    GameEdition::Legacy,
                    vec![InstallSource::Steam],
                    Some(3889)
                ),
                (
                    enhanced,
                    GameEdition::Enhanced,
                    vec![InstallSource::Steam],
                    Some(1158)
                ),
            ]
        );
    }

    #[test]
    fn a_steam_folder_name_cannot_leave_the_library() {
        let tmp = tempfile::tempdir().expect("tmp");
        let lib = tmp.path().join("Lib");
        let reg = steam(tmp.path(), &[(&lib, "271590", r"..\\..\\Evil")]);
        game(&tmp.path().join("Evil"), "GTA5.exe");
        assert_eq!(go(&env(reg, None, vec![])), SearchResult::default());
    }

    #[test]
    fn epic_is_read_from_its_items_and_from_its_list() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (one, two) = (tmp.path().join("One"), tmp.path().join("Two"));
        game(&one, "GTA5.exe");
        game(&two, "GTA5.exe");
        // The name in the record does not matter; the exe decides.
        let item = serde_json::json!({ "DisplayName": "x", "InstallLocation": s(&one) });
        epic_item(tmp.path(), "a.item", &item);
        let other = serde_json::json!({ "InstallLocation": s(tmp.path()) });
        epic_item(tmp.path(), "b.item", &other);
        std::fs::write(
            tmp.path()
                .join(r"Epic\EpicGamesLauncher\Data\Manifests\c.item"),
            "{not json",
        )
        .expect("broken");
        let dat = tmp.path().join(r"Epic\UnrealEngineLauncher");
        std::fs::create_dir_all(&dat).expect("mkdir");
        let list = serde_json::json!({ "InstallationList": [
            { "InstallLocation": s(&two).replace('\\', "/"), "AppName": "y" },
            { "InstallLocation": s(&one), "AppName": "x" },
        ]});
        std::fs::write(dat.join("LauncherInstalled.dat"), list.to_string()).expect("dat");
        let r = go(&env(
            FakeRegistry::default(),
            Some(tmp.path().to_path_buf()),
            vec![],
        ));
        let mut roots: Vec<_> = r.games.iter().map(|g| g.root.clone()).collect();
        roots.sort();
        assert_eq!(roots, [one, two]);
        assert!(r.games.iter().all(|g| g.sources == [InstallSource::Epic]));
    }

    #[test]
    fn rockstar_names_the_folder_under_several_value_names() {
        let tmp = tempfile::tempdir().expect("tmp");
        let dirs = ["R", "E", "X", "N"].map(|d| tmp.path().join(d));
        for d in &dirs[..3] {
            game(d, "GTA5.exe");
        }
        game(&dirs[3], "GTA5_Enhanced.exe");
        let hklm = Hive::LocalMachine;
        let reg = FakeRegistry::default()
            .with(hklm, LEGACY_KEY, "InstallFolder", &s(&dirs[0]))
            .with(hklm, LEGACY_KEY, "InstallFolderEpic", &s(&dirs[1]))
            .with(hklm, LEGACY_KEY, "InstallFolderNew", &s(&dirs[2]))
            .with(hklm, LEGACY_KEY, "Language", &s(tmp.path()))
            .with(hklm, ENHANCED_KEY, "InstallFolder", &s(&dirs[3]));
        let r = go(&env(reg, None, vec![]));
        let source = |d: &Path| {
            let g = r.games.iter().find(|g| g.root == d).expect("found");
            (g.edition, g.sources[0])
        };
        let legacy = GameEdition::Legacy;
        assert_eq!(r.games.len(), 4);
        assert_eq!(source(&dirs[0]), (legacy, InstallSource::Rockstar));
        assert_eq!(source(&dirs[1]), (legacy, InstallSource::Epic));
        assert_eq!(source(&dirs[2]), (legacy, InstallSource::Rockstar));
        assert_eq!(source(&dirs[3]).0, GameEdition::Enhanced);
    }

    #[test]
    fn without_a_record_known_folders_on_every_disk_are_tried() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (d1, d2) = (tmp.path().join("disk1"), tmp.path().join("disk2"));
        std::fs::create_dir_all(&d1).expect("mkdir");
        let epic = d2.join(r"Oyunlar\Epic Games\GTAV");
        game(&epic, "GTA5.exe");
        std::fs::create_dir_all(epic.join(".egstore")).expect("egstore");
        let steam = d2.join(r"SteamLibrary\steamapps\common\Grand Theft Auto V");
        game(&steam, "GTA5.exe");
        let plain = d2.join("GTA V");
        game(&plain, "GTA5.exe");
        // Too deep, and a known name without the game.
        game(&d2.join(r"a\b\c\GTAV"), "GTA5.exe");
        std::fs::create_dir_all(d1.join("GTAV")).expect("mkdir");
        let r = go(&env(FakeRegistry::default(), None, vec![d1, d2]));
        let mut got: Vec<_> = r
            .games
            .iter()
            .map(|g| (g.root.clone(), g.sources.clone()))
            .collect();
        got.sort_by_key(|x| x.0.clone());
        let mut want = vec![
            (epic, vec![InstallSource::Epic]),
            (steam, vec![InstallSource::Steam]),
            (plain, vec![InstallSource::Disk]),
        ];
        want.sort_by_key(|x| x.0.clone());
        assert_eq!(got, want);
    }

    #[test]
    fn disks_are_left_alone_when_a_record_names_a_legacy_game() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (rec, disk) = (tmp.path().join("rec"), tmp.path().join("disk"));
        game(&rec, "GTA5.exe");
        game(&disk.join("GTAV"), "GTA5.exe");
        let reg = |v: &Path| {
            FakeRegistry::default().with(Hive::LocalMachine, LEGACY_KEY, "InstallFolder", &s(v))
        };
        let r = go(&env(reg(&rec), None, vec![disk.clone()]));
        assert_eq!(r.games.len(), 1);
        // An Enhanced record alone does not end the search.
        let enhanced = tmp.path().join("enh");
        game(&enhanced, "GTA5_Enhanced.exe");
        let r = go(&env(reg(&enhanced), None, vec![disk]));
        assert_eq!(r.games.len(), 2);
        assert_eq!(r.games[0].edition, GameEdition::Legacy);
    }

    #[cfg(windows)]
    #[test]
    fn a_game_on_a_missing_disk_is_named_not_lost() {
        let gone = no_disk().join(r"Games\GTAV");
        let tmp = tempfile::tempdir().expect("tmp");
        let item = serde_json::json!({
            "DisplayName": "Grand Theft Auto V Legacy", "InstallLocation": s(&gone) });
        epic_item(tmp.path(), "a.item", &item);
        // Another game there is nobody's business.
        let other = serde_json::json!({
            "DisplayName": "Other", "InstallLocation": s(&no_disk().join("Other")) });
        epic_item(tmp.path(), "b.item", &other);
        let reg = FakeRegistry::default().with(
            Hive::LocalMachine,
            LEGACY_KEY,
            "InstallFolderEpic",
            &format!("{}\\", s(&gone)),
        );
        let r = go(&env(reg, Some(tmp.path().to_path_buf()), vec![]));
        assert!(r.games.is_empty());
        assert_eq!(
            r.offline,
            [OfflineGame {
                root: gone.clone(),
                source: InstallSource::Epic
            }]
        );
        assert!(!disk_present(&gone));
        assert!(disk_present(tmp.path()));
    }

    /// Blocks on one file, as a sleeping disk does.
    struct Sleepy(PathBuf);
    impl VersionReader for Sleepy {
        fn file_version(&self, path: &Path) -> Result<Option<FileVersion>, String> {
            if path.starts_with(&self.0) {
                std::thread::sleep(Duration::from_secs(3));
            }
            versions().file_version(path)
        }
        fn product_name(&self, _: &Path) -> Option<String> {
            None
        }
    }

    #[test]
    fn a_sleeping_disk_ends_at_the_limit_or_on_cancel() {
        let tmp = tempfile::tempdir().expect("tmp");
        let slow = tmp.path().join("slow");
        game(&slow, "GTA5.exe");
        let reg = FakeRegistry::default().with(
            Hive::LocalMachine,
            LEGACY_KEY,
            "InstallFolder",
            &s(&slow),
        );
        let mut e = env(reg, None, vec![]);
        e.versions = Arc::new(Sleepy(slow));
        e.limit = Duration::from_millis(200);
        let start = Instant::now();
        let r = go(&e);
        assert_eq!((r.games.len(), r.slow.len(), r.cancelled), (0, 1, false));
        e.limit = Duration::from_secs(60);
        let r = search(&e, &AtomicBool::new(true));
        assert!(r.cancelled && r.games.is_empty());
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn the_store_of_a_chosen_folder_is_known_from_records_or_contents() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        std::fs::create_dir_all(b.join(".egstore")).expect("mkdir");
        let reg =
            FakeRegistry::default().with(Hive::LocalMachine, LEGACY_KEY, "InstallFolder", &s(&a));
        let e = env(reg, None, vec![]);
        assert_eq!(store_of(&a, &e), Some(InstallSource::Rockstar));
        assert_eq!(store_of(&b, &e), Some(InstallSource::Epic));
        assert_eq!(store_of(tmp.path(), &e), None);
        let steam = Path::new(r"X:\Lib\steamapps\common\Grand Theft Auto V");
        assert_eq!(store_of(steam, &e), Some(InstallSource::Steam));
    }
}
