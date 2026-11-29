//! Tauri commands for installing and removing mods (M2, first end-to-end
//! version). Thin wrappers around `gtaforge_core::{intake, engine,
//! conflicts, mod_install}`.

use std::path::{Path, PathBuf};

use gtaforge_core::conflicts::{self, Conflict, PartRef, Resolution};
use gtaforge_core::engine::{self, Analysis, Handler, PartDetail};
use gtaforge_core::handlers;
use gtaforge_core::intake::{self, IntakeLimits};
use gtaforge_core::journal::Journal;
use gtaforge_core::mod_install::{self, BatchMod, DEFAULT_CARS_PER_PACK, InstalledMod};
use gtaforge_core::modtree::ModTree;
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use crate::AppState;
use crate::commands::{CmdResult, CommandError, blocking, current_game, ensure_game_closed, lock};

impl From<mod_install::InstallError> for CommandError {
    fn from(e: mod_install::InstallError) -> Self {
        Self::new(e.code(), &e)
    }
}

/// A readme shown in the report (first 16 KiB).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Readme {
    pub rel: String,
    pub text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModReport {
    pub analysis: Analysis,
    pub readmes: Vec<Readme>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportFailure {
    pub path: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchReport {
    pub mods: Vec<ModReport>,
    pub conflicts: Vec<Conflict>,
    pub failures: Vec<ImportFailure>,
    /// Number of vehicle parts that would be installed.
    pub installable: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModsInstallOutcome {
    pub tx_id: String,
    pub packs: Vec<String>,
    pub skipped: Vec<String>,
}

fn installable(a: &Analysis) -> usize {
    a.claims
        .iter()
        .filter(|c| {
            matches!(c.detail, PartDetail::Vehicle(_))
                && c.blocker.is_none()
                && c.question.is_none()
                && c.score >= engine::CONFIDENT
        })
        .count()
}

fn conflicts_of(state: &AppState, batch: &[BatchMod]) -> CmdResult<Vec<Conflict>> {
    let installed = mod_install::installed_index(&lock(&state.db))?;
    let parts: Vec<(String, _)> = batch
        .iter()
        .flat_map(|m| {
            m.analysis
                .claims
                .iter()
                .enumerate()
                .filter_map(|(i, c)| match &c.detail {
                    PartDetail::Vehicle(v) => {
                        Some((mod_install::part_key(&m.analysis.mod_id, i), v.clone()))
                    }
                    PartDetail::None => None,
                })
        })
        .collect();
    let refs: Vec<PartRef<'_>> = parts
        .iter()
        .map(|(k, d)| PartRef { key: k, detail: d })
        .collect();
    Ok(conflicts::find(&refs, &installed))
}

/// Deletes store folders that belong neither to an installed mod nor to
/// the current batch (left over from earlier, uninstalled analyses).
fn clean_store(state: &AppState, keep: &[PathBuf]) {
    let store = state.paths.mod_store();
    let installed = mod_install::installed_store_dirs(&lock(&state.db)).unwrap_or_default();
    let Ok(entries) = std::fs::read_dir(&store) else {
        return;
    };
    for e in entries.flatten() {
        let dir = e.path();
        let used = installed
            .iter()
            .chain(keep.iter())
            .any(|p| p.starts_with(&dir));
        if !used {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

/// Imports and analyses dropped folders / archives. Replaces any earlier
/// batch. Nothing is written to the game.
#[tauri::command]
pub async fn mods_analyze(app: AppHandle, paths: Vec<String>) -> CmdResult<BatchReport> {
    blocking(app, move |_, state| {
        let store = state.paths.mod_store();
        std::fs::create_dir_all(&store).map_err(|e| CommandError::new("E_IO", e))?;
        let handlers = handlers::all();
        let refs: Vec<&dyn Handler> = handlers.iter().map(AsRef::as_ref).collect();
        let mut batch = Vec::new();
        let mut failures = Vec::new();
        for p in &paths {
            match intake::import(Path::new(p), &store, IntakeLimits::default()) {
                Ok(imp) => match ModTree::from_import(&imp) {
                    Ok(tree) => {
                        let analysis = engine::analyze(&refs, &tree);
                        batch.push(BatchMod { tree, analysis });
                    }
                    Err(e) => failures.push(ImportFailure {
                        path: p.clone(),
                        code: "E_IO".into(),
                        message: e.to_string(),
                    }),
                },
                Err(e) => failures.push(ImportFailure {
                    path: p.clone(),
                    code: e.code().into(),
                    message: e.to_string(),
                }),
            }
        }
        let keep: Vec<PathBuf> = batch.iter().map(|m| m.tree.root.clone()).collect();
        clean_store(state, &keep);
        let conflicts = conflicts_of(state, &batch)?;
        let mods = batch
            .iter()
            .map(|m| ModReport {
                readmes: m
                    .analysis
                    .readmes
                    .iter()
                    .map(|rel| Readme {
                        rel: rel.clone(),
                        text: m.tree.read_text(rel, 16 * 1024).unwrap_or_default(),
                    })
                    .collect(),
                analysis: m.analysis.clone(),
            })
            .collect();
        let installable = batch.iter().map(|m| installable(&m.analysis)).sum();
        *lock(&state.batch) = batch;
        Ok(BatchReport {
            mods,
            conflicts,
            failures,
            installable,
        })
    })
    .await
}

/// Installs the analysed batch, applying the first suggestion of every
/// conflict, as one journal transaction.
#[tauri::command]
pub async fn mods_install(app: AppHandle) -> CmdResult<ModsInstallOutcome> {
    blocking(app, move |_, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let batch = std::mem::take(&mut *lock(&state.batch));
        if batch.is_empty() {
            return Err(CommandError::new(
                "E_NOTHING_TO_INSTALL",
                "no analysed mods",
            ));
        }
        let resolutions: Vec<Resolution> = conflicts_of(state, &batch)?
            .into_iter()
            .filter_map(|c| c.suggestions.into_iter().next())
            .collect();
        let db = lock(&state.db);
        let prepared = match mod_install::prepare_install(
            &db,
            &game.root,
            &state.paths.build_dir(),
            &batch,
            &resolutions,
            DEFAULT_CARS_PER_PACK,
        ) {
            Ok(p) => p,
            Err(e) => {
                drop(db);
                *lock(&state.batch) = batch;
                return Err(e.into());
            }
        };
        let packs = prepared.packs.clone();
        let skipped = prepared.skipped.clone();
        let journal = Journal::new(&db, state.paths.backups());
        let tx = mod_install::commit_install(&db, &journal, &game.root, prepared)?;
        Ok(ModsInstallOutcome {
            tx_id: tx,
            packs,
            skipped,
        })
    })
    .await
}

#[tauri::command]
pub async fn mods_installed(app: AppHandle) -> CmdResult<Vec<InstalledMod>> {
    blocking(app, move |_, state| {
        Ok(mod_install::installed(&lock(&state.db))?)
    })
    .await
}

#[tauri::command]
pub async fn mods_uninstall(app: AppHandle, id: String) -> CmdResult<String> {
    blocking(app, move |_, state| {
        ensure_game_closed()?;
        let game = current_game(state)?;
        let db = lock(&state.db);
        let p = mod_install::prepare_uninstall(&db, &game.root, &state.paths.build_dir(), &id)?;
        let journal = Journal::new(&db, state.paths.backups());
        Ok(mod_install::commit_uninstall(&db, &journal, &game.root, p)?)
    })
    .await
}

/// Lets the user pick archives.
#[tauri::command]
pub async fn mods_pick_files(app: AppHandle) -> CmdResult<Vec<String>> {
    blocking(app, move |app, _| {
        let picked = app
            .dialog()
            .file()
            .add_filter("Mod", &["zip", "7z", "rar"])
            .blocking_pick_files()
            .unwrap_or_default();
        Ok(picked
            .into_iter()
            .filter_map(|p| p.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned())
            .collect())
    })
    .await
}

/// Lets the user pick a mod folder.
#[tauri::command]
pub async fn mods_pick_folder(app: AppHandle) -> CmdResult<Vec<String>> {
    blocking(app, move |app, _| {
        Ok(app
            .dialog()
            .file()
            .blocking_pick_folder()
            .and_then(|p| p.into_path().ok())
            .map(|p| vec![p.to_string_lossy().into_owned()])
            .unwrap_or_default())
    })
    .await
}
