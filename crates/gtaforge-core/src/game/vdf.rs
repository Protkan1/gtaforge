//! Minimal parser for Valve's text KeyValues format (VDF). Used for
//! `libraryfolders.vdf` and `appmanifest_*.acf`.
//!
//! Supported: quoted and bare tokens, nested `{}` blocks, `\\` `\"` `\n` `\t`
//! escapes, and `//` comments. The input is untrusted, so the parser never
//! panics and limits nesting depth.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Value(String),
    Block(Vec<(String, Node)>),
}

impl Node {
    /// Case-insensitive child lookup (the first match wins).
    pub fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Block(items) => items
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Node::Value(_) => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Node::Value(s) => Some(s),
            Node::Block(_) => None,
        }
    }

    pub fn entries(&self) -> &[(String, Node)] {
        match self {
            Node::Block(items) => items,
            Node::Value(_) => &[],
        }
    }
}

const MAX_DEPTH: usize = 32;

#[derive(Debug, PartialEq)]
enum Tok {
    Str(String),
    Open,
    Close,
}

fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let mut chars = src.chars().peekable();
    while let Some(&c) = chars.peek() {
        match c {
            c if c.is_whitespace() => {
                chars.next();
            }
            '{' => {
                chars.next();
                out.push(Tok::Open);
            }
            '}' => {
                chars.next();
                out.push(Tok::Close);
            }
            '/' => {
                chars.next();
                if chars.peek() == Some(&'/') {
                    for c in chars.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                } else {
                    return Err("unexpected '/'".into());
                }
            }
            '"' => {
                chars.next();
                let mut s = String::new();
                loop {
                    match chars.next() {
                        None => return Err("unterminated string".into()),
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(other) => s.push(other),
                            None => return Err("unterminated escape".into()),
                        },
                        Some(other) => s.push(other),
                    }
                }
                out.push(Tok::Str(s));
            }
            _ => {
                let mut s = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                        break;
                    }
                    s.push(c);
                    chars.next();
                }
                out.push(Tok::Str(s));
            }
        }
    }
    Ok(out)
}

/// Parse a whole document into a root block.
pub fn parse(src: &str) -> Result<Node, String> {
    let toks = tokenize(src.trim_start_matches('\u{feff}'))?;
    let mut pos = 0;
    let items = parse_items(&toks, &mut pos, 0)?;
    if pos != toks.len() {
        return Err("unexpected '}'".into());
    }
    Ok(Node::Block(items))
}

fn parse_items(toks: &[Tok], pos: &mut usize, depth: usize) -> Result<Vec<(String, Node)>, String> {
    if depth > MAX_DEPTH {
        return Err("nesting too deep".into());
    }
    let mut items = Vec::new();
    while *pos < toks.len() {
        match &toks[*pos] {
            Tok::Close => break,
            Tok::Open => return Err("block without a key".into()),
            Tok::Str(key) => {
                *pos += 1;
                match toks.get(*pos) {
                    Some(Tok::Str(v)) => {
                        items.push((key.clone(), Node::Value(v.clone())));
                        *pos += 1;
                    }
                    Some(Tok::Open) => {
                        *pos += 1;
                        let child = parse_items(toks, pos, depth + 1)?;
                        if toks.get(*pos) != Some(&Tok::Close) {
                            return Err("unclosed block".into());
                        }
                        *pos += 1;
                        items.push((key.clone(), Node::Block(child)));
                    }
                    Some(Tok::Close) | None => return Err(format!("key {key:?} has no value")),
                }
            }
        }
    }
    Ok(items)
}

/// Steam library paths from `libraryfolders.vdf`. Handles both the current
/// format (`"0" { "path" "..." }`) and the old one (`"1" "D:\\Lib"`).
pub fn library_paths(doc: &Node) -> Vec<String> {
    let Some(root) = doc.get("libraryfolders") else {
        return Vec::new();
    };
    let mut seen = BTreeMap::new();
    for (key, node) in root.entries() {
        if !key.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let path = match node {
            Node::Value(p) => Some(p.as_str()),
            Node::Block(_) => node.get("path").and_then(Node::as_str),
        };
        if let Some(p) = path {
            seen.entry(p.to_ascii_lowercase())
                .or_insert_with(|| p.to_owned());
        }
    }
    seen.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW_FORMAT: &str = r#"
"libraryfolders"
{
    "0"
    {
        "path"      "C:\\Program Files (x86)\\Steam"
        "label"     ""
        "apps" { "228980" "1" }
    }
    "1"
    {
        "path"      "F:\\GamesLib"
        "apps" { "271590" "100000" }
    }
}
"#;

    #[test]
    fn parses_new_library_format() {
        let doc = parse(NEW_FORMAT).expect("parse");
        let mut libs = library_paths(&doc);
        libs.sort();
        assert_eq!(
            libs,
            vec![r"C:\Program Files (x86)\Steam", r"F:\GamesLib"]
        );
    }

    #[test]
    fn parses_old_library_format() {
        let doc = parse(
            r#""LibraryFolders" { "TimeNextStatsReport" "123" "ContentStatsID" "-1" "1" "E:\\Games\\Steam" }"#,
        )
        .expect("parse");
        assert_eq!(library_paths(&doc), vec![r"E:\Games\Steam"]);
    }

    #[test]
    fn parses_appmanifest() {
        let doc = parse(
            "\"AppState\"\n{\n\t\"appid\"\t\t\"271590\"\n\t\"installdir\"\t\t\"Grand Theft Auto V\"\n}\n",
        )
        .expect("parse");
        let state = doc.get("appstate").expect("AppState");
        assert_eq!(
            state.get("installdir").and_then(Node::as_str),
            Some("Grand Theft Auto V")
        );
    }

    #[test]
    fn comments_and_bom_are_ignored() {
        let doc = parse("\u{feff}// hello\n\"a\" \"b\" // tail\n").expect("parse");
        assert_eq!(doc.get("a").and_then(Node::as_str), Some("b"));
    }

    #[test]
    fn malformed_input_is_an_error() {
        for bad in [
            "\"a\" {",
            "\"a\"",
            "}",
            "\"a\" { \"b\" }",
            "\"unterminated",
            "{ }",
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn deep_nesting_is_rejected() {
        let src = "\"k\" {".repeat(100) + &"}".repeat(100);
        assert!(parse(&src).is_err());
    }
}
