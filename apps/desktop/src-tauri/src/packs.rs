//! GTAForge mod packs (M7a): export the Garage's mods as a list, open a
//! pack on another PC. Logic lives in `gtaforge_core::gfpack`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gtaforge_core::gfpack::{self, Pack, PackError};
use gtaforge_core::mod_install::{self, InstalledMod};
use gtaforge_core::presentation;
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use crate::AppState;
use crate::commands::{CmdResult, CommandError, blocking, lock};

impl From<PackError> for CommandError {
    fn from(e: PackError) -> Self {
        Self::new(e.code(), &e)
    }
}

/// One Garage mod as it would go into a pack.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackEntryView {
    pub id: String,
    pub title: String,
    pub archive: String,
    pub version: Option<String>,
    pub link: Option<String>,
    pub enabled: bool,
}

fn entries(state: &AppState, ids: Option<&[String]>) -> CmdResult<Vec<gfpack::PackMod>> {
    let all: Vec<String> = match ids {
        Some(ids) => ids.to_vec(),
        None => {
            let db = lock(&state.db);
            let mut v: Vec<String> = mod_install::installed(&db)?
                .into_iter()
                .map(|m| m.id)
                .collect();
            v.extend(
                mod_install::disabled(&db)?
                    .into_iter()
                    .map(|d| d.snapshot.id),
            );
            v
        }
    };
    let title = |m: &InstalledMod| {
        (
            presentation::clean_name(m.display_name.as_deref().unwrap_or(&m.name)),
            crate::mods::library_version(state, m),
        )
    };
    let db = lock(&state.db);
    Ok(gfpack::export_mods(&db, &all, &title)?)
}

/// The Garage's mods with what a pack would say about them.
#[tauri::command]
pub async fn pack_preview(app: AppHandle) -> CmdResult<Vec<PackEntryView>> {
    blocking(app, move |_, state| {
        Ok(entries(state, None)?
            .into_iter()
            .map(|m| PackEntryView {
                id: m.id,
                title: m.title,
                archive: m.archive,
                version: m.version,
                link: m.link,
                enabled: m.enabled,
            })
            .collect())
    })
    .await
}

/// Remembers a mod's download link; returns the cleaned link (`None` when
/// it was empty or not a web link).
#[tauri::command]
pub async fn pack_set_link(
    app: AppHandle,
    id: String,
    link: Option<String>,
) -> CmdResult<Option<String>> {
    blocking(app, move |_, state| {
        Ok(gfpack::set_link(&lock(&state.db), &id, link.as_deref())?)
    })
    .await
}

fn deps_of(state: &AppState) -> BTreeMap<String, String> {
    let Some(game) = lock(&state.game).clone() else {
        return BTreeMap::new();
    };
    crate::commands::dep_statuses(state, &game)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|d| d.installed_version.map(|v| (d.id, v)))
        .collect()
}

pub(crate) fn build_pack(state: &AppState, name: &str, ids: &[String]) -> CmdResult<Pack> {
    let (edition, build) = lock(&state.game)
        .as_ref()
        .map(|g| (format!("{:?}", g.edition).to_ascii_lowercase(), g.build))
        .unwrap_or_else(|| ("legacy".into(), None));
    Ok(gfpack::new_pack(
        name,
        &edition,
        build,
        deps_of(state),
        entries(state, Some(ids))?,
    ))
}

/// Writes the chosen mods as a pack where the user picks; `None` when the
/// user cancelled.
#[tauri::command]
pub async fn pack_export(
    app: AppHandle,
    name: String,
    ids: Vec<String>,
) -> CmdResult<Option<String>> {
    blocking(app, move |app, state| {
        let pack = build_pack(state, &name, &ids)?;
        let file = format!(
            "{}.{}",
            sanitize(&name).unwrap_or_else(|| "mod-paketi".into()),
            gfpack::EXTENSION
        );
        let Some(picked) = app
            .dialog()
            .file()
            .set_file_name(&file)
            .add_filter("GTAForge", &[gfpack::EXTENSION])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path: PathBuf = picked
            .into_path()
            .map_err(|e| CommandError::new("E_IO", e))?;
        gfpack::write(&path, &pack)?;
        tracing::info!(mods = pack.mods.len(), "mod pack exported");
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
}

fn sanitize(name: &str) -> Option<String> {
    let s: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.chars().take(60).collect())
}

/// A pack opened on the Install page.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackView {
    pub name: String,
    pub edition: String,
    pub build: Option<u32>,
    /// This PC's build differs from the pack's.
    pub build_differs: bool,
    pub mods: Vec<PackModView>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackModView {
    pub id: String,
    pub title: String,
    pub archive: String,
    pub version: Option<String>,
    pub link: Option<String>,
    /// Already in the Garage on this PC.
    pub installed: bool,
    pub models: Vec<String>,
}

pub(crate) fn open_pack(state: &AppState, path: &Path) -> CmdResult<PackView> {
    let pack = gfpack::read(path)?;
    let db = lock(&state.db);
    gfpack::prepare_import(&db, &pack)?;
    let mut have: Vec<String> = mod_install::installed(&db)?
        .into_iter()
        .map(|m| m.id)
        .collect();
    have.extend(
        mod_install::disabled(&db)?
            .into_iter()
            .map(|d| d.snapshot.id),
    );
    drop(db);
    let here = lock(&state.game).as_ref().and_then(|g| g.build);
    Ok(PackView {
        build_differs: pack.build.is_some() && here.is_some() && pack.build != here,
        name: pack.name,
        edition: pack.edition,
        build: pack.build,
        mods: pack
            .mods
            .into_iter()
            .map(|m| PackModView {
                installed: have.iter().any(|h| h.eq_ignore_ascii_case(&m.id)),
                id: m.id.to_ascii_lowercase(),
                title: m.title,
                archive: m.archive,
                version: m.version,
                link: m.link,
                models: m.models.into_iter().map(|x| x.name).collect(),
            })
            .collect(),
    })
}

/// Opens a pack: its answers are stored for its mods, so the archives the
/// user drops install with the same choices.
#[tauri::command]
pub async fn pack_open(app: AppHandle, path: String) -> CmdResult<PackView> {
    blocking(app, move |_, state| {
        let v = open_pack(state, Path::new(&path))?;
        tracing::info!(mods = v.mods.len(), "mod pack opened");
        Ok(v)
    })
    .await
}

/// Opens a mod's download link in the user's browser (only web links;
/// GTAForge itself never downloads from it, A125).
#[tauri::command]
pub async fn pack_open_link(app: AppHandle, url: String) -> CmdResult<()> {
    use tauri_plugin_opener::OpenerExt;
    blocking(app, move |app, _| {
        let url = gfpack::clean_link(&url)
            .ok_or_else(|| CommandError::new("E_BAD_LINK", "not a web link"))?;
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| CommandError::new("E_IO", e))
    })
    .await
}

/// Lets the user pick a pack.
#[tauri::command]
pub async fn pack_pick(app: AppHandle) -> CmdResult<Option<String>> {
    blocking(app, move |app, _| {
        Ok(app
            .dialog()
            .file()
            .add_filter("GTAForge", &[gfpack::EXTENSION])
            .blocking_pick_file()
            .and_then(|p| p.into_path().ok())
            .map(|p| p.to_string_lossy().into_owned()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_keep_letters_only() {
        assert_eq!(sanitize("Co-op: Polis!").as_deref(), Some("Co-op Polis"));
        assert_eq!(sanitize("../.."), None);
    }
}
