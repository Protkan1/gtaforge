//! Works out each dependency's state in a game folder.
//!
//! The state is one of:
//! - **Missing**: none of the detect files exist.
//! - **Incompatible**: a known rule says this version does not work with the
//!   current build (for example ScriptHookVDotNet ≤ 3.6.0 on build 3258+, or
//!   a Script Hook V build that does not match the game build).
//! - **Outdated**: GTAForge installed an older release than the newest one
//!   listed. Versions of user-installed files are not compared, because PE
//!   versions of third-party files do not reliably match release names.
//! - **Unverified**: present, but the detection is an assumption, or the
//!   release does not list the current build.
//! - **Installed**: present, with no known problem.

use std::collections::HashMap;

use serde::Serialize;

use super::manifest::{Dependency, InstallKind, Manifest, Requirement};
use crate::game::{GameFs, VersionReader};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DepState {
    Installed,
    Missing,
    Outdated,
    Incompatible,
    Unverified,
}

/// Why a state was chosen. The UI translates these via `deps.reason.<code>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    DetectUnverified,
    BuildNotListed,
    ShvdnTooOld,
    ShvBuildMismatch,
    NewerRelease,
    /// GTAForge provides it itself (its own gameconfig, A32).
    ManagedByGtaforge,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DepStatus {
    pub id: String,
    pub name: String,
    pub requirement: Requirement,
    pub requirement_note: String,
    pub official_page: String,
    pub install_kind: InstallKind,
    pub state: DepState,
    pub reasons: Vec<Reason>,
    pub detected_files: Vec<String>,
    pub installed_version: Option<String>,
    pub installed_by_gtaforge: bool,
    pub latest_version: Option<String>,
    pub can_download: bool,
    pub can_install_from_file: bool,
    pub can_uninstall: bool,
    pub manual_guide: bool,
    pub privacy_note: bool,
}

/// A dependency GTAForge installed: (version, transaction id).
pub type InstalledMap = HashMap<String, (String, String)>;

/// Numeric parts of a version string: "3.7.0-nightly.206" → [3, 7, 0, 206].
/// Trailing zeros are dropped, so "10.0.5" and "10.0.5.0" are equal.
pub fn version_key(v: &str) -> Vec<u64> {
    let mut parts: Vec<u64> = v
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();
    while parts.last() == Some(&0) {
        parts.pop();
    }
    parts
}

pub fn statuses(
    manifest: &Manifest,
    fs: &dyn GameFs,
    versions: &dyn VersionReader,
    build: Option<u32>,
    installed: &InstalledMap,
) -> Vec<DepStatus> {
    manifest
        .dependencies
        .iter()
        .map(|d| status_of(d, fs, versions, build, installed))
        .collect()
}

fn status_of(
    d: &Dependency,
    fs: &dyn GameFs,
    versions: &dyn VersionReader,
    build: Option<u32>,
    installed: &InstalledMap,
) -> DepStatus {
    let detected: Vec<String> = d
        .detect
        .any_of
        .iter()
        .filter(|p| fs.is_file(p) || fs.is_dir(p))
        .cloned()
        .collect();
    let ours = installed.get(&d.id);
    let file_version = d
        .version_file
        .as_ref()
        .filter(|p| !detected.is_empty() && fs.is_file(p))
        .or_else(|| {
            detected.iter().find(|p| {
                let l = p.to_ascii_lowercase();
                l.ends_with(".dll") || l.ends_with(".asi")
            })
        })
        .and_then(|p| versions.file_version(&fs.abs(p)).ok().flatten());
    let installed_version = ours
        .map(|(v, _)| v.clone())
        .or_else(|| file_version.map(|v| v.to_string()));
    let latest = d.for_build(build);

    let mut reasons = Vec::new();
    let state = if detected.is_empty() {
        DepState::Missing
    } else {
        let mut incompatible = false;
        if let (Some(rule), Some(b), Some(v)) =
            (&d.incompatible_below, build, installed_version.as_deref())
            && b >= rule.min_build
            && version_key(v) <= version_key(&rule.max_version)
        {
            reasons.push(Reason::ShvdnTooOld);
            incompatible = true;
        }
        // ScriptHookV.dll's FileVersion is "<legacy build>.<rev>.<enhanced
        // build>.<rev>", e.g. 3889.0.1158.13 for "v3889.0 / 1158.13"
        // (observed on the owner's install; assumption A12). For Legacy, the
        // first number must equal the game build.
        if d.id == "scripthookv"
            && let (Some(b), Some(fv)) = (build, file_version)
            && fv.major != 0
            && u32::from(fv.major) != b
        {
            reasons.push(Reason::ShvBuildMismatch);
            incompatible = true;
        }
        if incompatible {
            DepState::Incompatible
        } else if let (Some((v, _)), Some(l)) = (ours, latest)
            && version_key(v) < version_key(&l.version)
        {
            reasons.push(Reason::NewerRelease);
            DepState::Outdated
        } else if let (None, Some(fv), Some(lfv)) = (
            ours,
            file_version,
            latest.and_then(|l| l.file_version.as_deref()),
        ) && version_key(&fv.to_string()) < version_key(lfv)
        {
            // A copy GTAForge did not install (a mod brought it, or by
            // hand) that is older than the release (owner, M4 test).
            reasons.push(Reason::NewerRelease);
            DepState::Outdated
        } else {
            let mut unverified = false;
            if !d.detect.verified {
                reasons.push(Reason::DetectUnverified);
                unverified = true;
            }
            let release = ours.and_then(|(v, _)| d.release(v)).or(latest);
            if let (Some(r), Some(b)) = (release, build)
                && !r.builds.fits(b)
            {
                reasons.push(Reason::BuildNotListed);
                unverified = true;
            }
            if unverified {
                DepState::Unverified
            } else {
                DepState::Installed
            }
        }
    };

    let has_hash = latest.and_then(|r| r.sha256.as_deref()).is_some();
    let has_files = latest.is_some_and(|r| !r.files.is_empty());
    DepStatus {
        id: d.id.clone(),
        name: d.display_name.clone().unwrap_or_else(|| d.name.clone()),
        requirement: d.requirement,
        requirement_note: d.requirement_note.clone(),
        official_page: d.official_page.clone(),
        install_kind: d.install,
        state,
        reasons,
        detected_files: detected,
        installed_version: installed_version.map(|v| super::manifest::display_version(&v)),
        installed_by_gtaforge: ours.is_some(),
        latest_version: latest.map(|r| super::manifest::display_version(&r.version)),
        can_download: d.downloadable_for(build).is_some(),
        can_install_from_file: has_hash
            && match d.install {
                InstallKind::PageOnly => false,
                InstallKind::OwnInstaller => true,
                InstallKind::CopyFiles => has_files,
            },
        can_uninstall: ours.is_some(),
        manual_guide: d.manual_guide,
        privacy_note: d.privacy_note,
    }
}

/// Is any required dependency not in a usable state?
pub fn missing_required(statuses: &[DepStatus]) -> Vec<&DepStatus> {
    statuses
        .iter()
        .filter(|s| {
            s.requirement == Requirement::Required
                && matches!(s.state, DepState::Missing | DepState::Incompatible)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{FakeVersionReader, FileVersion, MemGameFs};

    fn m() -> Manifest {
        Manifest::embedded().expect("manifest")
    }

    fn find<'a>(s: &'a [DepStatus], id: &str) -> &'a DepStatus {
        s.iter().find(|x| x.id == id).expect(id)
    }

    #[test]
    fn version_keys_compare_sensibly() {
        assert_eq!(version_key("10.0.5"), version_key("10.0.5.0"));
        assert!(version_key("3.6.0") < version_key("3.7.0-nightly.206"));
        assert!(version_key("3.6.0-nightly.89") > version_key("3.6.0"));
        assert!(version_key("0.4 Build 9692") > version_key("0.4 Build 8825"));
    }

    #[test]
    fn empty_game_has_everything_missing_and_required_flagged() {
        let s = statuses(
            &m(),
            &MemGameFs::new(),
            &FakeVersionReader::default(),
            Some(3889),
            &InstalledMap::new(),
        );
        assert!(s.iter().all(|x| x.state == DepState::Missing));
        let req: Vec<&str> = missing_required(&s).iter().map(|x| x.id.as_str()).collect();
        assert_eq!(
            req,
            vec![
                "lml",
                "asi-loader",
                "heap-adjuster",
                "packfile-limit-adjuster"
            ]
        );
    }

    #[test]
    fn present_files_are_detected() {
        let fs = MemGameFs::new()
            .with_file("dinput8.dll", b"x")
            .with_file("HeapAdjuster.asi", b"x")
            .with_file("vfs.dll", b"x");
        let s = statuses(
            &m(),
            &fs,
            &FakeVersionReader::default(),
            Some(3889),
            &InstalledMap::new(),
        );
        assert_eq!(find(&s, "asi-loader").state, DepState::Installed);
        // HeapAdjuster lists no builds → cannot be confirmed for 3889.
        assert_eq!(find(&s, "heap-adjuster").state, DepState::Unverified);
        assert_eq!(
            find(&s, "heap-adjuster").reasons,
            vec![Reason::BuildNotListed]
        );
        // LML: detected by vfs.dll (verified in T1) and listed for 3889.
        assert_eq!(find(&s, "lml").state, DepState::Installed);
    }

    /// M4 owner test: a NativeUI 1.0 that a mod brought is older than the
    /// release (file version 1.9.0.0): "outdated", not just "installed".
    #[test]
    fn an_older_copy_not_installed_by_us_is_outdated() {
        let fs = MemGameFs::new().with_file("scripts/NativeUI.dll", b"x");
        let old = FakeVersionReader::default().with(
            "NativeUI.dll",
            FileVersion {
                major: 1,
                minor: 0,
                build: 0,
                revision: 0,
            },
        );
        let s = statuses(&m(), &fs, &old, Some(3889), &InstalledMap::new());
        assert_eq!(find(&s, "nativeui").state, DepState::Outdated);
        assert_eq!(find(&s, "nativeui").reasons, vec![Reason::NewerRelease]);
        let new = FakeVersionReader::default().with(
            "NativeUI.dll",
            FileVersion {
                major: 1,
                minor: 9,
                build: 0,
                revision: 0,
            },
        );
        let s = statuses(&m(), &fs, &new, Some(3889), &InstalledMap::new());
        assert_eq!(find(&s, "nativeui").state, DepState::Installed);
    }

    /// SHVDN nightly installed by hand: the loader ASI says 3.6.0.0, the
    /// core DLL the real version; it must not look "too old".
    #[test]
    fn shvdn_version_comes_from_its_core_dll() {
        let fs = MemGameFs::new()
            .with_file("ScriptHookVDotNet-Loader.asi", b"x")
            .with_file("ScriptHookVDotNet.dll", b"x");
        let v = |major, minor, build, revision| FileVersion {
            major,
            minor,
            build,
            revision,
        };
        let r = FakeVersionReader::default()
            .with("ScriptHookVDotNet-Loader.asi", v(3, 6, 0, 0))
            .with("ScriptHookVDotNet.dll", v(3, 7, 0, 211));
        let s = statuses(&m(), &fs, &r, Some(3889), &InstalledMap::new());
        assert_ne!(find(&s, "shvdn").state, DepState::Incompatible);
        assert_eq!(
            find(&s, "shvdn").installed_version.as_deref(),
            Some("3.7.0.211")
        );
    }

    #[test]
    fn packfile_adjuster_is_unverified_on_3889() {
        let fs = MemGameFs::new().with_file("PackfileLimitAdjuster.asi", b"x");
        let s = statuses(
            &m(),
            &fs,
            &FakeVersionReader::default(),
            Some(3889),
            &InstalledMap::new(),
        );
        assert_eq!(
            find(&s, "packfile-limit-adjuster").state,
            DepState::Unverified
        );
        let s = statuses(
            &m(),
            &fs,
            &FakeVersionReader::default(),
            Some(2699),
            &InstalledMap::new(),
        );
        assert_eq!(
            find(&s, "packfile-limit-adjuster").state,
            DepState::Installed
        );
    }

    #[test]
    fn old_shvdn_is_incompatible_on_new_builds() {
        let fs = MemGameFs::new().with_file("ScriptHookVDotNet.asi", b"x");
        let v = FakeVersionReader::default()
            .with("ScriptHookVDotNet.asi", FileVersion::new(3, 6, 0, 0));
        let s = statuses(&m(), &fs, &v, Some(3889), &InstalledMap::new());
        assert_eq!(find(&s, "shvdn").state, DepState::Incompatible);
        let s = statuses(&m(), &fs, &v, Some(3179), &InstalledMap::new());
        assert_ne!(find(&s, "shvdn").state, DepState::Incompatible);
    }

    #[test]
    fn script_hook_v_for_another_build_is_incompatible() {
        let fs = MemGameFs::new().with_file("ScriptHookV.dll", b"x");
        let v = FakeVersionReader::default()
            .with("ScriptHookV.dll", FileVersion::new(3788, 0, 1013, 34));
        let s = statuses(&m(), &fs, &v, Some(3889), &InstalledMap::new());
        assert_eq!(find(&s, "scripthookv").state, DepState::Incompatible);
        let v = FakeVersionReader::default()
            .with("ScriptHookV.dll", FileVersion::new(3889, 0, 1158, 13));
        let s = statuses(&m(), &fs, &v, Some(3889), &InstalledMap::new());
        assert_eq!(find(&s, "scripthookv").state, DepState::Installed);
    }

    #[test]
    fn older_release_installed_by_us_is_outdated_and_uninstallable() {
        let fs = MemGameFs::new().with_file("dinput8.dll", b"x");
        let mut inst = InstalledMap::new();
        inst.insert("asi-loader".into(), ("9.0.0".into(), "tx1".into()));
        let s = statuses(&m(), &fs, &FakeVersionReader::default(), Some(3889), &inst);
        let a = find(&s, "asi-loader");
        assert_eq!(a.state, DepState::Outdated);
        assert!(a.can_uninstall && a.installed_by_gtaforge);
    }

    #[test]
    fn action_flags_follow_the_manifest() {
        let s = statuses(
            &m(),
            &MemGameFs::new(),
            &FakeVersionReader::default(),
            Some(3889),
            &InstalledMap::new(),
        );
        assert!(find(&s, "asi-loader").can_download);
        assert!(find(&s, "shvdn").can_download);
        assert!(!find(&s, "scripthookv").can_download, "no pinned hash");
        // Owner decision 2026-11-29: GTAForge never installs LML itself.
        let lml = find(&s, "lml");
        assert!(!lml.can_install_from_file && !lml.can_download);
        assert!(lml.manual_guide && lml.privacy_note);
        assert!(!find(&s, "menyoo").can_install_from_file, "page only");
        assert!(find(&s, "heap-adjuster").can_install_from_file);
        assert!(!find(&s, "openiv").can_install_from_file);
    }
}
