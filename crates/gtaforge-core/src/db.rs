//! GTAForge's own SQLite database (in AppData).
//!
//! It stores settings, the install journal and the list of installed
//! dependencies. The schema is versioned with `PRAGMA user_version`;
//! `MIGRATIONS[i]` upgrades version `i` to `i + 1`.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("database schema version {found} is newer than this app supports ({supported})")]
    TooNew { found: i64, supported: i64 },
}

const MIGRATIONS: &[&str] = &[
    // v1
    "CREATE TABLE meta (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    CREATE TABLE tx (
        id         TEXT PRIMARY KEY,
        kind       TEXT NOT NULL,
        label      TEXT NOT NULL,
        game_root  TEXT NOT NULL,
        state      TEXT NOT NULL CHECK (state IN ('pending', 'committed', 'rolled_back', 'reverted')),
        created_at INTEGER NOT NULL
    );
    CREATE TABLE tx_step (
        tx_id    TEXT NOT NULL REFERENCES tx(id),
        idx      INTEGER NOT NULL,
        op       TEXT NOT NULL CHECK (op IN ('put', 'remove')),
        rel_path TEXT NOT NULL,
        source   TEXT,
        backup   TEXT,
        new_sha  TEXT,
        existed  INTEGER NOT NULL DEFAULT 0,
        state    TEXT NOT NULL CHECK (state IN ('planned', 'started', 'done', 'undone')),
        PRIMARY KEY (tx_id, idx)
    );
    CREATE TABLE tx_dir (
        tx_id    TEXT NOT NULL REFERENCES tx(id),
        rel_path TEXT NOT NULL,
        PRIMARY KEY (tx_id, rel_path)
    );
    CREATE TABLE installed_dep (
        dep_id       TEXT PRIMARY KEY,
        version      TEXT NOT NULL,
        tx_id        TEXT NOT NULL REFERENCES tx(id),
        installed_at INTEGER NOT NULL
    );",
    // v2 (M2): installed mods, their parts and GTAForge's merged packs.
    "CREATE TABLE installed_mod (
        id           TEXT PRIMARY KEY,
        name         TEXT NOT NULL,
        store_dir    TEXT NOT NULL,
        tx_id        TEXT NOT NULL REFERENCES tx(id),
        installed_at INTEGER NOT NULL
    );
    CREATE TABLE installed_part (
        mod_id       TEXT NOT NULL REFERENCES installed_mod(id) ON DELETE CASCADE,
        part_index   INTEGER NOT NULL,
        title        TEXT NOT NULL,
        detail_json  TEXT NOT NULL,
        renames_json TEXT NOT NULL,
        car_key      TEXT,
        pack         TEXT,
        folder       TEXT,
        files_json   TEXT NOT NULL,
        PRIMARY KEY (mod_id, part_index)
    );
    CREATE TABLE gf_pack (
        name   TEXT PRIMARY KEY,
        folder TEXT NOT NULL
    );",
    // v3: what the Installed screen shows.
    "ALTER TABLE installed_mod ADD COLUMN display_name TEXT;
    ALTER TABLE installed_mod ADD COLUMN size_bytes INTEGER NOT NULL DEFAULT 0;",
    // v4: folder steps (remove an empty folder, create it again on revert).
    // SQLite cannot change a CHECK constraint, so the table is rebuilt.
    "CREATE TABLE tx_step_v4 (
        tx_id    TEXT NOT NULL REFERENCES tx(id),
        idx      INTEGER NOT NULL,
        op       TEXT NOT NULL CHECK (op IN ('put', 'remove', 'rmdir', 'mkdir')),
        rel_path TEXT NOT NULL,
        source   TEXT,
        backup   TEXT,
        new_sha  TEXT,
        existed  INTEGER NOT NULL DEFAULT 0,
        state    TEXT NOT NULL CHECK (state IN ('planned', 'started', 'done', 'undone')),
        PRIMARY KEY (tx_id, idx)
    );
    INSERT INTO tx_step_v4 SELECT tx_id, idx, op, rel_path, source, backup, new_sha, existed, state FROM tx_step;
    DROP TABLE tx_step;
    ALTER TABLE tx_step_v4 RENAME TO tx_step;",
    // v5: the user's answers per mod (variants, manual mappings, conflicts).
    "CREATE TABLE mod_answer (
        mod_id TEXT NOT NULL,
        key    TEXT NOT NULL,
        value  TEXT NOT NULL,
        PRIMARY KEY (mod_id, key)
    );",
    // v6: GTAForge's own gameconfig mod (one row): its journal transaction,
    // the value it set, and the gameconfig mods it disabled.
    "CREATE TABLE gf_gameconfig (
        id              INTEGER PRIMARY KEY CHECK (id = 1),
        tx_id           TEXT NOT NULL REFERENCES tx(id),
        chandlingobject INTEGER NOT NULL,
        disabled_json   TEXT NOT NULL
    );",
    // v7 (M3 3.5): script parts. The kind of a part, the files it replaced
    // that GTAForge did not write (rel + sha256 of the original, restored on
    // removal), and the users of shared library files.
    "ALTER TABLE installed_part ADD COLUMN kind TEXT NOT NULL DEFAULT 'vehicle';
    ALTER TABLE installed_part ADD COLUMN replaced_json TEXT NOT NULL DEFAULT '[]';
    CREATE TABLE shared_file (
        rel    TEXT NOT NULL,
        mod_id TEXT NOT NULL,
        PRIMARY KEY (rel, mod_id)
    );",
    // v8 (M3.5): mods disabled for a while. Their files are out of the game,
    // their stored copy stays for "Etkinleştir"; the snapshot is what the
    // Garage shows.
    "CREATE TABLE disabled_mod (
        id            TEXT PRIMARY KEY,
        name          TEXT NOT NULL,
        store_dir     TEXT NOT NULL,
        snapshot_json TEXT NOT NULL,
        disabled_at   INTEGER NOT NULL
    );",
    // v9 (M4 close): the user's own version of a mod's settings file, kept
    // when GTAForge takes the file out of the game (`kept_settings`).
    "CREATE TABLE kept_setting (
        target   TEXT PRIMARY KEY,
        content  BLOB NOT NULL,
        mod_name TEXT NOT NULL,
        saved_at INTEGER NOT NULL
    );",
    // v10 (M4.5a, A47): store files the journal hard-linked into the game,
    // with the content they had; checked before the file is used again.
    "CREATE TABLE store_link (
        source    TEXT PRIMARY KEY COLLATE NOCASE,
        sha256    TEXT NOT NULL,
        size      INTEGER NOT NULL,
        linked_at INTEGER NOT NULL
    );",
    // v11 (M5a): replacements of base-game models. One LML folder per part;
    // the highest priority is last in LML's load order and wins (A58).
    "CREATE TABLE replace_part (
        mod_id       TEXT NOT NULL REFERENCES installed_mod(id) ON DELETE CASCADE,
        part_index   INTEGER NOT NULL,
        category     TEXT NOT NULL,
        model        TEXT NOT NULL,
        folder       TEXT NOT NULL,
        targets_json TEXT NOT NULL,
        priority     INTEGER NOT NULL,
        PRIMARY KEY (mod_id, part_index)
    );",
    // v12 (M6, A115): car sound changes, one row per applied batch: what
    // each car's sound was before, so the batch can be undone in one step.
    "CREATE TABLE sound_batch (
        tx_id       TEXT PRIMARY KEY,
        at          INTEGER NOT NULL,
        before_json TEXT NOT NULL
    );",
];

pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

#[derive(Debug)]
pub struct Db {
    pub(crate) conn: Connection,
}

pub(crate) fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

impl Db {
    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self, DbError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self, DbError> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // Journal rows must survive a crash or power loss.
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let mut db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&mut self) -> Result<(), DbError> {
        let found: i64 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        if found > SCHEMA_VERSION {
            return Err(DbError::TooNew {
                found,
                supported: SCHEMA_VERSION,
            });
        }
        for (i, sql) in MIGRATIONS
            .iter()
            .enumerate()
            .skip(usize::try_from(found).unwrap_or(0))
        {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(
                None,
                "user_version",
                i64::try_from(i + 1).unwrap_or(i64::MAX),
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64, DbError> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>, DbError> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// Every `(key, value)` whose key starts with `prefix`.
    pub fn meta_with_prefix(&self, prefix: &str) -> Result<Vec<(String, String)>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT key, value FROM meta WHERE substr(key, 1, length(?1)) = ?1 ORDER BY key",
        )?;
        let rows = stmt
            .query_map([prefix], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn delete_meta(&self, key: &str) -> Result<(), DbError> {
        self.conn
            .execute("DELETE FROM meta WHERE key = ?1", [key])?;
        Ok(())
    }
}

/// Well-known `meta` keys.
pub mod keys {
    pub const SELECTED_GAME: &str = "selected_game_root";
    pub const LAST_SEEN_BUILD: &str = "last_seen_build";
    pub const BUILD_CHANGED_FROM: &str = "build_changed_from";
    pub const DEPS_PROMPT_DISMISSED: &str = "deps_prompt_dismissed";
    /// Paths of the last analysis that was neither installed nor dropped
    /// (offered again after a restart).
    pub const PENDING_ANALYSIS: &str = "pending_analysis";
    /// Mod packs the user made or opened (`pack_list::Listed` as JSON).
    pub const PACK_LIST: &str = "pack_list";
    /// The folder the user chose for backups (absent: AppData default).
    pub const BACKUP_DIR: &str = "backup_dir";
    /// A backup move in progress (`backup_location::MoveRecord` as JSON).
    pub const BACKUP_MOVE: &str = "backup_move";
    /// The folder the user chose for the mod store (absent: AppData
    /// default, A46).
    pub const STORE_DIR: &str = "store_dir";
    /// A store move in progress (`backup_location::MoveRecord` as JSON).
    pub const STORE_MOVE: &str = "store_move";
    /// "0": GTAForge does not look for its own updates by itself.
    pub const APP_UPDATE_AUTO: &str = "app_update_auto";
    /// When the update server last answered (Unix seconds).
    pub const APP_UPDATE_CHECKED: &str = "app_update_checked";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_fresh_db_to_current_version() {
        let db = Db::open_in_memory().expect("open");
        assert_eq!(db.schema_version().expect("version"), SCHEMA_VERSION);
    }

    #[test]
    fn meta_roundtrip_and_upsert() {
        let db = Db::open_in_memory().expect("open");
        assert_eq!(db.get_meta("x").expect("get"), None);
        db.set_meta("x", "1").expect("set");
        db.set_meta("x", "2").expect("set");
        assert_eq!(db.get_meta("x").expect("get").as_deref(), Some("2"));
        db.delete_meta("x").expect("del");
        assert_eq!(db.get_meta("x").expect("get"), None);
    }

    #[test]
    fn reopening_a_file_db_keeps_data_and_does_not_remigrate() {
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("g.sqlite");
        Db::open(&path)
            .expect("open")
            .set_meta("k", "v")
            .expect("set");
        let db = Db::open(&path).expect("reopen");
        assert_eq!(db.get_meta("k").expect("get").as_deref(), Some("v"));
    }

    #[test]
    fn refuses_newer_schema() {
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("g.sqlite");
        drop(Db::open(&path).expect("open"));
        let conn = Connection::open(&path).expect("raw");
        conn.pragma_update(None, "user_version", 99).expect("bump");
        drop(conn);
        assert!(matches!(
            Db::open(&path),
            Err(DbError::TooNew { found: 99, .. })
        ));
    }
}
