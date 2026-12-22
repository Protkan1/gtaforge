//! "Paketlerim": the `.gfpack` files the user made or opened (release
//! blocker 45). Only a list of paths in `meta`; taking a pack off the list
//! never touches its file or an installed mod.

use std::path::Path;

use crate::db::{Db, DbError, keys, now_unix};

/// Oldest entries beyond this go.
const MAX: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub path: String,
    /// Name and mod count as last seen, shown when the file is gone.
    pub name: String,
    pub mods: usize,
    /// Made on this PC (else opened).
    pub created: bool,
    /// Unix time it was made or last opened.
    pub at: i64,
}

fn same(a: &str, b: &str) -> bool {
    a.replace('/', "\\").to_lowercase() == b.replace('/', "\\").to_lowercase()
}

/// The list, newest first. An unreadable list counts as empty.
pub fn all(db: &Db) -> Result<Vec<Listed>, DbError> {
    Ok(db
        .get_meta(keys::PACK_LIST)?
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default())
}

fn save(db: &Db, list: &[Listed]) -> Result<(), DbError> {
    db.set_meta(
        keys::PACK_LIST,
        &serde_json::to_string(list).unwrap_or_else(|_| "[]".into()),
    )
}

/// Puts a pack on top of the list. One made here stays "made here" when it
/// is opened later.
pub fn remember(
    db: &Db,
    path: &Path,
    name: &str,
    mods: usize,
    created: bool,
) -> Result<(), DbError> {
    let path = path.to_string_lossy().into_owned();
    let mut list = all(db)?;
    let was_created = list.iter().any(|l| same(&l.path, &path) && l.created);
    list.retain(|l| !same(&l.path, &path));
    list.insert(
        0,
        Listed {
            path,
            name: name.to_string(),
            mods,
            created: created || was_created,
            at: now_unix(),
        },
    );
    list.truncate(MAX);
    save(db, &list)
}

/// Takes a pack off the list; the file stays where it is.
pub fn forget(db: &Db, path: &str) -> Result<(), DbError> {
    let mut list = all(db)?;
    list.retain(|l| !same(&l.path, path));
    save(db, &list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_once_per_file_and_forgetting_keeps_the_file() {
        let d = tempfile::tempdir().expect("tmp");
        let db = Db::open_in_memory().expect("db");
        let a = d.path().join("a.gfpack");
        std::fs::write(&a, b"x").expect("write");
        remember(&db, &a, "A", 3, true).expect("a");
        remember(&db, &d.path().join("b.gfpack"), "B", 1, false).expect("b");
        let upper = a.to_string_lossy().to_uppercase();
        remember(&db, Path::new(&upper), "A2", 4, false).expect("a again");
        let l = all(&db).expect("list");
        assert_eq!(l.len(), 2);
        assert_eq!(
            (l[0].name.as_str(), l[0].mods, l[0].created),
            ("A2", 4, true)
        );
        assert!(!l[1].created);
        forget(&db, &a.to_string_lossy()).expect("forget");
        assert_eq!(all(&db).expect("list").len(), 1);
        assert!(a.is_file());
    }
}
