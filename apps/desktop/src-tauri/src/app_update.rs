//! Updates of GTAForge itself (`docs/updater.md`).
//!
//! On in release builds only: they are built with the cargo feature `updater`
//! and `tauri.release.conf.json` (address and public key). Any other build
//! holds no updater code: the check answers "nothing" without going online.

use std::sync::{RwLock, RwLockWriteGuard, TryLockError};

use serde::Serialize;
use tauri::AppHandle;

use crate::commands::{CmdResult, CommandError};

/// A newer version the user can install.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdate {
    pub version: String,
    pub notes: Option<String>,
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

/// Asked once at every start. Offline, a server error or a switched-off
/// updater all answer `None`: the user is not told.
#[tauri::command]
pub async fn app_update_check(app: AppHandle) -> CmdResult<Option<AppUpdate>> {
    #[cfg(feature = "updater")]
    return Ok(on::check(&app).await);
    #[cfg(not(feature = "updater"))]
    {
        let _ = app;
        Ok(None)
    }
}

/// Installs the version the user agreed to; the app closes and the installer
/// starts it again. Refused while the game or any work is running.
#[tauri::command]
pub async fn app_update_install(app: AppHandle, version: String) -> CmdResult<()> {
    #[cfg(feature = "updater")]
    return on::install(&app, &version).await;
    #[cfg(not(feature = "updater"))]
    {
        let _ = (app, version);
        Err(CommandError::new("E_APP_UPDATE", "switched off"))
    }
}

#[cfg(feature = "updater")]
pub(crate) mod on {
    use std::time::Duration;

    use tauri::{AppHandle, Manager};
    use tauri_plugin_updater::{Update, UpdaterExt};

    use super::{AppUpdate, channel_address, may_update};
    use crate::AppState;
    use crate::commands::{CmdResult, CommandError, ensure_game_closed};

    fn configured(app: &AppHandle) -> bool {
        app.config().plugins.0.contains_key("updater")
    }

    /// Without an address and a key there is nothing to register.
    pub(crate) fn register(app: &AppHandle) -> tauri::Result<()> {
        if configured(app) {
            app.plugin(tauri_plugin_updater::Builder::new().build())?;
        }
        Ok(())
    }

    async fn find(app: &AppHandle) -> Result<Option<Update>, tauri_plugin_updater::Error> {
        if !configured(app) {
            return Ok(None);
        }
        // The time limit is for this question only, not for the download.
        let mut builder = app.updater_builder().timeout(Duration::from_secs(10));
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

    pub(super) async fn check(app: &AppHandle) -> Option<AppUpdate> {
        match find(app).await {
            Ok(u) => u.map(|u| AppUpdate {
                version: u.version,
                notes: u.body,
            }),
            Err(e) => {
                tracing::info!(error = %e, "no answer about updates");
                None
            }
        }
    }

    pub(super) async fn install(app: &AppHandle, version: &str) -> CmdResult<()> {
        let failed = |e: tauri_plugin_updater::Error| CommandError::new("E_APP_UPDATE", e);
        let state = app.state::<AppState>();
        // Asked before the download, so the user does not wait for nothing.
        drop(may_update(&state.work, ensure_game_closed)?);
        let update = find(app)
            .await
            .map_err(failed)?
            .filter(|u| u.version == version)
            .ok_or_else(|| CommandError::new("E_APP_UPDATE", "the version has changed"))?;
        // Checks the signature.
        let bytes = update.download(|_, _| {}, || {}).await.map_err(failed)?;
        // Held until the app closes: nothing can start in between.
        let _guard = may_update(&state.work, ensure_game_closed)?;
        tracing::info!(version, "starting the installer of the new version");
        update.install(bytes).map_err(failed)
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
}
