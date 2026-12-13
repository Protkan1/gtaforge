//! The game's own `settings.xml` (Documents\Rockstar Games\GTA V), A94.
//!
//! Some graphics mods need in-game MSAA off (NVE: "Players must disable
//! in-game MSAA"; with it on, owner test 3 hung on a black screen, A93).
//! GTAForge may turn MSAA and reflection MSAA off for them, and only that:
//! the file is written through the journal (backup, temp file, rename,
//! sha256 check) in a transaction of kind [`KIND`], whose only allowed step
//! is replacing `settings.xml` itself. The values it replaced are kept in
//! the database; when no installed mod wants MSAA off any more they come
//! back, unless the user changed them in the meantime.

use std::path::{Path, PathBuf};

use crate::db::Db;
use crate::journal::{JournalError, Op, Plan};
use crate::modtree::ModTree;

/// The file, inside the settings folder.
pub const FILE: &str = "settings.xml";
/// Journal transaction kind of a `settings.xml` change.
pub const KIND: &str = "gameSettings";
/// Change kind on an installed part that asks for MSAA off: `from` the
/// document that asks, `to` the user's choice, [`OFF`] or [`KEEP`].
pub const MSAA_CHANGE: &str = "msaaOff";
pub const OFF: &str = "off";
pub const KEEP: &str = "keep";
/// Meta key: the MSAA values GTAForge replaced (`"4,4"`), while it keeps
/// MSAA off.
const META_BEFORE: &str = "game_settings.msaa_before";

/// `(MSAA, ReflectionMSAA)` as written in the file.
pub type Msaa = (String, String);

fn value_of(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag} value=\"");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find('"')? + start;
    Some(text[start..end].to_string())
}

fn with_value(text: &str, tag: &str, value: &str) -> String {
    let open = format!("<{tag} value=\"");
    let Some(start) = text.find(&open).map(|i| i + open.len()) else {
        return text.to_string();
    };
    let Some(end) = text[start..].find('"').map(|i| i + start) else {
        return text.to_string();
    };
    format!("{}{value}{}", &text[..start], &text[end..])
}

/// The MSAA values of `settings.xml`, when both are there.
pub fn msaa(text: &str) -> Option<Msaa> {
    Some((value_of(text, "MSAA")?, value_of(text, "ReflectionMSAA")?))
}

/// `settings.xml` with both MSAA values set; nothing else changes.
pub fn with_msaa(text: &str, m: &Msaa) -> String {
    with_value(&with_value(text, "MSAA", &m.0), "ReflectionMSAA", &m.1)
}

fn is_off(m: &Msaa) -> bool {
    m.0.trim() == "0" && m.1.trim() == "0"
}

/// A sentence of the mod's documents that asks for in-game MSAA off
/// (A94): it names MSAA and says it must / needs to / should be
/// disabled or turned off. Returns the document's path in the mod.
pub fn asks_msaa_off(tree: &ModTree) -> Option<String> {
    tree.files
        .iter()
        .filter(|f| {
            let l = f.rel.to_ascii_lowercase();
            f.size < 4 << 20
                && [".txt", ".md", ".html", ".htm"]
                    .iter()
                    .any(|e| l.ends_with(e))
        })
        .find(|f| {
            std::fs::read(tree.path(&f.rel))
                .is_ok_and(|b| text_asks_msaa_off(&String::from_utf8_lossy(&b)))
        })
        .map(|f| f.rel.clone())
}

/// [`asks_msaa_off`] for one text (HTML tags are read as spaces).
pub fn text_asks_msaa_off(text: &str) -> bool {
    let mut plain = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                plain.push(' ');
            }
            _ if !in_tag => plain.push(c),
            _ => {}
        }
    }
    let lower = plain.to_lowercase();
    lower.split(['.', '!', '\n', '•', '·', '�']).any(|s| {
        s.contains("msaa")
            && ["must", "need to", "needs to", "have to", "has to", "should"]
                .iter()
                .any(|w| s.contains(w))
            && [
                "disable",
                "turn off",
                "turned off",
                "switch off",
                "set to off",
            ]
            .iter()
            .any(|w| s.contains(w))
    })
}

/// Does an installed, enabled part want MSAA off?
pub fn wanted(db: &Db) -> Result<bool, crate::mod_install::InstallError> {
    Ok(crate::mod_install::installed_changes(db, MSAA_CHANGE)?
        .iter()
        .any(|(_, c)| c.to == OFF))
}

/// What [`sync`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Synced {
    /// Nothing to do.
    Same,
    /// MSAA turned off; the values it had.
    TurnedOff(Msaa),
    /// The values from before put back.
    PutBack(Msaa),
    /// No mod wants MSAA off any more, but the user changed it since:
    /// left as it is.
    LeftAsUserSet,
}

/// Brings `settings.xml` in line with the installed mods: MSAA off while
/// one wants it (the values it had are remembered), the remembered values
/// back when none does. `apply` runs the journal (root: `dir`).
pub fn sync(
    db: &Db,
    dir: &Path,
    work: &Path,
    apply: impl FnOnce(&Path, &Plan) -> Result<String, JournalError>,
) -> Result<Synced, crate::mod_install::InstallError> {
    let want = wanted(db)?;
    let before = db.get_meta(META_BEFORE)?;
    let path = dir.join(FILE);
    let text = match std::fs::read(&path) {
        Ok(b) => String::from_utf8_lossy(&b).into_owned(),
        Err(_) if !want => {
            if before.is_some() {
                db.delete_meta(META_BEFORE)?;
            }
            return Ok(Synced::Same);
        }
        Err(e) => return Err(e.into()),
    };
    let Some(now) = msaa(&text) else {
        return Ok(Synced::Same);
    };
    let write = |m: &Msaa, apply: &mut dyn FnMut(&Plan) -> Result<String, JournalError>| {
        std::fs::create_dir_all(work)?;
        let src = work.join(FILE);
        std::fs::write(&src, with_msaa(&text, m))?;
        apply(&Plan {
            kind: KIND.into(),
            label: format!("MSAA {},{} -> {},{}", now.0, now.1, m.0, m.1),
            ops: vec![Op::Put {
                rel: FILE.into(),
                source: src,
                expected_replace: true,
            }],
            data_folders: Vec::new(),
        })?;
        Ok::<_, crate::mod_install::InstallError>(())
    };
    let mut apply = Some(apply);
    let mut run = |p: &Plan| (apply.take().expect("one write"))(dir, p);
    match (want, before) {
        (true, None) if !is_off(&now) => {
            write(&("0".into(), "0".into()), &mut run)?;
            db.set_meta(META_BEFORE, &format!("{},{}", now.0, now.1))?;
            Ok(Synced::TurnedOff(now))
        }
        (false, Some(b)) => {
            db.delete_meta(META_BEFORE)?;
            let Some((a, r)) = b.split_once(',') else {
                return Ok(Synced::Same);
            };
            if !is_off(&now) {
                return Ok(Synced::LeftAsUserSet);
            }
            let back: Msaa = (a.into(), r.into());
            write(&back, &mut run)?;
            Ok(Synced::PutBack(back))
        }
        _ => Ok(Synced::Same),
    }
}

/// Where the game keeps `settings.xml`, below the user's Documents folder.
pub fn dir_in(documents: &Path) -> PathBuf {
    documents.join("Rockstar Games").join("GTA V")
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<?xml version=\"1.0\"?>\r\n<Settings>\r\n    <ReflectionMSAA value=\"4\" />\r\n    <MSAA value=\"4\" />\r\n    <MSAAFragments value=\"0\" />\r\n</Settings>\r\n";

    #[test]
    fn reads_and_sets_only_the_two_values() {
        assert_eq!(msaa(XML), Some(("4".into(), "4".into())));
        let off = with_msaa(XML, &("0".into(), "0".into()));
        assert_eq!(msaa(&off), Some(("0".into(), "0".into())));
        assert_eq!(off, XML.replace("value=\"4\"", "value=\"0\""));
        assert!(off.contains("<MSAAFragments value=\"0\" />\r\n"));
        assert_eq!(msaa("<Settings/>"), None);
    }

    #[test]
    fn finds_a_document_that_asks_for_msaa_off() {
        assert!(text_asks_msaa_off(
            "<li>Overhauled clouds. Players <b>must disable</b> in-game MSAA to use the new volumetric clouds</li>"
        ));
        assert!(text_asks_msaa_off(
            "You need to turn off MSAA in the game settings."
        ));
        // A changelog line that only mentions MSAA is not a request.
        assert!(!text_asks_msaa_off(
            "• Improved traffic light visibility when MSAA is disabled • Fixed parallax interiors with MSAA disabled"
        ));
        assert!(!text_asks_msaa_off("MSAA 4x looks good with this mod."));
    }
}
