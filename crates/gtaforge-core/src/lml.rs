//! Helpers for Lenny's Mod Loader's own files (`lml\mods.xml`).
//!
//! LML adds every `lml\<folder>\install.xml` it finds to `lml\mods.xml`
//! (a `<Mod folder="...">` block under `<Mods>` and a `<Mod>name</Mod>` line
//! under `<LoadOrder>`), but it never removes entries whose folder is gone
//! (T3, `docs/manual-tests/T3-lml-loose.md`). When GTAForge uninstalls a
//! mod it therefore removes the mod's entries too, through the journal.
//!
//! The format is only known from files LML wrote on the test machine, so
//! the editing is deliberately narrow: whole `<Mod folder="X">…</Mod>` blocks
//! and whole `<Mod>X</Mod>` load-order lines are dropped; every other byte
//! (BOM, line endings, other elements) is kept as it was.

/// Result of [`prune_mods_xml`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pruned {
    pub xml: String,
    /// Folder names whose entries were removed, in file order, no duplicates.
    pub removed: Vec<String>,
}

/// Removes the entries of every mod for which `keep(folder)` is false.
pub fn prune_mods_xml(xml: &str, keep: impl Fn(&str) -> bool) -> Pruned {
    let mut out = String::with_capacity(xml.len());
    let mut removed: Vec<String> = Vec::new();
    let mut note = |name: &str| {
        if !removed.iter().any(|r| r == name) {
            removed.push(name.to_string());
        }
    };
    let mut rest = xml;
    while !rest.is_empty() {
        // Work line by line, keeping each line's own ending.
        let end = rest.find('\n').map_or(rest.len(), |i| i + 1);
        let line = &rest[..end];
        let t = line.trim();
        if let Some(name) = block_start(t) {
            // A <Mod folder="X"> block: find its closing </Mod>.
            let close = rest.find("</Mod>").map(|i| i + "</Mod>".len());
            let Some(close) = close else {
                out.push_str(rest);
                break;
            };
            let block_end = rest[close..]
                .find('\n')
                .map_or(rest.len(), |i| close + i + 1);
            if keep(name) {
                out.push_str(&rest[..block_end]);
            } else {
                note(name);
            }
            rest = &rest[block_end..];
            continue;
        }
        if let Some(name) = t
            .strip_prefix("<Mod>")
            .and_then(|s| s.strip_suffix("</Mod>"))
            && !keep(name)
        {
            note(name);
            rest = &rest[end..];
            continue;
        }
        out.push_str(line);
        rest = &rest[end..];
    }
    Pruned { xml: out, removed }
}

fn block_start(t: &str) -> Option<&str> {
    let inner = t.strip_prefix("<Mod folder=\"")?;
    let (name, tail) = inner.split_once('"')?;
    (tail.trim() == ">").then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ModsManager>\n  <Mods>\n    <Mod folder=\"old\">\n      <Name>old</Name>\n      <Enabled>true</Enabled>\n      <DisabledGroups />\n    </Mod>\n    <Mod folder=\"gameconfig\">\n      <Name>Gameconfig</Name>\n      <Enabled>true</Enabled>\n    </Mod>\n  </Mods>\n  <LoadOrder>\n    <Mod>old</Mod>\n    <Mod>gameconfig</Mod>\n  </LoadOrder>\n</ModsManager>";

    #[test]
    fn removes_blocks_and_load_order_lines_of_missing_mods() {
        let p = prune_mods_xml(SAMPLE, |f| f == "gameconfig");
        assert_eq!(p.removed, ["old"]);
        assert!(!p.xml.contains("\"old\"") && !p.xml.contains("<Mod>old</Mod>"));
        assert!(p.xml.starts_with('\u{feff}'), "BOM kept");
        assert!(
            p.xml
                .contains("<Mod folder=\"gameconfig\">\n      <Name>Gameconfig</Name>")
        );
        assert!(
            p.xml.contains(
                "  <LoadOrder>\n    <Mod>gameconfig</Mod>\n  </LoadOrder>\n</ModsManager>"
            )
        );
    }

    #[test]
    fn keeping_everything_is_byte_identical() {
        let p = prune_mods_xml(SAMPLE, |_| true);
        assert_eq!(p.xml, SAMPLE);
        assert!(p.removed.is_empty());
        let crlf = SAMPLE.replace('\n', "\r\n");
        assert_eq!(prune_mods_xml(&crlf, |_| true).xml, crlf);
    }

    #[test]
    fn crlf_files_are_pruned_too() {
        let crlf = SAMPLE.replace('\n', "\r\n");
        let p = prune_mods_xml(&crlf, |f| f != "old");
        assert_eq!(p.removed, ["old"]);
        assert!(!p.xml.contains("\"old\"") && !p.xml.contains("<Mod>old</Mod>"));
        assert!(!p.xml.contains("\n\n") && !p.xml.contains("\r\n\r\n"));
    }

    #[test]
    fn empty_mod_list_and_unclosed_block_are_safe() {
        assert_eq!(
            prune_mods_xml("<ModsManager/>", |_| false).xml,
            "<ModsManager/>"
        );
        let broken = "<Mods>\n<Mod folder=\"x\">\n<Name>x</Name>\n";
        assert_eq!(prune_mods_xml(broken, |_| false).xml, broken);
    }
}
