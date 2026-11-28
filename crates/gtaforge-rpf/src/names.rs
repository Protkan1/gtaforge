//! Entry-name rules shared by the reader and the builder.

use crate::error::{Error, Result};

/// Longest entry name we read or write, in bytes. Not documented for RPF7;
/// it is our own bound [A17].
pub const MAX_NAME_LEN: usize = 1024;

/// Rules every non-root entry name must follow, in archives we read and in
/// archives we build: non-empty, not `.`/`..`, no path separators, no NUL,
/// at most [`MAX_NAME_LEN`] bytes.
pub fn validate(name: &str) -> Result<()> {
    let bad = |why: &str| Err(Error::InvalidName(format!("{name:?}: {why}")));
    if name.is_empty() {
        return bad("empty");
    }
    if name.len() > MAX_NAME_LEN {
        return bad("too long");
    }
    if name == "." || name == ".." {
        return bad("dot name");
    }
    if name.contains(['/', '\\', '\0']) {
        return bad("contains a separator or NUL");
    }
    Ok(())
}

/// Stricter rules for names that become files on disk during extraction.
pub fn validate_for_windows(name: &str) -> Result<()> {
    validate(name)?;
    let bad = |why: &str| Err(Error::InvalidName(format!("{name:?}: {why}")));
    if name
        .chars()
        .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return bad("character not allowed in Windows file names");
    }
    if name.ends_with(['.', ' ']) {
        return bad("ends with a dot or space");
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        return bad("reserved Windows device name");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal_and_separators() {
        for n in ["", ".", "..", "a/b", "a\\b", "a\0b"] {
            assert!(validate(n).is_err(), "{n:?}");
        }
        assert!(validate(&"x".repeat(MAX_NAME_LEN + 1)).is_err());
        assert!(validate("vehicles.meta").is_ok());
    }

    #[test]
    fn windows_rules() {
        for n in ["con", "COM1.txt", "a:b", "x.", "y ", "q?"] {
            assert!(validate_for_windows(n).is_err(), "{n:?}");
        }
        for n in ["dlc.rpf", "content.xml", "console.meta", "com.txt"] {
            assert!(validate_for_windows(n).is_ok(), "{n:?}");
        }
    }
}
