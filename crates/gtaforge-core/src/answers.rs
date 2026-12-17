//! The user's answers for one mod (variant choices, manual mappings,
//! conflict choices), stored by mod id so analysing the same mod again does
//! not ask again (M2 2.10).
//!
//! Keys are namespaced by what they answer:
//! - `variant:<group key>` → chosen variant folder;
//! - `map:<file rel>` → manual target (see `mapping`);
//! - `conflict:<kind>:<value>` → chosen resolution.

use std::collections::BTreeMap;

use rusqlite::params;

use crate::db::{Db, DbError};

pub const VARIANT: &str = "variant:";
pub const MAP: &str = "map:";
pub const CONFLICT: &str = "conflict:";

/// Every stored answer of `mod_id`, key → value.
pub fn load(db: &Db, mod_id: &str) -> Result<BTreeMap<String, String>, DbError> {
    let mut stmt = db
        .conn
        .prepare("SELECT key, value FROM mod_answer WHERE mod_id = ?1")?;
    let rows = stmt.query_map(params![mod_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut out = BTreeMap::new();
    for r in rows {
        let (k, v): (String, String) = r?;
        out.insert(k, v);
    }
    Ok(out)
}

/// Stores (or replaces) one answer; `None` removes it.
/// Drops the answers of `mod_id` whose key starts with `prefix`.
pub fn forget_prefix(db: &Db, mod_id: &str, prefix: &str) -> Result<(), DbError> {
    db.conn.execute(
        "DELETE FROM mod_answer WHERE mod_id = ?1 AND substr(key, 1, length(?2)) = ?2",
        params![mod_id, prefix],
    )?;
    Ok(())
}

pub fn save(db: &Db, mod_id: &str, key: &str, value: Option<&str>) -> Result<(), DbError> {
    match value {
        Some(v) => db.conn.execute(
            "INSERT INTO mod_answer (mod_id, key, value) VALUES (?1, ?2, ?3)
             ON CONFLICT (mod_id, key) DO UPDATE SET value = excluded.value",
            params![mod_id, key, v],
        )?,
        None => db.conn.execute(
            "DELETE FROM mod_answer WHERE mod_id = ?1 AND key = ?2",
            params![mod_id, key],
        )?,
    };
    Ok(())
}

/// The answers with one prefix, prefix removed.
pub fn with_prefix(all: &BTreeMap<String, String>, prefix: &str) -> BTreeMap<String, String> {
    all.iter()
        .filter_map(|(k, v)| k.strip_prefix(prefix).map(|k| (k.to_string(), v.clone())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_round_trip_per_mod() {
        let db = Db::open_in_memory().expect("db");
        save(&db, "m1", "variant:pack:a", Some("Add-On/a")).expect("save");
        save(&db, "m1", "map:x.asi", Some("skip")).expect("save");
        save(&db, "m2", "variant:pack:a", Some("other")).expect("save");
        save(&db, "m1", "variant:pack:a", Some("Add-On/b")).expect("replace");
        let a = load(&db, "m1").expect("load");
        assert_eq!(a.len(), 2);
        assert_eq!(with_prefix(&a, VARIANT)["pack:a"], "Add-On/b");
        save(&db, "m1", "map:x.asi", None).expect("remove");
        assert_eq!(load(&db, "m1").expect("load").len(), 1);
    }
}
