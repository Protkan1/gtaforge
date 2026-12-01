//! The user's own changes to a mod's settings files (M4 close, owner
//! 2026-12-01): a `Settings.ini` edited by hand is not damage. When
//! GTAForge takes such a file out of the game (disable, remove, before an
//! update) and its content differs from what the journal wrote, the user's
//! version is kept in the database; the next install of a file at the same
//! place (enable, re-install, a newer version) gets the user's values back.
//!
//! `.ini` files are merged: the new file is the base and every key the user
//! had keeps the user's value, so settings a newer version adds are not
//! lost. Other settings files (`.xml`, `.json`, `.cfg`, `.toml`) come back
//! as the user had them.

use std::path::Path;

use rusqlite::{OptionalExtension, params};

use crate::db::Db;

/// Journal kind of GTAForge's own changes to a mod's settings.
pub const SETTING_TX: &str = "mod-setting";

/// Extensions of settings files.
const SETTINGS_EXTS: [&str; 5] = [".ini", ".cfg", ".xml", ".json", ".toml"];

/// A game-relative file that holds a mod's settings (not GTAForge's own
/// LML files, not packs).
pub fn is_settings_file(rel: &str) -> bool {
    let l = rel.to_ascii_lowercase().replace('\\', "/");
    if l.starts_with("lml/") || l.starts_with("mods/") {
        return false;
    }
    SETTINGS_EXTS.iter().any(|e| l.ends_with(e))
}

/// The current content of `rel` when it differs from what GTAForge last
/// wrote there (the user changed it), else `None`.
pub fn changed_by_user(db: &Db, game_root: &Path, rel: &str) -> Option<Vec<u8>> {
    if !is_settings_file(rel) {
        return None;
    }
    let path = game_root.join(rel);
    let data = std::fs::read(&path).ok()?;
    let written: Option<String> = db
        .conn
        .query_row(
            // What the mod's install wrote: GTAForge's own setting changes
            // (`SETTING_TX`) count as the user's, so they are kept too.
            "SELECT s.new_sha FROM tx_step s JOIN tx t ON t.id = s.tx_id
             WHERE s.rel_path = ?1 COLLATE NOCASE AND s.op = 'put' AND s.new_sha IS NOT NULL
               AND t.kind <> 'mod-setting'
             ORDER BY s.rowid DESC LIMIT 1",
            params![rel],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let now = crate::hash::sha256_bytes(&data);
    match written {
        Some(w) if w.eq_ignore_ascii_case(&now) => None,
        Some(_) => Some(data),
        None => None,
    }
}

/// Keeps the user's version of `rel` (inside a transaction of the caller).
pub fn save(
    conn: &rusqlite::Connection,
    rel: &str,
    content: &[u8],
    mod_name: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO kept_setting (target, content, mod_name, saved_at) VALUES (?1, ?2, ?3, ?4)",
        params![
            rel.to_ascii_lowercase(),
            content,
            mod_name,
            crate::db::now_unix()
        ],
    )?;
    Ok(())
}

/// The user's kept version of `rel`, if any.
pub fn kept(db: &Db, rel: &str) -> Option<Vec<u8>> {
    db.conn
        .query_row(
            "SELECT content FROM kept_setting WHERE target = ?1",
            params![rel.to_ascii_lowercase()],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten()
}

/// Forgets the kept version of `rel` (after it went back into the game).
pub fn forget(conn: &rusqlite::Connection, rel: &str) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM kept_setting WHERE target = ?1",
        params![rel.to_ascii_lowercase()],
    )?;
    Ok(())
}

/// Forgets every kept version ("Her şeyi temiz duruma döndür").
pub fn forget_all(db: &Db) -> rusqlite::Result<usize> {
    db.conn.execute("DELETE FROM kept_setting", [])
}

/// What goes into the game for `rel`: the mod's file `new` with the user's
/// kept values (`.ini`: merged per key; others: the user's file).
pub fn restored(rel: &str, new: &[u8], user: &[u8]) -> Vec<u8> {
    if rel.to_ascii_lowercase().ends_with(".ini") {
        merge_ini(
            &String::from_utf8_lossy(new),
            &String::from_utf8_lossy(user),
        )
        .into_bytes()
    } else {
        user.to_vec()
    }
}

/// `new` with the value of every `key` the user set in the same `[section]`
/// (case-insensitive names); comments, order and new keys of `new` stay.
pub fn merge_ini(new: &str, user: &str) -> String {
    let mut values: std::collections::BTreeMap<(String, String), String> =
        std::collections::BTreeMap::new();
    let mut section = String::new();
    for line in user.lines() {
        let t = line.trim();
        if let Some(s) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = s.trim().to_ascii_lowercase();
        } else if !t.starts_with(';')
            && !t.starts_with('#')
            && let Some((k, v)) = t.split_once('=')
        {
            values.insert(
                (section.clone(), k.trim().to_ascii_lowercase()),
                v.trim().to_string(),
            );
        }
    }
    let crlf = new.contains("\r\n");
    let mut out = Vec::new();
    let mut section = String::new();
    for line in new.lines() {
        let t = line.trim();
        if let Some(s) = t.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = s.trim().to_ascii_lowercase();
            out.push(line.to_string());
            continue;
        }
        if !t.starts_with(';')
            && !t.starts_with('#')
            && let Some((k, _)) = line.split_once('=')
            && let Some(v) = values.get(&(section.clone(), k.trim().to_ascii_lowercase()))
        {
            out.push(format!("{}={v}", k.trim_end()));
            continue;
        }
        out.push(line.to_string());
    }
    let mut s = out.join(if crlf { "\r\n" } else { "\n" });
    if new.ends_with('\n') {
        s.push_str(if crlf { "\r\n" } else { "\n" });
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_merge_keeps_user_values_and_new_keys() {
        let new = "[General]\r\nInteractKey=E\r\nNewKey=1\r\n\r\n[Blips]\r\n; comment\r\nEnableDoorBlips=false\r\n";
        let user = "[General]\nInteractKey=F\n[blips]\nenabledoorblips = true\nGone=3\n";
        let m = merge_ini(new, user);
        assert_eq!(
            m,
            "[General]\r\nInteractKey=F\r\nNewKey=1\r\n\r\n[Blips]\r\n; comment\r\nEnableDoorBlips=true\r\n"
        );
    }

    #[test]
    fn settings_files_are_mod_files_only() {
        assert!(is_settings_file(
            "scripts/NewFamiliesHoodEnterableDoors/Settings.ini"
        ));
        assert!(is_settings_file("TrainerV.ini"));
        assert!(is_settings_file("menyooStuff/Spooner/chalet.xml"));
        assert!(!is_settings_file("lml/gtaforge_x/install.xml"));
        assert!(!is_settings_file("scripts/Mod.dll"));
    }
}
