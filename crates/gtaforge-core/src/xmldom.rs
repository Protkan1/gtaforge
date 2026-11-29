//! A small, bounded XML element tree for `.meta` / `.xml` mod files.
//!
//! Mod XML is untrusted and often sloppy, so parsing is lenient where it is
//! safe (BOM, comments, stray whitespace) and bounded everywhere (input
//! size, depth, element count). Errors are returned, never panics; handlers
//! turn them into "broken XML" warnings (spec §3.3).

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

pub const MAX_INPUT: usize = 32 << 20;
pub const MAX_DEPTH: usize = 64;
pub const MAX_ELEMENTS: usize = 2_000_000;

/// One element: name, attributes, direct text and children.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<Element>,
}

impl Element {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// First child with this name (ASCII case-insensitive, as Rockstar's
    /// own files are not consistent about case).
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
    }

    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children
            .iter()
            .filter(move |c| c.name.eq_ignore_ascii_case(name))
    }

    /// Follows a `/`-separated path of child names.
    pub fn path(&self, path: &str) -> Option<&Element> {
        path.split('/').try_fold(self, |e, p| e.child(p))
    }

    /// Text of the child at `path`, trimmed; `None` if missing or empty.
    pub fn text_at(&self, path: &str) -> Option<&str> {
        self.path(path)
            .map(|e| e.text.trim())
            .filter(|t| !t.is_empty())
    }
}

/// Parses a document and returns its root element.
pub fn parse(input: &str) -> Result<Element, String> {
    if input.len() > MAX_INPUT {
        return Err(format!("larger than {MAX_INPUT} bytes"));
    }
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut reader = Reader::from_str(input);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;
    let mut count = 0usize;
    loop {
        let ev = reader
            .read_event()
            .map_err(|e| format!("at byte {}: {e}", reader.buffer_position()))?;
        match ev {
            Event::Start(s) => {
                count += 1;
                if count > MAX_ELEMENTS || stack.len() >= MAX_DEPTH {
                    return Err("too many or too deeply nested elements".into());
                }
                stack.push(element(&s)?);
            }
            Event::Empty(s) => {
                count += 1;
                if count > MAX_ELEMENTS {
                    return Err("too many elements".into());
                }
                let e = element(&s)?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(e),
                    None if root.is_none() => root = Some(e),
                    None => return Err("more than one root element".into()),
                }
            }
            Event::End(_) => {
                let done = stack.pop().ok_or("unexpected closing tag")?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(done),
                    None if root.is_none() => root = Some(done),
                    None => return Err("more than one root element".into()),
                }
            }
            Event::Text(t) => {
                if let Some(e) = stack.last_mut() {
                    e.text.push_str(&t);
                }
            }
            Event::CData(t) => {
                if let Some(e) = stack.last_mut() {
                    e.text.push_str(&t);
                }
            }
            Event::GeneralRef(r) => {
                if let Some(e) = stack.last_mut() {
                    let name: &str = &r;
                    e.text.push_str(match name {
                        "amp" => "&",
                        "lt" => "<",
                        "gt" => ">",
                        "quot" => "\"",
                        "apos" => "'",
                        _ => "",
                    });
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err(format!(
            "<{}> is not closed",
            stack.last().map_or("", |e| e.name.as_str())
        ));
    }
    root.ok_or_else(|| "no root element".to_string())
}

fn element(s: &BytesStart<'_>) -> Result<Element, String> {
    let name = s.name().as_ref().to_string();
    let mut attrs = Vec::new();
    for a in s.attributes() {
        let a = a.map_err(|e| format!("<{name}>: {e}"))?;
        let key = a.key.as_ref().to_string();
        let value = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map(|v| v.into_owned())
            .unwrap_or_else(|_| a.value.to_string());
        attrs.push((key, value));
    }
    Ok(Element {
        name,
        attrs,
        ..Element::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_meta_like_document() {
        let doc = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- c -->\n<CVehicleModelInfo__InitDataList>\n  <InitDatas>\n    <Item>\n      <modelName>car1</modelName>\n      <txdName>car1</txdName>\n      <flags>A &amp; B</flags>\n    </Item>\n    <Item><modelName>car2</modelName></Item>\n  </InitDatas>\n  <order value=\"9\" />\n</CVehicleModelInfo__InitDataList>";
        let root = parse(doc).expect("parse");
        assert_eq!(root.name, "CVehicleModelInfo__InitDataList");
        let items: Vec<_> = root
            .path("InitDatas")
            .expect("datas")
            .children_named("Item")
            .collect();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].text_at("modelName"), Some("car1"));
        assert_eq!(items[0].text_at("flags"), Some("A & B"));
        assert_eq!(root.child("ORDER").and_then(|e| e.attr("value")), Some("9"));
        assert_eq!(items[1].text_at("txdName"), None);
    }

    #[test]
    fn broken_documents_are_errors() {
        for bad in ["", "plain text", "<a><b></a>", "<a>", "<a/><b/>", "</a>"] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
        let deep = "<a>".repeat(MAX_DEPTH + 1);
        assert!(parse(&deep).is_err());
    }
}
