//! Game build ↔ mod compatibility (M3.5, `docs/compatibility.md`).
//!
//! One label per mod, from the signals that can be checked:
//! - script runtimes (M3 `script_needs`): a script that needs more than any
//!   known ScriptHookVDotNet release → "needs newer"; runtimes present and
//!   fitting → "compatible"; missing or fixable runtimes → "unknown" (the
//!   needs box says what to install);
//! - known issues (`data/known-issues.json`, owner-approved entries only,
//!   matched by a file's sha256, never by name) → "known issue";
//! - readme hints (build numbers, Legacy / Enhanced) → information only,
//!   never change the label (owner answer 4);
//! - packs a mod reads from other DLC packs → off until the owner confirms
//!   the format facts (A35, `data/compat.json`).
//!
//! A "needs newer" or "known issue" mod starts unticked in the report.

use std::path::Path;

use crate::engine::{Analysis, Note, PartDetail};
use crate::script_needs::{NeedState, ScriptNeed};

const KNOWN_ISSUES_JSON: &str = include_str!("../../../data/known-issues.json");
const COMPAT_JSON: &str = include_str!("../../../data/compat.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompatLabel {
    Compatible,
    Unknown,
    NeedsNewer,
    KnownIssue,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compat {
    pub label: CompatLabel,
    /// Why (translated by the UI: `compat.reason.<code>`).
    pub reasons: Vec<Note>,
    /// Readme hints: information only (`compat.hint.<code>`).
    pub hints: Vec<Note>,
    /// Ticked in the report by default.
    pub default_install: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildRange {
    #[serde(default)]
    pub min: Option<u32>,
    #[serde(default)]
    pub max: Option<u32>,
    #[serde(default)]
    pub listed: Vec<u32>,
}

impl BuildRange {
    pub fn contains(&self, build: u32) -> bool {
        self.listed.contains(&build)
            || ((self.min.is_some() || self.max.is_some())
                && self.min.is_none_or(|m| build >= m)
                && self.max.is_none_or(|m| build <= m))
    }
}

/// An owner-approved entry of `data/known-issues.json`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownIssue {
    pub sha256: String,
    pub name: String,
    pub builds: BuildRange,
    pub issue: String,
    pub source: String,
}

#[derive(serde::Deserialize)]
struct IssuesFile {
    entries: Vec<KnownIssue>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct CompatFile {
    pack_references: bool,
}

/// The embedded known-issues list (checked by a test).
pub fn known_issues() -> Vec<KnownIssue> {
    parse_known_issues(KNOWN_ISSUES_JSON).unwrap_or_default()
}

pub fn parse_known_issues(json: &str) -> Result<Vec<KnownIssue>, String> {
    let f: IssuesFile = serde_json::from_str(json).map_err(|e| e.to_string())?;
    for e in &f.entries {
        if !crate::hash::is_sha256(&e.sha256) {
            return Err(format!("{}: malformed sha256", e.name));
        }
        if e.issue.trim().is_empty() || e.source.trim().is_empty() {
            return Err(format!("{}: issue and source are required", e.name));
        }
    }
    Ok(f.entries)
}

/// The A35 switch (off until the owner confirms).
pub fn pack_references_enabled() -> bool {
    serde_json::from_str::<CompatFile>(COMPAT_JSON).is_ok_and(|c| c.pack_references)
}

/// Files whose hash can match a known issue: packs and code.
pub fn hashed_file(rel: &str) -> bool {
    let l = rel.to_ascii_lowercase();
    l.ends_with(".rpf") || l.ends_with(".asi") || l.ends_with(".dll")
}

/// Build numbers and editions the author mentions (information only).
pub fn readme_hints(text: &str) -> Vec<Note> {
    let mut builds: Vec<String> = Vec::new();
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // "1.0.3095", "b3095", "build 3095", "build3095"
        let rest = &lower[i..];
        let num_after = |skip: usize| -> Option<String> {
            let d: String = rest[skip..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            (d.len() == 4 && d.starts_with(['1', '2', '3', '4'])).then_some(d)
        };
        let word_start = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        let found = if rest.starts_with("1.0.") {
            num_after(4)
        } else if word_start && rest.starts_with("build") {
            let skip = 5 + rest[5..]
                .chars()
                .take_while(|c| *c == ' ' || *c == ':')
                .count();
            num_after(skip)
        } else if word_start && rest.starts_with('b') {
            num_after(1)
        } else {
            None
        };
        if let Some(b) = found
            && !builds.contains(&b)
        {
            builds.push(b);
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    let mut out: Vec<Note> = builds
        .iter()
        .map(|b| Note::new("readme_build", &[b]))
        .collect();
    let has = |w: &str| {
        lower
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|t| t == w)
    };
    if has("enhanced") {
        out.push(Note::new("readme_enhanced", &[]));
    }
    if has("legacy") {
        out.push(Note::new("readme_legacy", &[]));
    }
    out
}

/// The label of one analysed mod.
///
/// `needs` are the batch's script needs (`script_needs`), `hashes` gives the
/// sha256 of the mod's packs / code files (called only when there are known
/// issues), `readmes` the author's notes.
pub fn evaluate(
    analysis: &Analysis,
    needs: &[ScriptNeed],
    build: Option<u32>,
    issues: &[KnownIssue],
    hashes: &dyn Fn() -> Vec<String>,
    readmes: &[String],
) -> Compat {
    let hints: Vec<Note> =
        readmes
            .iter()
            .flat_map(|t| readme_hints(t))
            .fold(Vec::new(), |mut acc, n| {
                if !acc.contains(&n) {
                    acc.push(n);
                }
                acc
            });
    let mut reasons = Vec::new();
    let Some(build) = build else {
        reasons.push(Note::new("unknown_build", &[]));
        return Compat {
            label: CompatLabel::Unknown,
            reasons,
            hints,
            default_install: true,
        };
    };
    // Known issue for this build (hash match only).
    let relevant: Vec<&KnownIssue> = issues.iter().filter(|i| i.builds.contains(build)).collect();
    if !relevant.is_empty() {
        let mine = hashes();
        if let Some(hit) = relevant
            .iter()
            .find(|i| mine.iter().any(|h| h.eq_ignore_ascii_case(&i.sha256)))
        {
            reasons.push(Note::new("known_issue", &[&hit.issue, &hit.source]));
            return Compat {
                label: CompatLabel::KnownIssue,
                reasons,
                hints,
                default_install: false,
            };
        }
    }
    // Script runtimes.
    let scripts = analysis
        .claims
        .iter()
        .any(|c| matches!(c.detail, PartDetail::Script(_)) && c.blocker.is_none());
    if scripts {
        let mine: Vec<&ScriptNeed> = needs
            .iter()
            .filter(|n| n.mods.contains(&analysis.mod_name))
            .collect();
        if let Some(n) = mine.iter().find(|n| n.state == NeedState::NoKnownRelease) {
            reasons.push(Note::new(
                "needs_newer_runtime",
                &[&n.name, n.needed.as_deref().unwrap_or("")],
            ));
            return Compat {
                label: CompatLabel::NeedsNewer,
                reasons,
                hints,
                default_install: false,
            };
        }
        let open: Vec<&&ScriptNeed> = mine
            .iter()
            .filter(|n| !matches!(n.state, NeedState::Ok | NeedState::InBatch))
            .collect();
        if open.is_empty() {
            reasons.push(Note::new("runtimes_fit", &[&build.to_string()]));
            return Compat {
                label: CompatLabel::Compatible,
                reasons,
                hints,
                default_install: true,
            };
        }
        for n in open {
            reasons.push(Note::new("runtime_open", &[&n.name]));
        }
        return Compat {
            label: CompatLabel::Unknown,
            reasons,
            hints,
            default_install: true,
        };
    }
    reasons.push(Note::new("nothing_checkable", &[]));
    Compat {
        label: CompatLabel::Unknown,
        reasons,
        hints,
        default_install: true,
    }
}

/// sha256 of the files of `tree` a known issue can name.
pub fn tree_hashes(tree: &crate::modtree::ModTree) -> Vec<String> {
    tree.files
        .iter()
        .filter(|f| hashed_file(&f.rel))
        .filter_map(|f| crate::hash::sha256_file(&tree.path(&f.rel)).ok())
        .collect()
}

/// sha256 of game-relative files that exist (installed mods).
pub fn file_hashes(root: &Path, rels: &[String]) -> Vec<String> {
    rels.iter()
        .filter(|r| hashed_file(r))
        .filter_map(|r| crate::hash::sha256_file(&root.join(r)).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script_needs::NeedAction;

    fn analysis(script: bool) -> Analysis {
        let detail = if script {
            PartDetail::Script(Box::new(crate::handlers::script::ScriptDetail {
                runtime: crate::handlers::script::ScriptRuntime::Shvdn3,
                shvdn_version: Some("3.7.0.166".into()),
                assembly: None,
                libraries: Vec::new(),
                imports: Vec::new(),
                files: Vec::new(),
                data_folders: Vec::new(),
            }))
        } else {
            PartDetail::None
        };
        Analysis {
            mod_id: "id".into(),
            mod_name: "Menu".into(),
            claims: vec![crate::engine::Claim {
                handler: "x".into(),
                kind: crate::engine::PartKind::ScriptDotNet,
                title: "Menu.dll".into(),
                files: Vec::new(),
                ignored: Vec::new(),
                score: 95,
                evidence: Vec::new(),
                warnings: Vec::new(),
                infos: Vec::new(),
                needs: Vec::new(),
                question: None,
                blocker: None,
                detail,
            }],
            overlaps: Vec::new(),
            unclaimed: Vec::new(),
            readmes: Vec::new(),
            extras: Vec::new(),
            infos: Vec::new(),
        }
    }

    fn need(state: NeedState) -> ScriptNeed {
        ScriptNeed {
            id: "shvdn".into(),
            name: "ScriptHookVDotNet".into(),
            state,
            needed: Some("3.7.0.166".into()),
            present: None,
            mods: vec!["Menu".into()],
            action: NeedAction::None,
        }
    }

    fn issue(sha: &str) -> KnownIssue {
        KnownIssue {
            sha256: sha.into(),
            name: "Some House".into(),
            builds: BuildRange {
                min: Some(3400),
                max: None,
                listed: Vec::new(),
            },
            issue: "crash on load".into(),
            source: "owner test".into(),
        }
    }

    #[test]
    fn labels_follow_the_signals() {
        let none = || Vec::new();
        let ok = evaluate(
            &analysis(true),
            &[need(NeedState::Ok)],
            Some(3889),
            &[],
            &none,
            &[],
        );
        assert_eq!(
            (ok.label, ok.default_install),
            (CompatLabel::Compatible, true)
        );
        let open = evaluate(
            &analysis(true),
            &[need(NeedState::Missing)],
            Some(3889),
            &[],
            &none,
            &[],
        );
        assert_eq!(open.label, CompatLabel::Unknown);
        let newer = evaluate(
            &analysis(true),
            &[need(NeedState::NoKnownRelease)],
            Some(3889),
            &[],
            &none,
            &[],
        );
        assert_eq!(
            (newer.label, newer.default_install),
            (CompatLabel::NeedsNewer, false)
        );
        let car = evaluate(&analysis(false), &[], Some(3889), &[], &none, &[]);
        assert_eq!(
            (car.label, car.reasons[0].code.as_str()),
            (CompatLabel::Unknown, "nothing_checkable")
        );
        let unknown = evaluate(
            &analysis(true),
            &[need(NeedState::Ok)],
            None,
            &[],
            &none,
            &[],
        );
        assert_eq!(unknown.label, CompatLabel::Unknown);
    }

    #[test]
    fn known_issues_match_by_hash_and_build_only() {
        let sha = "a".repeat(64);
        let issues = vec![issue(&sha)];
        let mine = || vec![sha.clone()];
        let other = || vec!["b".repeat(64)];
        let hit = evaluate(&analysis(false), &[], Some(3889), &issues, &mine, &[]);
        assert_eq!(
            (hit.label, hit.default_install),
            (CompatLabel::KnownIssue, false)
        );
        assert_eq!(hit.reasons[0].args, ["crash on load", "owner test"]);
        assert_eq!(
            evaluate(&analysis(false), &[], Some(3889), &issues, &other, &[]).label,
            CompatLabel::Unknown,
            "same name, other file: no match"
        );
        assert_eq!(
            evaluate(&analysis(false), &[], Some(3095), &issues, &mine, &[]).label,
            CompatLabel::Unknown,
            "build outside the range"
        );
        // Hashes are only computed when an issue could apply.
        let called = std::cell::Cell::new(false);
        let spy = || {
            called.set(true);
            Vec::new()
        };
        evaluate(&analysis(false), &[], Some(3889), &[], &spy, &[]);
        assert!(!called.get());
    }

    #[test]
    fn readme_hints_never_change_the_label() {
        let text = "Works on build 3095 and 1.0.3258.0 (b3407). Legacy only, not Enhanced. Version 2.0, 1080p.".to_string();
        let r = evaluate(
            &analysis(true),
            &[need(NeedState::Ok)],
            Some(3889),
            &[],
            &|| Vec::new(),
            &[text],
        );
        assert_eq!(r.label, CompatLabel::Compatible);
        let codes: Vec<String> = r
            .hints
            .iter()
            .map(|n| format!("{}{:?}", n.code, n.args))
            .collect();
        assert_eq!(
            codes,
            [
                "readme_build[\"3095\"]",
                "readme_build[\"3258\"]",
                "readme_build[\"3407\"]",
                "readme_enhanced[]",
                "readme_legacy[]"
            ]
        );
    }

    #[test]
    fn embedded_data_is_valid_and_pack_references_are_off() {
        assert!(parse_known_issues(KNOWN_ISSUES_JSON).is_ok());
        assert!(!pack_references_enabled(), "A35 waits for the owner");
        let bad = r#"{"entries":[{"sha256":"x","name":"n","builds":{},"issue":"i","source":"s"}]}"#;
        assert!(parse_known_issues(bad).is_err());
    }
}
