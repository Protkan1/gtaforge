//! Consistent renaming of an add-on vehicle pack's model name.
//!
//! Prototype of M2's "conflict resolution": when two packs use the same
//! model name, one of them is renamed. A pack is handled as a map of
//! `/`-separated paths to file bytes (the unpacked `dlc.rpf`, with nested
//! archives as folders named `*.rpf`, as `rpftool extract` writes it).
//!
//! What is renamed (every case-insensitive whole-token match of the old
//! name, see [`replace_token`]):
//! - path components: `avantcps.yft`, `avantcps_hi.yft`, `avantcps_mods.rpf`;
//! - text in `.meta` and `.xml` files: `modelName`, `txdName`, `handlingId`,
//!   `gameName`, `handlingName`, `carvariations` `modelName`,
//!   `dlc_avantcps:/` device paths, `avantcps_AUTOGEN` change sets,
//!   `CU_VEH_avantcps` shop entries, `setup2.xml` names.
//!
//! What is not touched: the contents of binary files (`.yft`, `.ytd`, `.ymt`,
//! ...). Whether the game cares about names stored inside resources is
//! assumption A21; [`RenameReport::binary_hits`] lists binary files that
//! contain the old name, so a caller can warn.

use std::collections::BTreeMap;

/// Longest model name we produce. Not a documented game limit; see A22.
pub const MAX_MODEL_NAME: usize = 11;

/// Extensions treated as text and rewritten.
const TEXT_EXTS: &[&str] = &["meta", "xml"];

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RenameError {
    #[error(
        "invalid model name {0:?}: use 1-{MAX_MODEL_NAME} ASCII letters, digits or '_', starting with a letter"
    )]
    InvalidName(String),
    #[error("old and new model name are the same")]
    SameName,
    #[error("the pack does not mention {0:?}")]
    NotFound(String),
    #[error("the pack already mentions the new name {0:?}")]
    TargetInUse(String),
    #[error("renaming makes two paths collide: {0}")]
    PathCollision(String),
}

/// What [`rename_pack`] changed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RenameReport {
    /// `(old path, new path)` for every path that changed.
    pub renamed_paths: Vec<(String, String)>,
    /// `(new path, number of replacements)` for every rewritten text file.
    pub text_replacements: Vec<(String, usize)>,
    /// Binary files (new path) whose bytes contain the old name. Left as is.
    pub binary_hits: Vec<String>,
}

pub fn validate_model_name(name: &str) -> Result<(), RenameError> {
    let ok = !name.is_empty()
        && name.len() <= MAX_MODEL_NAME
        && name.as_bytes()[0].is_ascii_alphabetic()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if ok {
        Ok(())
    } else {
        Err(RenameError::InvalidName(name.to_string()))
    }
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric()
}

/// Replaces every case-insensitive occurrence of `from` in `hay` that is not
/// directly preceded or followed by an ASCII letter or digit. `_` and other
/// punctuation count as boundaries, so `dlc_avantcps`, `avantcps_hi` and
/// `CU_VEH_avantcps` match, but `avantcpsx` and `xavantcps` do not.
///
/// Case is kept in a simple way: an all-uppercase match becomes `to` in
/// uppercase, anything else becomes `to` in lowercase.
pub fn replace_token(hay: &[u8], from: &str, to: &str) -> (Vec<u8>, usize) {
    let pat = from.as_bytes();
    let mut out = Vec::with_capacity(hay.len());
    let mut count = 0;
    let mut i = 0;
    while i < hay.len() {
        let end = i + pat.len();
        let hit = !pat.is_empty()
            && end <= hay.len()
            && hay[i..end].eq_ignore_ascii_case(pat)
            && (i == 0 || !is_word(hay[i - 1]))
            && (end == hay.len() || !is_word(hay[end]));
        if hit {
            let m = &hay[i..end];
            let upper =
                m.iter().any(u8::is_ascii_alphabetic) && m.iter().all(|b| !b.is_ascii_lowercase());
            if upper {
                out.extend_from_slice(to.to_ascii_uppercase().as_bytes());
            } else {
                out.extend_from_slice(to.to_ascii_lowercase().as_bytes());
            }
            count += 1;
            i = end;
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    (out, count)
}

fn contains_token(hay: &[u8], name: &str) -> bool {
    replace_token(hay, name, name).1 > 0
}

fn is_text(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| TEXT_EXTS.iter().any(|t| ext.eq_ignore_ascii_case(t)))
}

/// Renames model `from` to `to` throughout a pack. Nothing is written; the
/// caller gets the new file map and a report.
pub fn rename_pack(
    files: &BTreeMap<String, Vec<u8>>,
    from: &str,
    to: &str,
) -> Result<(BTreeMap<String, Vec<u8>>, RenameReport), RenameError> {
    validate_model_name(from)?;
    validate_model_name(to)?;
    if from.eq_ignore_ascii_case(to) {
        return Err(RenameError::SameName);
    }
    let mentions = |name: &str| {
        files.iter().any(|(p, d)| {
            contains_token(p.as_bytes(), name) || (is_text(p) && contains_token(d, name))
        })
    };
    if !mentions(from) {
        return Err(RenameError::NotFound(from.to_string()));
    }
    if mentions(to) {
        return Err(RenameError::TargetInUse(to.to_string()));
    }

    let mut out = BTreeMap::new();
    let mut seen = BTreeMap::new();
    let mut report = RenameReport::default();
    for (path, data) in files {
        let new_path = path
            .split('/')
            .map(|seg| {
                let (b, _) = replace_token(seg.as_bytes(), from, to);
                String::from_utf8_lossy(&b).into_owned()
            })
            .collect::<Vec<_>>()
            .join("/");
        if let Some(prev) = seen.insert(new_path.to_ascii_lowercase(), path.clone()) {
            return Err(RenameError::PathCollision(format!("{prev} and {path}")));
        }
        if &new_path != path {
            report.renamed_paths.push((path.clone(), new_path.clone()));
        }
        let new_data = if is_text(path) {
            let (b, n) = replace_token(data, from, to);
            if n > 0 {
                report.text_replacements.push((new_path.clone(), n));
            }
            b
        } else {
            if contains_token(data, from) {
                report.binary_hits.push(new_path.clone());
            }
            data.clone()
        };
        out.insert(new_path, new_data);
    }
    Ok((out, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack() -> BTreeMap<String, Vec<u8>> {
        let mut m = BTreeMap::new();
        let mut put = |p: &str, d: &str| {
            m.insert(p.to_string(), d.as_bytes().to_vec());
        };
        put(
            "content.xml",
            "<filename>dlc_avantcps:/common/data/handling.meta</filename>\n\
             <filename>dlc_avantcps:/%PLATFORM%/levels/gta5/vehiclemods/avantcps_mods.rpf</filename>\n\
             <changeSetName>avantcps_AUTOGEN</changeSetName>",
        );
        put(
            "setup2.xml",
            "<deviceName>dlc_avantcps</deviceName><nameHash>avantcps</nameHash>\
             <Item>avantcps_UNLOCKS_AUTOGEN</Item>",
        );
        put(
            "common/data/levels/gta5/vehicles.meta",
            "<modelName>avantcps</modelName><txdName>avantcps</txdName>\
             <handlingId>AVANTCPS</handlingId><gameName>avantcps</gameName>\
             <audioNameHash>turismor</audioNameHash><layout>LAYOUT_STANDARD</layout>",
        );
        put(
            "common/data/handling.meta",
            "<handlingName>AVANTCPS</handlingName>",
        );
        put(
            "common/data/shop_vehicle.meta",
            "<Item>CU_VEH_avantcps</Item>",
        );
        put("common/data/notes.meta", "avantcpsx xavantcps avantcps2");
        put(
            "x64/levels/gta5/vehicles/vehicles.rpf/avantcps.yft",
            "RSC7..avantcps..",
        );
        put(
            "x64/levels/gta5/vehicles/vehicles.rpf/avantcps_hi.yft",
            "RSC7 binary",
        );
        put(
            "x64/levels/gta5/vehicles/vehicles.rpf/avantcps.ytd",
            "RSC7 binary",
        );
        put("x64/levels/gta5/vehiclemods/avantcps_mods.rpf/.keep", "");
        m
    }

    #[test]
    fn renames_paths_and_text_consistently() {
        let (out, rep) = rename_pack(&pack(), "avantcps", "avantcps07").expect("rename");
        let s = |p: &str| String::from_utf8(out[p].clone()).expect("utf8");
        assert!(s("content.xml").contains("dlc_avantcps07:/common/data/handling.meta"));
        assert!(s("content.xml").contains("vehiclemods/avantcps07_mods.rpf"));
        assert!(s("content.xml").contains("avantcps07_AUTOGEN"));
        assert!(s("setup2.xml").contains("<deviceName>dlc_avantcps07</deviceName>"));
        assert!(s("setup2.xml").contains("avantcps07_UNLOCKS_AUTOGEN"));
        let v = s("common/data/levels/gta5/vehicles.meta");
        assert!(v.contains("<modelName>avantcps07</modelName>"));
        assert!(v.contains("<txdName>avantcps07</txdName>"));
        assert!(v.contains("<handlingId>AVANTCPS07</handlingId>"));
        assert!(v.contains("<gameName>avantcps07</gameName>"));
        assert!(
            v.contains("<audioNameHash>turismor</audioNameHash>"),
            "other names untouched"
        );
        assert_eq!(
            s("common/data/handling.meta"),
            "<handlingName>AVANTCPS07</handlingName>"
        );
        assert_eq!(
            s("common/data/shop_vehicle.meta"),
            "<Item>CU_VEH_avantcps07</Item>"
        );
        assert_eq!(
            s("common/data/notes.meta"),
            "avantcpsx xavantcps avantcps2",
            "whole tokens only"
        );
        for p in [
            "x64/levels/gta5/vehicles/vehicles.rpf/avantcps07.yft",
            "x64/levels/gta5/vehicles/vehicles.rpf/avantcps07_hi.yft",
            "x64/levels/gta5/vehicles/vehicles.rpf/avantcps07.ytd",
            "x64/levels/gta5/vehiclemods/avantcps07_mods.rpf/.keep",
        ] {
            assert!(out.contains_key(p), "{p}");
        }
        assert_eq!(out.len(), pack().len());
        // Binary content is kept but reported.
        assert_eq!(
            out["x64/levels/gta5/vehicles/vehicles.rpf/avantcps07.yft"],
            b"RSC7..avantcps.."
        );
        assert_eq!(
            rep.binary_hits,
            ["x64/levels/gta5/vehicles/vehicles.rpf/avantcps07.yft"]
        );
        assert_eq!(rep.renamed_paths.len(), 4);
    }

    #[test]
    fn rename_is_reversible() {
        let (a, _) = rename_pack(&pack(), "avantcps", "avantcps07").expect("rename");
        let (b, _) = rename_pack(&a, "avantcps07", "avantcps").expect("back");
        assert_eq!(b, pack());
    }

    #[test]
    fn refuses_bad_or_conflicting_names() {
        let p = pack();
        assert_eq!(
            rename_pack(&p, "avantcps", "avantcps").expect_err("same name"),
            RenameError::SameName
        );
        assert!(matches!(
            rename_pack(&p, "avantcps", "9car"),
            Err(RenameError::InvalidName(_))
        ));
        assert!(matches!(
            rename_pack(&p, "avantcps", "a-b"),
            Err(RenameError::InvalidName(_))
        ));
        assert!(matches!(
            rename_pack(&p, "avantcps", "abcdefghijkl"),
            Err(RenameError::InvalidName(_))
        ));
        assert!(matches!(
            rename_pack(&p, "zentorno", "zentorno2"),
            Err(RenameError::NotFound(_))
        ));
        // "turismor" is already used by the pack (audio), so it cannot be a new model name.
        assert!(matches!(
            rename_pack(&p, "avantcps", "turismor"),
            Err(RenameError::TargetInUse(_))
        ));
    }

    #[test]
    fn target_used_only_in_a_path_is_refused() {
        let mut q = BTreeMap::new();
        q.insert("x/car.yft".to_string(), vec![]);
        q.insert("x/bus.yft".to_string(), vec![]);
        // Renaming bus -> car would make two paths collide; it is refused
        // up front because "car" already appears in a path.
        assert!(matches!(
            rename_pack(&q, "bus", "car"),
            Err(RenameError::TargetInUse(_))
        ));
    }

    #[test]
    fn replace_token_keeps_case_style() {
        let (b, n) = replace_token(b"Avantcps AVANTCPS avantcps", "avantcps", "rs4");
        assert_eq!(n, 3);
        assert_eq!(b, b"rs4 RS4 rs4");
    }
}
