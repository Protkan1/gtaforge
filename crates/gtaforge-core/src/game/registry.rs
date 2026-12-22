//! Read-only registry access behind a trait (fakeable in tests).

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}

pub trait Registry: Send + Sync {
    /// Read a string value. `key` uses `\` separators, e.g.
    /// `SOFTWARE\WOW6432Node\Rockstar Games\Grand Theft Auto V`.
    fn read_string(&self, hive: Hive, key: &str, value: &str) -> Option<String>;
    /// Read a REG_DWORD value.
    fn read_u32(&self, hive: Hive, key: &str, value: &str) -> Option<u32>;
    /// Every string value of a key as (name, data).
    fn strings(&self, hive: Hive, key: &str) -> Vec<(String, String)>;
}

/// The real Windows registry, read through the safe `winreg` crate.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemRegistry;

#[cfg(windows)]
fn open(hive: Hive, key: &str) -> Option<winreg::RegKey> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
    let root = RegKey::predef(match hive {
        Hive::CurrentUser => HKEY_CURRENT_USER,
        Hive::LocalMachine => HKEY_LOCAL_MACHINE,
    });
    root.open_subkey_with_flags(key, KEY_READ).ok()
}

#[cfg(windows)]
fn read<T: winreg::types::FromRegValue>(hive: Hive, key: &str, value: &str) -> Option<T> {
    open(hive, key)?.get_value(value).ok()
}

impl Registry for SystemRegistry {
    #[cfg(windows)]
    fn read_string(&self, hive: Hive, key: &str, value: &str) -> Option<String> {
        read(hive, key, value)
    }

    #[cfg(windows)]
    fn read_u32(&self, hive: Hive, key: &str, value: &str) -> Option<u32> {
        read(hive, key, value)
    }

    #[cfg(windows)]
    fn strings(&self, hive: Hive, key: &str) -> Vec<(String, String)> {
        let Some(k) = open(hive, key) else {
            return Vec::new();
        };
        k.enum_values()
            .flatten()
            .filter_map(|(name, _)| Some((name.clone(), k.get_value(&name).ok()?)))
            .collect()
    }

    #[cfg(not(windows))]
    fn strings(&self, _hive: Hive, _key: &str) -> Vec<(String, String)> {
        Vec::new()
    }

    #[cfg(not(windows))]
    fn read_u32(&self, _hive: Hive, _key: &str, _value: &str) -> Option<u32> {
        None
    }

    #[cfg(not(windows))]
    fn read_string(&self, _hive: Hive, _key: &str, _value: &str) -> Option<String> {
        None
    }
}

/// In-memory registry for tests. Keys are case-insensitive, as in Windows.
#[derive(Debug, Default, Clone)]
pub struct FakeRegistry {
    values: HashMap<(Hive, String, String), String>,
}

impl FakeRegistry {
    #[must_use]
    pub fn with(mut self, hive: Hive, key: &str, value: &str, data: &str) -> Self {
        self.values.insert(
            (hive, key.to_ascii_lowercase(), value.to_ascii_lowercase()),
            data.to_owned(),
        );
        self
    }
}

impl Registry for FakeRegistry {
    fn read_string(&self, hive: Hive, key: &str, value: &str) -> Option<String> {
        self.values
            .get(&(hive, key.to_ascii_lowercase(), value.to_ascii_lowercase()))
            .cloned()
    }

    fn strings(&self, hive: Hive, key: &str) -> Vec<(String, String)> {
        let key = key.to_ascii_lowercase();
        let mut out: Vec<(String, String)> = self
            .values
            .iter()
            .filter(|((h, k, _), _)| *h == hive && *k == key)
            .map(|((_, _, name), data)| (name.clone(), data.clone()))
            .collect();
        out.sort();
        out
    }

    /// The fake keeps numbers as text.
    fn read_u32(&self, hive: Hive, key: &str, value: &str) -> Option<u32> {
        self.read_string(hive, key, value)?.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_registry_is_case_insensitive() {
        let r = FakeRegistry::default().with(
            Hive::CurrentUser,
            r"Software\Valve\Steam",
            "SteamPath",
            "c:/steam",
        );
        assert_eq!(
            r.read_string(Hive::CurrentUser, r"SOFTWARE\valve\steam", "steampath")
                .as_deref(),
            Some("c:/steam")
        );
        assert_eq!(
            r.read_string(Hive::LocalMachine, r"Software\Valve\Steam", "SteamPath"),
            None
        );
    }

    #[cfg(windows)]
    #[test]
    fn system_registry_reads_a_well_known_value() {
        let v = SystemRegistry.read_string(
            Hive::LocalMachine,
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "ProductName",
        );
        assert!(v.is_some());
    }
}
