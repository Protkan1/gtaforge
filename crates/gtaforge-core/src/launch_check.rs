//! "Oyun açılmıyor": turns groups of tools off one after another, to find
//! the one that keeps the game from starting (docs/launch-check.md).
//!
//! The journal is the record of what is off: every committed transaction of
//! kind [`KIND`] is still to be put back. What this module keeps in the
//! database besides is only what the user is shown.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::db::{Db, DbError};
use crate::deps::Manifest;
use crate::journal::{Journal, JournalError, Op, Plan};

/// Kind of the transactions that turn a group off.
pub const KIND: &str = "launch-check";
/// Kind of the ones that put it back.
pub const UNDO_KIND: &str = "launch-check-undo";
const META: &str = "launch_check";

/// In the order they are turned off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Layer {
    Shvdn,
    Asi,
    Cars,
    Lml,
}

impl Layer {
    pub const ALL: [Layer; 4] = [Layer::Shvdn, Layer::Asi, Layer::Cars, Layer::Lml];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Off {
    pub layer: Layer,
    pub files: Vec<String>,
}

/// What the answers led to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// `None`: the game does not start with every group off either.
    pub culprit: Option<Off>,
}

/// What the page shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    /// Turned off so far, in order.
    pub off: Vec<Off>,
    pub outcome: Option<Outcome>,
}

pub fn load(db: &Db) -> Result<Option<Run>, DbError> {
    Ok(db
        .get_meta(META)?
        .and_then(|t| serde_json::from_str(&t).ok()))
}

pub fn save(db: &Db, run: Option<&Run>) -> Result<(), DbError> {
    match run {
        Some(r) => db.set_meta(META, &serde_json::to_string(r).unwrap_or_default()),
        None => db.delete_meta(META),
    }
}

/// Is anything still off?
pub fn is_open(db: &Db) -> Result<bool, DbError> {
    Ok(db.conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM tx WHERE kind = ?1 AND state = 'committed')",
        [KIND],
        |r| r.get(0),
    )?)
}

fn asi_files(game_root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for dir in ["", "scripts", "plugins"] {
        for e in fs::read_dir(game_root.join(dir))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.to_ascii_lowercase().ends_with(".asi") && e.path().is_file() {
                out.push(if dir.is_empty() {
                    name
                } else {
                    format!("{dir}/{name}")
                });
            }
        }
    }
    out.sort_by_key(|n| n.to_ascii_lowercase());
    out
}

/// `install.xml` of every folder that holds a car GTAForge installed.
fn car_packs(db: &Db, game_root: &Path) -> Result<Vec<String>, DbError> {
    let folders: Vec<String> = db
        .conn
        .prepare(
            "SELECT DISTINCT COALESCE(g.folder, p.folder) FROM installed_part p
             LEFT JOIN gf_pack g ON g.name = p.pack
             WHERE p.car_key IS NOT NULL AND COALESCE(g.folder, p.folder) IS NOT NULL
             ORDER BY 1",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(folders
        .into_iter()
        .map(|f| format!("{f}/install.xml"))
        .filter(|f| game_root.join(f).is_file())
        .collect())
}

/// The groups that have something to turn off now.
pub fn groups(db: &Db, game_root: &Path, manifest: &Manifest) -> Result<Vec<Off>, DbError> {
    let cars = car_packs(db, game_root)?;
    // Many cars do not load without these (T8): they go with the cars.
    let helpers: Vec<String> = ["heap-adjuster", "packfile-limit-adjuster"]
        .iter()
        .filter_map(|id| manifest.get(id))
        .flat_map(|d| d.detect.any_of.iter())
        .map(|f| f.to_ascii_lowercase())
        .collect();
    let is_shvdn = |f: &String| f.to_ascii_lowercase().starts_with("scripthookvdotnet");
    let (shvdn, rest): (Vec<_>, Vec<_>) = asi_files(game_root).into_iter().partition(is_shvdn);
    let (helper, asi): (Vec<_>, Vec<_>) = rest
        .into_iter()
        .partition(|f| !cars.is_empty() && helpers.contains(&f.to_ascii_lowercase()));
    let lml = if game_root.join("vfs.dll").is_file() {
        ["version.dll", "vfs.dll"]
            .into_iter()
            .filter(|f| game_root.join(f).is_file())
            .map(str::to_owned)
            .collect()
    } else {
        Vec::new()
    };
    let cars = cars.into_iter().chain(helper).collect();
    Ok(Layer::ALL
        .into_iter()
        .zip([shvdn, asi, cars, lml])
        .map(|(layer, files)| Off { layer, files })
        .filter(|o| !o.files.is_empty())
        .collect())
}

/// Turns one group off.
pub fn turn_off(
    journal: &Journal<'_>,
    game_root: &Path,
    work: &Path,
    off: &Off,
) -> Result<String, JournalError> {
    let mut ops = Vec::new();
    // LML rewrites its list when folders come and go; writing the same
    // content makes the journal keep it, and undoing puts it back.
    let list = game_root.join("lml/mods.xml");
    let copy = work.join(format!("launch-check-{}.xml", uuid::Uuid::new_v4()));
    if off.layer == Layer::Cars && list.is_file() {
        let io = |e: std::io::Error| JournalError::Io {
            path: copy.display().to_string(),
            source: e,
        };
        fs::create_dir_all(work).map_err(io)?;
        fs::copy(&list, &copy).map_err(io)?;
        ops.push(Op::Put {
            rel: "lml/mods.xml".into(),
            source: copy.clone(),
            expected_replace: true,
        });
    }
    ops.extend(off.files.iter().map(|rel| Op::Remove { rel: rel.clone() }));
    let done = journal.apply(
        game_root,
        &Plan {
            kind: KIND.into(),
            label: format!("Launch check: {:?} off", off.layer),
            ops,
            ..Default::default()
        },
    );
    let _ = fs::remove_file(copy);
    done
}

/// Puts everything back, the last group first. Returns how many groups.
pub fn restore(journal: &Journal<'_>) -> Result<usize, JournalError> {
    let open: Vec<String> = journal
        .transactions()?
        .into_iter()
        .filter(|(_, kind, state)| kind == KIND && state == "committed")
        .map(|(id, _, _)| id)
        .collect();
    for tx in open.iter().rev() {
        // `force`: the only file these steps wrote is LML's own list, which
        // LML may have changed since.
        journal.revert(tx, true)?;
    }
    Ok(open.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        fs::write(p, text).expect("write");
    }

    fn tree(root: &Path) -> Vec<(String, Vec<u8>)> {
        fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
            for e in fs::read_dir(dir).expect("dir").flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(root, &p, out);
                } else {
                    let rel = p.strip_prefix(root).expect("rel");
                    out.push((
                        rel.to_string_lossy().replace('\\', "/"),
                        fs::read(&p).expect("read"),
                    ));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out.sort();
        out
    }

    fn game(root: &Path, db: &Db, with_car: bool) {
        for f in [
            "GTA5.exe",
            "ScriptHookV.dll",
            "ScriptHookVDotNet.asi",
            "scripthookvdotnet-loader.asi",
            "Menyoo.asi",
            "HeapAdjuster.asi",
            "scripts/Extra.asi",
            "scripts/a.dll",
            "version.dll",
            "vfs.dll",
            "lml/gtaforge_map/install.xml",
            "lml/gtaforge_gfveh001/install.xml",
            "lml/gtaforge_gfveh001/dlc.rpf",
        ] {
            put(root, f, f);
        }
        put(root, "lml/mods.xml", "<mine/>");
        if with_car {
            db.conn
                .execute_batch(
                    "INSERT INTO gf_pack (name, folder) VALUES ('gfveh001', 'lml/gtaforge_gfveh001');",
                )
                .expect("pack");
            db.conn
                .execute_batch("PRAGMA foreign_keys = OFF;")
                .expect("fk");
            db.conn
                .execute_batch(
                    "INSERT INTO installed_part (mod_id, part_index, title, detail_json, renames_json, car_key, pack, files_json)
                     VALUES ('m', 0, 't', '{}', '[]', 'k', 'gfveh001', '[]');",
                )
                .expect("part");
        }
    }

    fn files(g: &[Off], layer: Layer) -> Vec<&str> {
        g.iter()
            .find(|o| o.layer == layer)
            .map(|o| o.files.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }

    #[test]
    fn groups_hold_what_belongs_to_them() {
        let tmp = tempfile::tempdir().expect("tmp");
        let db = Db::open_in_memory().expect("db");
        let m = Manifest::embedded().expect("manifest");
        assert_eq!(groups(&db, tmp.path(), &m).expect("empty"), []);
        game(tmp.path(), &db, false);
        let g = groups(&db, tmp.path(), &m).expect("no cars");
        assert_eq!(
            files(&g, Layer::Asi),
            ["HeapAdjuster.asi", "Menyoo.asi", "scripts/Extra.asi"]
        );
        assert!(files(&g, Layer::Cars).is_empty());

        let tmp = tempfile::tempdir().expect("tmp");
        game(tmp.path(), &db, true);
        let g = groups(&db, tmp.path(), &m).expect("cars");
        assert_eq!(
            files(&g, Layer::Shvdn),
            ["scripthookvdotnet-loader.asi", "ScriptHookVDotNet.asi"]
        );
        assert_eq!(files(&g, Layer::Asi), ["Menyoo.asi", "scripts/Extra.asi"]);
        assert_eq!(
            files(&g, Layer::Cars),
            ["lml/gtaforge_gfveh001/install.xml", "HeapAdjuster.asi"]
        );
        assert_eq!(files(&g, Layer::Lml), ["version.dll", "vfs.dll"]);
    }

    #[test]
    fn everything_comes_back_and_nothing_else_is_written_meanwhile() {
        let tmp = tempfile::tempdir().expect("tmp");
        let root = tmp.path().join("game");
        let db = Db::open_in_memory().expect("db");
        game(&root, &db, true);
        let before = tree(&root);
        let journal = Journal::new(&db, tmp.path().join("backups"));
        let m = Manifest::embedded().expect("manifest");
        for off in groups(&db, &root, &m).expect("groups") {
            turn_off(&journal, &root, &tmp.path().join("work"), &off).expect("off");
            assert!(off.files.iter().all(|f| !root.join(f).exists()));
        }
        assert!(is_open(&db).expect("open"));
        assert_eq!(groups(&db, &root, &m).expect("all off"), []);
        assert!(root.join("lml/gtaforge_gfveh001/dlc.rpf").is_file());

        // The game ran: LML rewrote its list.
        put(&root, "lml/mods.xml", "<rewritten/>");
        let plan = Plan {
            kind: "install".into(),
            label: "x".into(),
            ops: vec![Op::Remove {
                rel: "scripts/a.dll".into(),
            }],
            ..Default::default()
        };
        let e = journal.apply(&root, &plan).expect_err("refused");
        assert_eq!(e.code(), "E_LAUNCH_CHECK");
        assert!(matches!(
            crate::backup_cleanup::plan(&db, &tmp.path().join("backups")),
            Err(crate::backup_cleanup::CleanupError::Busy)
        ));

        assert_eq!(restore(&journal).expect("restore"), 4);
        assert_eq!(tree(&root), before);
        assert!(!is_open(&db).expect("closed"));
        assert_eq!(restore(&journal).expect("again"), 0);
        journal.apply(&root, &plan).expect("allowed again");
    }

    /// Every point a crash or a failing disk can hit, while turning off and
    /// while putting back.
    #[test]
    fn a_failure_at_any_step_leaves_nothing_off() {
        for at in 0..4 {
            let tmp = tempfile::tempdir().expect("tmp");
            let root = tmp.path().join("game");
            let db = Db::open_in_memory().expect("db");
            game(&root, &db, true);
            let before = tree(&root);
            let journal = Journal::new(&db, tmp.path().join("backups"));
            let plan = Plan {
                kind: KIND.into(),
                label: "x".into(),
                ops: ["version.dll", "vfs.dll", "Menyoo.asi", "HeapAdjuster.asi"]
                    .map(|rel| Op::Remove { rel: rel.into() })
                    .to_vec(),
                ..Default::default()
            };
            journal
                .apply_then_crash(&root, &plan, &|i, _| {
                    if i == at {
                        Err(std::io::Error::other("crash"))
                    } else {
                        Ok(())
                    }
                })
                .expect_err("crash");
            journal.recover().expect("recover");
            assert!(!is_open(&db).expect("open"));
            assert_eq!(tree(&root), before, "crash at step {at}");

            // Off for good, then a file cannot be put back: a folder is in
            // its place. Nothing is half restored, and later it works.
            let off = Off {
                layer: Layer::Lml,
                files: vec!["version.dll".into(), "vfs.dll".into()],
            };
            turn_off(&journal, &root, tmp.path(), &off).expect("off");
            fs::create_dir_all(root.join("vfs.dll/x")).expect("in the way");
            restore(&journal).expect_err("in the way");
            assert!(is_open(&db).expect("still open"));
            fs::remove_dir_all(root.join("vfs.dll")).expect("clear");
            restore(&journal).expect("restore");
            assert_eq!(tree(&root), before);
        }
    }
}
