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
//! - packs a mod reads from other DLC packs (`dlc_<other>:/` paths in its
//!   `content.xml`, A35, owner decision 2026-11-30): a pack the game lacks →
//!   "missing pack", a warning only (stays ticked), because the game's own
//!   pack names cannot be confirmed yet ([`with_pack_refs`]).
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
    /// Reads from a DLC pack the game does not seem to have (A35): a
    /// warning, never a blocker.
    MissingPack,
    /// A known issue that the compatibility patch fixes, and the patch is
    /// chosen or installed (A42).
    Patched,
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

/// What the owner's test found (M5d, 2026-12-12). Older entries have no
/// verdict: they are problems.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    /// Tested in game, works: label [`CompatLabel::Compatible`].
    Works,
    /// Works in part (`issue` says what does not): a known issue that stays
    /// ticked in the report.
    Partial,
    /// A plain heads-up before install: the mod is known not to work on some
    /// builds, but the owner chose not to untick it (M4.5b close: Liberty
    /// City V Remix on 3889).
    Warn,
    /// Does not work (or has the problem in `issue`): a known issue, unticked.
    #[default]
    Broken,
}

/// An owner-approved entry of `data/known-issues.json` (problems, and since
/// M5d also mods the owner tested and found working).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownIssue {
    pub sha256: String,
    /// Size of the file in bytes: only files of this size are hashed, so
    /// checking a batch stays cheap (M4 close).
    #[serde(default)]
    pub size: Option<u64>,
    pub name: String,
    /// The author forbids changing the mod's files: GTAForge never offers
    /// the compatibility patch for it (owner rule, 2026-12-02).
    #[serde(default)]
    pub no_patch: bool,
    /// The compatibility patch fixes this issue (owner test, A42): with the
    /// patch chosen or installed the label is [`CompatLabel::Patched`].
    #[serde(default)]
    pub patch_fixes: bool,
    /// What still differs with the fix (shown as a hint).
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub note_en: Option<String>,
    pub builds: BuildRange,
    #[serde(default)]
    pub verdict: Verdict,
    /// What the user reads, in Turkish; `issue_en` in English.
    pub issue: String,
    #[serde(default)]
    pub issue_en: Option<String>,
    pub source: String,
    /// The entry is about one add-on ped outfit of a mod, not the whole
    /// mod (A110): only that outfit is warned about and starts unticked.
    #[serde(default)]
    pub outfit: bool,
    /// The entry is about one OIV replace package of a mod with several
    /// packages (A113, Superman props): that package installs switched off.
    #[serde(default)]
    pub package: bool,
}

impl KnownIssue {
    /// The English text, or the Turkish one while there is none.
    #[must_use]
    pub fn english(&self) -> &str {
        self.issue_en.as_deref().unwrap_or(&self.issue)
    }

    fn note_hint(&self) -> Option<Note> {
        let note = self.note.as_deref()?;
        let en = self.note_en.as_deref().unwrap_or(note);
        Some(Note::new("known_issue_note", &[note, en]))
    }
}

/// The label a matched entry gives.
fn verdict_compat(hit: &KnownIssue, hints: Vec<Note>) -> Compat {
    let mut hints = hints;
    hints.extend(hit.note_hint());
    let (label, code, default_install) = match hit.verdict {
        Verdict::Works => (CompatLabel::Compatible, "tested_works", true),
        Verdict::Partial => (CompatLabel::KnownIssue, "tested_partial", true),
        Verdict::Warn => (CompatLabel::KnownIssue, "known_issue_warn", true),
        Verdict::Broken => (CompatLabel::KnownIssue, "known_issue", false),
    };
    Compat {
        label,
        reasons: vec![Note::new(code, &[&hit.issue, &hit.source, hit.english()])],
        hints,
        default_install,
    }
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
    parse_known_issues(KNOWN_ISSUES_JSON)
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.outfit && !i.package)
        .collect()
}

/// Entries about single replace packages of a mod (A113).
pub fn package_known_issues() -> Vec<KnownIssue> {
    parse_known_issues(KNOWN_ISSUES_JSON)
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i.package)
        .collect()
}

/// Replace packages of `analysis` (OIV packages read as replacements) with
/// a file a package entry names: (claim index, entry). Only files of a
/// listed size are hashed.
pub fn package_hits<'a>(
    tree: &crate::modtree::ModTree,
    analysis: &Analysis,
    issues: &'a [KnownIssue],
) -> Vec<(usize, &'a KnownIssue)> {
    let mut out = Vec::new();
    for (i, c) in analysis.claims.iter().enumerate() {
        if !matches!(&c.detail, PartDetail::Replace(d)
            if d.category == crate::handlers::replace::ReplaceCategory::Oiv)
        {
            continue;
        }
        let hit = c.files.iter().find_map(|rel| {
            let size = tree.files.iter().find(|f| &f.rel == rel)?.size;
            let candidates: Vec<&KnownIssue> =
                issues.iter().filter(|e| e.size == Some(size)).collect();
            if candidates.is_empty() {
                return None;
            }
            let sha = cached_sha256(&tree.path(rel))?;
            candidates
                .into_iter()
                .find(|e| e.sha256.eq_ignore_ascii_case(&sha))
        });
        if let Some(e) = hit {
            out.push((i, e));
        }
    }
    out
}

/// Entries about single add-on ped outfits (A110).
pub fn outfit_known_issues() -> Vec<KnownIssue> {
    parse_known_issues(KNOWN_ISSUES_JSON)
        .unwrap_or_default()
        .into_iter()
        .filter(|i| i.outfit)
        .collect()
}

/// Add-on ped outfits of `analysis` with a file an outfit entry names:
/// (claim index, model, entry). Only files of a listed size are hashed.
pub fn outfit_hits<'a>(
    tree: &crate::modtree::ModTree,
    analysis: &Analysis,
    issues: &'a [KnownIssue],
) -> Vec<(usize, String, &'a KnownIssue)> {
    let mut out = Vec::new();
    if issues.is_empty() {
        return out;
    }
    for (i, c) in analysis.claims.iter().enumerate() {
        let PartDetail::Map(d) = &c.detail else {
            continue;
        };
        let Some(model) = d.peds.first() else {
            continue;
        };
        let hit = c.files.iter().find_map(|rel| {
            let size = tree.files.iter().find(|f| &f.rel == rel)?.size;
            let candidates: Vec<&KnownIssue> =
                issues.iter().filter(|e| e.size == Some(size)).collect();
            if candidates.is_empty() {
                return None;
            }
            let sha = cached_sha256(&tree.path(rel))?;
            candidates.into_iter().find(|e| e.sha256 == sha)
        });
        if let Some(e) = hit {
            out.push((i, model.clone(), e));
        }
    }
    out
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
    HASHED_EXTS.iter().any(|e| l.ends_with(e))
}

/// Files a known issue can name (M4: map files too, so a map shipped as
/// loose files, an `.oiv` package or a ready pack is found by its map; M5d:
/// `.xml`, for whole data files such as `water.xml`, and `.ytd`, for texture
/// replacements such as the minimap; A138: `.ycd`). Only files of a listed size are
/// hashed, so this stays cheap.
const HASHED_EXTS: [&str; 10] = [
    ".rpf", ".asi", ".dll", ".oiv", ".ymap", ".ybn", ".ytyp", ".xml", ".ytd", ".ycd",
];

/// Map files inside a pack that a known issue can name.
const HASHED_INNER: [&str; 3] = [".ymap", ".ybn", ".ytyp"];

type HashKey = (std::path::PathBuf, u64, Option<std::time::SystemTime>);

/// sha256 of a file, remembered by path, size and modification time, so
/// re-checking installed mods (Garage, Doctor) does not hash big packs again.
pub fn cached_sha256(path: &Path) -> Option<String> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<std::collections::HashMap<HashKey, String>>> = OnceLock::new();
    let meta = std::fs::metadata(path).ok()?;
    let key = (path.to_path_buf(), meta.len(), meta.modified().ok());
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(h) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return Some(h);
    }
    let h = crate::hash::sha256_file(path).ok()?;
    if let Ok(mut c) = cache.lock() {
        c.insert(key, h.clone());
    }
    Some(h)
}

/// sha256 of the map files inside a pack (nested archives too), remembered
/// like [`cached_sha256`].
fn inner_hashes(path: &Path) -> Vec<String> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<std::collections::HashMap<HashKey, Vec<String>>>> =
        OnceLock::new();
    let Ok(meta) = std::fs::metadata(path) else {
        return Vec::new();
    };
    let key = (path.to_path_buf(), meta.len(), meta.modified().ok());
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(h) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return h;
    }
    let h = inner_hashes_uncached(path);
    if let Ok(mut c) = cache.lock() {
        c.insert(key, h.clone());
    }
    h
}

fn inner_hashes_uncached(path: &Path) -> Vec<String> {
    let Ok(f) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let Ok(mut a) = crate::rpf::Archive::open(f) else {
        return Vec::new();
    };
    let mut files = std::collections::BTreeMap::new();
    if crate::vehicle_pack::read_tree(&mut a, "", &mut files).is_err() {
        return Vec::new();
    }
    files
        .iter()
        .filter(|(k, _)| {
            let l = k.to_ascii_lowercase();
            HASHED_INNER.iter().any(|e| l.ends_with(e))
        })
        .map(|(_, v)| crate::hash::sha256_bytes(v))
        .collect()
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
            return verdict_compat(hit, hints);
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

/// A42: a known-issue label whose issue the compatibility patch fixes
/// becomes [`CompatLabel::Patched`] when the file it matched is patched;
/// `patched` are the sha256 of the originals of patched files (chosen in
/// the report, or installed). Otherwise `c` is unchanged.
pub fn with_compat_patch(
    mut c: Compat,
    issues: &[KnownIssue],
    build: Option<u32>,
    patched: &[String],
) -> Compat {
    let Some(build) = build else {
        return c;
    };
    if c.label != CompatLabel::KnownIssue {
        return c;
    }
    let hit = issues.iter().find(|i| {
        i.builds.contains(build)
            && c.reasons
                .iter()
                .any(|n| n.code == "known_issue" && n.args.first() == Some(&i.issue))
            && patched.iter().any(|h| h.eq_ignore_ascii_case(&i.sha256))
    });
    let Some(hit) = hit else {
        return c;
    };
    if !hit.patch_fixes {
        return c;
    }
    c.label = CompatLabel::Patched;
    c.default_install = true;
    c.reasons = vec![Note::new("compat_patched", &[&hit.issue, hit.english()])];
    c.hints.extend(hit.note_hint());
    c
}

/// Adds the pack-reference signal (A35) to `c`: every vehicle part's
/// `pack_refs` is looked up with `present`; a missing one turns an
/// "unknown" or "compatible" label into [`CompatLabel::MissingPack`] (still
/// ticked by default). Off while `data/compat.json` says so.
pub fn with_pack_refs(
    mut c: Compat,
    analysis: &Analysis,
    present: &dyn Fn(&str) -> bool,
) -> Compat {
    if !pack_references_enabled()
        || matches!(c.label, CompatLabel::NeedsNewer | CompatLabel::KnownIssue)
    {
        return c;
    }
    let mut refs: Vec<&str> = Vec::new();
    for claim in analysis.claims.iter().filter(|c| c.blocker.is_none()) {
        if let PartDetail::Vehicle(v) = &claim.detail {
            for r in &v.pack_refs {
                if !refs.contains(&r.as_str()) {
                    refs.push(r);
                }
            }
        }
    }
    let missing: Vec<&str> = refs.iter().copied().filter(|r| !present(r)).collect();
    if missing.is_empty() {
        if !refs.is_empty() {
            c.reasons
                .push(Note::new("pack_refs_present", &[&refs.join(", ")]));
        }
        return c;
    }
    c.label = CompatLabel::MissingPack;
    c.default_install = true;
    c.reasons.retain(|n| n.code != "nothing_checkable");
    for m in missing {
        c.reasons.push(Note::new("pack_missing", &[m]));
    }
    c
}

/// DLC pack names (lower case folder names) the game has: the game's own
/// `update/x64/dlcpacks`, and the same folders under `mods/` (A35). Packs
/// GTAForge merged are not listed: their device names were changed.
pub fn game_packs(root: &Path) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    for dir in [
        "update/x64/dlcpacks",
        "x64/dlcpacks",
        "mods/update/x64/dlcpacks",
        "mods/x64/dlcpacks",
    ] {
        let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
            continue;
        };
        for e in entries.flatten() {
            if e.path().is_dir() {
                out.insert(e.file_name().to_string_lossy().to_ascii_lowercase());
            }
        }
    }
    out
}

/// The known issue of this build that one of `hashes` matches, as a label
/// (used for installed mods without scripts: no analysis needed).
pub fn known_issue_for(
    issues: &[KnownIssue],
    build: u32,
    hashes: &dyn Fn(&Sizes) -> Vec<String>,
) -> Option<Compat> {
    let relevant: Vec<&KnownIssue> = issues.iter().filter(|i| i.builds.contains(build)).collect();
    if relevant.is_empty() {
        return None;
    }
    let mine = hashes(&sizes_of(relevant.iter().map(|i| i.size)));
    let hit = relevant
        .iter()
        .find(|i| mine.iter().any(|h| h.eq_ignore_ascii_case(&i.sha256)))?;
    Some(verdict_compat(hit, Vec::new()))
}

/// File sizes worth hashing; `None` = every size (an entry without size).
pub type Sizes = Option<std::collections::BTreeSet<u64>>;

/// The sizes of a list of entries; one entry without a size means all.
pub fn sizes_of(sizes: impl Iterator<Item = Option<u64>>) -> Sizes {
    let mut out = std::collections::BTreeSet::new();
    for s in sizes {
        out.insert(s?);
    }
    Some(out)
}

fn size_ok(sizes: &Sizes, n: u64) -> bool {
    sizes.as_ref().is_none_or(|s| s.contains(&n))
}

/// sha256 of the files of `tree` (and of map files inside its packs) a
/// known issue or a mod fact can name, only of the given sizes.
pub fn tree_hashes_sized(tree: &crate::modtree::ModTree, sizes: &Sizes) -> Vec<String> {
    if sizes
        .as_ref()
        .is_some_and(std::collections::BTreeSet::is_empty)
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    for f in tree.files.iter().filter(|f| hashed_file(&f.rel)) {
        let path = tree.path(&f.rel);
        if size_ok(sizes, f.size) {
            out.extend(cached_sha256(&path));
        }
        if f.rel.to_ascii_lowercase().ends_with(".rpf") {
            out.extend(inner_hashes_sized(&path, sizes));
        }
    }
    out
}

/// Map files inside a pack of the given sizes (only their entries are read).
fn inner_hashes_sized(path: &Path, sizes: &Sizes) -> Vec<String> {
    if sizes.is_none() {
        return inner_hashes(path);
    }
    let Ok(f) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let Ok(mut a) = crate::rpf::Archive::open(f) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    inner_walk(&mut a, sizes, &mut out, 0);
    out
}

fn inner_walk<R: std::io::Read + std::io::Seek>(
    a: &mut crate::rpf::Archive<R>,
    sizes: &Sizes,
    out: &mut Vec<String>,
    nesting: u32,
) {
    let items: Vec<_> = a
        .list()
        .into_iter()
        .map(|(id, e)| (id, e.name.to_ascii_lowercase(), e.kind))
        .collect();
    for (id, name, kind) in items {
        if name.ends_with(".rpf") && nesting < 4 {
            if let Ok(mut n) = a.open_nested(id) {
                inner_walk(&mut n, sizes, out, nesting + 1);
            }
            continue;
        }
        if HASHED_INNER.iter().any(|e| name.ends_with(e))
            && size_ok(sizes, kind.size())
            && let Ok(data) = a.read(id)
            && size_ok(sizes, data.len() as u64)
        {
            out.push(crate::hash::sha256_bytes(&data));
        }
    }
}

/// sha256 of the files of `tree` a known issue can name.
pub fn tree_hashes(tree: &crate::modtree::ModTree) -> Vec<String> {
    let mut out = Vec::new();
    for f in tree.files.iter().filter(|f| hashed_file(&f.rel)) {
        let path = tree.path(&f.rel);
        out.extend(cached_sha256(&path));
        // The content of a pack: a known map found in any packaging.
        if f.rel.to_ascii_lowercase().ends_with(".rpf") {
            out.extend(inner_hashes(&path));
        }
    }
    out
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
                compat_patch: Vec::new(),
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
                answered: None,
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
            size: None,
            name: "Some House".into(),
            no_patch: false,
            patch_fixes: false,
            verdict: Verdict::Broken,
            note: None,
            note_en: None,
            issue_en: None,
            builds: BuildRange {
                min: Some(3400),
                max: None,
                listed: Vec::new(),
            },
            issue: "crash on load".into(),
            source: "owner test".into(),
            outfit: false,
            package: false,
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
    fn a_patched_known_issue_is_labelled_as_working_with_the_patch() {
        let sha = "a".repeat(64);
        let mut fixed = issue(&sha);
        fixed.patch_fixes = true;
        fixed.note = Some("cashiers inside".into());
        let issues = vec![fixed.clone()];
        let mine = || vec![sha.clone()];
        let c = evaluate(&analysis(false), &[], Some(3889), &issues, &mine, &[]);
        assert_eq!(c.label, CompatLabel::KnownIssue);
        assert_eq!(c.hints[0].code, "known_issue_note");
        // Not patched: unchanged.
        let same = with_compat_patch(c.clone(), &issues, Some(3889), &[]);
        assert_eq!(same, c);
        let p = with_compat_patch(c.clone(), &issues, Some(3889), &[sha.to_uppercase()]);
        assert_eq!((p.label, p.default_install), (CompatLabel::Patched, true));
        assert_eq!(p.reasons[0].code, "compat_patched");
        assert!(
            p.hints
                .iter()
                .any(|n| n.args.first().is_some_and(|a| a == "cashiers inside"))
        );
        // An issue the patch does not fix keeps its warning.
        let mut other = fixed;
        other.patch_fixes = false;
        let o = [other];
        let c = evaluate(&analysis(false), &[], Some(3889), &o, &mine, &[]);
        assert_eq!(
            with_compat_patch(c, &o, Some(3889), std::slice::from_ref(&sha)).label,
            CompatLabel::KnownIssue
        );
    }

    #[test]
    fn tested_verdicts_give_their_labels() {
        let sha = "c".repeat(64);
        let mine = || vec![sha.clone()];
        let mut e = issue(&sha);
        e.verdict = Verdict::Works;
        let c = evaluate(&analysis(false), &[], Some(3889), &[e.clone()], &mine, &[]);
        assert_eq!(
            (c.label, c.default_install, c.reasons[0].code.as_str()),
            (CompatLabel::Compatible, true, "tested_works")
        );
        e.verdict = Verdict::Partial;
        let c = known_issue_for(&[e.clone()], 3889, &|_| vec![sha.clone()]).expect("hit");
        assert_eq!(
            (c.label, c.default_install, c.reasons[0].code.as_str()),
            (CompatLabel::KnownIssue, true, "tested_partial")
        );
        e.verdict = Verdict::Warn;
        let c = known_issue_for(&[e.clone()], 3889, &|_| vec![sha.clone()]).expect("hit");
        assert_eq!(
            (c.label, c.default_install, c.reasons[0].code.as_str()),
            (CompatLabel::KnownIssue, true, "known_issue_warn")
        );
        // The embedded list parses and holds the M5d entries.
        let list = known_issues();
        assert!(list.iter().any(|i| i.verdict == Verdict::Works));
        assert!(list.iter().any(|i| i.verdict == Verdict::Partial));
        assert!(hashed_file("Flood/water.xml"));
        assert!(hashed_file("Minimap/minimap_0_0.ytd"));
        // M6a: NVE, tested with its add-ons, keyed by its own `NVE.asi`.
        assert!(
            list.iter()
                .any(|i| i.verdict == Verdict::Works && i.name.contains("NVE.asi"))
        );
        assert!(hashed_file("NVE.asi"));
        // M6: GTA 5 Redux v1.21 tested on 3889, keyed by a timecycle file.
        assert!(
            list.iter()
                .any(|i| i.verdict == Verdict::Works && i.name.starts_with("GTA 5 Redux"))
        );
        assert!(hashed_file("update/update.rpf/w_extrasunny.xml"));
        // M4.5b close: Liberty City V Remix warns, never unticks.
        assert!(
            list.iter()
                .any(|i| i.verdict == Verdict::Warn && i.name.contains("LibertyCity3.asi"))
        );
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
        assert_eq!(
            hit.reasons[0].args,
            ["crash on load", "owner test", "crash on load"]
        );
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
    fn pack_refs_missing_is_a_ticked_warning() {
        let mut a = analysis(false);
        a.claims[0].detail =
            PartDetail::Vehicle(Box::new(crate::handlers::vehicle::VehicleDetail {
                source: crate::handlers::vehicle::VehicleSource::Loose { dir: String::new() },
                dlc_name: Some("mycar".into()),
                models: Vec::new(),
                handling_items: 0,
                modkit_ids: Vec::new(),
                siren_ids: Vec::new(),
                light_ids: Vec::new(),
                archives: 1,
                large_resources: Vec::new(),
                has_name_text: false,
                pack_refs: vec!["mpheist".into(), "mpbiker".into()],
                own_pack: false,
                keep_apart: Vec::new(),
                peds: Vec::new(),
                ped_label: None,
                weapons: Vec::new(),
            }));
        let base = evaluate(&a, &[], Some(3889), &[], &Vec::new, &[]);
        let c = with_pack_refs(base.clone(), &a, &|n| n == "mpheist");
        assert_eq!(
            (c.label, c.default_install),
            (CompatLabel::MissingPack, true)
        );
        assert_eq!(c.reasons.len(), 1);
        assert_eq!(c.reasons[0].code, "pack_missing");
        assert_eq!(c.reasons[0].args, vec!["mpbiker".to_string()]);
        let all = with_pack_refs(base, &a, &|_| true);
        assert_eq!(all.label, CompatLabel::Unknown);
        assert!(all.reasons.iter().any(|n| n.code == "pack_refs_present"));
    }

    #[test]
    fn other_pack_paths_name_the_pack_they_read_from() {
        use crate::handlers::vehicle::other_pack;
        let own = Some("dlc_mycar");
        assert_eq!(
            other_pack("dlc_mpHeist:/x64/a.rpf", own).as_deref(),
            Some("mpheist")
        );
        assert_eq!(other_pack("DLC_MYCAR:/data/vehicles.meta", own), None);
        assert_eq!(other_pack("dlc_mycarCRC:/data/peds.meta", own), None);
        assert_eq!(other_pack("platform:/data/x.meta", own), None);
        assert_eq!(other_pack("update:/x64/y.rpf", own), None);
        assert_eq!(other_pack("no device", own), None);
    }

    #[test]
    fn game_packs_are_folder_names() {
        let t = tempfile::tempdir().expect("tmp");
        std::fs::create_dir_all(t.path().join("update/x64/dlcpacks/MPHeist")).expect("d");
        std::fs::create_dir_all(t.path().join("mods/update/x64/dlcpacks/mpbiker")).expect("d");
        std::fs::write(t.path().join("update/x64/dlcpacks/file.txt"), b"x").expect("f");
        let p = game_packs(t.path());
        assert_eq!(
            p.into_iter().collect::<Vec<_>>(),
            vec!["mpbiker", "mpheist"]
        );
    }

    #[test]
    fn embedded_data_is_valid_and_pack_references_are_on() {
        let all = parse_known_issues(KNOWN_ISSUES_JSON).expect("list");
        for e in &all {
            // Every warning exists in both languages; the app adds the stop.
            let texts = [Some(&e.issue), e.issue_en.as_ref()];
            assert!(
                e.verdict == Verdict::Works || texts[1].is_some(),
                "{}",
                e.name
            );
            assert_eq!(e.note.is_some(), e.note_en.is_some(), "{}", e.name);
            for t in texts.into_iter().flatten() {
                assert!(!t.ends_with('.') && !t.contains("nightly"), "{t}");
            }
        }
        assert!(pack_references_enabled(), "A35 approved by the owner");
        let bad = r#"{"entries":[{"sha256":"x","name":"n","builds":{},"issue":"i","source":"s"}]}"#;
        assert!(parse_known_issues(bad).is_err());
    }
}
