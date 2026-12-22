//! GTAForge mod packs (M7a): export the Garage's mods as a list, open a
//! pack on another PC. Logic lives in `gtaforge_core::gfpack`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use gtaforge_core::db::Db;
use gtaforge_core::gfpack::{self, Pack, PackError};
use gtaforge_core::mod_install::{self, InstalledMod};
use gtaforge_core::pack_list;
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
    // Names and versions first, without the database lock held: a
    // library's version reads its stored copy, which locks the database
    // again (a held lock here hung the export dialog, owner test 2026-12-21).
    let mods: Vec<InstalledMod> = {
        let db = lock(&state.db);
        let mut v = mod_install::installed(&db)?;
        v.extend(mod_install::disabled(&db)?.into_iter().map(|d| d.snapshot));
        v
    };
    let shown: BTreeMap<String, (String, Option<String>)> = mods
        .iter()
        .filter(|m| all.contains(&m.id))
        .map(|m| {
            (
                m.id.clone(),
                (
                    presentation::clean_name(m.display_name.as_deref().unwrap_or(&m.name)),
                    crate::mods::library_version(state, m),
                ),
            )
        })
        .collect();
    let title = |m: &InstalledMod| {
        shown
            .get(&m.id)
            .cloned()
            .unwrap_or_else(|| (presentation::clean_name(&m.name), None))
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
    let Some(game) = crate::commands::game_now(state) else {
        return BTreeMap::new();
    };
    crate::commands::dep_statuses(state, &game)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|d| d.installed_version.map(|v| (d.id, v)))
        .collect()
}

pub(crate) fn build_pack(state: &AppState, name: &str, ids: &[String]) -> CmdResult<Pack> {
    let (edition, build) = crate::commands::game_now(state)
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
        pack_list::remember(&lock(&state.db), &path, &pack.name, pack.mods.len(), true)?;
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

/// Mods in the Garage, disabled ones too (lower case).
fn garage_ids(db: &Db) -> CmdResult<BTreeSet<String>> {
    let on = mod_install::installed(db)?.into_iter().map(|m| m.id);
    let off = mod_install::disabled(db)?
        .into_iter()
        .map(|d| d.snapshot.id);
    Ok(on.chain(off).map(|i| i.to_ascii_lowercase()).collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PackFile {
    Ok,
    /// Moved or deleted.
    Missing,
    /// There, but not a pack GTAForge can read.
    Broken,
}

/// One row of "Paketlerim".
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedPack {
    pub path: String,
    pub name: String,
    pub mods: usize,
    /// How many of them are in the Garage; `None` when the file cannot be
    /// read.
    pub installed: Option<usize>,
    pub created: bool,
    pub at: i64,
    pub file: PackFile,
}

/// Reads the packs again for their counts; stores nothing.
pub(crate) fn listed(state: &AppState) -> CmdResult<Vec<ListedPack>> {
    let (list, have) = {
        let db = lock(&state.db);
        (pack_list::all(&db)?, garage_ids(&db)?)
    };
    Ok(list
        .into_iter()
        .map(|l| {
            let path = Path::new(&l.path);
            let read = path.is_file().then(|| gfpack::read(path));
            let file = match &read {
                None => PackFile::Missing,
                Some(Err(_)) => PackFile::Broken,
                Some(Ok(_)) => PackFile::Ok,
            };
            let pack = read.and_then(Result::ok);
            ListedPack {
                installed: pack.as_ref().map(|p| {
                    p.mods
                        .iter()
                        .filter(|m| have.contains(&m.id.to_ascii_lowercase()))
                        .count()
                }),
                mods: pack.as_ref().map_or(l.mods, |p| p.mods.len()),
                name: pack.map_or(l.name, |p| p.name),
                path: l.path,
                created: l.created,
                at: l.at,
                file,
            }
        })
        .collect())
}

/// "Paketlerim": packs made or opened on this PC.
#[tauri::command]
pub async fn packs_list(app: AppHandle) -> CmdResult<Vec<ListedPack>> {
    blocking(app, move |_, state| listed(state)).await
}

/// Takes a pack off the list; its file and the installed mods stay.
#[tauri::command]
pub async fn packs_forget(app: AppHandle, path: String) -> CmdResult<()> {
    blocking(app, move |_, state| {
        Ok(pack_list::forget(&lock(&state.db), &path)?)
    })
    .await
}

pub(crate) fn open_pack(state: &AppState, path: &Path) -> CmdResult<PackView> {
    if !path.is_file() {
        return Err(CommandError::new("E_PACK_MISSING", "file not found"));
    }
    let pack = gfpack::read(path)?;
    let db = lock(&state.db);
    gfpack::prepare_import(&db, &pack)?;
    pack_list::remember(&db, path, &pack.name, pack.mods.len(), false)?;
    let have = garage_ids(&db)?;
    drop(db);
    let here = crate::commands::game_now(state)
        .as_ref()
        .and_then(|g| g.build);
    Ok(PackView {
        build_differs: pack.build.is_some() && here.is_some() && pack.build != here,
        name: pack.name,
        edition: pack.edition,
        build: pack.build,
        mods: pack
            .mods
            .into_iter()
            .map(|m| PackModView {
                installed: have.contains(&m.id.to_ascii_lowercase()),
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

/// Shows a saved pack in Explorer ("Klasörü aç"); only an existing
/// `.gfpack` file.
#[tauri::command]
pub async fn pack_reveal(app: AppHandle, path: String) -> CmdResult<()> {
    use tauri_plugin_opener::OpenerExt;
    blocking(app, move |app, _| {
        let p = std::path::PathBuf::from(&path);
        let ok = p.is_file()
            && p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(gfpack::EXTENSION));
        if !ok {
            return Err(CommandError::new("E_PACK_MISSING", "not a saved pack"));
        }
        app.opener()
            .reveal_item_in_dir(p)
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

    /// Owner test 2026-12-21: the export dialog listed nothing, because the
    /// list held the database lock while a library's version took it
    /// again. The list must come back, with every installed mod.
    #[test]
    fn the_export_list_comes_back_with_the_installed_mods() {
        use gtaforge_core::game::{GameEdition, GameInstall};
        let t = tempfile::tempdir().expect("tmp");
        let game_root = t.path().join("game");
        std::fs::create_dir_all(game_root.join("lml")).expect("game");
        std::fs::write(game_root.join("GTA5.exe"), b"MZ").expect("exe");
        let rsc = |ver: u32, body: &[u8]| {
            let mut v = b"RSC7".to_vec();
            v.extend_from_slice(&ver.to_le_bytes());
            v.extend_from_slice(&[0; 8]);
            let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            std::io::Write::write_all(&mut e, body).expect("deflate");
            v.extend(e.finish().expect("deflate"));
            v
        };
        let root = t.path().join("drop").join("JDoe ped");
        for (rel, data) in [
            ("Ped/JDoeX.yft", rsc(162, b"yft")),
            ("Ped/JDoeX.ymt", rsc(2, b"ymt")),
            ("Ped/JDoeX/berd_001_u.ydd", rsc(165, b"own")),
            (
                "ReadMe.txt",
                b"Ped Type: Female\nIs Streamed: True\n".to_vec(),
            ),
        ] {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(p, data).expect("w");
        }
        let game = GameInstall {
            root: game_root,
            edition: GameEdition::Legacy,
            sources: Vec::new(),
            exe_version: None,
            build: Some(3889),
        };
        let state = std::sync::Arc::new(AppState::for_test(&t.path().join("app"), Some(game)));
        crate::mods::analyze_paths(
            &state,
            vec![root.to_string_lossy().into_owned()],
            &[],
            &|_| {},
        )
        .expect("analysis");
        crate::mods::install_batch(&state, &[], &|_| {}).expect("install");
        // In a thread with a time limit: a lock taken twice hangs forever.
        let (tx, rx) = std::sync::mpsc::channel();
        let s = std::sync::Arc::clone(&state);
        std::thread::spawn(move || {
            let _ = tx.send(entries(&s, None).map(|v| v.len()).ok());
        });
        let got = rx
            .recv_timeout(std::time::Duration::from_secs(20))
            .expect("the export list did not come back (lock taken twice?)");
        assert_eq!(got, Some(1));

        // The list: made, opened, moved away, broken, taken off.
        let file = t.path().join("co-op.gfpack");
        let mut pack = build_pack(&state, "Co-op", &[]).expect("pack");
        pack.mods = entries(&state, None).expect("entries");
        let mut other = pack.mods[0].clone();
        other.id = "e".repeat(64);
        pack.mods.push(other);
        gfpack::write(&file, &pack).expect("write");
        open_pack(&state, &file).expect("open");
        let row = |s: &AppState| listed(s).expect("list").remove(0);
        let r = row(&state);
        assert_eq!(
            (r.name.as_str(), r.mods, r.installed, r.file),
            ("Co-op", 2, Some(1), PackFile::Ok)
        );
        std::fs::write(&file, b"junk").expect("junk");
        assert_eq!(row(&state).file, PackFile::Broken);
        std::fs::remove_file(&file).expect("gone");
        let r = row(&state);
        assert_eq!((r.file, r.mods, r.installed), (PackFile::Missing, 2, None));
        let e = open_pack(&state, &file).expect_err("missing");
        assert_eq!(e.code(), "E_PACK_MISSING");
        pack_list::forget(&lock(&state.db), &r.path).expect("forget");
        assert!(listed(&state).expect("list").is_empty());
        assert_eq!(garage_ids(&lock(&state.db)).expect("ids").len(), 1);
    }

    #[test]
    fn file_names_keep_letters_only() {
        assert_eq!(sanitize("Co-op: Polis!").as_deref(), Some("Co-op Polis"));
        assert_eq!(sanitize("../.."), None);
    }
}
