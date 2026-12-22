//! Commands of the "Oyun açılmıyor" helper (`gtaforge_core::launch_check`,
//! docs/launch-check.md).

use std::sync::atomic::Ordering;

use gtaforge_core::db::Db;
use gtaforge_core::journal::Journal;
use gtaforge_core::launch_check::{self as check, Off, Outcome, Run};
use serde::Serialize;
use tauri::AppHandle;

use crate::AppState;
use crate::commands::{
    CmdResult, CommandError, backups, blocking, current_game, ensure_game_closed, lock,
};

/// `ensure_game_closed`, or a stand-in in tests.
type Closed = fn() -> CmdResult<()>;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchCheck {
    /// Off now, in order; the last one is what the question is about.
    off: Vec<Off>,
    /// The answers led here; stays until the user closes it.
    outcome: Option<Outcome>,
    /// Something still has to be put back, as soon as the game is closed.
    waiting: bool,
    /// Why putting back failed, if it did.
    error: Option<String>,
}

fn put_back(state: &AppState, db: &Db, closed: Closed) -> CmdResult<()> {
    if check::is_open(db)? {
        closed()?;
        let n = check::restore(&Journal::new(db, backups(db, state)))?;
        tracing::info!(groups = n, "launch check: everything put back");
    }
    // The outcome stays to be read; an unfinished run is over.
    let run = check::load(db)?.filter(|r| r.outcome.is_some());
    check::save(db, run.as_ref())?;
    state.launch_check.store(false, Ordering::Relaxed);
    Ok(())
}

/// The state now. A run that is over, or was left behind by a closed
/// program, is put back here once the game is closed.
pub(crate) fn status(state: &AppState, closed: Closed) -> CmdResult<LaunchCheck> {
    let db = lock(&state.db);
    let live = state.launch_check.load(Ordering::Relaxed);
    let run = check::load(&db)?.unwrap_or_default();
    let mut out = LaunchCheck::default();
    if !live || run.outcome.is_some() {
        if let Err(e) = put_back(state, &db, closed) {
            out.waiting = true;
            out.error = Some(e.code().to_owned()).filter(|c| c != "E_GAME_RUNNING");
        }
    } else {
        out.off = run.off;
    }
    out.outcome = run.outcome;
    Ok(out)
}

/// Starts, or answers "Hayır": the next group goes off too.
pub(crate) fn next(state: &AppState, closed: Closed) -> CmdResult<LaunchCheck> {
    closed()?;
    let game = current_game(state)?;
    {
        let db = lock(&state.db);
        let live = state.launch_check.load(Ordering::Relaxed);
        if !live {
            // Leftovers first: groups are read from the complete game.
            put_back(state, &db, closed)?;
        }
        let mut run = if live {
            check::load(&db)?.unwrap_or_default()
        } else {
            Run::default()
        };
        let left = check::groups(&db, &game.root, &state.manifest)?;
        // A group whose files came back by themselves is not tried twice.
        let off = left
            .into_iter()
            .find(|o| run.off.iter().all(|x| x.layer != o.layer));
        if let Some(off) = off {
            let journal = Journal::new(&db, backups(&db, state));
            check::turn_off(&journal, &game.root, &state.paths.build_dir(), &off)?;
            tracing::info!(layer = ?off.layer, files = off.files.len(), "launch check: group off");
            state.launch_check.store(true, Ordering::Relaxed);
            run.off.push(off);
        } else if run.off.is_empty() {
            return Err(CommandError::new(
                "E_LAUNCH_CHECK_EMPTY",
                "nothing to turn off",
            ));
        } else {
            run.outcome = Some(Outcome { culprit: None });
        }
        check::save(&db, Some(&run))?;
    }
    status(state, closed)
}

/// "Evet": the game started, so the group turned off last is the one.
pub(crate) fn opened(state: &AppState, closed: Closed) -> CmdResult<LaunchCheck> {
    {
        let db = lock(&state.db);
        let mut run = check::load(&db)?.unwrap_or_default();
        let Some(last) = run.off.last().cloned() else {
            return Err(CommandError::new("E_LAUNCH_CHECK_EMPTY", "not running"));
        };
        tracing::info!(layer = ?last.layer, "launch check: the game started");
        run.outcome = Some(Outcome {
            culprit: Some(last),
        });
        check::save(&db, Some(&run))?;
    }
    status(state, closed)
}

/// "Vazgeç", and closing a result.
pub(crate) fn stop(state: &AppState, closed: Closed) -> CmdResult<LaunchCheck> {
    check::save(&lock(&state.db), None)?;
    state.launch_check.store(false, Ordering::Relaxed);
    status(state, closed)
}

/// The window closes: put back now if the game is closed; else the next
/// start does it.
pub(crate) fn on_exit(state: &AppState) {
    let db = lock(&state.db);
    if let Err(e) = put_back(state, &db, ensure_game_closed) {
        tracing::warn!(code = e.code(), "launch check: put back at the next start");
    }
}

#[tauri::command]
pub async fn launch_check_state(app: AppHandle) -> CmdResult<LaunchCheck> {
    blocking(app, |_, state| status(state, ensure_game_closed)).await
}

#[tauri::command]
pub async fn launch_check_next(app: AppHandle) -> CmdResult<LaunchCheck> {
    blocking(app, |_, state| next(state, ensure_game_closed)).await
}

#[tauri::command]
pub async fn launch_check_opened(app: AppHandle) -> CmdResult<LaunchCheck> {
    blocking(app, |_, state| opened(state, ensure_game_closed)).await
}

#[tauri::command]
pub async fn launch_check_stop(app: AppHandle) -> CmdResult<LaunchCheck> {
    blocking(app, |_, state| stop(state, ensure_game_closed)).await
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gtaforge_core::game::{GameEdition, GameInstall};
    use gtaforge_core::launch_check::Layer;

    use super::*;

    const CLOSED: Closed = || Ok(());
    const RUNNING: Closed = || Err(CommandError::new("E_GAME_RUNNING", "GTA5.exe"));
    const FILES: [&str; 4] = [
        "ScriptHookVDotNet.asi",
        "Menyoo.asi",
        "version.dll",
        "vfs.dll",
    ];

    fn state(tmp: &Path, files: &[&str]) -> AppState {
        let root = tmp.join("game");
        std::fs::create_dir_all(&root).expect("mkdir");
        for f in files {
            std::fs::write(root.join(f), f).expect("write");
        }
        let game = GameInstall {
            root,
            edition: GameEdition::Legacy,
            sources: Vec::new(),
            exe_version: None,
            build: Some(3889),
        };
        AppState::for_test(&tmp.join("app"), Some(game))
    }

    fn all_there(tmp: &Path) -> bool {
        FILES
            .iter()
            .all(|f| std::fs::read(tmp.join("game").join(f)).is_ok_and(|b| b == f.as_bytes()))
    }

    fn layers(c: &LaunchCheck) -> Vec<Layer> {
        c.off.iter().map(|o| o.layer).collect()
    }

    #[test]
    fn yes_names_the_last_group_and_puts_all_back_when_the_game_closes() {
        let tmp = tempfile::tempdir().expect("tmp");
        let s = state(tmp.path(), &FILES);
        assert_eq!(
            next(&s, RUNNING).expect_err("running").code(),
            "E_GAME_RUNNING"
        );
        assert!(all_there(tmp.path()));
        assert_eq!(layers(&next(&s, CLOSED).expect("start")), [Layer::Shvdn]);
        // The page asks again and again; that must not end the run.
        assert_eq!(status(&s, CLOSED).expect("poll").off.len(), 1);
        let c = next(&s, CLOSED).expect("no");
        assert_eq!(layers(&c), [Layer::Shvdn, Layer::Asi]);

        let c = opened(&s, RUNNING).expect("yes, still running");
        assert!(c.waiting && c.error.is_none() && !all_there(tmp.path()));
        let c = status(&s, CLOSED).expect("closed now");
        assert!(!c.waiting && all_there(tmp.path()));
        let culprit = c.outcome.expect("outcome").culprit.expect("culprit");
        assert_eq!(
            (culprit.layer, &*culprit.files),
            (Layer::Asi, &["Menyoo.asi".to_owned()][..])
        );
        // The answer stays until it is closed.
        assert!(status(&s, CLOSED).expect("again").outcome.is_some());
        assert_eq!(stop(&s, CLOSED).expect("close"), LaunchCheck::default());
    }

    #[test]
    fn no_to_everything_says_the_cause_is_elsewhere() {
        let tmp = tempfile::tempdir().expect("tmp");
        let s = state(tmp.path(), &FILES);
        for _ in 0..3 {
            assert!(next(&s, CLOSED).expect("next").outcome.is_none());
        }
        let c = next(&s, CLOSED).expect("last no");
        assert_eq!(c.outcome, Some(Outcome { culprit: None }));
        assert!(!c.waiting && all_there(tmp.path()));
        // A new run starts from the beginning.
        let c = next(&s, CLOSED).expect("again");
        assert_eq!((layers(&c), c.outcome), (vec![Layer::Shvdn], None));
    }

    #[test]
    fn giving_up_or_a_closed_program_puts_all_back() {
        let tmp = tempfile::tempdir().expect("tmp");
        let s = state(tmp.path(), &FILES);
        next(&s, CLOSED).expect("start");
        let c = stop(&s, RUNNING).expect("give up while it runs");
        assert!(c.waiting && !all_there(tmp.path()));
        assert_eq!(status(&s, CLOSED).expect("closed"), LaunchCheck::default());
        assert!(all_there(tmp.path()));

        next(&s, CLOSED).expect("start");
        next(&s, CLOSED).expect("second");
        // What a new start of the program sees.
        s.launch_check.store(false, Ordering::Relaxed);
        assert!(status(&s, RUNNING).expect("running").waiting);
        assert_eq!(status(&s, CLOSED).expect("closed"), LaunchCheck::default());
        assert!(all_there(tmp.path()));

        // Even when the program died before it wrote its own note.
        next(&s, CLOSED).expect("start");
        check::save(&lock(&s.db), None).expect("no note");
        s.launch_check.store(false, Ordering::Relaxed);
        status(&s, CLOSED).expect("closed");
        assert!(all_there(tmp.path()));
    }

    #[test]
    fn a_game_without_tools_has_nothing_to_try() {
        let tmp = tempfile::tempdir().expect("tmp");
        let s = state(tmp.path(), &["GTA5.exe"]);
        assert_eq!(
            next(&s, CLOSED).expect_err("empty").code(),
            "E_LAUNCH_CHECK_EMPTY"
        );
        assert_eq!(
            opened(&s, CLOSED).expect_err("empty").code(),
            "E_LAUNCH_CHECK_EMPTY"
        );
    }
}
