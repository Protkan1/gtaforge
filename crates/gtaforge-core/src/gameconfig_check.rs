//! Doctor: more than one gameconfig in `lml/`, or one LML cannot use
//! (owner, 2026-12-22, release blocker 52).
//!
//! Only facts are used: a file that is not there, XML that cannot be read, a
//! folder without the `install.xml` LML needs. Which of several versions a
//! hand-made package picks in LML is not known, so nothing is said about it
//! (rule 5). Folders GTAForge installed for a mod are left alone.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::db::{Db, DbError};
use crate::gameconfig::{self, FOLDER};
use crate::hash::sha256_file;
use crate::journal::Op;
use crate::xmldom::{self, Element};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Fault {
    /// Works, but another gameconfig is there too.
    Extra,
    /// A `gameconfig.xml` LML never loads: no `install.xml` in its folder.
    NoInstallXml,
    /// `install.xml` or the gameconfig it names is missing or unreadable.
    Broken,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Faulty {
    /// Game-relative folder, or the file itself for a loose one.
    pub path: String,
    pub fault: Fault,
}

/// What is in `lml/` now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Findings {
    /// The one that stays; `None` when the right one has to be installed.
    pub keep: Option<String>,
    /// Usable gameconfigs, the kept one included.
    pub working: Vec<String>,
    pub faulty: Vec<Faulty>,
}

enum State {
    Working { pinned: bool },
    Bad(Fault),
}

/// Files the elements that replace the game's gameconfig name.
fn named_files(e: &Element, out: &mut Vec<String>) {
    let is_ours = e.text_at("GamePath").is_some_and(|p| {
        p.replace('\\', "/")
            .eq_ignore_ascii_case(gameconfig::GAME_PATH)
    });
    if is_ours && let Some(f) = e.text_at("FilePath") {
        out.push(f.replace('\\', "/"));
    }
    for c in &e.children {
        named_files(c, out);
    }
}

fn is_gameconfig(rel: &str) -> bool {
    rel.rsplit('/')
        .next()
        .is_some_and(|n| n.eq_ignore_ascii_case("gameconfig.xml"))
}

fn readable(file: &Path) -> bool {
    fs::read(file).is_ok_and(|b| {
        let text = String::from_utf8_lossy(&b);
        xmldom::parse(&text).is_ok() && crate::limits::read_values(&text).0.is_some()
    })
}

/// `None`: the folder has nothing to do with the gameconfig.
fn state_of(game_root: &Path, folder: &str, pin: Option<&str>) -> Option<State> {
    let dir = game_root.join(folder);
    let has_file = || {
        crate::mod_install::walk_folder(game_root, folder)
            .is_ok_and(|(files, _)| files.iter().any(|(rel, _)| is_gameconfig(rel)))
    };
    let manifest = dir.join("install.xml");
    if !manifest.is_file() {
        return has_file().then_some(State::Bad(Fault::NoInstallXml));
    }
    let bytes = fs::read(&manifest).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let Ok(root) = xmldom::parse(&text) else {
        return (gameconfig::replaces_gameconfig(&text) || has_file())
            .then_some(State::Bad(Fault::Broken));
    };
    let mut files = Vec::new();
    named_files(&root, &mut files);
    if files.is_empty() {
        return gameconfig::replaces_gameconfig(&text).then_some(State::Bad(Fault::Broken));
    }
    files.retain(|f| !f.contains("..") && !f.starts_with('/') && !f.contains(':'));
    let is_pinned = |f: &String| {
        pin.is_some_and(|p| sha256_file(&dir.join(f)).is_ok_and(|s| s.eq_ignore_ascii_case(p)))
    };
    if files.iter().any(is_pinned) {
        return Some(State::Working { pinned: true });
    }
    Some(if files.iter().any(|f| readable(&dir.join(f))) {
        State::Working { pinned: false }
    } else {
        State::Bad(Fault::Broken)
    })
}

/// Looks at every gameconfig in `lml/`. `pin`: sha256 of the community file
/// for this game build.
pub fn check(db: &Db, game_root: &Path, pin: Option<&str>) -> Result<Findings, DbError> {
    let owned: HashSet<String> = db
        .conn
        .prepare("SELECT lower(folder) FROM installed_part WHERE folder IS NOT NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let ours = gameconfig::installed(db).ok().flatten().is_some();
    let mut out = Findings::default();
    let mut working: Vec<(u8, String)> = Vec::new();
    for e in fs::read_dir(game_root.join("lml"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = format!("lml/{}", e.file_name().to_string_lossy());
        let is_own = path.eq_ignore_ascii_case(FOLDER);
        // Without its record GTAForge's folder is a left-over, which has a
        // check of its own.
        if owned.contains(&path.to_ascii_lowercase()) || (is_own && !ours) {
            continue;
        }
        let state = if e.path().is_dir() {
            state_of(game_root, &path, pin)
        } else {
            is_gameconfig(&path).then_some(State::Bad(Fault::NoInstallXml))
        };
        match state {
            Some(State::Working { pinned }) => {
                working.push((if is_own { 0 } else { 2 - u8::from(pinned) }, path));
            }
            Some(State::Bad(fault)) => out.faulty.push(Faulty { path, fault }),
            None => {}
        }
    }
    working.sort();
    // GTAForge's own, else the known file; of unknown ones only a single one
    // stays, since nothing says which of them is right.
    out.keep = working
        .first()
        .filter(|(rank, _)| *rank < 2 || working.len() == 1)
        .map(|(_, p)| p.clone());
    for (_, p) in &working {
        if Some(p) != out.keep.as_ref() {
            out.faulty.push(Faulty {
                path: p.clone(),
                fault: Fault::Extra,
            });
        }
    }
    out.working = working.into_iter().map(|(_, p)| p).collect();
    out.working.sort();
    out.faulty
        .sort_by(|a, b| (a.fault, &a.path).cmp(&(b.fault, &b.path)));
    Ok(out)
}

/// Steps that take the faulty ones out of the game (the journal backs up
/// every file).
pub fn aside_ops(
    game_root: &Path,
    faulty: &[Faulty],
) -> Result<Vec<Op>, crate::mod_install::InstallError> {
    let mut ops = Vec::new();
    for f in faulty {
        if game_root.join(&f.path).is_file() {
            ops.push(Op::Remove {
                rel: f.path.clone(),
            });
            continue;
        }
        let (files, dirs) = crate::mod_install::walk_folder(game_root, &f.path)?;
        ops.extend(files.into_iter().map(|(rel, _)| Op::Remove { rel }));
        ops.extend(dirs.into_iter().map(|rel| Op::RemoveDir { rel }));
        ops.push(Op::RemoveDir {
            rel: f.path.clone(),
        });
    }
    Ok(ops)
}

/// Meta key: what the button put aside. The text names the transaction, so
/// the backup clean-up keeps its files.
const ASIDE_KEY: &str = "gameconfig_aside";

/// What one press of the button did; undone as a whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Aside {
    /// Transaction that holds the files put aside.
    pub tx: String,
    pub paths: Vec<String>,
}

/// Oldest first.
pub fn asides(db: &Db) -> Result<Vec<Aside>, DbError> {
    Ok(db
        .get_meta(ASIDE_KEY)?
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default())
}

pub fn set_asides(db: &Db, list: &[Aside]) -> Result<(), DbError> {
    if list.is_empty() {
        db.delete_meta(ASIDE_KEY)
    } else {
        db.set_meta(
            ASIDE_KEY,
            &serde_json::to_string(list).unwrap_or_else(|_| "[]".into()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str =
        "<A><Item><PoolName>chandlingobject</PoolName><PoolSize value=\"2500\"/></Item></A>";

    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        fs::write(p, text).expect("write");
    }

    fn package(root: &Path, folder: &str, config: &str) {
        put(
            root,
            &format!("lml/{folder}/install.xml"),
            &gameconfig::community_install_xml(3889),
        );
        put(
            root,
            &format!("lml/{folder}/versions/3889/gameconfig.xml"),
            config,
        );
    }

    fn faults(f: &Findings) -> Vec<(&str, Fault)> {
        f.faulty
            .iter()
            .map(|x| (x.path.as_str(), x.fault))
            .collect()
    }

    #[test]
    fn one_good_package_and_other_mods_are_fine() {
        let tmp = tempfile::tempdir().expect("tmp");
        let db = Db::open_in_memory().expect("db");
        assert_eq!(
            check(&db, tmp.path(), None).expect("no lml"),
            Findings::default()
        );
        package(tmp.path(), "gameconfig", GOOD);
        // Not about the gameconfig, however odd.
        put(tmp.path(), "lml/car/install.xml", "<EasyInstall/>");
        put(tmp.path(), "lml/odd/readme.txt", "x");
        put(tmp.path(), "lml/bad/install.xml", "<a");
        put(tmp.path(), "lml/mods.xml", "<x/>");
        let f = check(&db, tmp.path(), None).expect("check");
        assert_eq!(f.keep.as_deref(), Some("lml/gameconfig"));
        assert_eq!(faults(&f), []);
    }

    #[test]
    fn unusable_packages_are_told_apart() {
        let tmp = tempfile::tempdir().expect("tmp");
        let db = Db::open_in_memory().expect("db");
        let r = tmp.path();
        package(r, "a_cut", "<A><Item>");
        package(r, "b_nopool", "<A/>");
        package(r, "c_gone", GOOD);
        fs::remove_file(r.join("lml/c_gone/versions/3889/gameconfig.xml")).expect("rm");
        put(r, "lml/d_manifest/install.xml", "<EasyInstall><Name>");
        put(r, "lml/d_manifest/gameconfig.xml", GOOD);
        put(r, "lml/e_nested/in/install.xml", "<EasyInstall/>");
        put(r, "lml/e_nested/in/versions/1/gameconfig.xml", GOOD);
        put(r, "lml/GameConfig.xml", GOOD);
        let f = check(&db, r, None).expect("check");
        assert_eq!(
            faults(&f),
            [
                ("lml/GameConfig.xml", Fault::NoInstallXml),
                ("lml/e_nested", Fault::NoInstallXml),
                ("lml/a_cut", Fault::Broken),
                ("lml/b_nopool", Fault::Broken),
                ("lml/c_gone", Fault::Broken),
                ("lml/d_manifest", Fault::Broken),
            ]
        );
        assert_eq!((f.keep, f.working.len()), (None, 0));
    }

    #[test]
    fn of_several_the_known_one_stays_and_unknown_ones_all_go() {
        let tmp = tempfile::tempdir().expect("tmp");
        let db = Db::open_in_memory().expect("db");
        package(tmp.path(), "a", &GOOD.replace("2500", "9"));
        package(tmp.path(), "b", GOOD);
        let f = check(&db, tmp.path(), None).expect("unknown");
        assert_eq!(
            faults(&f),
            [("lml/a", Fault::Extra), ("lml/b", Fault::Extra)]
        );
        assert_eq!(f.keep, None);
        let pin = crate::hash::sha256_bytes(GOOD.as_bytes());
        let f = check(&db, tmp.path(), Some(&pin)).expect("pinned");
        assert_eq!(faults(&f), [("lml/a", Fault::Extra)]);
        assert_eq!(f.keep.as_deref(), Some("lml/b"));
        assert_eq!(f.working, ["lml/a", "lml/b"]);
    }

    #[test]
    fn a_package_with_several_versions_works_when_one_does() {
        let tmp = tempfile::tempdir().expect("tmp");
        let db = Db::open_in_memory().expect("db");
        let one = |v: &str| {
            format!(
                "<R><FileReplacement><FilePath>versions\\{v}\\gameconfig.xml</FilePath><GamePath>{}</GamePath></FileReplacement></R>",
                gameconfig::GAME_PATH
            )
        };
        put(
            tmp.path(),
            "lml/g/install.xml",
            &format!("<E>{}{}</E>", one("1"), one("2")),
        );
        put(tmp.path(), "lml/g/versions/2/gameconfig.xml", GOOD);
        let f = check(&db, tmp.path(), None).expect("check");
        assert_eq!(f.keep.as_deref(), Some("lml/g"));
    }
}
