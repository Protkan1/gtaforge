//! Masks personal paths and the Windows user name in text that leaves the
//! machine (bug reports, copied logs).
//!
//! Matching is ASCII-case-insensitive (Windows paths are case-insensitive) and
//! treats `\` and `/` as the same separator. A match only counts when it is not
//! followed by another identifier character, so masking `C:\Users\JDoe` does not
//! touch `C:\Users\JDoeX`.

/// Ordered set of `needle → placeholder` rules.
#[derive(Debug, Clone, Default)]
pub struct PathMasker {
    rules: Vec<(String, String)>,
}

fn normalize(s: &str) -> String {
    s.replace('/', "\\").to_ascii_lowercase()
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

impl PathMasker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a rule. Empty or very short needles (< 2 chars) are ignored to avoid
    /// shredding unrelated text. Trailing separators are stripped.
    #[must_use]
    pub fn with_rule(mut self, needle: impl AsRef<str>, placeholder: impl Into<String>) -> Self {
        let needle = needle.as_ref().trim_end_matches(['\\', '/']);
        if needle.chars().count() >= 2 {
            self.rules.push((normalize(needle), placeholder.into()));
            // Longest needle first so that e.g. a game path inside the user
            // profile gets its specific placeholder.
            self.rules.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
        }
        self
    }

    /// Rules for the current Windows user: profile dirs and the user name.
    pub fn from_env() -> Self {
        let mut m = Self::new();
        for (var, ph) in [
            ("LOCALAPPDATA", "<LOCALAPPDATA>"),
            ("APPDATA", "<APPDATA>"),
            ("USERPROFILE", "<USER_HOME>"),
            ("USERNAME", "<USER>"),
        ] {
            if let Ok(v) = std::env::var(var) {
                m = m.with_rule(v, ph);
            }
        }
        m
    }

    /// Return `text` with every rule applied.
    pub fn mask(&self, text: &str) -> String {
        let mut out = text.to_owned();
        for (needle, placeholder) in &self.rules {
            out = replace_rule(&out, needle, placeholder);
        }
        out
    }
}

fn replace_rule(text: &str, needle: &str, placeholder: &str) -> String {
    // `normalize` keeps byte length identical ('/'→'\\' and ASCII lowercase are
    // both 1:1), so indices found in `hay` are valid in `text`.
    let hay = normalize(text);
    let hay_b = hay.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut from = 0;
    while let Some(pos) = hay[from..].find(needle) {
        let start = from + pos;
        let end = start + needle.len();
        let starts_clean =
            start == 0 || !is_ident_byte(hay_b[start - 1]) || !is_ident_byte(needle.as_bytes()[0]);
        let ends_clean = end == hay_b.len() || !is_ident_byte(hay_b[end]);
        if starts_clean && ends_clean && text.is_char_boundary(start) && text.is_char_boundary(end)
        {
            out.push_str(&text[last..start]);
            out.push_str(placeholder);
            last = end;
            from = end;
        } else {
            // Advance by one char, staying on a UTF-8 boundary.
            from = start + hay[start..].chars().next().map_or(1, char::len_utf8);
        }
        if from >= hay.len() {
            break;
        }
    }
    out.push_str(&text[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn masker() -> PathMasker {
        PathMasker::new()
            .with_rule(r"C:\Users\JDoe", "<USER_HOME>")
            .with_rule("JDoe", "<USER>")
            .with_rule(r"D:\Games\Grand Theft Auto V", "<GAME>")
    }

    #[test]
    fn masks_home_case_insensitively_and_with_forward_slashes() {
        let m = masker();
        assert_eq!(
            m.mask(r"open c:\users\jdoe\AppData\x.log"),
            r"open <USER_HOME>\AppData\x.log"
        );
        assert_eq!(
            m.mask("open C:/Users/JDoe/AppData"),
            "open <USER_HOME>/AppData"
        );
    }

    #[test]
    fn does_not_mask_longer_names() {
        let m = masker();
        assert_eq!(m.mask(r"C:\Users\JDoeX\file"), r"C:\Users\JDoeX\file");
        assert_eq!(m.mask("JDoeL code"), "JDoeL code");
    }

    #[test]
    fn masks_standalone_user_name() {
        let m = masker();
        assert_eq!(m.mask("user=JDoe;"), "user=<USER>;");
    }

    #[test]
    fn game_path_gets_specific_placeholder() {
        let m = masker();
        assert_eq!(
            m.mask(r"D:\Games\Grand Theft Auto V\mods\update\update.rpf"),
            r"<GAME>\mods\update\update.rpf"
        );
    }

    #[test]
    fn keeps_non_ascii_text_intact() {
        let m = PathMasker::new().with_rule(r"C:\Users\Kullanıcı", "<USER_HOME>");
        assert_eq!(
            m.mask(r"hata: C:\Users\Kullanıcı\x — ğüşiöç"),
            r"hata: <USER_HOME>\x — ğüşiöç"
        );
    }

    #[test]
    fn ignores_too_short_rules() {
        let m = PathMasker::new().with_rule("a", "<X>").with_rule("", "<Y>");
        assert_eq!(m.mask("a b c"), "a b c");
    }

    #[test]
    fn trailing_separator_in_rule_is_ignored() {
        let m = PathMasker::new().with_rule(r"C:\Users\JDoe\", "<USER_HOME>");
        assert_eq!(m.mask(r"C:\Users\JDoe\x"), r"<USER_HOME>\x");
    }
}
