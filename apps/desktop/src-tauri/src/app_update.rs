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

    use super::{AppUpdate, may_update};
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
        app.updater_builder()
            .timeout(Duration::from_secs(10))
            .build()?
            .check()
            .await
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

    /// The updater library itself accepts a real signed build: address,
    /// installer kind, key and signed version. `GTAFORGE_SIGNED_BUILD` is a
    /// folder with the CI's `latest.json` and installer.
    #[cfg(feature = "updater")]
    #[test]
    #[ignore = "needs a signed build via GTAFORGE_SIGNED_BUILD"]
    fn a_signed_build_is_accepted() {
        use std::io::{BufRead, BufReader, Write};
        use tauri_plugin_updater::UpdaterExt;

        let dir = std::env::var("GTAFORGE_SIGNED_BUILD").expect("folder");
        let dir = std::path::PathBuf::from(dir);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("addr"));
        let text = std::fs::read_to_string(dir.join("latest.json")).expect("latest.json");
        let mut json: serde_json::Value = serde_json::from_str(&text).expect("json");
        let version = json["version"].as_str().expect("version").to_string();
        let url = &mut json["platforms"]["windows-x86_64-nsis"]["url"];
        let name = url
            .as_str()
            .and_then(|u| u.rsplit('/').next())
            .expect("url")
            .to_string();
        let exe = std::fs::read(dir.join(&name)).expect("installer");
        *url = format!("{base}/{name}").into();
        let size = exe.len();
        std::thread::spawn(move || {
            for s in listener.incoming() {
                let mut s = s.expect("connection");
                let mut line = String::new();
                let mut r = BufReader::new(s.try_clone().expect("clone"));
                r.read_line(&mut line).expect("request");
                let mut rest = String::new();
                while r.read_line(&mut rest).expect("header") > 2 {
                    rest.clear();
                }
                let body = if line.contains("latest.json") {
                    json.to_string().into_bytes()
                } else {
                    exe.clone()
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                s.write_all(head.as_bytes()).expect("head");
                s.write_all(&body).expect("body");
            }
        });

        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.release.conf.json")).expect("config");
        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context
            .config_mut()
            .plugins
            .0
            .insert("updater".into(), config["plugins"]["updater"].clone());
        let app = tauri::test::mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .expect("app");
        let updater = |target: &str| {
            app.updater_builder()
                .endpoints(vec![format!("{base}/latest.json").parse().expect("url")])
                .expect("endpoint")
                .target(target)
                .build()
                .expect("updater")
        };
        tauri::async_runtime::block_on(async {
            let mut update = updater("windows-x86_64-nsis")
                .check()
                .await
                .expect("check")
                .expect("newer than the test app");
            assert_eq!(update.version, version);
            let bytes = update.download(|_, _| {}, || {}).await.expect("signature");
            assert_eq!(bytes.len(), size);
            // The same file under another version number is refused.
            update.version = "99.0.0".into();
            assert!(update.download(|_, _| {}, || {}).await.is_err());
            // An MSI copy is not offered the NSIS installer.
            assert!(updater("windows-x86_64-msi").check().await.is_err());
        });
    }
}
