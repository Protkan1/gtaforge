//! Safe extraction of untrusted zip archives into a staging folder.
//!
//! Protections:
//! - Every entry name must pass `policy::rel_path`: no `..`, no absolute
//!   paths, no drive letters or ADS, no reserved names. This blocks zip-slip.
//! - Symlink entries are rejected.
//! - Limits on entry count, per-file size, total size and compression ratio
//!   stop zip bombs. The sizes are enforced on the bytes actually written, not
//!   on the declared size.
//! - Nothing extracted is ever executed here.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Entries smaller than this are not held to the compression ratio: a
/// small file that packs well (a mostly empty `heightmap.dat`, M4.5b) is no
/// bomb, and the entry count and total size limits still apply.
pub const RATIO_FLOOR: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_entries: usize,
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
    pub max_ratio: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_entries: 5_000,
            max_file_bytes: 512 * 1024 * 1024,
            max_total_bytes: 2 * 1024 * 1024 * 1024,
            max_ratio: 200,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ArchiveError {
    #[error("not a valid zip archive: {0}")]
    Invalid(String),
    #[error("unsafe entry name in archive: {0:?}")]
    UnsafeName(String),
    #[error("archive contains a symbolic link: {0:?}")]
    Symlink(String),
    #[error("archive exceeds safety limits: {0}")]
    TooLarge(String),
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
}

impl ArchiveError {
    pub fn code(&self) -> &'static str {
        match self {
            ArchiveError::Invalid(_) => "E_ARCHIVE_INVALID",
            ArchiveError::UnsafeName(_) | ArchiveError::Symlink(_) => "E_ARCHIVE_UNSAFE",
            ArchiveError::TooLarge(_) => "E_ARCHIVE_LIMITS",
            ArchiveError::Io(_) => "E_IO",
        }
    }
}

/// Does the file start with the zip local-header magic?
pub fn looks_like_zip(path: &Path) -> io::Result<bool> {
    let mut magic = [0u8; 4];
    let mut f = std::fs::File::open(path)?;
    Ok(f.read(&mut magic)? == 4 && magic == *b"PK\x03\x04")
}

/// Extract `zip_path` into `dest` (which must be empty or not exist yet).
/// Returns the extracted files as paths relative to `dest`, using `/`.
pub fn extract_zip(
    zip_path: &Path,
    dest: &Path,
    limits: Limits,
) -> Result<Vec<String>, ArchiveError> {
    let file = std::fs::File::open(zip_path)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| ArchiveError::Invalid(e.to_string()))?;
    if zip.len() > limits.max_entries {
        return Err(ArchiveError::TooLarge(format!("{} entries", zip.len())));
    }
    std::fs::create_dir_all(dest)?;

    let mut total: u64 = 0;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip
            .by_index(i)
            .map_err(|e| ArchiveError::Invalid(e.to_string()))?;
        let raw = entry
            .name()
            .map(std::borrow::Cow::into_owned)
            .map_err(|_| ArchiveError::UnsafeName("<non-UTF-8 entry name>".into()))?;
        if entry.is_symlink() {
            return Err(ArchiveError::Symlink(raw));
        }
        let trimmed = raw.trim_end_matches('/');
        if entry.is_dir() {
            if !trimmed.is_empty() {
                crate::policy::rel_path(trimmed)
                    .map_err(|_| ArchiveError::UnsafeName(raw.clone()))?;
            }
            continue;
        }
        // Our own validation, on top of the zip crate's `enclosed_name`.
        let rel =
            crate::policy::rel_path(trimmed).map_err(|_| ArchiveError::UnsafeName(raw.clone()))?;
        if entry.enclosed_name().is_none() {
            return Err(ArchiveError::UnsafeName(raw));
        }
        let declared = entry.size();
        let compressed = entry.compressed_size().max(1);
        if declared > limits.max_file_bytes
            || (declared > RATIO_FLOOR && declared / compressed > limits.max_ratio)
        {
            return Err(ArchiveError::TooLarge(format!("{raw}: {declared} bytes")));
        }

        let target: PathBuf = dest.join(rel.as_str());
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut w = std::fs::File::create(&target)?;
        // Count the bytes really written; the declared size may lie.
        let budget = limits
            .max_file_bytes
            .min(limits.max_total_bytes.saturating_sub(total))
            + 1;
        let written = io::copy(&mut (&mut entry).take(budget), &mut w)?;
        w.flush()?;
        if written >= budget {
            drop(w);
            let _ = std::fs::remove_file(&target);
            return Err(ArchiveError::TooLarge(format!(
                "{raw}: more data than declared"
            )));
        }
        total += written;
        out.push(rel.as_str().to_owned());
    }
    Ok(out)
}

/// Find the one extracted file whose name matches `name` (case-insensitive,
/// any folder). Returns `Ok(None)` if there is none, and an error if there
/// are several.
pub fn find_unique<'a>(files: &'a [String], name: &str) -> Result<Option<&'a str>, String> {
    // A plain name matches the last path component in any folder. A name
    // with `/` matches a path suffix on component boundaries, so
    // `ModLoader/NLog.dll` picks one of two same-named files.
    let want = name.to_ascii_lowercase();
    let hits: Vec<&String> = files
        .iter()
        .filter(|f| {
            let f = f.to_ascii_lowercase();
            if want.contains('/') {
                f == want || f.ends_with(&format!("/{want}"))
            } else {
                f.rsplit('/').next().is_some_and(|n| n == want)
            }
        })
        .collect();
    match hits.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one.as_str())),
        many => Err(format!(
            "{name} appears {} times in the archive",
            many.len()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let f = std::fs::File::create(path).expect("create");
        let mut w = zip::ZipWriter::new(f);
        for (name, data) in entries {
            w.start_file(*name, SimpleFileOptions::default())
                .expect("start");
            w.write_all(data).expect("write");
        }
        w.finish().expect("finish");
    }

    #[test]
    fn extracts_nested_files() {
        let t = tempfile::tempdir().expect("tmp");
        let z = t.path().join("a.zip");
        make_zip(
            &z,
            &[("bin/ScriptHookV.dll", b"dll"), ("readme.txt", b"hi")],
        );
        assert!(looks_like_zip(&z).expect("magic"));
        let files = extract_zip(&z, &t.path().join("out"), Limits::default()).expect("extract");
        assert_eq!(files, vec!["bin/ScriptHookV.dll", "readme.txt"]);
        assert_eq!(
            find_unique(&files, "scripthookv.DLL").expect("find"),
            Some("bin/ScriptHookV.dll")
        );
        assert_eq!(
            std::fs::read(t.path().join("out/bin/ScriptHookV.dll")).expect("read"),
            b"dll"
        );
    }

    #[test]
    fn zip_slip_entries_are_rejected_and_nothing_escapes() {
        for evil in [
            "../evil.dll",
            "..\\evil.dll",
            "/abs/evil.dll",
            "C:/evil.dll",
            "a/../../evil.dll",
            "x.asi:ads",
        ] {
            let t = tempfile::tempdir().expect("tmp");
            let z = t.path().join("evil.zip");
            make_zip(&z, &[("ok.txt", b"ok"), (evil, b"pwned")]);
            let out = t.path().join("sub").join("out");
            let r = extract_zip(&z, &out, Limits::default());
            assert!(
                matches!(r, Err(ArchiveError::UnsafeName(_))),
                "{evil}: {r:?}"
            );
            assert!(!t.path().join("evil.dll").exists(), "{evil}");
            assert!(!t.path().join("sub").join("evil.dll").exists(), "{evil}");
        }
    }

    #[test]
    fn limits_are_enforced() {
        let t = tempfile::tempdir().expect("tmp");
        let z = t.path().join("big.zip");
        let zeros = vec![0u8; (RATIO_FLOOR + 10_000) as usize];
        make_zip(&z, &[("a", &zeros), ("b", b"x")]);
        let tiny = Limits {
            max_entries: 1,
            ..Limits::default()
        };
        assert!(matches!(
            extract_zip(&z, &t.path().join("o1"), tiny),
            Err(ArchiveError::TooLarge(_))
        ));
        let small = Limits {
            max_file_bytes: 100,
            ..Limits::default()
        };
        assert!(matches!(
            extract_zip(&z, &t.path().join("o2"), small),
            Err(ArchiveError::TooLarge(_))
        ));
        let ratio = Limits {
            max_ratio: 2,
            ..Limits::default()
        };
        assert!(matches!(
            extract_zip(&z, &t.path().join("o3"), ratio),
            Err(ArchiveError::TooLarge(_))
        ));
    }

    #[test]
    fn a_small_file_that_packs_well_is_not_a_bomb() {
        let t = tempfile::tempdir().expect("tmp");
        let z = t.path().join("small.zip");
        make_zip(&z, &[("heightmap.dat", &[0u8; 50_000])]);
        let out = extract_zip(&z, &t.path().join("o"), Limits::default()).expect("ok");
        assert_eq!(out, vec!["heightmap.dat".to_string()]);
    }

    #[test]
    fn garbage_is_not_a_zip() {
        let t = tempfile::tempdir().expect("tmp");
        let p = t.path().join("x.zip");
        std::fs::write(&p, b"nope").expect("write");
        assert!(!looks_like_zip(&p).expect("magic"));
        assert!(matches!(
            extract_zip(&p, &t.path().join("o"), Limits::default()),
            Err(ArchiveError::Invalid(_))
        ));
    }

    #[test]
    fn duplicate_names_are_ambiguous() {
        let files = vec!["a/x.dll".to_owned(), "b/X.dll".to_owned()];
        assert!(find_unique(&files, "x.dll").is_err());
        assert_eq!(find_unique(&files, "y.dll").expect("none"), None);
    }

    #[test]
    fn path_suffix_resolves_duplicates() {
        let files = vec![
            "ModLoader/NLog.dll".to_owned(),
            "ModManager/NLog.dll".to_owned(),
            "xModLoader/vfs.dll".to_owned(),
        ];
        assert_eq!(
            find_unique(&files, "modloader/nlog.dll").expect("find"),
            Some("ModLoader/NLog.dll")
        );
        // Suffixes match whole components only.
        assert_eq!(
            find_unique(&files, "ModLoader/vfs.dll").expect("none"),
            None
        );
    }
}
