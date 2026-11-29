//! Limit advisor (M2 2.7), read-only part: how many handling entries and
//! archives the installed and the planned add-ons need, compared with the
//! values of the gameconfig and the Packfile Limit Adjuster in the game.
//!
//! Rule A24 (build 3889): `chandlingobject` must be at least
//! `ceil(margin × (baseHandlingMax + H), roundTo)`, with `H` the handling
//! items of all add-ons. Per-build numbers live in `data/limits.json`; an
//! unknown build gets no advice (spec §6).

use std::path::Path;

const JSON: &str = include_str!("../../../data/limits.json");

/// Measured numbers for one game build.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildLimits {
    pub build: u32,
    /// The community gameconfig these numbers were measured with.
    pub gameconfig_sha256: String,
    pub base_handling_max: u32,
    pub margin: f64,
    pub round_to: u32,
    pub base_archives: u32,
}

#[derive(serde::Deserialize)]
struct File {
    builds: Vec<BuildLimits>,
}

pub fn for_build(build: u32) -> Option<BuildLimits> {
    serde_json::from_str::<File>(JSON)
        .ok()?
        .builds
        .into_iter()
        .find(|b| b.build == build)
}

/// The `chandlingobject` value the rule asks for with `h` handling items.
pub fn needed_chandling(l: &BuildLimits, h: u32) -> u32 {
    let raw = (l.margin * f64::from(l.base_handling_max + h)).ceil() as u32;
    raw.div_ceil(l.round_to.max(1)) * l.round_to.max(1)
}

/// The values GTAForge reads from the active gameconfig.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameconfigValues {
    /// Game-relative path of the gameconfig file LML replaces with.
    pub file: String,
    pub chandlingobject: Option<u32>,
    pub archive_count: Option<u32>,
}

/// The number in `value="…"` of the first `tag` element after `from`.
fn value_after(xml: &str, from: usize, tag: &str) -> Option<u32> {
    let rest = &xml[from..];
    let i = rest.find(&format!("<{tag}"))?;
    let rest = &rest[i..];
    let v = rest.find("value=\"")? + "value=\"".len();
    let end = rest[v..].find('"')?;
    rest[v..v + end].trim().parse().ok()
}

/// Reads `chandlingobject` (pool size) and `ArchiveCount` from a gameconfig.
pub fn read_values(xml: &str) -> (Option<u32>, Option<u32>) {
    let lower = xml.to_ascii_lowercase();
    let pool = lower
        .find("<poolname>chandlingobject</poolname>")
        .and_then(|i| value_after(&lower, i, "poolsize"));
    let archives = lower
        .find("<archivecount")
        .and_then(|i| value_after(&lower, i, "archivecount"));
    (pool, archives)
}

/// Finds the LML mod that replaces `common/data/gameconfig.xml` and reads
/// its values. `None` when no gameconfig mod is installed.
pub fn find_gameconfig(game_root: &Path) -> Option<GameconfigValues> {
    let mut dirs: Vec<_> = std::fs::read_dir(game_root.join("lml"))
        .ok()?
        .flatten()
        .filter(|e| e.path().is_dir())
        .collect();
    // GTAForge's own gameconfig mod first, then the others by name.
    dirs.sort_by_key(|e| {
        let n = e.file_name().to_string_lossy().to_ascii_lowercase();
        (format!("lml/{n}") != crate::gameconfig::FOLDER, n)
    });
    for d in dirs {
        let Ok(xml) = std::fs::read_to_string(d.path().join("install.xml")) else {
            continue;
        };
        let lower = xml.to_ascii_lowercase();
        let Some(gp) = lower.find("common/data/gameconfig.xml</gamepath>") else {
            continue;
        };
        let Some(fp) = lower[gp..]
            .find("<filepath>")
            .map(|i| gp + i + "<filepath>".len())
        else {
            continue;
        };
        let Some(end) = lower[fp..].find("</filepath>") else {
            continue;
        };
        let inner = xml[fp..fp + end].trim().replace('\\', "/");
        if inner.contains("..") {
            continue;
        }
        let folder = d.file_name().to_string_lossy().into_owned();
        let rel = format!("lml/{folder}/{inner}");
        let (chandlingobject, archive_count) = std::fs::read_to_string(game_root.join(&rel))
            .map(|x| read_values(&x))
            .unwrap_or((None, None));
        return Some(GameconfigValues {
            file: rel,
            chandlingobject,
            archive_count,
        });
    }
    None
}

/// `packfile_list_size` of the Packfile Limit Adjuster, if installed.
pub fn pla_setting(game_root: &Path) -> Option<u32> {
    let ini = std::fs::read_to_string(game_root.join("PackfileLimitAdjuster.ini")).ok()?;
    ini.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim().eq_ignore_ascii_case("packfile_list_size"))
            .then(|| v.trim().parse().ok())
            .flatten()
    })
}

/// What the add-ons need.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    /// Handling items (CHandlingData + non-NULL SubHandlingData).
    pub handling: u32,
    /// Archives (`dlc.rpf` and nested `.rpf`), counted per car: an upper
    /// estimate, merged packs share some.
    pub archives: u32,
    /// Vehicle parts.
    pub cars: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HandlingStatus {
    /// Enough room, with the rule's margin.
    Ok,
    /// Enough for the measured base usage, but below the rule's margin.
    RaiseAdvised,
    /// Below even the measured base usage plus the add-ons: these cars may
    /// crash the game while it loads (T8).
    RaiseNeeded,
    /// No gameconfig mod found; many add-ons crash without one (T4).
    NoGameconfig,
    /// The game build has no measured numbers: no advice.
    UnknownBuild,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ArchiveStatus {
    Ok,
    /// Above 90 % of the lower of `ArchiveCount` and the PLA setting.
    Near,
    Over,
    Unknown,
}

/// The advisor's verdict for installed + planned add-ons.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Advice {
    pub build: Option<u32>,
    pub handling_installed: u32,
    pub handling_new: u32,
    pub handling_status: HandlingStatus,
    /// Current `chandlingobject` of the active gameconfig.
    pub chandlingobject: Option<u32>,
    /// What the rule asks for (A24).
    pub chandlingobject_needed: Option<u32>,
    pub gameconfig_file: Option<String>,
    /// The active gameconfig is the pinned community file the numbers were
    /// measured with.
    pub gameconfig_known: bool,
    pub archives_estimate: Option<u32>,
    pub archive_limit: Option<u32>,
    pub archive_status: ArchiveStatus,
}

use serde::Serialize;

pub fn advise(build: Option<u32>, game_root: &Path, installed: Usage, new: Usage) -> Advice {
    let limits = build.and_then(for_build);
    let gc = find_gameconfig(game_root);
    let gameconfig_known = match (&gc, &limits) {
        (Some(g), Some(l)) => crate::hash::sha256_file(&game_root.join(&g.file))
            .is_ok_and(|s| s.eq_ignore_ascii_case(&l.gameconfig_sha256)),
        _ => false,
    };
    let h = installed.handling + new.handling;
    let needed = limits.as_ref().map(|l| needed_chandling(l, h));
    let current = gc.as_ref().and_then(|g| g.chandlingobject);
    let handling_status = match (&limits, &gc, current, needed) {
        (None, _, _, _) => HandlingStatus::UnknownBuild,
        (Some(_), None, _, _) => HandlingStatus::NoGameconfig,
        (Some(_), Some(_), Some(c), Some(n)) if c >= n => HandlingStatus::Ok,
        (Some(l), Some(_), Some(c), _) if c >= l.base_handling_max + h => {
            HandlingStatus::RaiseAdvised
        }
        _ => HandlingStatus::RaiseNeeded,
    };
    let archives_estimate = limits
        .as_ref()
        .map(|l| l.base_archives + installed.archives + new.archives);
    let archive_limit = match (
        gc.as_ref().and_then(|g| g.archive_count),
        pla_setting(game_root),
    ) {
        (Some(a), Some(p)) => Some(a.min(p)),
        (a, p) => a.or(p),
    };
    let archive_status = match (archives_estimate, archive_limit) {
        (Some(e), Some(l)) if e > l => ArchiveStatus::Over,
        (Some(e), Some(l)) if u64::from(e) * 10 > u64::from(l) * 9 => ArchiveStatus::Near,
        (Some(_), Some(_)) => ArchiveStatus::Ok,
        _ => ArchiveStatus::Unknown,
    };
    Advice {
        build,
        handling_installed: installed.handling,
        handling_new: new.handling,
        handling_status,
        chandlingobject: current,
        chandlingobject_needed: needed,
        gameconfig_file: gc.map(|g| g.file),
        gameconfig_known,
        archives_estimate,
        archive_limit,
        archive_status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l3889() -> BuildLimits {
        for_build(3889).expect("3889 is measured")
    }

    #[test]
    fn rule_a24_matches_the_t8_table() {
        let l = l3889();
        // avantcps-like cars: 2 handling items each.
        assert_eq!(needed_chandling(&l, 0), 3000);
        assert_eq!(needed_chandling(&l, 200), 3000); // 100 cars
        assert_eq!(needed_chandling(&l, 800), 4000); // 400 cars
        assert_eq!(needed_chandling(&l, 1000), 4000); // 500 cars
        assert_eq!(needed_chandling(&l, 2000), 5500); // 1000 cars
        assert!(for_build(1234).is_none());
    }

    const GC: &str = r#"<CDataFileMgr><Item>
        <!-- R* cap = 1250 : Unknown usage-->
        <PoolName>chandlingobject</PoolName>
        <PoolSize value="2500" />
      </Item>
      <ConfigStreamingEngine>
        <ArchiveCount value="6024" />
      </ConfigStreamingEngine></CDataFileMgr>"#;

    #[test]
    fn values_are_read_from_a_gameconfig() {
        assert_eq!(read_values(GC), (Some(2500), Some(6024)));
        assert_eq!(read_values("<x/>"), (None, None));
    }

    fn game(with_gameconfig: bool, pla: bool) -> tempfile::TempDir {
        let t = tempfile::tempdir().expect("tmp");
        let lml = t.path().join("lml/gameconfig");
        std::fs::create_dir_all(lml.join("versions/3889")).expect("dir");
        if with_gameconfig {
            std::fs::write(
                lml.join("install.xml"),
                "<EasyInstall><Resources><Resource><FileReplacement>\
                 <GamePath>update:/common/data/gameconfig.xml</GamePath>\
                 <FilePath>versions/3889/gameconfig.xml</FilePath>\
                 </FileReplacement></Resource></Resources></EasyInstall>",
            )
            .expect("write");
            std::fs::write(lml.join("versions/3889/gameconfig.xml"), GC).expect("write");
        }
        if pla {
            std::fs::write(
                t.path().join("PackfileLimitAdjuster.ini"),
                "[x]\npackfile_list_size = 5000\n",
            )
            .expect("write");
        }
        t
    }

    #[test]
    fn advice_compares_needs_with_the_installed_values() {
        let t = game(true, true);
        let g = find_gameconfig(t.path()).expect("found");
        assert_eq!(g.file, "lml/gameconfig/versions/3889/gameconfig.xml");
        assert_eq!(pla_setting(t.path()), Some(5000));

        // 2500 is below the 3000 the rule asks for (margin), but above the
        // measured base usage plus 20 items.
        let a = advise(
            Some(3889),
            t.path(),
            Usage::default(),
            Usage {
                handling: 20,
                archives: 30,
                cars: 0,
            },
        );
        assert_eq!(a.handling_status, HandlingStatus::RaiseAdvised);
        let many = advise(
            Some(3889),
            t.path(),
            Usage {
                handling: 800,
                archives: 0,
                cars: 0,
            },
            Usage::default(),
        );
        assert_eq!(many.handling_status, HandlingStatus::RaiseNeeded);
        assert_eq!(
            (a.chandlingobject, a.chandlingobject_needed),
            (Some(2500), Some(3000))
        );
        assert!(!a.gameconfig_known, "test file is not the pinned one");
        assert_eq!(
            a.archive_limit,
            Some(5000),
            "the lower of ArchiveCount and PLA"
        );
        assert_eq!(a.archives_estimate, Some(3780));
        assert_eq!(a.archive_status, ArchiveStatus::Ok);
        let near = advise(
            Some(3889),
            t.path(),
            Usage {
                handling: 0,
                archives: 900,
                cars: 0,
            },
            Usage::default(),
        );
        assert_eq!(near.archive_status, ArchiveStatus::Near);
        let over = advise(
            Some(3889),
            t.path(),
            Usage {
                handling: 0,
                archives: 1300,
                cars: 0,
            },
            Usage::default(),
        );
        assert_eq!(over.archive_status, ArchiveStatus::Over);

        let none = game(false, false);
        let a = advise(Some(3889), none.path(), Usage::default(), Usage::default());
        assert_eq!(a.handling_status, HandlingStatus::NoGameconfig);
        assert_eq!(a.archive_status, ArchiveStatus::Unknown);
        let a = advise(Some(1234), t.path(), Usage::default(), Usage::default());
        assert_eq!(a.handling_status, HandlingStatus::UnknownBuild);
    }
}
