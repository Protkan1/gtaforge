//! Updates of GTAForge itself (`docs/updater.md`).
//!
//! On in release builds only: they are built with the cargo feature `updater`
//! and `tauri.release.conf.json` (address and public key). Any other build
//! holds no updater code: the check answers "nothing" without going online.

use std::path::PathBuf;
use std::sync::{RwLock, RwLockWriteGuard, TryLockError};

use gtaforge_core::db::{Db, keys};
use serde::Serialize;
use tauri::AppHandle;

use crate::commands::{CmdResult, CommandError, blocking, lock};

/// A newer version the user can install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdate {
    pub version: String,
    /// What is new, in both languages of the app.
    pub news: News,
}

/// Short texts of `latest.json` (from `data/whats-new.json`). The signature
/// covers the installer, not these: they are shown as plain text only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct News {
    pub tr: Vec<String>,
    pub en: Vec<String>,
}

#[cfg_attr(not(feature = "updater"), allow(dead_code))]
impl News {
    const LINES: usize = 6;
    const CHARS: usize = 200;

    fn read(manifest: &serde_json::Value) -> Self {
        let lines = |lang: &str| {
            let list = manifest["news"][lang].as_array();
            list.into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
                .take(Self::LINES)
                .map(|l| l.chars().take(Self::CHARS).collect())
                .collect()
        };
        Self {
            tr: lines("tr"),
            en: lines("en"),
        }
    }
}

/// The answer to "is there a newer version?".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(not(feature = "updater"), allow(dead_code))]
pub enum Answer {
    /// Not asked: this build has no updater, or the user switched the
    /// automatic check off.
    Off,
    UpToDate,
    Found {
        update: AppUpdate,
    },
    /// The internet could not be reached.
    Offline,
    /// The server answered, but not with something usable.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettings {
    /// The installed version.
    version: &'static str,
    /// This build can update itself.
    supported: bool,
    auto: bool,
    /// When the server last answered, in seconds since 1970.
    checked_at: Option<i64>,
}

/// On unless the user switched it off.
fn auto(db: &Db) -> CmdResult<bool> {
    Ok(db.get_meta(keys::APP_UPDATE_AUTO)?.as_deref() != Some("0"))
}

/// An automatic question is asked only when the user allows it; the button
/// in the settings always may.
#[cfg_attr(not(feature = "updater"), allow(dead_code))]
fn may_ask(db: &Db, by_user: bool) -> CmdResult<bool> {
    Ok(by_user || auto(db)?)
}

fn settings(db: &Db, supported: bool) -> CmdResult<UpdateSettings> {
    Ok(UpdateSettings {
        version: env!("CARGO_PKG_VERSION"),
        supported,
        auto: auto(db)?,
        checked_at: db
            .get_meta(keys::APP_UPDATE_CHECKED)?
            .and_then(|t| t.parse().ok()),
    })
}

fn supported(app: &AppHandle) -> bool {
    #[cfg(feature = "updater")]
    return on::configured(app);
    #[cfg(not(feature = "updater"))]
    {
        let _ = app;
        false
    }
}

/// Downloaded installers, kept so "Sonra" does not download again at every
/// start. A file is only used after `good` (the signature check) accepted it,
/// every time it is read.
#[cfg_attr(not(feature = "updater"), allow(dead_code))]
struct Downloads(PathBuf);

#[cfg_attr(not(feature = "updater"), allow(dead_code))]
impl Downloads {
    fn file(&self, version: &str) -> PathBuf {
        self.0.join(format!("GTAForge-{version}.exe"))
    }

    fn get(&self, version: &str, good: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
        let file = self.file(version);
        let bytes = std::fs::read(&file).ok()?;
        if good(&bytes) {
            return Some(bytes);
        }
        tracing::warn!("a downloaded update is damaged, it is downloaded again");
        let _ = std::fs::remove_file(&file);
        None
    }

    /// Whole or not at all: written beside, then renamed. Older versions go.
    fn put(&self, version: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.clear();
        std::fs::create_dir_all(&self.0)?;
        let part = self.0.join("download.part");
        std::fs::write(&part, bytes)?;
        std::fs::rename(&part, self.file(version))
    }

    fn clear(&self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The right to update: the game is closed and no command is running. While
/// the guard lives, no new command starts (`commands::blocking` waits).
#[cfg_attr(not(feature = "updater"), allow(dead_code))]
fn may_update<'a>(
    work: &'a RwLock<()>,
    game: impl Fn() -> CmdResult<()>,
) -> CmdResult<RwLockWriteGuard<'a, ()>> {
    let guard = match work.try_write() {
        Ok(g) => g,
        Err(TryLockError::Poisoned(p)) => p.into_inner(),
        Err(TryLockError::WouldBlock) => {
            return Err(CommandError::new("E_APP_UPDATE_BUSY", "work in progress"));
        }
    };
    game()?;
    Ok(guard)
}

/// The owner tries an update before everybody gets it: with
/// `GTAFORGE_UPDATE_CHANNEL=test` in the environment the app reads
/// `latest-test.json` beside the usual file. The signature rules stay.
#[cfg_attr(not(feature = "updater"), allow(dead_code))]
fn channel_address(address: &str, channel: Option<&str>) -> Option<String> {
    (channel == Some("test")).then(|| address.replace("/latest.json", "/latest-test.json"))
}

#[tauri::command]
pub async fn app_update_settings(app: AppHandle) -> CmdResult<UpdateSettings> {
    blocking(app, |app, state| settings(&lock(&state.db), supported(app))).await
}

#[tauri::command]
pub async fn app_update_set_auto(app: AppHandle, on: bool) -> CmdResult<UpdateSettings> {
    blocking(app, move |app, state| {
        let db = lock(&state.db);
        db.set_meta(keys::APP_UPDATE_AUTO, if on { "1" } else { "0" })?;
        settings(&db, supported(app))
    })
    .await
}

/// Asked at every start (`by_user` false: never goes online when switched
/// off) and by the button in the settings.
#[tauri::command]
pub async fn app_update_check(app: AppHandle, by_user: bool) -> CmdResult<Answer> {
    #[cfg(feature = "updater")]
    return on::check(&app, by_user).await;
    #[cfg(not(feature = "updater"))]
    {
        let _ = (app, by_user);
        Ok(Answer::Off)
    }
}

/// The installer's window during an update speaks the language of the app
/// (read by `installer/hooks.nsh`).
#[cfg_attr(not(feature = "updater"), allow(dead_code))]
fn installer_language(language: &str) -> &'static str {
    match language {
        "en" => "/LANGUAGE=1033",
        _ => "/LANGUAGE=1055",
    }
}

/// Downloads `version` and checks its signature. Installs nothing. `language`
/// is the one of the app, for the installer.
#[tauri::command]
pub async fn app_update_download(
    app: AppHandle,
    version: String,
    language: String,
) -> CmdResult<()> {
    #[cfg(feature = "updater")]
    return on::download(&app, &version, &language).await;
    #[cfg(not(feature = "updater"))]
    {
        let _ = (app, version, language);
        Err(CommandError::new("E_APP_UPDATE", "switched off"))
    }
}

/// Installs the downloaded version the user agreed to; the app closes and the
/// installer starts it again. Refused while the game or any work is running.
#[tauri::command]
pub async fn app_update_install(app: AppHandle, version: String) -> CmdResult<()> {
    #[cfg(feature = "updater")]
    return on::install(app, version).await;
    #[cfg(not(feature = "updater"))]
    {
        let _ = (app, version);
        Err(CommandError::new("E_APP_UPDATE", "switched off"))
    }
}

#[cfg(feature = "updater")]
pub(crate) mod on {
    use std::sync::Mutex;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use gtaforge_core::db::keys;
    use tauri::{AppHandle, Manager};
    use tauri_plugin_updater::{Error, Update, UpdaterExt};

    use super::{
        Answer, AppUpdate, Downloads, News, channel_address, installer_language, may_ask,
        may_update,
    };
    use crate::AppState;
    use crate::commands::{CmdResult, CommandError, blocking, ensure_game_closed, lock};

    /// The downloaded update, its signature checked.
    #[derive(Default)]
    struct Ready(Mutex<Option<(Update, Vec<u8>)>>);

    pub(super) fn configured(app: &AppHandle) -> bool {
        app.config().plugins.0.contains_key("updater")
    }

    /// Without an address and a key there is nothing to register.
    pub(crate) fn register(app: &AppHandle) -> tauri::Result<()> {
        app.manage(Ready::default());
        if configured(app) {
            app.plugin(tauri_plugin_updater::Builder::new().build())?;
        }
        Ok(())
    }

    fn downloads(app: &AppHandle) -> Downloads {
        Downloads(app.state::<AppState>().paths.app_updates())
    }

    async fn find(app: &AppHandle, language: &str) -> Result<Option<Update>, Error> {
        // The time limit is for this question only, not for the download.
        let mut builder = app
            .updater_builder()
            .timeout(Duration::from_secs(10))
            .installer_arg(installer_language(language));
        let channel = std::env::var("GTAFORGE_UPDATE_CHANNEL").ok();
        let address = app.config().plugins.0["updater"]["endpoints"][0]
            .as_str()
            .and_then(|a| channel_address(a, channel.as_deref()))
            .and_then(|a| tauri::Url::parse(&a).ok());
        if let Some(address) = address {
            tracing::info!("looking for updates on the test channel");
            builder = builder.endpoints(vec![address])?;
        }
        builder.build()?.check().await
    }

    pub(super) async fn check(app: &AppHandle, by_user: bool) -> CmdResult<Answer> {
        let ask = blocking(app.clone(), move |_, state| {
            may_ask(&lock(&state.db), by_user)
        });
        if !configured(app) || !ask.await? {
            return Ok(Answer::Off);
        }
        let answer = match find(app, "").await {
            Ok(Some(u)) => Answer::Found {
                update: AppUpdate {
                    news: News::read(&u.raw_json),
                    version: u.version,
                },
            },
            Ok(None) => {
                // Also the installer of the version that runs now.
                downloads(app).clear();
                Answer::UpToDate
            }
            Err(e) => {
                tracing::info!(error = %e, "no answer about updates");
                return Ok(match e {
                    Error::Reqwest(e) if !e.is_decode() => Answer::Offline,
                    _ => Answer::Failed,
                });
            }
        };
        blocking(app.clone(), |_, state| {
            let now = SystemTime::now().duration_since(UNIX_EPOCH);
            let now = now.unwrap_or_default().as_secs().to_string();
            Ok(lock(&state.db).set_meta(keys::APP_UPDATE_CHECKED, &now)?)
        })
        .await?;
        Ok(answer)
    }

    fn failed(e: Error) -> CommandError {
        match e {
            Error::Reqwest(e) => CommandError::new("E_APP_UPDATE_OFFLINE", e),
            e => CommandError::new("E_APP_UPDATE", e),
        }
    }

    pub(super) async fn download(app: &AppHandle, version: &str, language: &str) -> CmdResult<()> {
        let ready = app.state::<Ready>();
        if matches!(&*lock(&ready.0), Some((u, _)) if u.version == version) {
            return Ok(());
        }
        if !configured(app) {
            return Err(CommandError::new("E_APP_UPDATE", "switched off"));
        }
        let mut update = find(app, language)
            .await
            .map_err(failed)?
            .filter(|u| u.version == version)
            .ok_or_else(|| CommandError::new("E_APP_UPDATE", "the version has changed"))?;
        // A connection that stopped answering must not wait for ever.
        update.timeout = Some(Duration::from_secs(30 * 60));
        let kept = downloads(app);
        let bytes = match kept.get(version, |b| update.verify(b).is_ok()) {
            Some(bytes) => bytes,
            None => {
                // Kept in memory until it is whole; checks the signature.
                let bytes = update.download(|_, _| {}, || {}).await.map_err(failed)?;
                if let Err(e) = kept.put(version, &bytes) {
                    tracing::warn!(error = %e, "the downloaded update could not be kept");
                }
                bytes
            }
        };
        tracing::info!(version, "an update is ready");
        *lock(&ready.0) = Some((update, bytes));
        Ok(())
    }

    pub(super) async fn install(app: AppHandle, version: String) -> CmdResult<()> {
        tauri::async_runtime::spawn_blocking(move || {
            let state = app.state::<AppState>();
            // Held until the app closes: nothing can start in between.
            let _guard = may_update(&state.work, ensure_game_closed)?;
            let ready = app.state::<Ready>();
            let ready = lock(&ready.0);
            let (update, bytes) = ready
                .as_ref()
                .filter(|(u, _)| u.version == version)
                .ok_or_else(|| CommandError::new("E_APP_UPDATE", "not downloaded"))?;
            tracing::info!(version, "starting the installer of the new version");
            // Checks the signature once more.
            update.install(bytes).map_err(failed)
        })
        .await
        .map_err(|e| CommandError::new("E_INTERNAL", e))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closed() -> CmdResult<()> {
        Ok(())
    }

    #[test]
    fn only_the_test_channel_reads_another_file() {
        let config = include_str!("../tauri.release.conf.json");
        let config: serde_json::Value = serde_json::from_str(config).expect("config");
        let address = config["plugins"]["updater"]["endpoints"][0]
            .as_str()
            .expect("address");
        for other in [None, Some(""), Some("1")] {
            assert_eq!(channel_address(address, other), None);
        }
        assert_eq!(
            channel_address(address, Some("test")).as_deref(),
            Some("https://raw.githubusercontent.com/Protkan1/gtaforge/updates/latest-test.json")
        );
    }

    #[test]
    fn the_installer_reads_the_language_it_is_given() {
        let hooks = include_str!("../installer/hooks.nsh");
        for language in ["tr", "en"] {
            let arg = installer_language(language);
            let (name, id) = arg.split_at("/LANGUAGE=".len());
            assert!(hooks.contains(&format!("\"{name}\"")), "{name}");
            assert!(hooks.contains(&format!("\"{id}\"")), "{id}");
        }
    }

    #[test]
    fn no_update_while_the_game_or_any_work_runs() {
        let work = RwLock::new(());
        let game = || Err(CommandError::new("E_GAME_RUNNING", "GTA5.exe"));
        assert_eq!(
            may_update(&work, game).expect_err("refused").code(),
            "E_GAME_RUNNING"
        );
        {
            let _install = work.read().expect("read");
            assert_eq!(
                may_update(&work, closed).expect_err("refused").code(),
                "E_APP_UPDATE_BUSY"
            );
        }
        let guard = may_update(&work, closed).expect("free");
        assert!(work.try_read().is_err(), "no work starts meanwhile");
        drop(guard);
        assert!(work.try_read().is_ok(), "a failed update frees the app");
    }

    #[test]
    fn the_automatic_question_follows_the_setting_and_the_button_always_asks() {
        let db = Db::open_in_memory().expect("db");
        let s = settings(&db, true).expect("settings");
        assert!(s.auto, "on by default");
        assert_eq!((s.version, s.checked_at), (env!("CARGO_PKG_VERSION"), None));
        assert!(may_ask(&db, false).expect("ask"));
        db.set_meta(keys::APP_UPDATE_AUTO, "0").expect("off");
        db.set_meta(keys::APP_UPDATE_CHECKED, "1700000000")
            .expect("time");
        let s = settings(&db, true).expect("settings");
        assert_eq!((s.auto, s.checked_at), (false, Some(1_700_000_000)));
        assert!(!may_ask(&db, false).expect("ask"), "never goes online");
        assert!(may_ask(&db, true).expect("ask"));
    }

    #[test]
    fn a_kept_download_is_used_only_when_it_is_whole() {
        let tmp = tempfile::tempdir().expect("tmp");
        let d = Downloads(tmp.path().join("updates"));
        let good = |b: &[u8]| b == b"installer";
        assert_eq!(d.get("1.0.0", good), None);
        // Cut off while writing: the part file is never taken for the whole.
        std::fs::create_dir_all(&d.0).expect("dir");
        std::fs::write(d.0.join("download.part"), b"insta").expect("part");
        assert_eq!(d.get("1.0.0", good), None);
        d.put("1.0.0", b"installer").expect("put");
        assert_eq!(d.get("1.0.0", good).as_deref(), Some(&b"installer"[..]));
        assert!(!d.0.join("download.part").exists());
        // Changed on the disk: thrown away.
        std::fs::write(d.file("1.0.0"), b"something else").expect("damage");
        assert_eq!(d.get("1.0.0", good), None);
        assert!(!d.file("1.0.0").exists());
        // Only the newest is kept.
        d.put("1.0.0", b"installer").expect("put");
        d.put("1.0.1", b"installer").expect("put");
        assert!(!d.file("1.0.0").exists());
        assert!(d.file("1.0.1").exists());
    }

    #[test]
    fn news_are_short_lines_in_both_languages_or_nothing() {
        let long = "ş".repeat(500);
        let m = serde_json::json!({"news": {"tr": ["Bir", 5, long], "en": vec!["x"; 50]}});
        let n = News::read(&m);
        assert_eq!(n.tr[0], "Bir");
        assert_eq!((n.tr.len(), n.tr[1].chars().count()), (2, News::CHARS));
        assert_eq!(n.en.len(), News::LINES);
        for m in [serde_json::json!({}), serde_json::json!({"news": "text"})] {
            assert_eq!(News::read(&m), News::default());
        }
    }
}
