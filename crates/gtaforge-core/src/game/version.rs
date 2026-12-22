//! Exe VERSIONINFO reading. The game build is the third component of
//! FileVersion: `1.0.3889.0` → build 3889.

use std::fmt;
use std::path::Path;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct FileVersion {
    pub major: u16,
    pub minor: u16,
    pub build: u16,
    pub revision: u16,
}

impl FileVersion {
    pub const fn new(major: u16, minor: u16, build: u16, revision: u16) -> Self {
        Self {
            major,
            minor,
            build,
            revision,
        }
    }

    /// GTA V game build number (e.g. 3889 for 1.0.3889.0).
    pub fn game_build(&self) -> u32 {
        u32::from(self.build)
    }
}

impl fmt::Display for FileVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}.{}.{}.{}",
            self.major, self.minor, self.build, self.revision
        )
    }
}

impl std::str::FromStr for FileVersion {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let parts: Vec<u16> = s
            .trim()
            .split('.')
            .map(|p| p.parse::<u16>().map_err(|e| format!("{s:?}: {e}")))
            .collect::<Result<_, _>>()?;
        match parts.as_slice() {
            [a, b, c, d] => Ok(Self::new(*a, *b, *c, *d)),
            [a, b, c] => Ok(Self::new(*a, *b, *c, 0)),
            _ => Err(format!("{s:?}: expected 3 or 4 numbers")),
        }
    }
}

/// Reads FileVersion from an executable or DLL.
pub trait VersionReader: Send + Sync {
    fn file_version(&self, path: &Path) -> Result<Option<FileVersion>, String>;
    /// ProductName, when the file has one.
    fn product_name(&self, path: &Path) -> Option<String>;
}

/// Real reader. Parses the PE resource section with `pelite`, so our own code
/// needs no `unsafe`.
#[derive(Debug, Default, Clone, Copy)]
pub struct PeVersionReader;

impl VersionReader for PeVersionReader {
    fn file_version(&self, path: &Path) -> Result<Option<FileVersion>, String> {
        let map = pelite::FileMap::open(path).map_err(|e| e.to_string())?;
        let file = pelite::PeFile::from_bytes(&map).map_err(|e| e.to_string())?;
        let Ok(resources) = file.resources() else {
            return Ok(None);
        };
        let Ok(info) = resources.version_info() else {
            return Ok(None);
        };
        Ok(info.fixed().map(|f| {
            let v = f.dwFileVersion;
            // pelite names the low word of dwFileVersionLS `Build` and the
            // high word `Patch`. In "a.b.c.d" notation the high word is the
            // third number. Verified against GTA5.exe 1.0.3889.0 and
            // GTA5_Enhanced.exe on the owner's machine (assumption A12).
            FileVersion::new(v.Major, v.Minor, v.Patch, v.Build)
        }))
    }

    fn product_name(&self, path: &Path) -> Option<String> {
        pe_product(path).map(|(name, _)| name)
    }
}

/// ProductName and file version of a DLL / ASI (`None` when it has none).
pub fn pe_product(path: &Path) -> Option<(String, FileVersion)> {
    let map = pelite::FileMap::open(path).ok()?;
    let file = pelite::PeFile::from_bytes(&map).ok()?;
    let info = file.resources().ok()?.version_info().ok()?;
    let f = info.fixed()?.dwFileVersion;
    let product = info
        .translation()
        .iter()
        .find_map(|l| info.value(*l, "ProductName"))?;
    Some((
        product.trim_end_matches('\0').trim().to_string(),
        FileVersion::new(f.Major, f.Minor, f.Patch, f.Build),
    ))
}

/// Test reader: returns fixed versions by file name (case-insensitive).
#[derive(Debug, Default, Clone)]
pub struct FakeVersionReader {
    versions: std::collections::HashMap<String, FileVersion>,
    products: std::collections::HashMap<String, String>,
}

impl FakeVersionReader {
    #[must_use]
    pub fn with(mut self, file_name: &str, v: FileVersion) -> Self {
        self.versions.insert(file_name.to_ascii_lowercase(), v);
        self
    }

    #[must_use]
    pub fn with_product(mut self, file_name: &str, product: &str) -> Self {
        self.products
            .insert(file_name.to_ascii_lowercase(), product.to_owned());
        self
    }
}

impl VersionReader for FakeVersionReader {
    fn product_name(&self, path: &Path) -> Option<String> {
        let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
        self.products.get(&name).cloned()
    }

    fn file_version(&self, path: &Path) -> Result<Option<FileVersion>, String> {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        Ok(self.versions.get(&name).copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_is_third_component() {
        let v: FileVersion = "1.0.3889.0".parse().expect("parse");
        assert_eq!(v.game_build(), 3889);
        assert_eq!(v.to_string(), "1.0.3889.0");
    }

    #[test]
    fn rejects_garbage() {
        assert!("1.0".parse::<FileVersion>().is_err());
        assert!("a.b.c.d".parse::<FileVersion>().is_err());
    }

    #[test]
    fn reads_version_of_a_real_windows_binary() {
        // Any Windows system exe has VERSIONINFO; this exercises the pelite
        // path without needing GTA5.exe.
        let notepad = Path::new(r"C:\Windows\System32\notepad.exe");
        if !notepad.exists() {
            return;
        }
        let v = PeVersionReader
            .file_version(notepad)
            .expect("parse")
            .expect("has version");
        assert!(v.major >= 6, "{v}");
        // Windows system files are versioned 10.0.<OS build>.<revision>; the
        // OS build (e.g. 26100) must land in the third position. This catches
        // a swapped word order.
        assert!(
            v.build >= 10_000,
            "third component should be the OS build: {v}"
        );
    }

    #[test]
    fn non_pe_file_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = dir.path().join("fake.exe");
        std::fs::write(&p, b"definitely not a PE file").expect("write");
        assert!(PeVersionReader.file_version(&p).is_err());
    }
}
