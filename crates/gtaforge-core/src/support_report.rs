//! "Sorun raporunu kopyala": facts for someone who helps, without anything
//! personal. No path is part of it, names of mods are cleaned, and nothing is
//! sent anywhere: the user pastes it.

use std::path::Path;
use std::time::Duration;

use serde::Serialize;

use crate::deps::{DepState, DepStatus};
use crate::game::{GameInstall, InstallSource};
use crate::mask::PathMasker;
use crate::mod_install::{DisabledMod, InstalledMod};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DiskPlace {
    Internal,
    External,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportDep {
    pub name: String,
    pub state: DepState,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportMod {
    pub name: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupportReport {
    pub app_version: String,
    pub build: Option<u32>,
    pub exe_version: Option<String>,
    /// `None`: no launcher record and no sign in the folder.
    pub store: Option<InstallSource>,
    pub disk: DiskPlace,
    pub deps: Vec<ReportDep>,
    pub mods: Vec<ReportMod>,
}

/// A name without folders, the Windows user name or an e-mail address.
fn clean(name: &str, masker: &PathMasker) -> String {
    let last = name
        .rsplit(['\\', '/'])
        .find(|s| !s.trim().is_empty())
        .unwrap_or_default();
    let words: Vec<&str> = last
        .split_whitespace()
        .map(|w| if w.contains('@') { "<…>" } else { w })
        .collect();
    masker.mask(&words.join(" "))
}

pub fn build(
    app_version: &str,
    game: &GameInstall,
    store: Option<InstallSource>,
    disk: DiskPlace,
    deps: &[DepStatus],
    (installed, disabled): (&[InstalledMod], &[DisabledMod]),
    masker: &PathMasker,
) -> SupportReport {
    let one = |m: &InstalledMod, enabled| ReportMod {
        name: clean(m.display_name.as_deref().unwrap_or(&m.name), masker),
        enabled,
    };
    let mut mods: Vec<ReportMod> = installed
        .iter()
        .map(|m| one(m, true))
        .chain(disabled.iter().map(|d| one(&d.snapshot, false)))
        .collect();
    mods.sort_by_key(|m| (!m.enabled, m.name.to_lowercase()));
    SupportReport {
        app_version: app_version.to_owned(),
        build: game.build,
        exe_version: game.exe_version.as_ref().map(ToString::to_string),
        store,
        disk,
        deps: deps
            .iter()
            .map(|d| ReportDep {
                name: d.name.clone(),
                state: d.state,
                version: d.installed_version.clone(),
            })
            .collect(),
        mods,
    }
}

/// `BusType` of `MSFT_Disk` (Microsoft's documentation). A disk in a USB case
/// is "fixed" for Windows, so only the bus tells it is an external one.
fn place_of(bus: u16) -> DiskPlace {
    match bus {
        // ATA, RAID, SAS, SATA, NVMe
        3 | 8 | 10 | 11 | 17 => DiskPlace::Internal,
        // FireWire, USB, SD card
        4 | 7 | 12 => DiskPlace::External,
        _ => DiskPlace::Unknown,
    }
}

/// Is the disk of `path` inside the PC? Asks Windows, at most `limit`.
pub fn disk_place(path: &Path, limit: Duration) -> DiskPlace {
    let text = path.to_string_lossy();
    let mut c = text.chars();
    let (Some(letter), Some(':')) = (c.next().filter(char::is_ascii_alphabetic), c.next()) else {
        return DiskPlace::Unknown;
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(bus_of(letter.to_ascii_uppercase()));
    });
    rx.recv_timeout(limit)
        .ok()
        .flatten()
        .map_or(DiskPlace::Unknown, place_of)
}

#[cfg(windows)]
fn bus_of(letter: char) -> Option<u16> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Partition {
        disk_number: u32,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Disk {
        bus_type: u16,
    }
    let ask = || -> Result<Option<u16>, wmi::WMIError> {
        let wmi = wmi::WMIConnection::with_namespace_path(r"ROOT\Microsoft\Windows\Storage")?;
        // DriveLetter is a char16: WQL compares it as a number.
        let parts: Vec<Partition> = wmi.raw_query(format!(
            "SELECT DiskNumber FROM MSFT_Partition WHERE DriveLetter = {}",
            u32::from(letter)
        ))?;
        let Some(p) = parts.first() else {
            return Ok(None);
        };
        let disks: Vec<Disk> = wmi.raw_query(format!(
            "SELECT BusType FROM MSFT_Disk WHERE Number = {}",
            p.disk_number
        ))?;
        Ok(disks.first().map(|d| d.bus_type))
    };
    ask()
        .inspect_err(|e| tracing::warn!(error = %e, "the disk's kind could not be read"))
        .ok()
        .flatten()
}

#[cfg(not(windows))]
fn bus_of(_: char) -> Option<u16> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lose_folders_the_user_name_and_addresses() {
        let m = PathMasker::new().with_rule("JDoe", "<USER>");
        for (raw, want) in [
            ("Audi A6 [Add-On] 1.2", "Audi A6 [Add-On] 1.2"),
            (r"C:\Users\JDoe\Downloads\car", "car"),
            ("a/b/car/", "car"),
            ("jdoe car", "<USER> car"),
            ("car jdoe@example.com v2", "car <…> v2"),
            ("", ""),
        ] {
            assert_eq!(clean(raw, &m), want);
        }
    }

    #[test]
    fn only_the_bus_tells_an_external_disk() {
        assert_eq!(place_of(7), DiskPlace::External);
        assert_eq!(place_of(17), DiskPlace::Internal);
        assert_eq!(place_of(15), DiskPlace::Unknown);
        let none = Duration::ZERO;
        assert_eq!(disk_place(Path::new("game"), none), DiskPlace::Unknown);
        assert_eq!(
            disk_place(Path::new(r"\\server\share"), none),
            DiskPlace::Unknown
        );
    }

    /// Asks the real Windows for the system disk; run by hand.
    #[cfg(windows)]
    #[test]
    #[ignore = "touches the real system; run manually"]
    fn the_system_disk_is_known() {
        let place = disk_place(Path::new(r"C:\"), Duration::from_secs(10));
        assert_ne!(place, DiskPlace::Unknown);
    }
}
