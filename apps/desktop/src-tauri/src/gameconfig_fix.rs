//! Doctor's "Kenara al ve doğrusunu kur" for the gameconfig
//! (`gtaforge_core::gameconfig_check`).

use std::path::PathBuf;

use gtaforge_core::deps::{Dependency, Release, dropped::GAMECONFIG, install};
use gtaforge_core::gameconfig_check::{self as check, Aside, Fault, Faulty, Findings};
use gtaforge_core::journal::{Journal, Plan};
use gtaforge_core::limits::BuildLimits;
use serde::Serialize;
use tauri::AppHandle;

use crate::AppState;
use crate::commands::{
    CmdResult, CommandError, backups, blocking, current_game, download_release, ensure_game_closed,
    lock, set_limits_managed,
};

/// Which gameconfig the button installs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Right {
    /// GTAForge's own (A32): limits are managed, and cars are installed or it
    /// was there before.
    Gtaforge,
    /// The community file for this game build.
    Community,
}

/// Shown before anything happens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FixPreview {
    aside: Vec<Faulty>,
    keep: Option<String>,
    install: Option<Right>,
}

fn limits_of(build: Option<u32>) -> Option<BuildLimits> {
    build.and_then(gtaforge_core::limits::for_build)
}

pub(crate) fn findings(state: &AppState) -> CmdResult<Findings> {
    let game = current_game(state)?;
    let pin = limits_of(game.build).map(|l| l.gameconfig_sha256);
    Ok(check::check(&lock(&state.db), &game.root, pin.as_deref())?)
}

pub(crate) fn preview(state: &AppState) -> CmdResult<FixPreview> {
    let found = findings(state)?;
    let build = current_game(state)?.build;
    let install = if found.keep.is_some() {
        None
    } else {
        // Refused before anything moves when no gameconfig is known for
        // this game version.
        let dep = crate::commands::dependency(state, GAMECONFIG)?;
        install::gameconfig_release(dep, build)?;
        let db = lock(&state.db);
        let own = gtaforge_core::gameconfig::managed(&db)
            && limits_of(build).is_some()
            && (gtaforge_core::mod_install::installed_usage(&db)?.cars > 0
                || matches!(gtaforge_core::gameconfig::installed(&db), Ok(Some(_))));
        Some(if own {
            Right::Gtaforge
        } else {
            Right::Community
        })
    };
    Ok(FixPreview {
        aside: found.faulty,
        keep: found.keep,
        install,
    })
}

type Fetch<'a> = &'a dyn Fn(&Dependency, &Release) -> CmdResult<PathBuf>;

/// The community file, verified: from the cache, from a package in the game,
/// or downloaded.
fn source(state: &AppState, fetch: Fetch<'_>) -> CmdResult<PathBuf> {
    let game = current_game(state)?;
    let dep = crate::commands::dependency(state, GAMECONFIG)?;
    let release = install::gameconfig_release(dep, game.build)?;
    let sha = release.sha256.clone().unwrap_or_default();
    let cache = state.paths.gameconfig_cache();
    let cached = cache.join(format!("{sha}.xml"));
    let good = |p: &PathBuf| gtaforge_core::hash::sha256_file(p).is_ok_and(|s| s == sha);
    if let Some(l) = limits_of(game.build).filter(|l| l.gameconfig_sha256 == sha) {
        let _ = gtaforge_core::gameconfig::pinned_source(&game.root, &cache, &l);
    }
    if !good(&cached) {
        let file = fetch(dep, release)?;
        let io = |e: std::io::Error| CommandError::new("E_IO", e);
        std::fs::create_dir_all(&cache).map_err(io)?;
        std::fs::copy(file, &cached).map_err(io)?;
        if !good(&cached) {
            let _ = std::fs::remove_file(&cached);
            return Err(CommandError::new("E_HASH_MISMATCH", "gameconfig"));
        }
    }
    Ok(cached)
}

fn install_right(state: &AppState, right: Right, file: &std::path::Path) -> CmdResult<()> {
    if right == Right::Gtaforge {
        return set_limits_managed(state, true).map(|_| ());
    }
    let game = current_game(state)?;
    let dep = crate::commands::dependency(state, GAMECONFIG)?;
    let staging = state.paths.root().join("cache").join("staging");
    let prepared = install::prepare_gameconfig(dep, game.build, file, &game.root, false, &staging)?;
    let install::Prepared::Copy { plan, preview } = prepared else {
        return Err(CommandError::new("E_NOT_INSTALLABLE", GAMECONFIG));
    };
    let db = lock(&state.db);
    let journal = Journal::new(&db, backups(&db, state));
    install::install(&journal, &db, &game.root, &plan, &preview)?;
    Ok(())
}

/// Puts the faulty ones aside and installs the right one. Nothing moves
/// before its file is here; when installing fails, everything comes back.
pub(crate) fn fix(state: &AppState, fetch: Fetch<'_>) -> CmdResult<FixPreview> {
    ensure_game_closed()?;
    let p = preview(state)?;
    if p.aside.is_empty() {
        return Ok(p);
    }
    let game = current_game(state)?;
    let file = p.install.map(|_| source(state, fetch)).transpose()?;
    let paths: Vec<String> = p.aside.iter().map(|f| f.path.clone()).collect();
    let tx = {
        let db = lock(&state.db);
        let journal = Journal::new(&db, backups(&db, state));
        let plan = Plan {
            kind: "gameconfig-aside".into(),
            label: format!("Put aside {}", paths.join(", ")),
            ops: check::aside_ops(&game.root, &p.aside)?,
            ..Default::default()
        };
        let tx = journal.apply(&game.root, &plan)?;
        let mut list = check::asides(&db)?;
        list.push(Aside {
            tx: tx.clone(),
            paths,
        });
        check::set_asides(&db, &list)?;
        tx
    };
    if let (Some(right), Some(file)) = (p.install, &file)
        && let Err(e) = install_right(state, right, file)
    {
        tracing::warn!(
            code = e.code(),
            "the right gameconfig was not installed; putting back"
        );
        let db = lock(&state.db);
        Journal::new(&db, backups(&db, state)).revert(&tx, false)?;
        let mut list = check::asides(&db)?;
        list.retain(|a| a.tx != tx);
        check::set_asides(&db, &list)?;
        return Err(e);
    }
    tracing::info!(%tx, aside = p.aside.len(), install = ?p.install, "gameconfig put right");
    Ok(p)
}

/// Puts back what the last press took out. A path that exists again is left
/// alone and stays in the backups.
pub(crate) fn undo(state: &AppState) -> CmdResult<Vec<String>> {
    ensure_game_closed()?;
    let game = current_game(state)?;
    let db = lock(&state.db);
    let mut list = check::asides(&db)?;
    let last = list
        .pop()
        .ok_or_else(|| CommandError::new("E_NOT_INSTALLED", "nothing aside"))?;
    if last.paths.iter().any(|p| game.root.join(p).exists()) {
        return Err(CommandError::new(
            "E_GAMECONFIG_IN_THE_WAY",
            last.paths.join(", "),
        ));
    }
    let journal = Journal::new(&db, backups(&db, state));
    journal.revert(&last.tx, false)?;
    check::set_asides(&db, &list)?;
    Ok(last.paths)
}

/// Doctor's lines. The button is on the first one; it settles all of them.
pub(crate) fn doctor_checks(state: &AppState) -> Vec<gtaforge_core::doctor::Check> {
    let Ok(found) = findings(state) else {
        return Vec::new();
    };
    let aside = check::asides(&lock(&state.db)).unwrap_or_default();
    let of = |fault: Fault| -> Vec<String> {
        found
            .faulty
            .iter()
            .filter(|f| f.fault == fault)
            .map(|f| f.path.clone())
            .collect()
    };
    gtaforge_core::doctor::gameconfig_checks(
        &found.working,
        &of(Fault::NoInstallXml),
        &of(Fault::Broken),
        aside.last().map(|a| a.paths.as_slice()),
    )
}

#[tauri::command]
pub async fn gameconfig_fix_preview(app: AppHandle) -> CmdResult<FixPreview> {
    blocking(app, |_, state| preview(state)).await
}

#[tauri::command]
pub async fn gameconfig_fix(app: AppHandle) -> CmdResult<FixPreview> {
    blocking(app, |app, state| {
        fix(state, &|dep, release| {
            download_release(app, state, &dep.id, release)
        })
    })
    .await
}

#[tauri::command]
pub async fn gameconfig_fix_undo(app: AppHandle) -> CmdResult<Vec<String>> {
    blocking(app, |_, state| undo(state)).await
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gtaforge_core::deps::Manifest;
    use gtaforge_core::game::{GameEdition, GameInstall};

    use super::*;

    const GOOD: &str =
        "<A><Item><PoolName>chandlingobject</PoolName><PoolSize value=\"2500\"/></Item></A>";

    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, text).expect("write");
    }

    /// Every file below `lml/`, with its content.
    fn tree(root: &Path) -> Vec<(String, Vec<u8>)> {
        let (files, _) = gtaforge_core::mod_install::walk_folder(root, "lml").expect("walk");
        let mut out: Vec<_> = files
            .into_iter()
            .map(|(rel, _)| {
                let b = std::fs::read(root.join(&rel)).expect("read");
                (rel, b)
            })
            .collect();
        out.sort();
        out
    }

    /// A game with two unknown packages and a loose file; `pin` is the
    /// community file's hash in the manifest.
    fn state(tmp: &Path, build: u32, pin: &str) -> (AppState, PathBuf) {
        let root = tmp.join("game");
        put(&root, "GTA5.exe", "exe");
        let game = GameInstall {
            root: root.clone(),
            edition: GameEdition::Legacy,
            sources: Vec::new(),
            exe_version: None,
            build: Some(build),
        };
        for (name, config) in [("one", "<A/>"), ("gameconfig", &*GOOD.replace("2500", "7"))] {
            let xml = gtaforge_core::gameconfig::community_install_xml(3889);
            put(&root, &format!("lml/{name}/install.xml"), &xml);
            let rel = format!("lml/{name}/versions/3889/gameconfig.xml");
            put(&root, &rel, config);
        }
        put(&root, "lml/gameconfig.xml", GOOD);
        let mut s = AppState::for_test(&tmp.join("app"), Some(game));
        let mut m = Manifest::embedded().expect("manifest");
        let dep = m
            .dependencies
            .iter_mut()
            .find(|d| d.id == GAMECONFIG)
            .expect("dep");
        dep.releases[0].sha256 = Some(pin.into());
        s.manifest = m;
        (s, root)
    }

    fn sha(text: &str) -> String {
        gtaforge_core::hash::sha256_bytes(text.as_bytes())
    }

    fn no_fetch(_: &Dependency, _: &Release) -> CmdResult<PathBuf> {
        Err(CommandError::new("E_DOWNLOAD", "offline"))
    }

    #[test]
    fn a_single_working_package_stays_and_the_rest_goes_aside_and_back() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (s, root) = state(tmp.path(), 3889, &sha(GOOD));
        let before = tree(&root);
        let p = fix(&s, &no_fetch).expect("nothing to download");
        assert_eq!(p.keep.as_deref(), Some("lml/gameconfig"));
        assert_eq!((p.aside.len(), p.install), (2, None));
        assert!(!root.join("lml/one").exists() && !root.join("lml/gameconfig.xml").exists());
        let checks = doctor_checks(&s);
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].code, "aside");
        undo(&s).expect("undo");
        assert_eq!(tree(&root), before);
        assert!(check::asides(&lock(&s.db)).expect("list").is_empty());
    }

    #[test]
    fn the_right_one_is_downloaded_first_and_a_failure_changes_nothing() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (s, root) = state(tmp.path(), 3889, &sha(GOOD));
        put(&root, "lml/gameconfig/versions/3889/gameconfig.xml", "<A");
        let before = tree(&root);
        assert_eq!(
            fix(&s, &no_fetch).expect_err("offline").code(),
            "E_DOWNLOAD"
        );
        assert_eq!(tree(&root), before);

        let file = tmp.path().join("download");
        std::fs::write(&file, "other").expect("write");
        let wrong = |_: &Dependency, _: &Release| Ok(file.clone());
        assert_eq!(fix(&s, &wrong).expect_err("hash").code(), "E_HASH_MISMATCH");
        assert_eq!(tree(&root), before);

        std::fs::write(&file, GOOD).expect("write");
        let p = fix(&s, &wrong).expect("fix");
        assert_eq!((p.aside.len(), p.install), (3, Some(Right::Community)));
        let names: Vec<String> = tree(&root).into_iter().map(|x| x.0).collect();
        assert_eq!(
            names,
            [
                "lml/gameconfig/install.xml",
                "lml/gameconfig/versions/3889/gameconfig.xml"
            ]
        );
        assert!(findings(&s).expect("check").faulty.is_empty());
        // The new one is where an old one was: undo says so and does nothing.
        let after = tree(&root);
        assert_eq!(
            undo(&s).expect_err("in the way").code(),
            "E_GAMECONFIG_IN_THE_WAY"
        );
        assert_eq!(tree(&root), after);
        let db = lock(&s.db);
        let journal = Journal::new(&db, backups(&db, &s));
        install::uninstall(&journal, &db, GAMECONFIG, false).expect("uninstall");
        drop(db);
        undo(&s).expect("undo");
        assert_eq!(tree(&root), before);
    }

    #[test]
    fn a_failed_install_brings_the_old_ones_back() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (s, root) = state(tmp.path(), 3889, &sha(GOOD));
        put(&root, "lml/gameconfig/versions/3889/gameconfig.xml", "<A");
        let before = tree(&root);
        let file = tmp.path().join("download");
        std::fs::write(&file, GOOD).expect("write");
        // Staging cannot be made: a file is where its folder goes.
        put(s.paths.root(), "cache/staging", "x");
        fix(&s, &|_, _| Ok(file.clone())).expect_err("staging");
        assert_eq!(tree(&root), before);
        assert!(check::asides(&lock(&s.db)).expect("list").is_empty());
    }

    #[test]
    fn an_unknown_game_version_is_refused_before_anything_moves() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (s, root) = state(tmp.path(), 1, &sha(GOOD));
        std::fs::remove_dir_all(root.join("lml/gameconfig")).expect("rm");
        let before = tree(&root);
        let e = fix(&s, &no_fetch).expect_err("no release");
        assert_eq!(e.code(), "E_GAMECONFIG_NO_RELEASE");
        assert_eq!(tree(&root), before);
    }
}
