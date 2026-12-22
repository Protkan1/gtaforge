//! When GTAForge offers the compatibility patch of legacy SHVDN v2 scripts
//! and what the user chose (A42, `docs/plans/compat-patch.md`). The byte
//! rewrite itself is [`crate::dotnet_patch`].
//!
//! Offered for a .NET script DLL (not a shared library) when:
//! - it references the legacy name `ScriptHookVDotNet` with major ≤ 2;
//! - the game has the SHVDN 3.7 nightly layout: `ScriptHookVDotNet.dll` is
//!   the v3 core (a .NET assembly with major ≥ 3) and
//!   `ScriptHookVDotNet2.dll` is next to it;
//! - no owner data entry says the author forbids changes (`noPatch`);
//! - [`crate::dotnet_patch::check`] accepts the file (signed, mixed-mode
//!   and other refused files only get an info note).
//!
//! The answer is stored per mod (`compat_patch:<target>` = `yes` / `no`);
//! no answer means no, except for files whose patched copy passed an owner
//! game test ([`verified`], owner 2026-12-22). It is not a blocking
//! question: the part installs either way.

use std::path::Path;

use crate::engine::Note;
use crate::modtree::ModTree;

/// Answer key prefix.
pub const KEY: &str = "compat_patch:";
pub const YES: &str = "yes";
pub const NO: &str = "no";

/// `AppliedChange::kind` of an installed patched file.
pub const CHANGE: &str = "compat_patch";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PatchState {
    /// Offered, not chosen (the default): the original is installed.
    Off,
    /// Chosen: the patched copy is installed.
    On,
    /// The file cannot be patched safely (`refusal` says why).
    Refused,
    /// The author forbids changes (owner data, `noPatch`).
    Forbidden,
}

/// One script DLL the patch is about.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatPatch {
    /// The file in the mod.
    pub rel: String,
    /// Game-relative target.
    pub target: String,
    /// sha256 of the original (the store copy).
    pub sha256: String,
    /// The legacy reference's version and the one it gets.
    pub from_version: String,
    pub to_version: String,
    pub state: PatchState,
    /// [`crate::dotnet_patch::Refusal::code`] when refused.
    #[serde(default)]
    pub refusal: Option<String>,
    /// A145: moved ScriptHookVDotNet methods the copy is pointed at
    /// (`NativeMemory.FindPattern → MemScanner.FindPatternNaive`); empty
    /// for the legacy-name patch.
    #[serde(default)]
    pub methods: Vec<String>,
}

impl CompatPatch {
    /// The answer key of this file.
    pub fn key(&self) -> String {
        answer_key(&self.target)
    }
}

pub fn answer_key(target: &str) -> String {
    format!("{KEY}{}", target.to_ascii_lowercase())
}

fn ver(v: [u16; 4]) -> String {
    format!("{}.{}.{}.{}", v[0], v[1], v[2], v[3])
}

/// The SHVDN 3.7 nightly layout in `game_root` (the case the patch is for).
pub fn nightly_layout(game_root: &Path) -> bool {
    if !game_root.join("ScriptHookVDotNet2.dll").is_file() {
        return false;
    }
    crate::pe_facts::read(&game_root.join("ScriptHookVDotNet.dll"))
        .ok()
        .and_then(|f| f.dotnet)
        .and_then(|d| d.assembly)
        .is_some_and(|a| a.version[0] >= 3)
}

/// Whether owner data forbids changing the file with this hash.
pub fn forbidden(sha256: &str) -> bool {
    crate::compat::known_issues()
        .iter()
        .any(|i| i.no_patch && i.sha256.eq_ignore_ascii_case(sha256))
        || crate::mod_facts::facts()
            .iter()
            .any(|e| e.no_patch && e.sha256.eq_ignore_ascii_case(sha256))
}

/// Whether the patched copy of the file with this hash worked in an owner
/// game test (`patchFixes` in the known-issues data).
pub fn verified(sha256: &str) -> bool {
    crate::compat::known_issues()
        .iter()
        .any(|i| i.patch_fixes && !i.no_patch && i.sha256.eq_ignore_ascii_case(sha256))
}

/// The patch state of one script DLL of `tree`, `None` when it has no
/// legacy reference (or cannot be read). `forbid` is [`forbidden`] and
/// `verified` is [`verified`] (parameters for tests).
pub fn offer(
    tree: &ModTree,
    rel: &str,
    target: &str,
    answers: &std::collections::BTreeMap<String, String>,
    forbid: &dyn Fn(&str) -> bool,
    verified: &dyn Fn(&str) -> bool,
    moves: &[crate::member_patch::Move],
) -> Option<CompatPatch> {
    let data = std::fs::read(tree.path(rel)).ok()?;
    let facts = crate::pe_facts::parse(&data).ok()?;
    let legacy = crate::dotnet_patch::legacy_reference(&facts);
    let moved = crate::member_patch::needed(&data, moves);
    if legacy.is_none() && moved.is_empty() {
        return None;
    }
    let (from, to) = match legacy {
        Some(from) => (
            ver(from),
            ver(if from < [2, 9, 0, 0] {
                crate::dotnet_patch::V2_FALLBACK
            } else {
                from
            }),
        ),
        None => (String::new(), String::new()),
    };
    let sha256 = crate::hash::sha256_bytes(&data);
    let mut p = CompatPatch {
        rel: rel.to_string(),
        target: target.to_string(),
        from_version: from,
        to_version: to,
        state: PatchState::Off,
        refusal: None,
        sha256,
        methods: moved
            .iter()
            .map(|m| {
                format!(
                    "{}.{} → {}.{}",
                    m.class, m.method, m.new_class, m.new_method
                )
            })
            .collect(),
    };
    if forbid(&p.sha256) {
        p.state = PatchState::Forbidden;
    } else if let Err(r) = make(&data, moves) {
        p.state = PatchState::Refused;
        p.refusal = Some(r.code().to_string());
    } else if match answers.get(&p.key()).map(String::as_str) {
        Some(a) => a == YES,
        // No answer: yes only for a file whose patched copy passed an owner
        // game test (owner, 2026-12-22).
        None => verified(&p.sha256),
    } {
        p.state = PatchState::On;
    }
    Some(p)
}

/// The patched copy: the legacy name renamed when there is one, then the
/// moved methods pointed at their new place when the script calls any.
pub fn make(
    data: &[u8],
    moves: &[crate::member_patch::Move],
) -> Result<Vec<u8>, crate::dotnet_patch::Refusal> {
    let facts = crate::pe_facts::parse(data)
        .map_err(|e| crate::dotnet_patch::Refusal::Damaged(e.to_string()))?;
    let mut out = if crate::dotnet_patch::legacy_reference(&facts).is_some() {
        crate::dotnet_patch::patch(data)?
    } else {
        data.to_vec()
    };
    if !crate::member_patch::needed(&out, moves).is_empty() {
        out = crate::member_patch::patch(&out, moves)?;
    }
    if out == data {
        return Err(crate::dotnet_patch::Refusal::NothingToDo);
    }
    Ok(out)
}

/// The moved methods the game's ScriptHookVDotNet needs patched (A145):
/// all known moves when its core has the new places, else none.
pub fn moves_for(game_root: &Path) -> Vec<crate::member_patch::Move> {
    match std::fs::read(game_root.join("ScriptHookVDotNet.dll")) {
        Ok(core) if crate::member_patch::game_has_moves(&core) => {
            crate::member_patch::SHVDN_MOVES.to_vec()
        }
        _ => Vec::new(),
    }
}

/// The report note of a patch state (`compat_patch_*` codes).
pub fn note(p: &CompatPatch) -> Note {
    let file = p.target.rsplit('/').next().unwrap_or(&p.target);
    match p.state {
        PatchState::Off => Note::new("compat_patch_offered", &[file]),
        PatchState::On => Note::new("compat_patch_on", &[file, &p.to_version]),
        PatchState::Refused => Note::new(
            "compat_patch_refused",
            &[file, p.refusal.as_deref().unwrap_or("")],
        ),
        PatchState::Forbidden => Note::new("compat_patch_forbidden", &[file]),
    }
}

/// Writes the patched copy of `rel` to `out` (install time). Patched again
/// from the store copy and checked again; any refusal stops the install.
pub fn write_patched(
    tree: &ModTree,
    rel: &str,
    out: &Path,
    moves: &[crate::member_patch::Move],
) -> Result<String, String> {
    let data = std::fs::read(tree.path(rel)).map_err(|e| e.to_string())?;
    let new = make(&data, moves).map_err(|e| format!("{rel}: {e}"))?;
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(out, &new).map_err(|e| e.to_string())?;
    Ok(crate::hash::sha256_bytes(&new))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dotnet_patch::LEGACY;
    use crate::pe_facts::test_files::dotnet;
    use std::collections::BTreeMap;

    fn tree(t: &tempfile::TempDir, files: &[(&str, Vec<u8>)]) -> ModTree {
        let root = t.path().join("m");
        for (rel, data) in files {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().expect("p")).expect("mkdir");
            std::fs::write(p, data).expect("w");
        }
        ModTree::from_dir("m", "m", &root).expect("tree")
    }

    #[test]
    fn the_nightly_layout_needs_the_v3_core_and_the_v2_api() {
        let t = tempfile::tempdir().expect("t");
        let g = t.path();
        assert!(!nightly_layout(g));
        std::fs::write(
            g.join("ScriptHookVDotNet.dll"),
            dotnet(("ScriptHookVDotNet", [3, 7, 0, 0]), &[]),
        )
        .expect("w");
        assert!(!nightly_layout(g), "v2 API missing");
        std::fs::write(
            g.join("ScriptHookVDotNet2.dll"),
            dotnet(("ScriptHookVDotNet2", [2, 11, 6, 0]), &[]),
        )
        .expect("w");
        assert!(nightly_layout(g));
        // The old ScriptHookVDotNet 2.x layout: nothing to fix.
        std::fs::write(
            g.join("ScriptHookVDotNet.dll"),
            dotnet(("ScriptHookVDotNet", [2, 10, 10, 0]), &[]),
        )
        .expect("w");
        assert!(!nightly_layout(g));
    }

    #[test]
    fn states_follow_the_answer_the_data_and_the_file() {
        let t = tempfile::tempdir().expect("t");
        let old = dotnet(("Shop", [1, 0, 0, 0]), &[(LEGACY, [0, 0, 0, 0])]);
        let sha = crate::hash::sha256_bytes(&old);
        let tr = tree(
            &t,
            &[
                ("scripts/Shop.dll", old),
                (
                    "scripts/New.dll",
                    dotnet(
                        ("New", [1, 0, 0, 0]),
                        &[("ScriptHookVDotNet3", [3, 6, 0, 0])],
                    ),
                ),
            ],
        );
        let none = BTreeMap::new();
        let never = |_: &str| false;
        let p = offer(
            &tr,
            "scripts/Shop.dll",
            "scripts/Shop.dll",
            &none,
            &never,
            &never,
            &[],
        )
        .expect("offer");
        assert_eq!(p.state, PatchState::Off, "default is no");
        assert_eq!(
            (p.from_version.as_str(), p.to_version.as_str()),
            ("0.0.0.0", "2.8.0.0")
        );
        assert_eq!(p.sha256, sha);
        assert_eq!(p.key(), "compat_patch:scripts/shop.dll");
        let yes = BTreeMap::from([(p.key(), YES.to_string())]);
        let on = offer(
            &tr,
            "scripts/Shop.dll",
            "scripts/Shop.dll",
            &yes,
            &never,
            &never,
            &[],
        )
        .expect("on");
        assert_eq!(on.state, PatchState::On);
        assert_eq!(note(&on).code, "compat_patch_on");
        let no = BTreeMap::from([(p.key(), NO.to_string())]);
        assert_eq!(
            offer(
                &tr,
                "scripts/Shop.dll",
                "scripts/Shop.dll",
                &no,
                &never,
                &never,
                &[]
            )
            .expect("no")
            .state,
            PatchState::Off
        );
        // A file whose patch passed a game test: yes, unless the user says no.
        let state = |answers: &BTreeMap<String, String>| {
            offer(
                &tr,
                "scripts/Shop.dll",
                "scripts/Shop.dll",
                answers,
                &never,
                &|s: &str| s == sha,
                &[],
            )
            .expect("verified")
            .state
        };
        assert_eq!(state(&none), PatchState::On);
        assert_eq!(state(&no), PatchState::Off);
        let forbid = |s: &str| s == sha;
        let f = offer(
            &tr,
            "scripts/Shop.dll",
            "scripts/Shop.dll",
            &yes,
            &forbid,
            &never,
            &[],
        )
        .expect("f");
        assert_eq!(f.state, PatchState::Forbidden, "noPatch wins over a yes");
        assert!(
            offer(
                &tr,
                "scripts/New.dll",
                "scripts/New.dll",
                &none,
                &never,
                &never,
                &[]
            )
            .is_none()
        );
        // The patched copy is written elsewhere; the store copy is unchanged.
        let out = t.path().join("work/compat/0.dll");
        let new_sha = write_patched(&tr, "scripts/Shop.dll", &out, &[]).expect("write");
        assert_ne!(new_sha, sha);
        assert_eq!(
            crate::hash::sha256_file(&tr.path("scripts/Shop.dll")).expect("h"),
            sha
        );
    }

    #[test]
    fn a_signed_dll_is_refused_with_its_reason() {
        let t = tempfile::tempdir().expect("t");
        let mut old = dotnet(("Shop", [1, 0, 0, 0]), &[(LEGACY, [2, 9, 0, 0])]);
        // CLI header flags at section start + 16: strong-name signed.
        old[0x200 + 16] = 1 | 8;
        let tr = tree(&t, &[("scripts/Shop.dll", old)]);
        let p = offer(
            &tr,
            "scripts/Shop.dll",
            "scripts/Shop.dll",
            &BTreeMap::new(),
            &|_| false,
            &|_| true,
            &[],
        )
        .expect("offer");
        assert_eq!(p.state, PatchState::Refused);
        assert_eq!(p.refusal.as_deref(), Some("strongName"));
        assert_eq!(note(&p).code, "compat_patch_refused");
    }

    #[test]
    fn the_embedded_data_forbids_nothing_by_default() {
        assert!(!forbidden(&"0".repeat(64)));
    }

    #[test]
    fn only_files_whose_patch_passed_a_game_test_are_verified() {
        assert!(!verified(&"0".repeat(64)));
        let issues = crate::compat::known_issues();
        assert!(issues.iter().any(|i| i.patch_fixes));
        for i in issues {
            assert_eq!(verified(&i.sha256), i.patch_fixes && !i.no_patch);
        }
    }
}
