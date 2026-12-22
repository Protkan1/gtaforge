//! Dependency downloads dropped on the Install screen (release blockers 34,
//! 35, 43) and the Enhanced ASI loader put aside from Doctor. Thin commands
//! over `gtaforge_core::deps::dropped`.

use std::path::Path;

use gtaforge_core::db::Db;
use gtaforge_core::deps::dropped::{self, Choices, DropReport, Dropped, Found, Present};
use gtaforge_core::deps::install;
use gtaforge_core::game::{GameInstall, RealGameFs};
use gtaforge_core::journal::{Journal, Op, Plan};
use serde::Serialize;
use tauri::AppHandle;

use crate::AppState;
use crate::commands::{CmdResult, CommandError, blocking, current_game, ensure_game_closed, lock};

/// What of the last drop was no mod.
#[derive(Debug, Default)]
pub struct DroppedBatch {
    pub deps: Vec<Found>,
    /// A lone `gameconfig.xml` was dropped.
    pub bare_gameconfig: bool,
}

fn staging(state: &AppState) -> std::path::PathBuf {
    state
        .paths
        .root()
        .join("cache")
        .join("staging")
        .join("dropped")
}

fn pinned_gameconfig(game: &GameInstall) -> Option<String> {
    game.build
        .and_then(gtaforge_core::limits::for_build)
        .map(|l| l.gameconfig_sha256)
}

/// Takes the dependency downloads out of a drop, before anything reaches
/// the mod store; returns the paths that are mods.
pub(crate) fn take(state: &AppState, paths: Vec<String>) -> CmdResult<Vec<String>> {
    let game = crate::commands::game_now(state);
    let pin = game.as_ref().and_then(pinned_gameconfig);
    let root = staging(state);
    let mut out = DroppedBatch::default();
    let mut rest = Vec::new();
    for p in paths {
        match dropped::recognise(
            Path::new(&p),
            &state.manifest,
            &root,
            pin.as_deref(),
            &gtaforge_core::game::pe_product,
        ) {
            Ok(Some(Dropped::Dependency(f))) => {
                tracing::info!(dep = %f.dep_id, version = %f.version, known = f.known, "dependency download recognised");
                out.deps.push(*f);
            }
            Ok(Some(Dropped::BareGameconfig)) => out.bare_gameconfig = true,
            Ok(None) => rest.push(p),
            Err(e) => {
                tracing::warn!(error = %e, "dependency check failed; read as a mod");
                rest.push(p);
            }
        }
    }
    out.deps = dropped::in_order(out.deps);
    if !out.deps.is_empty() && game.is_none() {
        return Err(CommandError::new("E_NO_GAME", "no game selected"));
    }
    *lock(&state.dropped) = out;
    Ok(rest)
}

/// Forgets the recognised downloads and their unpacked files.
pub(crate) fn clear(state: &AppState) {
    *lock(&state.dropped) = DroppedBatch::default();
    let _ = std::fs::remove_dir_all(staging(state));
}

fn present(state: &AppState, db: &Db, game: &GameInstall, id: &str) -> CmdResult<Present> {
    let journal = Journal::new(db, crate::commands::backups(db, state));
    Ok(Present {
        ours: install::own_files(&journal, db, &game.root, id)?,
        managed_gameconfig: matches!(gtaforge_core::gameconfig::installed(db), Ok(Some(_))),
        gameconfigs: gtaforge_core::gameconfig::other_mods(
            &game.root,
            pinned_gameconfig(game).as_deref(),
        ),
    })
}

/// The recognised downloads as the report shows them.
pub(crate) fn reports(state: &AppState, game: &GameInstall) -> CmdResult<Vec<DropReport>> {
    let found = lock(&state.dropped).deps.clone();
    let db = lock(&state.db);
    found
        .iter()
        .map(|f| {
            Ok(dropped::report(
                f,
                &game.root,
                game.build,
                &present(state, &db, game, &f.dep_id)?,
            ))
        })
        .collect()
}

/// A ticked download with its boxes.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub id: String,
    #[serde(default)]
    pub choices: Choices,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepDone {
    pub id: String,
    pub name: String,
    pub version: String,
}

/// Installs the ticked downloads (LML first), each as its own journal
/// transaction. Called before the mods of the same drop are installed.
#[tauri::command]
pub async fn deps_install_dropped(app: AppHandle, picks: Vec<Pick>) -> CmdResult<Vec<DepDone>> {
    blocking(app, move |_, state| install_dropped(state, &picks)).await
}

pub(crate) fn install_dropped(state: &AppState, picks: &[Pick]) -> CmdResult<Vec<DepDone>> {
    ensure_game_closed()?;
    let game = current_game(state)?;
    let found = lock(&state.dropped).deps.clone();
    let mut done = Vec::new();
    for f in &found {
        let Some(pick) = picks.iter().find(|p| p.id == f.dep_id) else {
            continue;
        };
        {
            let db = lock(&state.db);
            let here = present(state, &db, &game, &f.dep_id)?;
            let (plan, preview) = dropped::plan(f, &game.root, &here, pick.choices)?;
            if !plan.ops.is_empty() {
                let journal = Journal::new(&db, crate::commands::backups(&db, state));
                let tx = install::install(&journal, &db, &game.root, &plan, &preview)?;
                tracing::info!(%tx, dep = %f.dep_id, version = %f.version, "dependency installed from a drop");
            }
            done.push(DepDone {
                id: f.dep_id.clone(),
                name: f.name.clone(),
                version: preview.version,
            });
        }
        lock(&state.dropped).deps.retain(|d| d.dep_id != f.dep_id);
    }
    if lock(&state.batch).is_empty() {
        clear(state);
        lock(&state.db).delete_meta(gtaforge_core::db::keys::PENDING_ANALYSIS)?;
    }
    Ok(done)
}

/// The most recent dependency GTAForge installed (id, name, when), unless
/// its files are put aside for GTAForge's own gameconfig.
pub(crate) fn last_dependency(
    state: &AppState,
    db: &Db,
) -> CmdResult<Option<(String, String, i64)>> {
    let managed = matches!(gtaforge_core::gameconfig::installed(db), Ok(Some(_)));
    Ok(install::newest_first(db)?
        .into_iter()
        .find(|(id, _)| !(managed && id == dropped::GAMECONFIG))
        .map(|(id, at)| {
            let name = state
                .manifest
                .get(&id)
                .map_or_else(|| id.clone(), |d| d.name.clone());
            (id, name, at)
        }))
}

// ------------------------------------------------ Enhanced ASI loader

/// Meta key: the transaction that put the Enhanced ASI loader aside.
const ASIDE_KEY: &str = "enhanced_loader_aside";

pub(crate) fn loader_aside(db: &Db) -> Option<String> {
    db.get_meta(ASIDE_KEY).ok().flatten()
}

/// Takes the Enhanced edition's ASI loader out of a Legacy folder. The
/// journal keeps it with the backups; [`restore_loader`] puts it back.
#[tauri::command]
pub async fn enhanced_loader_aside(app: AppHandle) -> CmdResult<()> {
    blocking(app, move |_, state| put_loader_aside(state)).await
}

pub(crate) fn put_loader_aside(state: &AppState) -> CmdResult<()> {
    ensure_game_closed()?;
    let game = current_game(state)?;
    let files = gtaforge_core::doctor::enhanced_asi_loaders(&RealGameFs::new(&game.root));
    if game.edition != gtaforge_core::game::GameEdition::Legacy || files.is_empty() {
        return Err(CommandError::new("E_NOT_INSTALLED", "no Enhanced loader"));
    }
    let db = lock(&state.db);
    let journal = Journal::new(&db, crate::commands::backups(&db, state));
    let plan = Plan {
        kind: "enhanced-loader-aside".into(),
        label: format!("Put aside {}", files.join(", ")),
        ops: files.into_iter().map(|rel| Op::Remove { rel }).collect(),
        ..Default::default()
    };
    let tx = journal.apply(&game.root, &plan)?;
    db.set_meta(ASIDE_KEY, &tx)?;
    tracing::info!(%tx, "Enhanced ASI loader put aside");
    Ok(())
}

#[tauri::command]
pub async fn enhanced_loader_restore(app: AppHandle) -> CmdResult<()> {
    blocking(app, move |_, state| restore_loader(state)).await
}

pub(crate) fn restore_loader(state: &AppState) -> CmdResult<()> {
    ensure_game_closed()?;
    let db = lock(&state.db);
    let tx =
        loader_aside(&db).ok_or_else(|| CommandError::new("E_NOT_INSTALLED", "nothing aside"))?;
    let journal = Journal::new(&db, crate::commands::backups(&db, state));
    journal.revert(&tx, false)?;
    db.delete_meta(ASIDE_KEY)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use gtaforge_core::deps::dropped::DropState;

    use super::*;
    use crate::mods::{analyze_paths, rollback_last_in};

    fn zip(path: &Path, entries: &[(&str, &[u8])]) -> String {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).expect("create"));
        for (n, b) in entries {
            w.start_file(*n, zip::write::SimpleFileOptions::default())
                .expect("start");
            w.write_all(b).expect("write");
        }
        w.finish().expect("finish");
        path.to_string_lossy().into_owned()
    }

    const LML: &[(&str, &[u8])] = &[
        ("ModLoader/vfs.dll", b"vfs"),
        ("ModLoader/version.dll", b"version"),
        ("ModLoader/lml/_MODS GO HERE", b""),
    ];

    fn state(tmp: &Path) -> AppState {
        let root = tmp.join("game");
        std::fs::create_dir_all(&root).expect("mkdir");
        std::fs::write(root.join("GTA5.exe"), b"exe").expect("exe");
        let game = GameInstall {
            root,
            edition: gtaforge_core::game::GameEdition::Legacy,
            sources: Vec::new(),
            exe_version: None,
            build: Some(3889),
        };
        AppState::for_test(&tmp.join("app"), Some(game))
    }

    /// LML and a car in one drop: LML never reaches the store, the car's
    /// report does not ask for it once it is installed, and "undo the last
    /// install" takes LML back.
    #[test]
    fn a_dependency_in_the_drop_is_installed_and_undone() {
        let tmp = tempfile::tempdir().expect("tmp");
        let s = state(tmp.path());
        let car = tmp.path().join("jdcar");
        std::fs::create_dir_all(&car).expect("mkdir");
        std::fs::write(car.join("dlc.rpf"), crate::mods::tests::car_pack("jdcar")).expect("car");
        let car = car.to_string_lossy().into_owned();
        let lml = zip(&tmp.path().join("lml.zip"), LML);
        let r = analyze_paths(&s, vec![lml, car.clone()], &[], &|_| {}).expect("analyse");
        assert_eq!((r.mods.len(), r.deps.len()), (1, 1));
        assert_eq!(r.deps[0].state, DropState::New);
        assert!(r.lml_missing && !r.bare_gameconfig);
        let store = std::fs::read_dir(s.paths.mod_store()).expect("store");
        assert_eq!(store.count(), 1, "only the car");

        let pick = Pick {
            id: "lml".into(),
            choices: Choices::default(),
        };
        let done = install_dropped(&s, &[pick]).expect("install");
        assert_eq!(done[0].id, "lml");
        let vfs = tmp.path().join("game/vfs.dll");
        assert!(vfs.is_file());
        assert_eq!(lock(&s.batch).len(), 1, "the car still waits");
        let r = analyze_paths(&s, vec![car], &[], &|_| {}).expect("again");
        assert!(!r.lml_missing && r.deps.is_empty());

        assert_eq!(rollback_last_in(&s, &|_| {}).expect("undo"), 1);
        assert!(!vfs.exists());
    }

    #[test]
    fn a_lone_gameconfig_is_reported_without_a_mod() {
        let tmp = tempfile::tempdir().expect("tmp");
        let s = state(tmp.path());
        let xml = tmp.path().join("gameconfig.xml");
        std::fs::write(&xml, b"<CGameConfig/>").expect("xml");
        let r = analyze_paths(&s, vec![xml.to_string_lossy().into_owned()], &[], &|_| {})
            .expect("analyse");
        assert!(r.bare_gameconfig);
        assert!(r.mods.is_empty() && r.failures.is_empty() && r.deps.is_empty());
    }

    #[test]
    fn the_enhanced_loader_goes_aside_and_comes_back() {
        let tmp = tempfile::tempdir().expect("tmp");
        let s = state(tmp.path());
        let dll = tmp.path().join("game/xinput1_4.dll");
        let mut b = b"MZ".to_vec();
        b.extend(
            "GTA V ENHANCED Asi loader"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        std::fs::write(&dll, &b).expect("dll");
        put_loader_aside(&s).expect("aside");
        assert!(!dll.exists() && loader_aside(&lock(&s.db)).is_some());
        restore_loader(&s).expect("back");
        assert_eq!(std::fs::read(&dll).expect("read"), b);
        assert!(loader_aside(&lock(&s.db)).is_none());
    }
}
