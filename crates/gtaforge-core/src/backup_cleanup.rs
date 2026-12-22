//! "Eski yedekleri temizle" (release blocker 38): deletes backups nothing
//! can use any more, only when the user presses the button.
//!
//! A backup is one file per content hash. It is **kept** when
//! - anything outside the journal's own tables names it, or names a
//!   transaction that used it: the files an installed or disabled mod
//!   replaced, an installed dependency, GTAForge's gameconfig and the mods
//!   it put aside, the last sound change, a loader put aside. Every table is
//!   read, so a new kind of record is covered without a change here;
//! - GTAForge never wrote that content: it is the user's own file;
//! - the journal does not know it.
//!
//! What goes is content GTAForge itself wrote: files of removed mods and
//! older versions of rebuilt car packs.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use rusqlite::types::ValueRef;

use crate::db::{Db, DbError};
use crate::hash::is_sha256;

/// The journal's own tables and the store's link list: they name every
/// file ever written, so they do not say what is still needed.
const LOG_TABLES: [&str; 4] = ["tx", "tx_step", "tx_dir", "store_link"];

#[derive(Debug, thiserror::Error)]
pub enum CleanupError {
    #[error("the backups are being moved or an installation is running")]
    Busy,
    #[error("the backups changed since the summary was shown")]
    Changed,
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("database: {0}")]
    Sql(#[from] rusqlite::Error),
}

impl CleanupError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Busy => "E_BACKUP_BUSY",
            Self::Changed => "E_CLEANUP_CHANGED",
            Self::Db(_) | Self::Sql(_) => "E_DB",
        }
    }
}

/// What a clean-up deletes and keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cleanup {
    pub files: u64,
    pub bytes: u64,
    pub kept_files: u64,
    pub kept_bytes: u64,
    #[serde(skip)]
    names: Vec<(String, u64)>,
}

/// Every word (letters, digits, `-`) in the text values outside the
/// journal's tables, lower case.
fn mentioned(db: &Db) -> Result<HashSet<String>, CleanupError> {
    let tables: Vec<String> = db
        .conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut out = HashSet::new();
    for t in tables.iter().filter(|t| !LOG_TABLES.contains(&t.as_str())) {
        let mut stmt = db
            .conn
            .prepare(&format!("SELECT * FROM \"{}\"", t.replace('"', "\"\"")))?;
        let columns = stmt.column_count();
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            for i in 0..columns {
                if let ValueRef::Text(b) = r.get_ref(i)? {
                    out.extend(
                        String::from_utf8_lossy(b)
                            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                            .filter(|w| !w.is_empty())
                            .map(str::to_ascii_lowercase),
                    );
                }
            }
        }
    }
    Ok(out)
}

/// The backups nothing can use any more.
fn unused(db: &Db) -> Result<BTreeSet<String>, CleanupError> {
    let named = mentioned(db)?;
    let mut keep: BTreeMap<String, bool> = BTreeMap::new();
    let mut stmt = db
        .conn
        .prepare("SELECT tx_id, backup FROM tx_step WHERE backup IS NOT NULL")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let (tx, sha): (String, String) = (r.get(0)?, r.get(1)?);
        let needed = named.contains(&tx.to_ascii_lowercase()) || named.contains(&sha);
        *keep.entry(sha).or_default() |= needed;
    }
    let written: HashSet<String> = db
        .conn
        .prepare("SELECT DISTINCT new_sha FROM tx_step WHERE new_sha IS NOT NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(keep
        .into_iter()
        .filter(|(sha, needed)| !needed && is_sha256(sha) && written.contains(sha))
        .map(|(sha, _)| sha)
        .collect())
}

/// What a clean-up would do now; changes nothing.
pub fn plan(db: &Db, dir: &Path) -> Result<Cleanup, CleanupError> {
    let pending: i64 =
        db.conn
            .query_row("SELECT COUNT(*) FROM tx WHERE state = 'pending'", [], |r| {
                r.get(0)
            })?;
    if pending > 0 || crate::launch_check::is_open(db)? || crate::backup_location::moving(db)? {
        return Err(CleanupError::Busy);
    }
    let unused = unused(db)?;
    let mut out = Cleanup::default();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(out);
    };
    for e in entries.flatten() {
        // `metadata` of a directory entry does not follow links.
        let Ok(m) = e.metadata() else { continue };
        if !m.is_file() {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if unused.contains(&name) {
            out.files += 1;
            out.bytes += m.len();
            out.names.push((name, m.len()));
        } else {
            out.kept_files += 1;
            out.kept_bytes += m.len();
        }
    }
    Ok(out)
}

/// Deletes what the user was shown (`files`, `bytes`); when that is no
/// longer what would go, nothing is deleted. Returns what really went: a
/// file that cannot be deleted stays and counts as kept.
pub fn run(db: &Db, dir: &Path, files: u64, bytes: u64) -> Result<Cleanup, CleanupError> {
    let p = plan(db, dir)?;
    if (p.files, p.bytes) != (files, bytes) {
        return Err(CleanupError::Changed);
    }
    let mut out = Cleanup {
        kept_files: p.kept_files,
        kept_bytes: p.kept_bytes,
        ..Default::default()
    };
    for (name, size) in p.names {
        match std::fs::remove_file(dir.join(&name)) {
            Ok(()) => {
                out.files += 1;
                out.bytes += size;
            }
            Err(e) => {
                tracing::warn!(file = %name, error = %e, "old backup could not be deleted");
                out.kept_files += 1;
                out.kept_bytes += size;
            }
        }
    }
    tracing::info!(
        files = out.files,
        bytes = out.bytes,
        "old backups deleted by the user"
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::{Journal, Op, Plan};

    fn put(rel: &str, source: std::path::PathBuf) -> Plan {
        Plan {
            kind: "t".into(),
            label: "t".into(),
            ops: vec![Op::Put {
                rel: rel.into(),
                source,
                expected_replace: true,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn only_unused_files_gtaforge_wrote_go_and_only_as_shown() {
        let t = tempfile::tempdir().expect("tmp");
        let (game, backups) = (t.path().join("game"), t.path().join("b"));
        std::fs::create_dir_all(game.join("scripts")).expect("game");
        std::fs::write(game.join("scripts/a.ini"), b"the user's").expect("own");
        let db = Db::open_in_memory().expect("db");
        let j = Journal::new(&db, &backups);
        let mut txs = Vec::new();
        for body in ["one", "two!", "three"] {
            let src = t.path().join(body);
            std::fs::write(&src, body).expect("src");
            txs.push(j.apply(&game, &put("scripts/a.ini", src)).expect("apply"));
        }
        // A file the journal does not know stays too.
        std::fs::write(backups.join("f".repeat(64)), b"unknown").expect("file");

        let p = plan(&db, &backups).expect("plan");
        assert_eq!((p.files, p.bytes, p.kept_files), (2, 7, 2));
        // Named anywhere, by transaction or by hash: kept.
        db.set_meta("aside", &txs[1]).expect("meta");
        assert_eq!(plan(&db, &backups).expect("plan").bytes, 4);
        let two = crate::hash::sha256_bytes(b"two!");
        db.set_meta("json", &format!("[[\"x\",\"{two}\"]]"))
            .expect("meta");
        assert_eq!(plan(&db, &backups).expect("plan").files, 0);
        db.delete_meta("json").expect("meta");

        // Not what was shown: nothing goes.
        assert_eq!(
            run(&db, &backups, 2, 7).expect_err("changed").code(),
            "E_CLEANUP_CHANGED"
        );
        assert!(backups.join(&two).is_file());
        assert_eq!(run(&db, &backups, 1, 4).expect("run").files, 1);
        assert!(!backups.join(&two).exists());
        for kept in [b"the user's".as_slice(), b"one"] {
            assert!(backups.join(crate::hash::sha256_bytes(kept)).is_file());
        }

        db.conn
            .execute("UPDATE tx SET state = 'pending' WHERE id = ?1", [&txs[0]])
            .expect("pending");
        assert_eq!(
            plan(&db, &backups).expect_err("busy").code(),
            "E_BACKUP_BUSY"
        );
    }

    /// Only calculates, on a **copy** of a real database:
    /// `GTAFORGE_DB_COPY=<copy> GTAFORGE_BACKUPS=<folder>`.
    #[test]
    #[ignore = "needs a copy of a real database"]
    fn plan_for_a_real_folder() {
        let env = |k: &str| std::path::PathBuf::from(std::env::var(k).expect(k));
        let db = Db::open(&env("GTAFORGE_DB_COPY")).expect("db");
        let p = plan(&db, &env("GTAFORGE_BACKUPS")).expect("plan");
        println!("{} files, {} bytes go", p.files, p.bytes);
        println!("{} files, {} bytes stay", p.kept_files, p.kept_bytes);
    }
}
