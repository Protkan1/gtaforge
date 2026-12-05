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

/// A new `lml/mods.xml` when LML has not written one yet (the layout of the
/// files LML wrote on the test machine).
pub const EMPTY_MODS_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<ModsManager>\r\n  <Mods>\r\n  </Mods>\r\n  <LoadOrder>\r\n  </LoadOrder>\r\n</ModsManager>\r\n";

/// Puts `order` (folder, display name) at the end of `<LoadOrder>`, in that
/// order, so the last one wins a game file several of them replace (A58,
/// verified in R3: the mod later in the load order wins). Folders in
/// `order` without a `<Mod folder>` block get one (enabled). Every other
/// line is kept as it was; other mods keep their order.
pub fn order_mods_xml(xml: &str, order: &[(String, String)]) -> String {
    let nl = if xml.contains("\r\n") { "\r\n" } else { "\n" };
    let ours = |name: &str| order.iter().any(|(f, _)| f.eq_ignore_ascii_case(name));
    let mut out = String::with_capacity(xml.len() + order.len() * 64);
    let mut present: Vec<String> = Vec::new();
    for line in xml.split_inclusive('\n') {
        let t = line.trim();
        if let Some(name) = block_start(t) {
            present.push(name.to_ascii_lowercase());
        }
        let drop = t
            .strip_prefix("<Mod>")
            .and_then(|x| x.strip_suffix("</Mod>"))
            .is_some_and(ours);
        if !drop {
            out.push_str(line);
        }
    }
    let blocks: String = order
        .iter()
        .filter(|(f, _)| !present.contains(&f.to_ascii_lowercase()))
        .map(|(f, n)| {
            format!(
                "    <Mod folder=\"{f}\">{nl}      <Name>{}</Name>{nl}      <Enabled>true</Enabled>{nl}      <Overwrite>false</Overwrite>{nl}      <DisabledGroups />{nl}    </Mod>{nl}",
                escape(n)
            )
        })
        .collect();
    if !blocks.is_empty() {
        out = insert_before_line(&out, "</Mods>", &blocks).unwrap_or_else(|| {
            let wrapped = format!("  <Mods>{nl}{blocks}  </Mods>{nl}");
            insert_before_line(&out, "</ModsManager>", &wrapped).unwrap_or_else(|| out.clone())
        });
    }
    let lines: String = order
        .iter()
        .map(|(f, _)| format!("    <Mod>{f}</Mod>{nl}"))
        .collect();
    if !lines.is_empty() {
        out = insert_before_line(&out, "</LoadOrder>", &lines).unwrap_or_else(|| {
            let wrapped = format!("  <LoadOrder>{nl}{lines}  </LoadOrder>{nl}");
            insert_before_line(&out, "</ModsManager>", &wrapped).unwrap_or_else(|| out.clone())
        });
    }
    out
}

/// Inserts `text` before the first line whose trimmed content is `tag`.
fn insert_before_line(xml: &str, tag: &str, text: &str) -> Option<String> {
    let mut pos = 0;
    for line in xml.split_inclusive('\n') {
        if line.trim() == tag {
            return Some(format!("{}{text}{}", &xml[..pos], &xml[pos..]));
        }
        pos += line.len();
    }
    None
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Folder names in `<LoadOrder>`, first to last.
pub fn load_order(xml: &str) -> Vec<String> {
    let Some(start) = xml.find("<LoadOrder>") else {
        return Vec::new();
    };
    let end = xml[start..]
        .find("</LoadOrder>")
        .map_or(xml.len(), |e| start + e);
    xml[start..end]
        .lines()
        .filter_map(|l| {
            l.trim()
                .strip_prefix("<Mod>")
                .and_then(|x| x.strip_suffix("</Mod>"))
                .map(str::to_string)
        })
        .collect()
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

    #[test]
    fn order_moves_our_packs_to_the_end_in_order_and_adds_missing_blocks() {
        let order = vec![
            ("gameconfig".to_string(), "x".to_string()),
            ("new".to_string(), "New <pack>".to_string()),
        ];
        let out = order_mods_xml(SAMPLE, &order);
        assert_eq!(load_order(&out), ["old", "gameconfig", "new"]);
        assert!(out.contains("<Mod folder=\"new\">"));
        assert!(out.contains("<Name>New &lt;pack&gt;</Name>"));
        assert_eq!(out.matches("<Mod folder=\"gameconfig\">").count(), 1);
        assert!(out.starts_with('\u{feff}'), "BOM kept");
        // Swapping two of ours changes only their order.
        let swapped = vec![order[1].clone(), order[0].clone()];
        let out2 = order_mods_xml(&out, &swapped);
        assert_eq!(load_order(&out2), ["old", "new", "gameconfig"]);
        assert_eq!(out2.matches("<Mod folder=").count(), 3);
        // Nothing to order: unchanged.
        assert_eq!(order_mods_xml(SAMPLE, &[]), SAMPLE);
    }

    #[test]
    fn order_builds_a_new_file_and_keeps_crlf() {
        let out = order_mods_xml(EMPTY_MODS_XML, &[("a".into(), "A".into())]);
        assert_eq!(load_order(&out), ["a"]);
        assert!(!out.replace("\r\n", "").contains('\n'), "only CRLF");
        assert!(out.contains("<Mod folder=\"a\">"));
    }
}
