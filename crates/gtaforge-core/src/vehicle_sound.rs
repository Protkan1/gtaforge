//! Engine sounds of add-on cars (M6, A115): "put this sound on that car".
//!
//! A car's sound is the `<audioNameHash>` of its entry in `vehicles.meta`
//! (the sound mods' own readmes say so). GTAForge changes it only in its
//! own copy: the car's stored part gets an [`AUDIO_CHANGE`] change, and the
//! car's merged pack is rebuilt through the journal, like a rename (M2).
//! The mod's files in the store are never touched.
//!
//! Only the text between `<audioNameHash>` and `</audioNameHash>` of the
//! car's own `<Item>` is replaced; everything else stays byte for byte.

use std::collections::BTreeMap;

/// Kind of the [`crate::mod_install::AppliedChange`] that sets a car's
/// sound: `from` = the car's model name as installed, `to` = the sound.
pub const AUDIO_CHANGE: &str = "audio";

/// Kind of the change that records a sound an installed part brings:
/// `from` = the pack, `to` = the sound name (A115).
pub const SOUND_CHANGE: &str = "sound";

/// Longest sound name accepted (a guard, not a documented game limit).
const MAX_SOUND_NAME: usize = 64;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SoundError {
    #[error("invalid sound name {0:?}")]
    InvalidName(String),
    #[error("no vehicles.meta entry for {0}")]
    NoEntry(String),
    #[error("the vehicles.meta entry of {0} has no audioNameHash")]
    NoAudioTag(String),
}

/// A sound name GTAForge writes: ASCII letters, digits and `_`.
pub fn valid_sound_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_SOUND_NAME
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Byte span of the `<Item>` of `vehicles.meta` text whose `<modelName>`
/// is `model` (case-insensitive): the item that is a direct child of
/// `<InitDatas>`.
fn item_span(text: &str, model: &str) -> Option<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    let start = lower.find("<initdatas")?;
    let mut depth = 0usize;
    let mut item_start = None;
    let mut i = start;
    while let Some(off) = lower[i..].find('<') {
        let at = i + off;
        if lower[at..].starts_with("<!--") {
            i = at + lower[at..].find("-->").map_or(lower.len() - at, |e| e + 3);
            continue;
        }
        let end = at + lower[at..].find('>')?;
        let tag = &lower[at + 1..end];
        i = end + 1;
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            depth = depth.saturating_sub(1);
            if depth == 1
                && name.trim() == "item"
                && let Some(s) = item_start.take()
            {
                let body = &lower[s..i];
                let open = format!("<modelname>{}</modelname>", model.to_ascii_lowercase());
                if body.contains(&open) {
                    return Some((s, i));
                }
            }
            if depth == 0 {
                return None;
            }
            continue;
        }
        let self_closing = tag.ends_with('/');
        let name = tag
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        if depth == 1 && name == "item" && !self_closing {
            item_start = Some(at);
        }
        if !self_closing {
            depth += 1;
        }
    }
    None
}

/// The `audioNameHash` of `model` in `vehicles.meta` text.
pub fn audio_name_in(text: &str, model: &str) -> Option<String> {
    let (s, e) = item_span(text, model)?;
    let body = &text[s..e];
    let lower = body.to_ascii_lowercase();
    let a = lower.find("<audionamehash>")? + "<audionamehash>".len();
    let b = a + lower[a..].find("</audionamehash>")?;
    Some(body[a..b].trim().to_string())
}

/// Flag that, on a car, makes an add-on engine sound hang story mode while
/// it loads (owner tests S1b–S1e; strong sign, not proven: A116).
pub const TRAILER_FLAG: &str = "FLAG_SPAWN_ON_TRAILER";

/// A116: whether add-on sounds are refused on cars with [`TRAILER_FLAG`].
/// Off while the owner re-tests without Superman V2 (2026-12-19): the
/// earlier hangs were seen with Superman V2 installed, which broke game
/// starts on its own. Turned back on if the re-test hangs.
pub const TRAILER_SOUND_BLOCK: bool = false;

/// `model`'s `<flags>` in `vehicles.meta` text hold `flag` (whole word).
pub fn has_flag_in(text: &str, model: &str, flag: &str) -> bool {
    let Some((s, e)) = item_span(text, model) else {
        return false;
    };
    let lower = text[s..e].to_ascii_lowercase();
    let Some(a) = lower.find("<flags>").map(|a| a + "<flags>".len()) else {
        return false;
    };
    let b = lower[a..].find("</flags>").map_or(lower.len(), |b| a + b);
    lower[a..b]
        .split_whitespace()
        .any(|w| w.eq_ignore_ascii_case(flag))
}

/// `model` in the installed merged pack `pack` (car folder `key`) has
/// `flag`. Reads only the `.meta` entries of that car; `false` when the
/// pack cannot be read.
pub fn pack_car_has_flag(pack: &std::path::Path, key: &str, model: &str, flag: &str) -> bool {
    let Ok(f) = std::fs::File::open(pack) else {
        return false;
    };
    let Ok(mut a) = crate::rpf::Archive::open(f) else {
        return false;
    };
    let dir = format!("common/data/{}/", key.to_ascii_lowercase());
    let metas: Vec<_> = a
        .list()
        .into_iter()
        .filter(|(_, e)| {
            let p = e.path.to_ascii_lowercase();
            p.starts_with(&dir) && is_meta(&p) && e.kind.size() < 1 << 22
        })
        .map(|(id, _)| id)
        .collect();
    metas.into_iter().any(|id| {
        a.read(id)
            .ok()
            .is_some_and(|d| has_flag_in(&String::from_utf8_lossy(&d), model, flag))
    })
}

/// `text` with `model`'s `audioNameHash` set to `sound`; the old value.
pub fn set_audio_name(
    text: &str,
    model: &str,
    sound: &str,
) -> Result<(String, String), SoundError> {
    if !valid_sound_name(sound) {
        return Err(SoundError::InvalidName(sound.into()));
    }
    let (s, e) = item_span(text, model).ok_or_else(|| SoundError::NoEntry(model.into()))?;
    let lower = text[s..e].to_ascii_lowercase();
    let open = "<audionamehash>";
    let a = s
        + lower
            .find(open)
            .ok_or_else(|| SoundError::NoAudioTag(model.into()))?
        + open.len();
    let b = a + text[a..e]
        .to_ascii_lowercase()
        .find("</audionamehash>")
        .ok_or_else(|| SoundError::NoAudioTag(model.into()))?;
    let old = text[a..b].trim().to_string();
    Ok((format!("{}{sound}{}", &text[..a], &text[b..]), old))
}

fn is_meta(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".meta")
}

/// Sets `model`'s sound in the car's files (the unpacked pack or loose
/// files, path -> bytes): the `.meta` file whose `InitDatas` holds the
/// model. Returns the old sound.
pub fn set_in_files(
    files: &mut BTreeMap<String, Vec<u8>>,
    model: &str,
    sound: &str,
) -> Result<String, SoundError> {
    for (path, data) in files.iter_mut() {
        if !is_meta(path) {
            continue;
        }
        let Ok(text) = std::str::from_utf8(data) else {
            continue;
        };
        if item_span(text, model).is_none() {
            continue;
        }
        let (new, old) = set_audio_name(text, model, sound)?;
        *data = new.into_bytes();
        return Ok(old);
    }
    Err(SoundError::NoEntry(model.into()))
}

/// `model`'s sound in the car's files, if found.
pub fn audio_in_files(files: &BTreeMap<String, Vec<u8>>, model: &str) -> Option<String> {
    files
        .iter()
        .filter(|(p, _)| is_meta(p))
        .find_map(|(_, d)| audio_name_in(std::str::from_utf8(d).ok()?, model))
}

/// `setup2.xml` `order` GTAForge gives its copy of an add-on sound pack
/// (A116): below the car packs' [`crate::vehicle_pack::DEFAULT_ORDER`], so
/// the sound is there before any car that uses it. Car packs keep theirs.
pub const SOUND_ORDER: u32 = crate::vehicle_pack::DEFAULT_ORDER - 1;

/// Writes to `out` a copy of the sound pack `src` whose `setup2.xml`
/// `order` is [`SOUND_ORDER`] (A116). Only the number in `<order value=…>`
/// changes; every other entry keeps its bytes (stored without compression,
/// which every RPF7 reader accepts [A18]). `Ok(false)`: the pack's order is
/// already at most [`SOUND_ORDER`], nothing written, install it as shipped.
/// A pack with resources or nested archives is refused (sound packs have
/// none; never guess how to copy them).
pub fn early_copy(src: &std::path::Path, out: &std::path::Path) -> Result<bool, String> {
    let mut a = crate::rpf::Archive::open(std::fs::File::open(src).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let id = a.find("setup2.xml").ok_or("no setup2.xml")?;
    let setup = String::from_utf8(a.read(id).map_err(|e| e.to_string())?)
        .map_err(|_| "setup2.xml is not UTF-8")?;
    let Some((patched, order)) = with_order(&setup, SOUND_ORDER) else {
        return Err("no <order value> in setup2.xml".into());
    };
    if order <= SOUND_ORDER {
        return Ok(false);
    }
    let mut b = crate::rpf::Builder::new();
    let entries: Vec<_> = a
        .list()
        .into_iter()
        .map(|(id, e)| (id, e.path.clone(), e.kind))
        .collect();
    for (id, path, kind) in entries {
        match kind {
            crate::rpf::EntryKind::Directory { .. } => b.add_dir(&path),
            crate::rpf::EntryKind::Binary {
                encrypted: false, ..
            } => {
                if path.eq_ignore_ascii_case("setup2.xml") {
                    b.add_file(&path, patched.clone().into_bytes())
                } else if path.to_ascii_lowercase().ends_with(".rpf") {
                    return Err(format!("nested archive {path}"));
                } else {
                    b.add_file(&path, a.read(id).map_err(|e| e.to_string())?)
                }
            }
            _ => return Err(format!("entry {path} cannot be copied")),
        }
        .map_err(|e| e.to_string())?;
    }
    let mut f = std::fs::File::create(out).map_err(|e| e.to_string())?;
    b.write(&mut f).map_err(|e| e.to_string())?;
    Ok(true)
}

/// `setup` with the number of its first `<order value="N"` set to `order`,
/// and the old number; everything else byte for byte.
fn with_order(setup: &str, order: u32) -> Option<(String, u32)> {
    let lower = setup.to_ascii_lowercase();
    let tag = lower.find("<order")?;
    let attr = tag + lower[tag..].find("value")?;
    let q = attr + lower[attr..].find('"')? + 1;
    let end = q + setup[q..].find('"')?;
    if lower[tag..attr].contains('>') {
        return None;
    }
    let old = setup[q..end].trim().parse().ok()?;
    Some((format!("{}{order}{}", &setup[..q], &setup[end..]), old))
}

/// A pack's `setup2.xml` `nameHash` and `order` value (A116).
pub fn setup2_order(path: &std::path::Path) -> Option<(String, u32)> {
    let mut a = crate::rpf::Archive::open(std::fs::File::open(path).ok()?).ok()?;
    let id = a.find("setup2.xml")?;
    if a.entry(id).is_some_and(|e| e.kind.size() > 1 << 20) {
        return None;
    }
    let bytes = a.read(id).ok()?;
    let doc = crate::xmldom::parse(&String::from_utf8_lossy(&bytes)).ok()?;
    let name = doc.text_at("nameHash")?.trim().to_string();
    let order = doc.child("order")?.attr("value")?.trim().parse().ok()?;
    Some((name, order))
}

#[cfg(test)]
mod tests {
    use super::*;

    const META: &str = "<?xml version=\"1.0\"?>\n<CVehicleModelInfo__InitDataList>\n  <InitDatas>\n    <Item>\n      <modelName>carA</modelName>\n      <audioNameHash>ADDER</audioNameHash>\n      <drivers><Item><driverName>S_M_Y_Cop_01</driverName></Item></drivers>\n    </Item>\n    <!-- <Item><modelName>carB</modelName> -->\n    <Item>\n      <audioNameHash>  turismor </audioNameHash>\n      <flags>FLAG_A</flags>\n      <modelName>CarB</modelName>\n      <rewards />\n    </Item>\n  </InitDatas>\n</CVehicleModelInfo__InitDataList>\n";

    #[test]
    fn finds_a_flag_of_one_car_only() {
        let x = "<InitDatas><Item><modelName>a</modelName><flags>FLAG_SPORTS FLAG_SPAWN_ON_TRAILER</flags></Item><Item><modelName>b</modelName><flags>FLAG_SPAWN_ON_TRAILERX</flags></Item></InitDatas>";
        assert!(has_flag_in(x, "A", TRAILER_FLAG));
        assert!(!has_flag_in(x, "b", TRAILER_FLAG));
        assert!(!has_flag_in(x, "c", TRAILER_FLAG));
    }

    #[test]
    fn sets_only_the_order_number() {
        let x = "<SSetupData>\r\n  <nameHash>x</nameHash>\r\n  <order value=\"52\" />  \r\n</SSetupData>";
        let (out, old) = with_order(x, 8).expect("order");
        assert_eq!(old, 52);
        assert_eq!(out, x.replace("\"52\"", "\"8\""));
        assert!(with_order("<SSetupData />", 8).is_none());
    }

    #[test]
    fn early_copy_changes_only_setup2() {
        let dir = tempfile::tempdir().expect("tmp");
        let setup =
            "<SSetupData>\n  <nameHash>v10</nameHash>\n  <order value=\"52\" />\n</SSetupData>";
        let mut b = crate::rpf::Builder::new().with_compression(crate::rpf::Compression::Deflate);
        b.add_file("setup2.xml", setup.as_bytes().to_vec())
            .expect("a");
        b.add_file("content.xml", b"<c/>".to_vec()).expect("a");
        b.add_file("x64/audio/sfx/dlc_v10/v10.awc", vec![7; 5000])
            .expect("a");
        let src = dir.path().join("in.rpf");
        b.write(&mut std::fs::File::create(&src).expect("c"))
            .expect("w");
        let out = dir.path().join("out.rpf");
        assert_eq!(early_copy(&src, &out), Ok(true));
        let mut a = crate::rpf::Archive::open(std::fs::File::open(&out).expect("o")).expect("rpf");
        assert_eq!(
            a.read_path("setup2.xml").expect("s"),
            setup.replace("\"52\"", "\"8\"").into_bytes()
        );
        assert_eq!(a.read_path("content.xml").expect("c"), b"<c/>");
        assert_eq!(
            a.read_path("x64/audio/sfx/dlc_v10/v10.awc").expect("w"),
            vec![7; 5000]
        );
        assert_eq!(a.list().len(), 7);
        // Already early: nothing written.
        let again = dir.path().join("again.rpf");
        assert_eq!(early_copy(&out, &again), Ok(false));
        assert!(!again.exists());
    }

    #[test]
    fn reads_the_sound_of_each_car() {
        assert_eq!(audio_name_in(META, "carA").as_deref(), Some("ADDER"));
        assert_eq!(audio_name_in(META, "carb").as_deref(), Some("turismor"));
        assert_eq!(audio_name_in(META, "carC"), None);
    }

    #[test]
    fn sets_only_that_cars_sound() {
        let (out, old) = set_audio_name(META, "CARB", "aq68lam52v10").expect("set");
        assert_eq!(old, "turismor");
        assert_eq!(audio_name_in(&out, "carB").as_deref(), Some("aq68lam52v10"));
        assert_eq!(audio_name_in(&out, "carA").as_deref(), Some("ADDER"));
        // Nothing else changed.
        assert_eq!(
            out.replace("aq68lam52v10", "  turismor "),
            META,
            "only the value changes"
        );
        // Back to the original.
        let (back, _) = set_audio_name(&out, "carB", "turismor").expect("back");
        assert_eq!(audio_name_in(&back, "carB").as_deref(), Some("turismor"));
    }

    #[test]
    fn refuses_bad_names_and_missing_entries() {
        assert_eq!(
            set_audio_name(META, "carA", "a b"),
            Err(SoundError::InvalidName("a b".into()))
        );
        assert_eq!(
            set_audio_name(META, "nope", "adder"),
            Err(SoundError::NoEntry("nope".into()))
        );
        let no_tag = "<InitDatas><Item><modelName>x</modelName></Item></InitDatas>";
        assert_eq!(
            set_audio_name(no_tag, "x", "adder"),
            Err(SoundError::NoAudioTag("x".into()))
        );
    }

    #[test]
    fn finds_the_meta_file_among_the_cars_files() {
        let mut files = BTreeMap::new();
        files.insert("content.xml".to_string(), b"<x/>".to_vec());
        files.insert(
            "data/handling.meta".to_string(),
            b"<CHandlingDataMgr/>".to_vec(),
        );
        files.insert("data/vehicles.meta".to_string(), META.as_bytes().to_vec());
        assert_eq!(
            set_in_files(&mut files, "carA", "str020rb26"),
            Ok("ADDER".into())
        );
        assert_eq!(
            audio_in_files(&files, "carA").as_deref(),
            Some("str020rb26")
        );
        assert!(set_in_files(&mut files, "zz", "adder").is_err());
    }
}
