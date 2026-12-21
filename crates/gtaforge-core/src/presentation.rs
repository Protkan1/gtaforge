//! What the UI shows for a mod: a readable name, the car's display name
//! from its own text files, and a small thumbnail. Nothing here touches the
//! game; thumbnails live in GTAForge's data folder.
//!
//! - GXT2 layout from the GTAMods wiki "GXT2" page (see `docs/rpf-format.md`
//!   sources): `2TXG`, entry count, `(hash, offset from file start)` pairs
//!   sorted by hash, then a second `2TXG` block with NUL-terminated texts.
//! - Text keys are the Jenkins one-at-a-time hash of the **lower-cased**
//!   label; checked on a real pack (`joaat("bmw")` = the "BMW" entry), A28.
//! - Images are untrusted: size, dimension and allocation limits apply.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Seek};
use std::path::Path;

use crate::engine::{Analysis, PartDetail};
use crate::handlers::vehicle::VehicleSource;
use crate::modtree::{FileKind, ModTree};
use crate::rpf::Archive;

/// Largest image file decoded.
pub const MAX_IMAGE_FILE: u64 = 24 << 20;
/// Largest image dimension decoded.
pub const MAX_IMAGE_SIDE: u32 = 8192;
/// Thumbnail size (fits inside, keeps the aspect ratio).
pub const THUMB_W: u32 = 480;
pub const THUMB_H: u32 = 270;

/// Archive name without a gta5-mods download prefix (`46759b-`) and
/// without the archive extension.
pub fn clean_name(source_name: &str) -> String {
    let mut s = source_name.trim().to_string();
    for ext in [".zip", ".7z", ".rar", ".oiv"] {
        if s.to_ascii_lowercase().ends_with(ext) {
            s.truncate(s.len() - ext.len());
            break;
        }
    }
    let b = s.as_bytes();
    if b.len() > 7
        && b[..6].iter().all(u8::is_ascii_hexdigit)
        && b[6] == b'-'
        && b[..6].iter().any(u8::is_ascii_digit)
    {
        s = s[7..].to_string();
    }
    s.trim().to_string()
}

/// Jenkins one-at-a-time hash.
pub fn joaat(s: &str) -> u32 {
    let mut h: u32 = 0;
    for &c in s.as_bytes() {
        h = h.wrapping_add(u32::from(c));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// Key of a text label (A28).
pub fn label_hash(label: &str) -> u32 {
    joaat(&label.to_ascii_lowercase())
}

/// Reads a GXT2 file into `hash -> text`. Bounded; errors instead of panics.
pub fn parse_gxt2(b: &[u8]) -> Result<BTreeMap<u32, String>, String> {
    const MAX_ENTRIES: usize = 100_000;
    let u32_at = |at: usize| {
        b.get(at..at + 4)
            .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
    };
    if b.get(..4) != Some(b"2TXG".as_slice()) {
        return Err("not a GXT2 file".into());
    }
    let n = u32_at(4).ok_or("truncated")? as usize;
    if n > MAX_ENTRIES || 8 + n * 8 > b.len() {
        return Err("bad entry count".into());
    }
    let mut out = BTreeMap::new();
    for i in 0..n {
        let hash = u32_at(8 + i * 8).ok_or("truncated")?;
        let off = u32_at(12 + i * 8).ok_or("truncated")? as usize;
        let rest = b.get(off..).ok_or("offset out of range")?;
        let end = rest
            .iter()
            .position(|&c| c == 0)
            .ok_or("text not terminated")?;
        out.insert(
            hash,
            String::from_utf8_lossy(&rest[..end.min(1024)]).into_owned(),
        );
    }
    Ok(out)
}

/// The English text file of a part, if it can be read.
fn gxt2_of(tree: &ModTree, source: &VehicleSource) -> Option<Vec<u8>> {
    match source {
        VehicleSource::Pack { rel } => {
            let mut a = Archive::open(std::fs::File::open(tree.path(rel)).ok()?).ok()?;
            let lang = a.find("x64/data/lang/americandlc.rpf")?;
            let mut n = a.open_nested(lang).ok()?;
            let g = n.find("global.gxt2")?;
            n.read(g).ok()
        }
        VehicleSource::Loose { dir } => {
            let f = tree.files.iter().find(|f| {
                (dir.is_empty() || f.rel.starts_with(&format!("{dir}/")))
                    && f.name().eq_ignore_ascii_case("global.gxt2")
            })?;
            std::fs::read(tree.path(&f.rel)).ok()
        }
    }
}

/// "Make Model" from the mod's own text (A28): labels first; if only the
/// make label is found and the file holds exactly one other text, that one
/// is taken as the model name. `None` when nothing can be read.
pub fn display_name(tree: &ModTree, analysis: &Analysis) -> Option<String> {
    car_name(tree, analysis)
        .or_else(|| oiv_name(analysis))
        .or_else(|| content_name(analysis))
}

/// An `.oiv` mod: its package name from `assembly.xml`, which is the claim's
/// title (owner, M5b test).
fn oiv_name(analysis: &Analysis) -> Option<String> {
    several_packages_name(analysis).or_else(|| one_oiv_name(analysis))
}

/// An archive with several OIV packages (A112, Superman: script, suits,
/// props): the words their names start with, and the author they name
/// with "by", e.g. "Superman V2 (JulioNIB)". `None` without a shared
/// start.
fn several_packages_name(analysis: &Analysis) -> Option<String> {
    let titles: Vec<&str> = analysis
        .claims
        .iter()
        .filter(|c| {
            c.kind == crate::engine::PartKind::OivPackage
                || matches!(&c.detail, PartDetail::Replace(d)
                    if d.category == crate::handlers::replace::ReplaceCategory::Oiv)
        })
        .map(|c| c.title.as_str())
        .collect();
    if titles.len() < 2 {
        return None;
    }
    let words: Vec<Vec<&str>> = titles
        .iter()
        .map(|t| t.split_whitespace().collect())
        .collect();
    let mut n = 0;
    while words.iter().all(|w| {
        w.get(n)
            .is_some_and(|x| x.eq_ignore_ascii_case(words[0][n]))
    }) {
        n += 1;
    }
    let start = words[0][..n]
        .join(" ")
        .trim_end_matches(['-', ':', ',', ' '])
        .to_string();
    if start.is_empty() {
        return None;
    }
    let authors: BTreeSet<String> = words
        .iter()
        .filter_map(|w| {
            let i = w.iter().position(|x| x.eq_ignore_ascii_case("by"))?;
            let a = w.get(i + 1)?.trim_matches(|c: char| !c.is_alphanumeric());
            (!a.is_empty()).then(|| a.to_string())
        })
        .collect();
    Some(match authors.len() {
        1 => format!("{start} ({})", authors.iter().next()?),
        _ => start,
    })
}

fn one_oiv_name(analysis: &Analysis) -> Option<String> {
    analysis.claims.iter().find_map(|c| match &c.detail {
        PartDetail::Replace(d) if d.category == crate::handlers::replace::ReplaceCategory::Oiv => {
            Some(c.title.clone())
        }
        _ => None,
    })
}

/// Archive names that say nothing about the mod (`Release.zip`, …).
const GENERIC_NAMES: [&str; 8] = [
    "release", "releases", "download", "files", "mod", "main", "build", "bin",
];

/// For an archive with a generic name: the name of its main part
/// (`NativeUI.dll` → "NativeUI"; owner, M4 test).
pub fn content_name(analysis: &Analysis) -> Option<String> {
    let clean = clean_name(&analysis.mod_name).to_ascii_lowercase();
    let generic = GENERIC_NAMES.iter().any(|g| {
        clean == *g
            || clean.strip_prefix(g).is_some_and(|r| {
                r.trim_start_matches(['_', '-', ' ', 'v', '.'])
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '.')
            })
    });
    if !generic {
        return None;
    }
    let first = analysis.claims.iter().find(|c| c.blocker.is_none())?;
    let title = first.title.rsplit('/').next().unwrap_or(&first.title);
    let stem = title.rsplit_once('.').map_or(title, |(s, _)| s);
    (!stem.is_empty()).then(|| stem.to_string())
}

fn car_name(tree: &ModTree, analysis: &Analysis) -> Option<String> {
    let v = analysis.claims.iter().find_map(|c| match &c.detail {
        PartDetail::Vehicle(v) => Some(v),
        PartDetail::None
        | PartDetail::Script(_)
        | PartDetail::Map(_)
        | PartDetail::Placement(_)
        | PartDetail::Replace(_)
        | PartDetail::ReShade(_)
        | PartDetail::Oiv(_) => None,
    })?;
    let m = v.models.first()?;
    let texts = parse_gxt2(&gxt2_of(tree, &v.source)?).ok()?;
    let make = (!m.make_name.is_empty())
        .then(|| texts.get(&label_hash(&m.make_name)))
        .flatten();
    let model = texts.get(&label_hash(&m.game_name)).or_else(|| {
        let others: Vec<&String> = texts
            .iter()
            .filter(|(h, _)| make.is_none() || **h != label_hash(&m.make_name))
            .map(|(_, t)| t)
            .collect();
        (make.is_some() && others.len() == 1).then(|| others[0])
    });
    let name = match (make, model) {
        (Some(a), Some(b)) => format!("{a} {b}"),
        (None, Some(b)) => b.clone(),
        (Some(a), None) => format!("{a} {}", m.game_name),
        (None, None) => return None,
    };
    let name = name.trim().to_string();
    (!name.is_empty()).then_some(name)
}

/// The best picture in a mod: names like preview / screenshot / cover first,
/// then the largest; only jpg / png / webp within the size limit.
pub fn pick_image(tree: &ModTree) -> Option<String> {
    // An `.oiv` dropped as itself: its `content/` is what it installs.
    let oiv_root = tree.get("assembly.xml").is_some();
    let mut best: Option<(u32, u64, &str)> = None;
    for f in &tree.files {
        let ext = f.ext();
        if f.kind != FileKind::Image
            || !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp")
            || f.size > MAX_IMAGE_FILE
            || f.size < 1024
        {
            continue;
        }
        // Files a mod installs into the game are data, not pictures of the
        // mod (Redux's ReShade LUT atlas looked like a rainbow cover).
        let lower = f.rel.to_ascii_lowercase();
        if lower.contains("reshade-shaders/")
            || lower.contains(".oiv/content/")
            || (oiv_root && lower.starts_with("content/"))
        {
            continue;
        }
        // A script's icon folder (WebWheelV's `WebWheelVIcons/`, a white
        // icon became the cover, owner 2026-12-20) is data, not a picture.
        if in_icon_folder(&lower) {
            continue;
        }
        // Paint templates of a car are its unwrapped texture, not a
        // picture of it (SFPD Pack, owner 2026-12-20).
        if ["template", "livery", "_uv"]
            .iter()
            .any(|k| lower.contains(k))
        {
            continue;
        }
        const WORDS: [&str; 7] = [
            "preview",
            "screenshot",
            "screen",
            "cover",
            "thumb",
            "main",
            "banner",
        ];
        let n = f.name().to_ascii_lowercase();
        let folder = lower.rsplit_once('/').map_or("", |(d, _)| d);
        // The name first; else a folder named so (`Screenshots/1.png`).
        let rank = WORDS
            .iter()
            .position(|k| n.contains(k))
            .map(|i| 100 - i as u32)
            .or_else(|| {
                WORDS
                    .iter()
                    .position(|k| folder.contains(k))
                    .map(|i| 90 - i as u32)
            })
            .unwrap_or(0);
        if best.is_none_or(|(r, s, _)| (rank, f.size) > (r, s)) {
            best = Some((rank, f.size, f.rel.as_str()));
        }
    }
    best.map(|(_, _, rel)| rel.to_string())
}

/// Decodes an untrusted image and writes a JPEG thumbnail to `dest`.
pub fn make_thumbnail(source: &Path, dest: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(source).map_err(|e| e.to_string())?;
    if meta.len() > MAX_IMAGE_FILE {
        return Err("image file too large".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(source)
        .map_err(|e| e.to_string())?
        .take(MAX_IMAGE_FILE)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    thumbnail_from(Cursor::new(bytes), dest)
}

fn thumbnail_from<R: std::io::BufRead + Seek>(r: R, dest: &Path) -> Result<(), String> {
    let mut reader = image::ImageReader::new(r)
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    match reader.format() {
        Some(image::ImageFormat::Jpeg | image::ImageFormat::Png | image::ImageFormat::WebP) => {}
        _ => return Err("unsupported image format".into()),
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let img = reader.decode().map_err(|e| e.to_string())?;
    let thumb = img.thumbnail(THUMB_W, THUMB_H).to_rgb8();
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = dest.with_extension("tmp");
    let mut out = std::io::BufWriter::new(std::fs::File::create(&tmp).map_err(|e| e.to_string())?);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&thumb)
        .map_err(|e| e.to_string())?;
    drop(out);
    std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
}

/// `data:image/jpeg;base64,…` for a stored thumbnail.
pub fn data_url(path: &Path) -> Option<String> {
    use base64::Engine;
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() > 2 << 20 {
        return None;
    }
    Some(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Where a mod's thumbnails live: `<dir>/<id>.jpg` (from the mod) and
/// `<dir>/<id>.custom.jpg` (picked by the user, preferred).
pub fn thumb_paths(dir: &Path, mod_id: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    (
        dir.join(format!("{mod_id}.jpg")),
        dir.join(format!("{mod_id}.custom.jpg")),
    )
}

/// Thumbnail of one add-on ped of a mod (its outfit picture, A105).
pub fn ped_thumb_path(dir: &Path, mod_id: &str, model: &str) -> std::path::PathBuf {
    let safe: String = model
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    dir.join(format!("{mod_id}.ped.{safe}.jpg"))
}

fn in_icon_folder(rel: &str) -> bool {
    rel.to_ascii_lowercase()
        .rsplit_once('/')
        .is_some_and(|(d, _)| d.split('/').any(|p| p.contains("icon")))
}

/// The thumbnail to show for a mod, user's choice first. A cover made
/// before a rule refused its picture (an icon folder, WebWheelV) is
/// dropped, so the card shows the silhouette (owner, 2026-12-20).
pub fn thumbnail_url(dir: &Path, mod_id: &str) -> Option<String> {
    let (auto, custom) = thumb_paths(dir, mod_id);
    let src = auto.with_extension("src");
    if std::fs::read_to_string(&src).is_ok_and(|r| in_icon_folder(&r)) {
        let _ = std::fs::remove_file(&auto);
        let _ = std::fs::remove_file(&src);
    }
    data_url(&custom).or_else(|| data_url(&auto))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_archive_names_take_the_content_name() {
        let claim = |title: &str| crate::engine::Claim {
            handler: "script".into(),
            kind: crate::engine::PartKind::ScriptLibrary,
            title: title.into(),
            files: Vec::new(),
            ignored: Vec::new(),
            score: 95,
            evidence: Vec::new(),
            warnings: Vec::new(),
            infos: Vec::new(),
            needs: Vec::new(),
            answered: None,
            question: None,
            blocker: None,
            detail: PartDetail::None,
        };
        let a = |name: &str| Analysis {
            mod_id: "x".into(),
            mod_name: name.into(),
            claims: vec![claim("NativeUI.dll")],
            overlaps: Vec::new(),
            unclaimed: Vec::new(),
            readmes: Vec::new(),
            extras: Vec::new(),
            infos: Vec::new(),
        };
        assert_eq!(content_name(&a("Release.zip")).as_deref(), Some("NativeUI"));
        assert_eq!(
            content_name(&a("a1b2c3-release_v1.9.1.zip")).as_deref(),
            Some("NativeUI")
        );
        assert_eq!(content_name(&a("Working Burger Shot.zip")), None);
    }

    /// A112: an archive with three packages (Superman) is named by what
    /// the package names share and their author, not by the props one.
    #[test]
    fn several_packages_take_their_shared_name() {
        let claim = |title: &str| crate::engine::Claim {
            handler: "oiv".into(),
            kind: crate::engine::PartKind::OivPackage,
            title: title.into(),
            files: Vec::new(),
            ignored: Vec::new(),
            score: 95,
            evidence: Vec::new(),
            warnings: Vec::new(),
            infos: Vec::new(),
            needs: Vec::new(),
            answered: None,
            question: None,
            blocker: None,
            detail: PartDetail::None,
        };
        let a = |titles: &[&str]| Analysis {
            mod_id: "x".into(),
            mod_name: "a93883-Superman V2.R3c Free.zip".into(),
            claims: titles.iter().map(|t| claim(t)).collect(),
            overlaps: Vec::new(),
            unclaimed: Vec::new(),
            readmes: Vec::new(),
            extras: Vec::new(),
            infos: Vec::new(),
        };
        assert_eq!(
            oiv_name(&a(&[
                "Superman V2 script - Suits INI files setup",
                "Superman V2 script by JulioNIB - Free version",
                "Superman v2 props by JulioNIB (Replace)",
            ]))
            .as_deref(),
            Some("Superman V2 (JulioNIB)")
        );
        // Thor by JulioNIB (owner archive, 2026-12-19): four packages.
        assert_eq!(
            oiv_name(&a(&[
                "Thor props by JulioNIB",
                "Thor props by JulioNIB (Replace)",
                "Thor script by JulioNIB - Script setup",
                "Thor weapons by JulioNIB",
            ]))
            .as_deref(),
            Some("Thor (JulioNIB)")
        );
        assert_eq!(oiv_name(&a(&["Alpha pack", "Beta pack"])), None);
        assert_eq!(oiv_name(&a(&["One package by Someone"])), None);
    }

    #[test]
    fn clean_names() {
        assert_eq!(clean_name("R10-red-pony2-test.oiv"), "R10-red-pony2-test");
        assert_eq!(
            clean_name("46759b-HappyEndgr Ferrari F40 Competizione 1989 V1.1.zip"),
            "HappyEndgr Ferrari F40 Competizione 1989 V1.1"
        );
        assert_eq!(
            clean_name("d59142-BMW M3 G80 2022 v2.5 - By ElioMinati.rar"),
            "BMW M3 G80 2022 v2.5 - By ElioMinati"
        );
        assert_eq!(clean_name("2021 Bugatti Chiron.7z"), "2021 Bugatti Chiron");
        assert_eq!(
            clean_name("abcdef-not-a-prefix.zip"),
            "abcdef-not-a-prefix",
            "needs at least one digit"
        );
        assert_eq!(clean_name("My Car Folder"), "My Car Folder");
    }

    #[test]
    fn joaat_matches_known_values() {
        // Value seen as the key of the "BMW" text in a real pack (A28).
        assert_eq!(label_hash("BMW"), 0x4949_a7f8);
        assert_eq!(joaat(""), 0);
    }

    #[test]
    fn gxt2_round_trip_and_bad_input() {
        // 2 entries, sorted by hash, texts after a second 2TXG block.
        let (h1, h2) = (label_hash("bmw"), label_hash("m3 g80"));
        let mut b = b"2TXG".to_vec();
        b.extend_from_slice(&2u32.to_le_bytes());
        let data_start = 8 + 16;
        let t1 = data_start + 8;
        let t2 = t1 + 4;
        let mut keys = vec![(h1, t1), (h2, t2)];
        keys.sort();
        for (h, o) in &keys {
            b.extend_from_slice(&h.to_le_bytes());
            b.extend_from_slice(&(*o as u32).to_le_bytes());
        }
        b.extend_from_slice(b"2TXG");
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(b"BMW\0M3 G80\0");
        let m = parse_gxt2(&b).expect("parse");
        assert_eq!(m[&h1], "BMW");
        assert_eq!(m[&h2], "M3 G80");
        for bad in [&b"2TXG"[..], b"XXXX\0\0\0\0", &b[..20]] {
            assert!(parse_gxt2(bad).is_err());
        }
    }

    #[test]
    fn thumbnails_are_made_and_garbage_is_refused() {
        let t = tempfile::tempdir().expect("tmp");
        let png = t.path().join("shot.png");
        let img = image::RgbImage::from_fn(1200, 800, |x, y| {
            image::Rgb([(x % 255) as u8, (y % 255) as u8, 90])
        });
        img.save(&png).expect("save");
        let dest = t.path().join("thumbs/x.jpg");
        make_thumbnail(&png, &dest).expect("thumb");
        let out = image::open(&dest).expect("open");
        assert!(out.width() <= THUMB_W && out.height() <= THUMB_H);
        assert!(
            data_url(&dest)
                .expect("url")
                .starts_with("data:image/jpeg;base64,")
        );

        let junk = t.path().join("junk.png");
        std::fs::write(&junk, b"\x89PNG\r\n\x1a\nnot really").expect("write");
        assert!(make_thumbnail(&junk, &t.path().join("j.jpg")).is_err());
        // A huge declared size is refused by the dimension limit.
        let big = t.path().join("big.png");
        image::GrayImage::new(MAX_IMAGE_SIDE + 1, 1)
            .save(&big)
            .expect("save");
        assert!(make_thumbnail(&big, &t.path().join("b.jpg")).is_err());
    }

    #[test]
    fn icon_folders_are_never_the_cover() {
        let t = tempfile::tempdir().expect("tmp");
        let big = vec![0x89u8; 4096];
        std::fs::create_dir_all(t.path().join("WebWheelVIcons")).expect("dir");
        std::fs::write(t.path().join("WebWheelVIcons/blur.png"), &big).expect("w");
        std::fs::write(t.path().join("WebWheelV.cs"), b"class A {}").expect("w");
        let tree = ModTree::from_dir("w", "WebWheelV", t.path()).expect("tree");
        assert_eq!(pick_image(&tree), None, "a silhouette instead");
        std::fs::write(t.path().join("shot.png"), &big).expect("w");
        let tree = ModTree::from_dir("w", "WebWheelV", t.path()).expect("tree");
        assert_eq!(pick_image(&tree).as_deref(), Some("shot.png"));
    }

    #[test]
    fn an_old_icon_cover_is_dropped() {
        let t = tempfile::tempdir().expect("tmp");
        let (auto, _) = thumb_paths(t.path(), "m");
        std::fs::write(&auto, b"jpg").expect("w");
        std::fs::write(auto.with_extension("src"), "WebWheelVIcons/blur.png").expect("w");
        assert_eq!(thumbnail_url(t.path(), "m"), None);
        assert!(!auto.exists());
        std::fs::write(&auto, b"jpg").expect("w");
        std::fs::write(auto.with_extension("src"), "shots/1.png").expect("w");
        assert!(thumbnail_url(t.path(), "m").is_some());
    }

    #[test]
    fn preview_named_picture_wins_over_a_larger_one() {
        let t = tempfile::tempdir().expect("tmp");
        let write = |rel: &str, len: usize| {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(p, vec![0u8; len]).expect("write");
        };
        write("Add-On/textures/big.png", 900_000);
        write("Add-On/preview.jpg", 50_000);
        write("tiny.webp", 10);
        write("readme.txt", 10);
        let tree = ModTree::from_dir("id", "m", t.path()).expect("tree");
        assert_eq!(pick_image(&tree).as_deref(), Some("Add-On/preview.jpg"));
        std::fs::remove_file(t.path().join("Add-On/preview.jpg")).expect("rm");
        let tree = ModTree::from_dir("id", "m", t.path()).expect("tree");
        assert_eq!(
            pick_image(&tree).as_deref(),
            Some("Add-On/textures/big.png")
        );
    }

    #[test]
    fn files_a_package_installs_are_never_the_cover() {
        let t = tempfile::tempdir().expect("tmp");
        let write = |rel: &str, len: usize| {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(p, vec![0u8; len]).expect("write");
        };
        write("R.oiv/content/reshade-shaders/Textures/lut.png", 900_000);
        write("R.oiv/content/mods/a.png", 800_000);
        write("Shaders/reshade-shaders/Textures/x.png", 700_000);
        let tree = ModTree::from_dir("id", "m", t.path()).expect("tree");
        assert_eq!(pick_image(&tree), None);
        write("R.oiv/icon.png", 5_000);
        let tree = ModTree::from_dir("id", "m", t.path()).expect("tree");
        assert_eq!(pick_image(&tree).as_deref(), Some("R.oiv/icon.png"));
    }

    #[test]
    fn an_oiv_dropped_as_itself_shows_its_icon() {
        let t = tempfile::tempdir().expect("tmp");
        let write = |rel: &str, len: usize| {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(p, vec![0u8; len]).expect("write");
        };
        write("assembly.xml", 2_000);
        write("content/reshade/Textures/MultiLut_atlas1.png", 900_000);
        write("icon.png", 5_000);
        let tree = ModTree::from_dir("id", "m", t.path()).expect("tree");
        assert_eq!(pick_image(&tree).as_deref(), Some("icon.png"));
    }
}

/// The version of a library mod (M4 close: the Garage shows it instead of
/// an archive name like "Release"): the FileVersion of the library's file
/// in the stored copy (`target`'s file name), else its assembly version.
/// A trailing `.0` is dropped (`1.9.1.0` → `1.9.1`).
pub fn library_version(
    tree: &ModTree,
    target: &str,
    versions: &dyn crate::game::VersionReader,
) -> Option<String> {
    let name = target.rsplit('/').next().unwrap_or(target);
    let f = tree.files.iter().find(|f| {
        f.rel
            .rsplit('/')
            .next()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    })?;
    let path = tree.path(&f.rel);
    let v = match versions.file_version(&path).ok().flatten() {
        Some(v) => [v.major, v.minor, v.build, v.revision],
        None => crate::pe_facts::read(&path).ok()?.dotnet?.assembly?.version,
    };
    let mut parts: Vec<String> = v.iter().map(u16::to_string).collect();
    while parts.len() > 2 && parts.last().is_some_and(|p| p == "0") {
        parts.pop();
    }
    Some(parts.join("."))
}

#[cfg(test)]
mod library_version_tests {
    use super::*;
    use crate::game::{FakeVersionReader, FileVersion};

    #[test]
    fn the_file_version_wins_and_trailing_zeros_go() {
        let t = tempfile::tempdir().expect("t");
        let root = t.path().join("Release");
        std::fs::create_dir_all(root.join("bin")).expect("mkdir");
        std::fs::write(
            root.join("bin/NativeUI.dll"),
            crate::pe_facts::test_files::dotnet(("NativeUI", [1, 9, 0, 0]), &[]),
        )
        .expect("w");
        let tree = ModTree::from_dir("r", "Release", &root).expect("tree");
        let file = FakeVersionReader::default().with("NativeUI.dll", FileVersion::new(1, 9, 1, 0));
        assert_eq!(
            library_version(&tree, "scripts/NativeUI.dll", &file).as_deref(),
            Some("1.9.1")
        );
        // No version resource: the assembly version.
        let none = FakeVersionReader::default();
        assert_eq!(
            library_version(&tree, "scripts/NativeUI.dll", &none).as_deref(),
            Some("1.9")
        );
        assert_eq!(library_version(&tree, "scripts/Other.dll", &none), None);
    }

    /// SFPD Pack: a paint template is never the cover; a picture in a
    /// `Screenshots/` folder is; only templates leave no cover (silhouette).
    #[test]
    fn screenshots_folder_over_paint_templates() {
        let t = tempfile::tempdir().expect("tmp");
        let write = |rel: &str, len: usize| {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(p, vec![0u8; len]).expect("write");
        };
        write("Pack/Templates/18-23 Charger/CHARGER TEMPLATE.png", 900_000);
        write("Pack/Templates/20-24 FPIU/livery_sign_1.png", 800_000);
        let tree = ModTree::from_dir("id", "m", t.path()).expect("tree");
        assert_eq!(pick_image(&tree), None);
        write("Pack/Screenshots/1.png", 50_000);
        let tree = ModTree::from_dir("id", "m", t.path()).expect("tree");
        assert_eq!(pick_image(&tree).as_deref(), Some("Pack/Screenshots/1.png"));
    }
}
