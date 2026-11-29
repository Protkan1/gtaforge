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
    #[serde(default)]
    pub note: Option<String>,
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
    /// The UI shows step-by-step manual install instructions
    /// (`deps.guide.<id>.*`) and an "open game folder" button.
    #[serde(default)]
    pub manual_guide: bool,
    /// The UI shows a privacy note (`deps.privacy.<id>`).
    #[serde(default)]
    pub privacy_note: bool,
    pub releases: Vec<Release>,
}

impl Dependency {
    /// The newest known release (the first one listed).
    pub fn latest(&self) -> Option<&Release> {
        self.releases.first()
    }

    pub fn release(&self, version: &str) -> Option<&Release> {
        self.releases.iter().find(|r| r.version == version)
    }

    /// A release GTAForge may download by itself: direct download allowed,
    /// an https URL, and a pinned sha256.
    pub fn downloadable(&self) -> Option<&Release> {
        if !self.direct_download {
            return None;
        }
        self.latest().filter(|r| {
            r.download_url
                .as_deref()
                .is_some_and(|u| u.starts_with("https://"))
                && r.sha256.as_deref().is_some_and(crate::hash::is_sha256)
        })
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
            if d.direct_download && d.downloadable().is_none() {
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
    fn rejects_direct_download_without_hash() {
        let json = EMBEDDED_JSON.replace(
            "0da70825976f4b051e45de10adffcea35e952b8ac58bfda4f5b9e4bef1d9ba4b",
            "not-a-hash",
        );
        assert!(Manifest::parse(&json).is_err());
    }
}
