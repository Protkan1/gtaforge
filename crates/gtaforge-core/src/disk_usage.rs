//! Disk use of GTAForge (owner request, 2026-12-12): what each installed
//! mod takes in the game folder, grouped by kind, plus the store, the
//! backups and the game's `lml` folder.
//!
//! Two sizes for everything:
//! - **apparent**: the sum of the file sizes, what Explorer shows;
//! - **real**: what the disk really loses. A file the journal hard-linked
//!   from the store into the game (same volume, A45) holds its data once:
//!   it counts in the store, and as 0 in the game.
//!
//! A full scan reads file sizes from disk. Its result is kept in the
//! database (`meta` key [`CACHE_KEY`]), so opening the view is instant;
//! only "Yenile" scans again.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::db::{Db, DbError};
use crate::engine::Analysis;
use crate::modtree::ModTree;

/// `meta` key of the last scan (JSON of [`Usage`]).
pub const CACHE_KEY: &str = "disk_usage";

/// One row of the view: a group, a mod or a folder.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageNode {
    /// Stable key: `group:<kind>`, `mod:<id>`, `folder:<name>`.
    pub key: String,
    /// Group kind (`vehicle`, `map`, …), mod name or folder name.
    pub label: String,
    /// Installed mod id, for the link to its Garage card.
    #[serde(default)]
    pub mod_id: Option<String>,
    pub apparent: u64,
    pub real: u64,
    /// Largest first.
    #[serde(default)]
    pub children: Vec<UsageNode>,
}

/// The whole view.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// Mods in the game folder, by kind, then each mod.
    pub mods: UsageNode,
    pub store: UsageNode,
    pub backups: UsageNode,
    /// The game's `lml` folder as a whole. It holds most mod files, so it
    /// overlaps `mods` and is not added to the total.
    pub lml: UsageNode,
    /// `mods + store + backups`, real and apparent.
    pub total_apparent: u64,
    pub total_real: u64,
    /// Unix time of the scan.
    pub scanned_at: i64,
}

/// What a mod will take once installed: the files its installable parts
/// use (blocked parts and unused files left out). Shown in the report and
/// kept as the Garage size, so both say the same.
pub fn install_bytes(tree: &ModTree, analysis: &Analysis) -> u64 {
    let rels: BTreeSet<&str> = analysis
        .claims
        .iter()
        .filter(|c| c.blocker.is_none() && !c.is_off())
        .flat_map(|c| c.files.iter().map(String::as_str))
        .collect();
    tree.files
        .iter()
        .filter(|f| rels.contains(f.rel.as_str()))
        .map(|f| f.size)
        .sum()
}

/// The group of a part kind.
pub fn group_of(kind: &str) -> &'static str {
    let k = kind.to_ascii_lowercase();
    if k.contains("script") {
        "script"
    } else if k.contains("map") || k.contains("placement") {
        "map"
    } else if k.contains("replace") {
        "replace"
    } else if k.contains("reshade") || k.contains("preset") {
        "graphics"
    } else if k == "vehicle" {
        "vehicle"
    } else {
        "other"
    }
}

/// Apparent size of a folder tree (0 if it does not exist). `seen` is
/// called once for every folder read, for the progress display.
fn dir_size(p: &Path, seen: &mut dyn FnMut()) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else {
        return 0;
    };
    seen();
    rd.flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path(), seen),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

/// What a scan needs from the database, read in one short step so the
/// lock is not held while the disk is walked.
#[derive(Debug, Clone, Default)]
pub struct ScanInput {
    /// Installed mods: id, name, transaction, size (the share weight).
    mods: Vec<(String, String, String, u64)>,
    /// Part groups of each mod, with counts.
    kinds: BTreeMap<String, BTreeMap<&'static str, usize>>,
    /// Game-relative path (lower case) → (time, transaction, hard-linked).
    owner: BTreeMap<String, (i64, String, bool)>,
}

fn sort(nodes: &mut [UsageNode]) {
    nodes.sort_by(|a, b| b.real.cmp(&a.real).then(b.apparent.cmp(&a.apparent)));
}

fn folder(name: &str, size: u64) -> UsageNode {
    UsageNode {
        key: format!("folder:{name}"),
        label: name.to_string(),
        mod_id: None,
        apparent: size,
        real: size,
        children: Vec::new(),
    }
}

/// Scans the disk and keeps the result (tests and simple callers; the app
/// uses [`read_input`], [`measure`] and [`save`] so the database lock is
/// held only for the two short database steps).
pub fn scan(db: &Db, game: &Path, store: &Path, backups: &Path) -> Result<Usage, DbError> {
    let input = read_input(db)?;
    let usage = measure(&input, game, store, backups, &mut |_| {});
    save(db, &usage)?;
    Ok(usage)
}

/// Keeps a scan for the next opening of the view.
pub fn save(db: &Db, usage: &Usage) -> Result<(), DbError> {
    if let Ok(json) = serde_json::to_string(usage) {
        db.set_meta(CACHE_KEY, &json)?;
    }
    Ok(())
}

/// Reads what a scan needs from the database.
///
/// Each file the journal wrote for an installed mod is counted once, for
/// the latest transaction that wrote it; a transaction that installed
/// several mods (a batch, a merged car pack) is shared by their sizes.
pub fn read_input(db: &Db) -> Result<ScanInput, DbError> {
    // Installed mods: id, name, tx, size share, part kinds.
    let mut mods: Vec<(String, String, String, u64)> = Vec::new();
    {
        let mut st = db
            .conn
            .prepare("SELECT id, display_name, name, tx_id, size_bytes FROM installed_mod")?;
        // The same name the Garage shows: the mod's "Make Model", else the
        // archive name without its download prefix and extension.
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?.unwrap_or_else(|| {
                    crate::presentation::clean_name(&r.get::<_, String>(2).unwrap_or_default())
                }),
                r.get::<_, String>(3)?,
                u64::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
            ))
        })?;
        for r in rows {
            mods.push(r?);
        }
    }
    let mut kinds: BTreeMap<String, BTreeMap<&'static str, usize>> = BTreeMap::new();
    {
        let mut st = db.conn.prepare("SELECT mod_id, kind FROM installed_part")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for r in rows {
            let (id, kind) = r?;
            *kinds
                .entry(id)
                .or_default()
                .entry(group_of(&kind))
                .or_default() += 1;
        }
    }
    let linked: BTreeSet<String> = {
        let mut st = db.conn.prepare("SELECT source FROM store_link")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect::<Result<_, _>>()?
    };
    // Files of the mods' transactions: each path for its latest writer.
    let txs: BTreeSet<&str> = mods.iter().map(|m| m.2.as_str()).collect();
    let mut owner: BTreeMap<String, (i64, String, bool)> = BTreeMap::new();
    {
        let mut st = db.conn.prepare(
            "SELECT s.rel_path, s.source, t.created_at, t.id FROM tx_step s JOIN tx t ON t.id = s.tx_id
             WHERE s.op = 'put' AND t.state = 'committed'",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        for r in rows {
            let (rel, source, at, tx) = r?;
            if !txs.contains(tx.as_str()) {
                continue;
            }
            let is_link = source.is_some_and(|s| linked.contains(&s));
            let key = rel.to_ascii_lowercase();
            if owner.get(&key).is_none_or(|(old, _, _)| at >= *old) {
                owner.insert(key, (at, tx, is_link));
            }
        }
    }
    Ok(ScanInput { mods, kinds, owner })
}

/// Walks the disk (no database access). `progress` gets the number of
/// folders and files read so far, now and then.
pub fn measure(
    input: &ScanInput,
    game: &Path,
    store: &Path,
    backups: &Path,
    progress: &mut dyn FnMut(u64),
) -> Usage {
    let ScanInput { mods, kinds, owner } = input;
    let mut done = 0u64;
    let mut tick = |done: &mut u64| {
        *done += 1;
        if (*done).is_multiple_of(64) {
            progress(*done);
        }
    };
    // Sizes per transaction.
    let mut per_tx: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for (rel, (_, tx, is_link)) in owner {
        tick(&mut done);
        let Ok(meta) = std::fs::metadata(game.join(rel)) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let e = per_tx.entry(tx.clone()).or_default();
        let is_link = *is_link;
        e.0 += meta.len();
        if !is_link {
            e.1 += meta.len();
        }
    }
    // Share each transaction among its mods.
    let mut by_tx: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, m) in mods.iter().enumerate() {
        by_tx.entry(m.2.as_str()).or_default().push(i);
    }
    let mut groups: BTreeMap<&'static str, Vec<UsageNode>> = BTreeMap::new();
    for (tx, idx) in &by_tx {
        let (apparent, real) = per_tx.get(*tx).copied().unwrap_or_default();
        let weights: u64 = idx.iter().map(|&i| mods[i].3.max(1)).sum();
        for &i in idx {
            let (id, name, _, w) = &mods[i];
            let share = |v: u64| {
                u64::try_from(u128::from(v) * u128::from((*w).max(1)) / u128::from(weights.max(1)))
                    .unwrap_or(v)
            };
            let group = kinds
                .get(id)
                .and_then(|k| k.iter().max_by_key(|(_, n)| **n).map(|(g, _)| *g))
                .unwrap_or("other");
            groups.entry(group).or_default().push(UsageNode {
                key: format!("mod:{id}"),
                label: name.clone(),
                mod_id: Some(id.clone()),
                apparent: share(apparent),
                real: share(real),
                children: Vec::new(),
            });
        }
    }
    let mut children: Vec<UsageNode> = groups
        .into_iter()
        .map(|(g, mut list)| {
            sort(&mut list);
            UsageNode {
                key: format!("group:{g}"),
                label: g.to_string(),
                mod_id: None,
                apparent: list.iter().map(|n| n.apparent).sum(),
                real: list.iter().map(|n| n.real).sum(),
                children: list,
            }
        })
        .collect();
    sort(&mut children);
    let mods_node = UsageNode {
        key: "mods".into(),
        label: "mods".into(),
        mod_id: None,
        apparent: children.iter().map(|n| n.apparent).sum(),
        real: children.iter().map(|n| n.real).sum(),
        children,
    };
    let mut seen = || tick(&mut done);
    let store_node = folder("store", dir_size(store, &mut seen));
    let backups_node = folder("backups", dir_size(backups, &mut seen));
    let lml_node = folder("lml", dir_size(&game.join("lml"), &mut seen));
    progress(done);
    Usage {
        total_apparent: mods_node.apparent + store_node.apparent + backups_node.apparent,
        total_real: mods_node.real + store_node.real + backups_node.real,
        mods: mods_node,
        store: store_node,
        backups: backups_node,
        lml: lml_node,
        scanned_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0)),
    }
}

/// The last scan, if any (no disk access).
pub fn cached(db: &Db) -> Result<Option<Usage>, DbError> {
    Ok(db
        .get_meta(CACHE_KEY)?
        .and_then(|j| serde_json::from_str(&j).ok()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file the journal hard-linked from the store counts 0 in the game;
    /// a batch transaction is shared by the mods' sizes.
    #[test]
    fn hard_links_count_in_the_store_only_and_batches_are_shared() {
        let t = tempfile::tempdir().expect("tmp");
        let game = t.path().join("game");
        let store = t.path().join("store");
        std::fs::create_dir_all(game.join("lml/a")).expect("mkdir");
        std::fs::create_dir_all(&store).expect("mkdir");
        std::fs::write(game.join("lml/a/big.rpf"), vec![0; 1000]).expect("w");
        std::fs::write(game.join("lml/a/small.xml"), vec![0; 100]).expect("w");
        std::fs::write(store.join("big.rpf"), vec![0; 1000]).expect("w");
        let db = Db::open_in_memory().expect("db");
        let src = store.join("big.rpf").display().to_string();
        db.conn
            .execute_batch(&format!(
                "INSERT INTO tx (id, kind, label, game_root, state, created_at) VALUES ('t1', 'install-mods', 'x', 'g', 'committed', 1);
                 INSERT INTO installed_mod (id, name, store_dir, tx_id, installed_at, size_bytes) VALUES ('m1', 'Car A', 's', 't1', 1, 300), ('m2', 'Car B', 's', 't1', 1, 100);
                 INSERT INTO installed_part (mod_id, part_index, title, detail_json, renames_json, files_json, kind) VALUES ('m1', 0, 'a', '{{}}', '[]', '[]', 'vehicle'), ('m2', 0, 'b', '{{}}', '[]', '[]', 'vehicle');
                 INSERT INTO tx_step (tx_id, idx, op, rel_path, source, state) VALUES ('t1', 0, 'put', 'lml/a/big.rpf', '{src}', 'done'), ('t1', 1, 'put', 'lml/a/small.xml', 'x', 'done');
                 INSERT INTO store_link (source, sha256, size, linked_at) VALUES ('{src}', 'h', 1000, 1);"
            ))
            .expect("rows");
        let u = scan(&db, &game, &store, &t.path().join("backups")).expect("scan");
        let cars = &u.mods.children[0];
        assert_eq!(
            (cars.key.as_str(), cars.apparent, cars.real),
            ("group:vehicle", 1100, 100)
        );
        assert_eq!(cars.children[0].label, "Car A");
        assert_eq!(
            (cars.children[0].apparent, cars.children[0].real),
            (825, 75)
        );
        assert_eq!(u.store.real, 1000);
        assert_eq!(u.total_real, 1100, "the linked file once");
        assert_eq!(u.total_apparent, 2100);
    }

    /// The disk walk reports progress and needs no database (the app holds
    /// the lock only for `read_input` and `save`).
    #[test]
    fn measure_reports_progress_without_the_database() {
        let t = tempfile::tempdir().expect("tmp");
        let store = t.path().join("store");
        for i in 0..100 {
            std::fs::create_dir_all(store.join(format!("m{i}"))).expect("mkdir");
            std::fs::write(store.join(format!("m{i}/f.bin")), [0u8; 10]).expect("w");
        }
        let mut calls = Vec::new();
        let u = measure(
            &ScanInput::default(),
            &t.path().join("game"),
            &store,
            &t.path().join("backups"),
            &mut |n| calls.push(n),
        );
        assert_eq!(u.store.apparent, 1000);
        assert!(calls.len() >= 2, "{calls:?}");
        assert_eq!(calls.last().copied(), Some(101), "every folder counted");
        assert!(calls.windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn part_kinds_map_to_groups() {
        assert_eq!(group_of("vehicle"), "vehicle");
        assert_eq!(group_of("scriptAsi"), "script");
        assert_eq!(group_of("map"), "map");
        assert_eq!(group_of("placement"), "map");
        assert_eq!(group_of("replace"), "replace");
        assert_eq!(group_of("reshadePreset"), "graphics");
        assert_eq!(group_of("manual"), "other");
    }
}
