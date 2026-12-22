//! `data/dependencies.json`, embedded at compile time.

use serde::{Deserialize, Serialize};

pub const EMBEDDED_JSON: &str = include_str!("../../../../data/dependencies.json");

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub schema_version: u32,
    pub checked_at: String,
    pub dependencies: Vec<Dependency>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Requirement {
    Required,
    Optional,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallKind {
    /// GTAForge copies files into the game folder through the journal.
    CopyFiles,
    /// The dependency has its own installer; GTAForge starts it (not silently).
    OwnInstaller,
    /// Only the official page can be opened.
    PageOnly,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detect {
    /// Present if any of these files/folders exists (relative to the game root).
    pub any_of: Vec<String>,
    /// `false` = the file names are an assumption, not confirmed by the source.
    pub verified: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Builds {
    #[serde(default)]
    pub any: bool,
    #[serde(default)]
    pub listed: Vec<u32>,
    #[serde(default)]
    pub min_build: Option<u32>,
    /// Last game build the release is for (A33: stable SHVDN below 3258).
    #[serde(default)]
    pub max_build: Option<u32>,
    #[serde(default)]
    pub note: Option<String>,
}

impl Builds {
    /// The release is meant for this game build.
    pub fn fits(&self, build: u32) -> bool {
        self.any
            || self.listed.contains(&build)
            || ((self.min_build.is_some() || self.max_build.is_some())
                && self.min_build.is_none_or(|m| build >= m)
                && self.max_build.is_none_or(|m| build <= m))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMap {
    /// File name to find inside the download (case-insensitive, any folder).
    #[serde(rename = "match")]
    pub match_name: String,
    /// Destination relative to the game root.
    pub to: String,
    #[serde(default)]
    pub optional: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    /// Version as published (an SHVDN nightly is `3.7.0-nightly.206`).
    pub version: String,
    pub date: String,
    #[serde(default)]
    pub builds: Builds,
    pub download_url: Option<String>,
    pub archive: Option<String>,
    pub sha256: Option<String>,
    #[serde(default)]
    pub sha256_source: Option<String>,
    #[serde(default)]
    pub files: Vec<FileMap>,
    /// File version of the release's main file (the detected `.dll` /
    /// `.asi`), when it is known: a copy found in the game with a lower
    /// file version is "outdated", even when GTAForge did not install it.
    #[serde(default)]
    pub file_version: Option<String>,
    /// A file of this release GTAForge's owner ran on a game build the
    /// author does not list.
    #[serde(default)]
    pub tested: Option<Tested>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tested {
    pub build: u32,
    /// The detected file (`detect.anyOf`) with this hash.
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IncompatibleBelow {
    pub min_build: u32,
    pub max_version: String,
    pub note: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dependency {
    pub id: String,
    pub name: String,
    /// Name shown to the user when it differs (A33: "ScriptHookVDotNet (oyun
    /// sürümüne uygun)", the word "nightly" is never shown).
    #[serde(default)]
    pub display_name: Option<String>,
    pub requirement: Requirement,
    pub requirement_note: String,
    pub official_page: String,
    pub install: InstallKind,
    pub direct_download: bool,
    #[serde(default)]
    pub direct_download_reason: Option<String>,
    pub detect: Detect,
    #[serde(default)]
    pub incompatible_below: Option<IncompatibleBelow>,
    /// The file whose version is the installed version, when it is not the
    /// first detected `.dll` / `.asi` (SHVDN nightly: the loader ASI keeps
    /// 3.6.0.0, `ScriptHookVDotNet.dll` has the real version).
    #[serde(default)]
    pub version_file: Option<String>,
    /// The UI shows step-by-step manual install instructions
    /// (`deps.guide.<id>.*`) and an "open game folder" button.
    #[serde(default)]
    pub manual_guide: bool,
    /// The downloaded archive is dropped on the Install screen
    /// (`deps::dropped`).
    #[serde(default)]
    pub drop_install: bool,
    /// The UI shows a privacy note (`deps.privacy.<id>`).
    #[serde(default)]
    pub privacy_note: bool,
    pub releases: Vec<Release>,
}

impl Release {
    /// An https download with a pinned sha256.
    pub fn pinned(&self) -> bool {
        self.download_url
            .as_deref()
            .is_some_and(|u| u.starts_with("https://"))
            && self.sha256.as_deref().is_some_and(crate::hash::is_sha256)
    }

    /// The version as four numbers for comparisons: `3.7.0-nightly.206` →
    /// 3.7.0.206 (a nightly's number is its assembly revision, A33).
    pub fn version_parts(&self) -> [u16; 4] {
        version_parts(&self.version)
    }
}

/// A version as shown to the user: `3.7.0-nightly.206` → `3.7.0.206`.
pub fn display_version(v: &str) -> String {
    if v.contains("-nightly.") {
        let [a, b, c, d] = version_parts(v);
        format!("{a}.{b}.{c}.{d}")
    } else {
        v.to_string()
    }
}

/// `3.7.0-nightly.206` / `3.7.0.206` / `3.6.0` → four numbers.
pub fn version_parts(v: &str) -> [u16; 4] {
    let mut out = [0u16; 4];
    let nums = v
        .split(['.', '-'])
        .filter_map(|p| p.parse::<u16>().ok())
        .take(4);
    for (o, n) in out.iter_mut().zip(nums) {
        *o = n;
    }
    out
}

impl Dependency {
    /// The newest known release (the first one listed).
    pub fn latest(&self) -> Option<&Release> {
        self.releases.first()
    }

    pub fn release(&self, version: &str) -> Option<&Release> {
        self.releases.iter().find(|r| r.version == version)
    }

    /// The release for this game build (A33): the first one meant for it,
    /// else the newest. Unknown build: the newest.
    pub fn for_build(&self, build: Option<u32>) -> Option<&Release> {
        build
            .and_then(|b| self.releases.iter().find(|r| r.builds.fits(b)))
            .or_else(|| self.latest())
    }

    /// A release GTAForge may download by itself: direct download allowed,
    /// an https URL, and a pinned sha256.
    pub fn downloadable(&self) -> Option<&Release> {
        self.downloadable_for(None)
    }

    /// [`Self::downloadable`] for the release meant for `build`.
    pub fn downloadable_for(&self, build: Option<u32>) -> Option<&Release> {
        if !self.direct_download {
            return None;
        }
        self.for_build(build).filter(|r| r.pinned())
    }
}

impl Manifest {
    pub fn embedded() -> Result<Self, String> {
        Self::parse(EMBEDDED_JSON)
    }

    pub fn parse(json: &str) -> Result<Self, String> {
        let m: Manifest = serde_json::from_str(json).map_err(|e| e.to_string())?;
        m.validate()?;
        Ok(m)
    }

    pub fn get(&self, id: &str) -> Option<&Dependency> {
        self.dependencies.iter().find(|d| d.id == id)
    }

    fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!("unsupported schemaVersion {}", self.schema_version));
        }
        let mut ids = std::collections::HashSet::new();
        for d in &self.dependencies {
            if !ids.insert(&d.id) {
                return Err(format!("duplicate id {}", d.id));
            }
            if !d.official_page.starts_with("https://") && !d.official_page.starts_with("http://") {
                return Err(format!("{}: officialPage must be a URL", d.id));
            }
            for r in &d.releases {
                if let Some(sha) = &r.sha256
                    && !crate::hash::is_sha256(sha)
                {
                    return Err(format!("{} {}: malformed sha256", d.id, r.version));
                }
                for f in &r.files {
                    crate::policy::rel_path(&f.to).map_err(|e| format!("{}: {e}", d.id))?;
                }
            }
            if d.direct_download && !d.releases.iter().any(Release::pinned) {
                return Err(format!(
                    "{}: directDownload needs an https URL and a sha256",
                    d.id
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_manifest_is_valid() {
        let m = Manifest::embedded().expect("valid manifest");
        for id in [
            "lml",
            "asi-loader",
            "heap-adjuster",
            "packfile-limit-adjuster",
            "scripthookv",
            "shvdn",
            "menyoo",
            "gameconfig-lml",
            "openiv",
        ] {
            assert!(m.get(id).is_some(), "{id} missing");
        }
    }

    #[test]
    fn only_github_entries_are_direct_downloads() {
        let m = Manifest::embedded().expect("valid");
        for d in &m.dependencies {
            if let Some(r) = d.downloadable() {
                let url = r.download_url.as_deref().unwrap_or_default();
                assert!(url.starts_with("https://github.com/"), "{}: {url}", d.id);
            }
        }
    }

    #[test]
    fn releases_are_chosen_per_build() {
        let m = Manifest::embedded().expect("valid");
        let shvdn = m.get("shvdn").expect("shvdn");
        let new = shvdn.for_build(Some(3889)).expect("3889");
        assert!(new.version.contains("nightly"), "{}", new.version);
        assert!(shvdn.downloadable_for(Some(3889)).is_some());
        let old = shvdn.for_build(Some(3095)).expect("3095");
        assert_eq!(old.version, "3.6.0");
        assert!(
            shvdn.downloadable_for(Some(3095)).is_none(),
            "no published digest for 3.6.0: official page only"
        );
        assert_eq!(version_parts("3.7.0-nightly.206"), [3, 7, 0, 206]);
        assert_eq!(version_parts("3.6.0"), [3, 6, 0, 0]);
        assert_eq!(version_parts("3.7.0.166"), [3, 7, 0, 166]);
        assert_eq!(display_version("3.7.0-nightly.206"), "3.7.0.206");
        assert_eq!(display_version("10.0.5"), "10.0.5");
    }

    #[test]
    fn rejects_direct_download_without_hash() {
        let json = EMBEDDED_JSON.replace(
            "0da70825976f4b051e45de10adffcea35e952b8ac58bfda4f5b9e4bef1d9ba4b",
            "not-a-hash",
        );
        assert!(Manifest::parse(&json).is_err());
    }
}
