//! M3 3.4: the script parts of a batch against the game and each other.
//! Run after every analysis or answer (the result depends on the game
//! folder and on the installed mods, not only on the archive):
//!
//! - a target GTAForge wrote for an installed mod → blocker
//!   `taken_by_installed` (removing that mod first is the way out);
//! - the same target twice in the batch → blocker `same_target` on the later
//!   part;
//! - a target that exists and that GTAForge did not write (e.g. a Menyoo the
//!   user installed by hand) → question `foreign:<target>`: keep the
//!   existing files (default; the part is not installed) or replace them
//!   (the originals are backed up and come back when the mod is removed);
//! - a library file that exists and is not ours → info `library_present`:
//!   it is used as it is, never written or removed by GTAForge.
//!
//! Earlier results are cleared first, so running it again is safe.

/// RAGE Plugin Hook's XInput1_4.dll (A120) and its answer's key.
const XINPUT: &str = "XInput1_4.dll";
const XINPUT_KEY: &str = "rage_xinput";

use std::collections::BTreeMap;
use std::path::Path;

use crate::db::Db;
use crate::engine::{Choice, Claim, Note, PartDetail, PartKind, Question};
use crate::mod_install::{BatchMod, InstallError, written_files};

fn root_name(target: &str) -> String {
    target.rsplit('/').next().unwrap_or(target).to_string()
}

/// Map Editor's script (A38).
const MAP_EDITOR: &str = "scripts/MapEditor.dll";

/// Answer key prefix of the "files exist" question.
pub const FOREIGN: &str = "foreign:";
const OURS: &[&str] = &[
    "update_of",
    "same_as_installed",
    "taken_by_installed",
    "same_target",
    "foreign_kept",
    "xinput_skipped",
    "foreign_replace",
    "foreign_files",
    "library_present",
    "menyoo_missing",
    "placement_exists",
    "mapeditor_missing",
    "library_newer_in_batch",
    "compat_patch_offered",
    "compat_patch_on",
    "compat_patch_refused",
    "compat_patch_forbidden",
];

fn clear(c: &mut Claim) {
    if let PartDetail::Script(sd) = &mut c.detail {
        sd.compat_patch.clear();
    }
    c.evidence.retain(|n| !OURS.contains(&n.code.as_str()));
    c.infos.retain(|n| !OURS.contains(&n.code.as_str()));
    if c.blocker
        .as_ref()
        .is_some_and(|b| OURS.contains(&b.code.as_str()))
    {
        c.blocker = None;
    }
    if c.question
        .as_ref()
        .is_some_and(|q| q.key.starts_with(FOREIGN) || q.key == XINPUT_KEY)
    {
        c.question = None;
    }
}

/// A137: `new` is a build of the same .NET assembly as the installed
/// `old`, not older, and not the same file: an update of it.
fn is_update(new: &Path, old: &Path) -> bool {
    let read = |p: &Path| crate::pe_facts::read(p).ok()?.dotnet?.assembly;
    let (Some(n), Some(o)) = (read(new), read(old)) else {
        return false;
    };
    n.name.eq_ignore_ascii_case(&o.name)
        && n.version >= o.version
        && crate::hash::sha256_file(new).ok() != crate::hash::sha256_file(old).ok()
}

pub fn annotate(db: &Db, game_root: &Path, batch: &mut [BatchMod]) -> Result<(), InstallError> {
    let written = written_files(db)?;
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    // The newest copy of each shared library in the batch is the one
    // installed; older copies say so (M4 owner test, NativeUI 1.0 / 1.9.1).
    let newest = crate::mod_install::newest_libraries(batch);
    let newest_v: BTreeMap<String, Option<[u16; 4]>> = newest
        .iter()
        .map(|(k, p)| (k.clone(), crate::mod_install::assembly_version(p)))
        .collect();
    let ver = |v: Option<[u16; 4]>| {
        v.map_or_else(
            || "?".to_string(),
            |v| format!("{}.{}.{}.{}", v[0], v[1], v[2], v[3]),
        )
    };
    let mut older: Vec<(usize, usize, Note)> = Vec::new();
    for (mi, m) in batch.iter().enumerate() {
        for (ci, c) in m.analysis.claims.iter().enumerate() {
            let PartDetail::Script(sd) = &c.detail else {
                continue;
            };
            if c.kind != PartKind::ScriptLibrary {
                continue;
            }
            for f in sd
                .files
                .iter()
                .filter(|f| f.rel.to_ascii_lowercase().ends_with(".dll"))
            {
                let mine = crate::mod_install::assembly_version(&m.tree.path(&f.rel));
                if let Some(best) = newest_v.get(&f.target.to_ascii_lowercase())
                    && *best > mine
                {
                    older.push((
                        mi,
                        ci,
                        Note::new(
                            "library_newer_in_batch",
                            &[&root_name(&f.target), &ver(mine), &ver(*best)],
                        ),
                    ));
                }
            }
        }
    }
    // Map Editor in this batch (A38): its maps need it.
    let editor_in_batch = batch.iter().any(|m| {
        m.analysis.claims.iter().any(|c| match &c.detail {
            PartDetail::Script(sd) => sd
                .files
                .iter()
                .any(|f| f.target.eq_ignore_ascii_case(MAP_EDITOR)),
            _ => false,
        })
    });
    for m in batch.iter_mut() {
        let answers = crate::answers::load(db, &m.analysis.mod_id).unwrap_or_default();
        let mod_name = m.analysis.mod_name.clone();
        let tree = &m.tree;
        for c in &mut m.analysis.claims {
            clear(c);
            // A38: a Menyoo placement needs Menyoo, and never replaces a
            // placement file GTAForge did not write.
            if let PartDetail::Placement(pd) = &c.detail {
                if c.blocker.is_none() {
                    if pd.tool == "mapEditor" {
                        if !editor_in_batch && !game_root.join(MAP_EDITOR).is_file() {
                            c.blocker = Some(Note::new("mapeditor_missing", &[&pd.target]));
                        } else if game_root.join(&pd.target).is_file()
                            && !written.contains_key(&pd.target.to_ascii_lowercase())
                        {
                            c.blocker = Some(Note::new("placement_exists", &[&pd.target]));
                        }
                    } else if !game_root.join("Menyoo.asi").is_file() {
                        c.blocker = Some(Note::new("menyoo_missing", &[&pd.target]));
                    } else if game_root.join(&pd.target).is_file()
                        && !written.contains_key(&pd.target.to_ascii_lowercase())
                    {
                        c.blocker = Some(Note::new("placement_exists", &[&pd.target]));
                    }
                }
                continue;
            }
            let PartDetail::Script(sd) = &c.detail else {
                continue;
            };
            if c.blocker.is_some() {
                continue;
            }
            let library = c.kind == PartKind::ScriptLibrary;
            let mut foreign = Vec::new();
            let mut blocked = None;
            let mut present = Vec::new();
            let mut mine = Vec::new();
            let mut updates: Vec<(String, String)> = Vec::new();
            let mut identical: Vec<(String, String)> = Vec::new();
            for f in &sd.files {
                let lower = f.target.to_ascii_lowercase();
                let exists = game_root.join(&f.target).is_file();
                if library && lower.ends_with(".dll") {
                    if exists && !written.get(&lower).is_some_and(|w| w.1) {
                        present.push(f.target.clone());
                    }
                    continue;
                }
                if let Some((owner, _)) = written.get(&lower) {
                    // A140: the very same file another mod brought (iFruit
                    // Jailbreak inside GTA Online Offline Mod): nothing to do.
                    let path = game_root.join(&f.target);
                    if crate::hash::sha256_file(&path).ok()
                        == crate::hash::sha256_file(&tree.path(&f.rel)).ok()
                        && path.is_file()
                    {
                        identical.push((f.target.clone(), owner.clone()));
                        continue;
                    }
                    // A137: a newer build of the same .NET assembly is an
                    // update of that mod's file (backed up, put back when
                    // this mod goes).
                    if is_update(&tree.path(&f.rel), &game_root.join(&f.target)) {
                        updates.push((f.target.clone(), owner.clone()));
                        mine.push(lower);
                        continue;
                    }
                    blocked = Some(Note::new("taken_by_installed", &[&f.target, owner]));
                    break;
                }
                if let Some(owner) = seen.get(&lower) {
                    blocked = Some(Note::new("same_target", &[&f.target, owner]));
                    break;
                }
                if exists {
                    foreign.push(f.target.clone());
                }
                mine.push(lower);
            }
            for t in &present {
                c.infos.push(Note::new("library_present", &[t]));
            }
            if blocked.is_none()
                && let Some((target, owner)) = identical.first()
            {
                // Every file already in the game, same bytes: said calmly.
                // Some of them only: the rest would clash with that mod.
                blocked = Some(if mine.is_empty() {
                    Note::new("same_as_installed", &[owner])
                } else {
                    Note::new("taken_by_installed", &[target, owner])
                });
            }
            if let Some(b) = blocked {
                c.blocker = Some(b);
                continue;
            }
            if let Some((_, owner)) = updates.first() {
                let list: Vec<&str> = updates.iter().map(|(t, _)| t.as_str()).collect();
                let n = Note::new("update_of", &[owner, &list.join(", ")]);
                // Shown in the report, not only under "why" (owner test 2).
                c.infos.push(n.clone());
                c.evidence.push(n);
            }
            for t in mine {
                seen.insert(t, mod_name.clone());
            }
            if foreign.is_empty() {
                // A120: RAGE Plugin Hook's XInput1_4.dll goes in only on
                // the user's word, even where the game folder has none.
                if c.handler == "rage"
                    && sd
                        .files
                        .iter()
                        .any(|f| f.target.eq_ignore_ascii_case(XINPUT))
                {
                    match answers.get(XINPUT_KEY).map(String::as_str) {
                        Some("install") => {}
                        Some(_) => c.blocker = Some(Note::new("xinput_skipped", &[])),
                        None => {
                            c.question = Some(Question {
                                key: XINPUT_KEY.into(),
                                code: "xinput".into(),
                                options: ["install", "skip"]
                                    .iter()
                                    .map(|o| Choice {
                                        id: (*o).into(),
                                        label: Note::new(&format!("xinput_{o}"), &[]),
                                    })
                                    .collect(),
                                suggested: None,
                            });
                        }
                    }
                }
                continue;
            }
            let list = foreign.join(", ");
            let key = format!("{FOREIGN}{}", foreign[0].to_ascii_lowercase());
            match answers.get(&key).map(String::as_str) {
                Some("replace") => c.evidence.push(Note::new("foreign_replace", &[&list])),
                Some("keep") => c.blocker = Some(Note::new("foreign_kept", &[&list])),
                _ => {
                    c.infos.push(Note::new("foreign_files", &[&list]));
                    if c.question.is_none() {
                        // Name the file for RAGE Plugin Hook's XInput (owner, 2026-12-20).
                        let xinput = c.handler == "rage"
                            && foreign.len() == 1
                            && foreign[0].eq_ignore_ascii_case(XINPUT);
                        c.question = Some(Question {
                            key,
                            code: if xinput {
                                "xinput_exists"
                            } else {
                                "foreign_files"
                            }
                            .into(),
                            options: ["keep", "replace"]
                                .iter()
                                .map(|o| Choice {
                                    id: (*o).into(),
                                    label: Note::new(&format!("foreign_{o}"), &[]),
                                })
                                .collect(),
                            suggested: Some("keep".into()),
                        });
                    }
                }
            }
        }
    }
    compat_patches(game_root, batch, &|db_id| {
        crate::answers::load(db, db_id).unwrap_or_default()
    });
    for (mi, ci, note) in older {
        if let Some(c) = batch
            .get_mut(mi)
            .and_then(|m| m.analysis.claims.get_mut(ci))
        {
            c.infos.push(note);
        }
    }
    Ok(())
}

/// A42: the compatibility patch of legacy SHVDN v2 script DLLs, offered
/// only on the SHVDN 3.7 nightly layout (`compat_patch`). Never a blocking
/// question: the part installs either way (the original by default).
fn compat_patches(
    game_root: &Path,
    batch: &mut [BatchMod],
    answers: &dyn Fn(&str) -> std::collections::BTreeMap<String, String>,
) {
    if !crate::compat_patch::nightly_layout(game_root) {
        return;
    }
    let moves = crate::compat_patch::moves_for(game_root);
    for m in batch.iter_mut() {
        let given = answers(&m.analysis.mod_id);
        for c in &mut m.analysis.claims {
            if c.kind != PartKind::ScriptDotNet || c.blocker.is_some() {
                continue;
            }
            let PartDetail::Script(sd) = &mut c.detail else {
                continue;
            };
            let found: Vec<crate::compat_patch::CompatPatch> = sd
                .files
                .iter()
                .filter(|f| f.rel.to_ascii_lowercase().ends_with(".dll"))
                .filter_map(|f| {
                    crate::compat_patch::offer(
                        &m.tree,
                        &f.rel,
                        &f.target,
                        &given,
                        &crate::compat_patch::forbidden,
                        &crate::compat_patch::verified,
                        &moves,
                    )
                })
                .collect();
            // Off / On are shown as the choice itself; a refused or
            // forbidden patch is an info note.
            for p in found.iter().filter(|p| {
                matches!(
                    p.state,
                    crate::compat_patch::PatchState::Refused
                        | crate::compat_patch::PatchState::Forbidden
                )
            }) {
                c.infos.push(crate::compat_patch::note(p));
            }
            // Not chosen: SHVDN's nightly will not load the original, so
            // say it plainly (After Hours SP installed but never ran).
            c.warnings
                .retain(|w| w.code != ADVISED && w.code != METHODS_ADVISED);
            for p in found
                .iter()
                .filter(|p| p.state == crate::compat_patch::PatchState::Off)
            {
                let file = p.target.rsplit('/').next().unwrap_or(&p.target);
                c.warnings.push(Note::new(
                    if p.methods.is_empty() {
                        ADVISED
                    } else {
                        METHODS_ADVISED
                    },
                    &[file],
                ));
            }
            sd.compat_patch = found;
        }
    }
}

/// Warning on a script whose compatibility patch is offered but not chosen.
pub const ADVISED: &str = "compat_patch_advised";
/// The same for a script that calls moved SHVDN methods (A145).
pub const METHODS_ADVISED: &str = "compat_patch_methods_advised";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Handler, analyze};
    use crate::handlers::script::ScriptHandler;
    use crate::journal::Journal;
    use crate::mod_install;
    use crate::modtree::ModTree;
    use crate::pe_facts::test_files::{dotnet, native};

    const V3: (&str, [u16; 4]) = ("ScriptHookVDotNet3", [3, 6, 0, 0]);
    const LEMON: (&str, [u16; 4]) = ("LemonUI.SHVDN3", [2, 2, 0, 0]);

    struct Env {
        t: tempfile::TempDir,
        game: std::path::PathBuf,
        db: Db,
    }

    fn env() -> Env {
        let t = tempfile::tempdir().expect("tmp");
        let game = t.path().join("game");
        std::fs::create_dir_all(game.join("lml")).expect("game");
        std::fs::write(game.join("GTA5.exe"), b"MZ").expect("exe");
        Env {
            game,
            db: Db::open_in_memory().expect("db"),
            t,
        }
    }

    fn put(root: &Path, rel: &str, data: &[u8]) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, data).expect("write");
    }

    fn batch_mod(e: &Env, name: &str, files: &[(&str, Vec<u8>)]) -> BatchMod {
        let root = e.t.path().join("store").join(name);
        for (rel, data) in files {
            put(&root, rel, data);
        }
        let tree = ModTree::from_dir(name, name, &root).expect("tree");
        let answers = crate::answers::load(&e.db, name).unwrap_or_default();
        let hs = crate::handlers::with_answers(&answers);
        let refs: Vec<&dyn Handler> = hs.iter().map(AsRef::as_ref).collect();
        let _ = ScriptHandler::default();
        let analysis = analyze(&refs, &tree);
        BatchMod {
            tree,
            analysis,
            mapped: Default::default(),
        }
    }

    fn install(e: &Env, mut batch: Vec<BatchMod>) -> Result<String, InstallError> {
        annotate(&e.db, &e.game, &mut batch)?;
        let work = e.t.path().join("work");
        let p = mod_install::prepare_install(&e.db, &e.game, &work, &batch, &[], 10)?;
        let j = Journal::new(&e.db, e.t.path().join("backups"));
        mod_install::commit_install(&e.db, &j, &e.game, p)
    }

    fn remove(e: &Env, ids: &[&str]) {
        let ids: Vec<String> = ids.iter().map(|s| (*s).to_string()).collect();
        let backups = e.t.path().join("backups");
        let p = mod_install::prepare_uninstall_many(
            &e.db,
            &e.game,
            &e.t.path().join("work"),
            &backups,
            &ids,
            &|_, _| {},
        )
        .expect("plan");
        let j = Journal::new(&e.db, &backups);
        mod_install::commit_uninstall(&e.db, &j, &e.game, p).expect("remove");
    }

    fn script_mod(e: &Env, name: &str, dll: &str) -> BatchMod {
        batch_mod(
            e,
            name,
            &[
                (
                    &format!("scripts/{dll}.dll"),
                    dotnet((dll, [1, 0, 0, 0]), &[V3, LEMON]),
                ),
                (&format!("scripts/{dll}.ini"), b"[keys]".to_vec()),
            ],
        )
    }

    fn lemon(e: &Env, name: &str, v: [u16; 4]) -> BatchMod {
        batch_mod(
            e,
            name,
            &[(
                "SHVDN3/LemonUI.SHVDN3.dll",
                dotnet(("LemonUI.SHVDN3", v), &[V3]),
            )],
        )
    }

    /// M4 owner test: Map Editor brings NativeUI 1.0, another mod 1.9.1;
    /// the newest is installed whatever the order, and the report says so.
    #[test]
    fn the_newest_shared_library_of_a_batch_is_installed() {
        let e = env();
        const UI10: (&str, [u16; 4]) = ("NativeUI", [1, 0, 0, 0]);
        const UI191: (&str, [u16; 4]) = ("NativeUI", [1, 9, 1, 0]);
        let editor = batch_mod(
            &e,
            "Editor",
            &[
                ("Editor.dll", dotnet(("Editor", [1, 0, 0, 0]), &[V3, UI10])),
                ("NativeUI.dll", dotnet(UI10, &[V3])),
            ],
        );
        let release = batch_mod(&e, "Release", &[("NativeUI.dll", dotnet(UI191, &[V3]))]);
        let mut batch = vec![editor, release];
        annotate(&e.db, &e.game, &mut batch).expect("annotate");
        let note = batch[0]
            .analysis
            .claims
            .iter()
            .flat_map(|c| &c.infos)
            .find(|n| n.code == "library_newer_in_batch")
            .expect("note on the older copy");
        assert_eq!(note.args, ["NativeUI.dll", "1.0.0.0", "1.9.1.0"]);
        install(&e, batch).expect("install");
        assert_eq!(
            mod_install::assembly_version(&e.game.join("scripts/NativeUI.dll")),
            Some([1, 9, 1, 0])
        );
    }

    #[test]
    fn scripts_install_and_shared_libraries_follow_their_users() {
        let e = env();
        install(
            &e,
            vec![
                script_mod(&e, "police", "Police"),
                lemon(&e, "lemon", [2, 2, 0, 0]),
                batch_mod(
                    &e,
                    "trainer",
                    &[
                        ("Trainer.asi", native(&["ScriptHookV.dll"])),
                        ("Trainer.ini", b"x".to_vec()),
                    ],
                ),
            ],
        )
        .expect("install");
        for f in [
            "scripts/Police.dll",
            "scripts/Police.ini",
            "scripts/LemonUI.SHVDN3.dll",
            "Trainer.asi",
            "Trainer.ini",
        ] {
            assert!(e.game.join(f).is_file(), "{f}");
        }
        let list = mod_install::installed(&e.db).expect("list");
        let kinds: BTreeMap<String, String> = list
            .iter()
            .map(|m| (m.id.clone(), m.parts[0].kind.clone()))
            .collect();
        assert_eq!(kinds["police"], "scriptDotNet");
        assert_eq!(kinds["lemon"], "scriptLibrary");
        assert_eq!(kinds["trainer"], "scriptAsi");

        // A second script using LemonUI: the library is not written again.
        install(&e, vec![script_mod(&e, "map", "Map")]).expect("second");
        // Removing the library's own mod keeps the file while scripts use it.
        remove(&e, &["lemon"]);
        assert!(e.game.join("scripts/LemonUI.SHVDN3.dll").is_file());
        remove(&e, &["police"]);
        assert!(!e.game.join("scripts/Police.dll").exists());
        assert!(
            e.game.join("scripts/LemonUI.SHVDN3.dll").is_file(),
            "Map still uses it"
        );
        remove(&e, &["map"]);
        assert!(
            !e.game.join("scripts/LemonUI.SHVDN3.dll").exists(),
            "last user gone"
        );
        remove(&e, &["trainer"]);
        assert!(!e.game.join("Trainer.asi").exists());
    }

    #[test]
    fn files_the_user_installed_are_kept_or_replaced_and_given_back() {
        let e = env();
        put(&e.game, "Menyoo.asi", b"the user's own Menyoo");
        let menyoo = || {
            batch_mod(
                &e,
                "menyoo",
                &[("Menyoo.asi", native(&["ScriptHookV.dll"]))],
            )
        };
        let mut b = vec![menyoo()];
        annotate(&e.db, &e.game, &mut b).expect("check");
        let q = b[0].analysis.claims[0].question.clone().expect("question");
        assert_eq!(
            (q.code.as_str(), q.suggested.as_deref()),
            ("foreign_files", Some("keep"))
        );
        assert_eq!(q.key, "foreign:menyoo.asi");

        // Keep: nothing to install, the file is untouched.
        crate::answers::save(&e.db, "menyoo", &q.key, Some("keep")).expect("answer");
        let mut b = vec![menyoo()];
        annotate(&e.db, &e.game, &mut b).expect("check");
        assert_eq!(
            b[0].analysis.claims[0]
                .blocker
                .as_ref()
                .map(|n| n.code.as_str()),
            Some("foreign_kept")
        );
        assert!(matches!(
            install(&e, vec![menyoo()]),
            Err(InstallError::Nothing)
        ));
        assert_eq!(
            std::fs::read(e.game.join("Menyoo.asi")).expect("f"),
            b"the user's own Menyoo"
        );

        // Replace: installed; removing the mod brings the user's file back.
        crate::answers::save(&e.db, "menyoo", &q.key, Some("replace")).expect("answer");
        install(&e, vec![menyoo()]).expect("replace");
        assert_ne!(
            std::fs::read(e.game.join("Menyoo.asi")).expect("f"),
            b"the user's own Menyoo"
        );
        remove(&e, &["menyoo"]);
        assert_eq!(
            std::fs::read(e.game.join("Menyoo.asi")).expect("f"),
            b"the user's own Menyoo"
        );
    }

    #[test]
    fn same_targets_installed_files_and_foreign_libraries() {
        let e = env();
        let mut b = vec![script_mod(&e, "a", "Menu"), script_mod(&e, "b", "Menu")];
        annotate(&e.db, &e.game, &mut b).expect("check");
        assert!(b[0].analysis.claims[0].blocker.is_none());
        assert_eq!(
            b[1].analysis.claims[0]
                .blocker
                .as_ref()
                .map(|n| n.code.as_str()),
            Some("same_target")
        );
        install(&e, vec![script_mod(&e, "a", "Menu")]).expect("install a");
        let mut b = vec![script_mod(&e, "b", "Menu")];
        annotate(&e.db, &e.game, &mut b).expect("check");
        assert_eq!(
            b[0].analysis.claims[0]
                .blocker
                .as_ref()
                .map(|n| (n.code.as_str(), n.args[0].as_str())),
            Some(("same_as_installed", "a")),
            "the same bytes: nothing to do (A140)"
        );

        // A LemonUI the user put there: used, never written or removed.
        put(&e.game, "scripts/LemonUI.SHVDN3.dll", &dotnet(LEMON, &[V3]));
        let before = std::fs::read(e.game.join("scripts/LemonUI.SHVDN3.dll")).expect("f");
        let mut b = vec![lemon(&e, "lemon", [2, 3, 0, 0])];
        annotate(&e.db, &e.game, &mut b).expect("check");
        assert!(
            b[0].analysis.claims[0]
                .infos
                .iter()
                .any(|n| n.code == "library_present")
        );
        assert!(matches!(
            install(&e, vec![lemon(&e, "lemon", [2, 3, 0, 0])]),
            Err(InstallError::Nothing)
        ));
        remove(&e, &["a"]);
        assert_eq!(
            std::fs::read(e.game.join("scripts/LemonUI.SHVDN3.dll")).expect("f"),
            before
        );
    }

    fn menyoo_with_data(e: &Env) -> BatchMod {
        batch_mod(
            e,
            "menyoo",
            &[
                ("Menyoo.asi", native(&["ScriptHookV.dll"])),
                ("menyooStuff/PedList.xml", b"<archive/>".to_vec()),
                ("menyooStuff/Language/French.json", b"{}".to_vec()),
            ],
        )
    }

    /// A34: the data folder is installed with its `.asi` and goes with it.
    #[test]
    fn an_asi_data_folder_is_installed_and_removed_whole() {
        let e = env();
        install(&e, vec![menyoo_with_data(&e)]).expect("install");
        assert!(e.game.join("menyooStuff/Language/French.json").is_file());
        remove(&e, &["menyoo"]);
        assert!(
            !e.game.join("menyooStuff").exists(),
            "the whole folder is gone"
        );
        assert!(!e.game.join("Menyoo.asi").exists());
    }

    /// A34: an existing data folder is a "files exist" question; replacing
    /// gives the user's files back on removal, extra files stay.
    #[test]
    fn an_existing_data_folder_is_asked_about_and_given_back() {
        let e = env();
        put(&e.game, "menyooStuff/PedList.xml", b"<mine/>");
        put(&e.game, "menyooStuff/MySaves.xml", b"<saves/>");
        let mut b = vec![menyoo_with_data(&e)];
        annotate(&e.db, &e.game, &mut b).expect("check");
        let q = b[0].analysis.claims[0].question.clone().expect("question");
        assert_eq!(q.key, "foreign:menyoostuff/pedlist.xml");
        crate::answers::save(&e.db, "menyoo", &q.key, Some("replace")).expect("answer");
        install(&e, vec![menyoo_with_data(&e)]).expect("replace");
        assert_eq!(
            std::fs::read(e.game.join("menyooStuff/PedList.xml")).expect("f"),
            b"<archive/>"
        );
        remove(&e, &["menyoo"]);
        assert_eq!(
            std::fs::read(e.game.join("menyooStuff/PedList.xml")).expect("f"),
            b"<mine/>"
        );
        assert!(e.game.join("menyooStuff/MySaves.xml").is_file());
        assert!(
            !e.game.join("menyooStuff/Language").exists(),
            "our sub-folder went"
        );
    }

    #[test]
    fn reverting_an_install_with_a_data_folder_works() {
        let e = env();
        let tx = install(&e, vec![menyoo_with_data(&e)]).expect("install");
        let j = Journal::new(&e.db, e.t.path().join("backups"));
        j.revert(&tx, false).expect("revert");
        assert!(!e.game.join("Menyoo.asi").exists());
        assert!(!e.game.join("menyooStuff").exists());
    }

    #[test]
    fn game_folders_are_never_data_folders() {
        for bad in ["update", "x64", "Mods", "lml", "scripts", "../x", "a/b", ""] {
            assert!(!crate::policy::data_folder_ok(bad), "{bad}");
        }
        assert!(crate::policy::data_folder_ok("menyooStuff"));
    }

    #[test]
    fn a_newer_library_replaces_our_older_copy() {
        let e = env();
        install(&e, vec![lemon(&e, "old", [2, 1, 0, 0])]).expect("old");
        install(&e, vec![lemon(&e, "new", [2, 2, 0, 0])]).expect("new");
        let v = crate::pe_facts::read(&e.game.join("scripts/LemonUI.SHVDN3.dll"))
            .expect("pe")
            .dotnet
            .and_then(|d| d.assembly)
            .map(|a| a.version);
        assert_eq!(v, Some([2, 2, 0, 0]));
        remove(&e, &["old"]);
        assert!(
            e.game.join("scripts/LemonUI.SHVDN3.dll").is_file(),
            "the newer mod still uses it"
        );
    }

    fn nightly(e: &Env) {
        put(
            &e.game,
            "ScriptHookVDotNet.dll",
            &dotnet(("ScriptHookVDotNet", [3, 7, 0, 0]), &[]),
        );
        put(
            &e.game,
            "ScriptHookVDotNet2.dll",
            &dotnet(("ScriptHookVDotNet2", [2, 11, 6, 0]), &[]),
        );
    }

    fn legacy(e: &Env, name: &str) -> BatchMod {
        batch_mod(
            e,
            name,
            &[(
                "scripts/Shop.dll",
                dotnet(
                    ("Shop", [1, 0, 0, 0]),
                    &[("ScriptHookVDotNet", [0, 0, 0, 0])],
                ),
            )],
        )
    }

    fn patches(m: &BatchMod) -> Vec<crate::compat_patch::CompatPatch> {
        m.analysis
            .claims
            .iter()
            .filter_map(|c| match &c.detail {
                PartDetail::Script(sd) => Some(sd.compat_patch.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn reference(path: &Path) -> Vec<(String, [u16; 4])> {
        crate::pe_facts::read(path)
            .expect("pe")
            .dotnet
            .expect("dotnet")
            .references
            .into_iter()
            .map(|r| (r.name, r.version))
            .collect()
    }

    #[test]
    fn the_compat_patch_is_offered_only_on_the_nightly_layout() {
        use crate::compat_patch::PatchState;
        let e = env();
        let mut batch = vec![legacy(&e, "shop")];
        annotate(&e.db, &e.game, &mut batch).expect("annotate");
        assert!(patches(&batch[0]).is_empty(), "no nightly: nothing offered");
        nightly(&e);
        annotate(&e.db, &e.game, &mut batch).expect("annotate");
        let p = patches(&batch[0]);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].state, PatchState::Off);
        let c = &batch[0].analysis.claims[0];
        assert!(c.question.is_none(), "never a blocking question");
        let advised = |b: &mod_install::BatchMod| {
            b.analysis.claims[0]
                .warnings
                .iter()
                .filter(|w| w.code == ADVISED)
                .count()
        };
        assert_eq!(advised(&batch[0]), 1, "not chosen: a plain warning");
        // Running it again does not repeat it.
        annotate(&e.db, &e.game, &mut batch).expect("annotate");
        assert_eq!(patches(&batch[0]).len(), 1);
        assert_eq!(advised(&batch[0]), 1);
    }

    #[test]
    fn a_refused_dll_gets_a_note_and_still_installs() {
        let e = env();
        nightly(&e);
        let mut batch = vec![legacy(&e, "shop")];
        // Signed: refused, with a note; the part still installs.
        let mut signed = dotnet(
            ("Shop", [1, 0, 0, 0]),
            &[("ScriptHookVDotNet", [0, 0, 0, 0])],
        );
        signed[0x200 + 16] = 1 | 8;
        batch.push(batch_mod(&e, "signed", &[("scripts/Signed.dll", signed)]));
        annotate(&e.db, &e.game, &mut batch).expect("annotate");
        let c = &batch[1].analysis.claims[0];
        assert!(c.infos.iter().any(|n| n.code == "compat_patch_refused"
            && n.args == ["Signed.dll", "strongName"]));
        assert!(c.blocker.is_none());
    }

    #[test]
    fn the_patched_copy_is_installed_and_the_store_keeps_the_original() {
        let e = env();
        nightly(&e);
        // Default: the original goes in.
        install(&e, vec![legacy(&e, "shop")]).expect("install");
        let dll = e.game.join("scripts/Shop.dll");
        assert_eq!(reference(&dll)[0].0, "ScriptHookVDotNet");
        remove(&e, &["shop"]);
        // Yes: the patched copy goes in, recorded for the Garage.
        let key = crate::compat_patch::answer_key("scripts/Shop.dll");
        crate::answers::save(&e.db, "shop", &key, Some("yes")).expect("answer");
        let m = legacy(&e, "shop");
        let store_sha = crate::hash::sha256_file(&m.tree.path("scripts/Shop.dll")).expect("h");
        install(&e, vec![m]).expect("install");
        assert_eq!(
            reference(&dll),
            [("ScriptHookVDotNet2".to_string(), [2, 8, 0, 0])]
        );
        assert_eq!(
            crate::hash::sha256_file(&e.t.path().join("store/shop/scripts/Shop.dll")).expect("h"),
            store_sha,
            "the stored copy is the original"
        );
        let parts = &crate::mod_install::installed(&e.db).expect("list")[0].parts;
        assert_eq!(parts[0].compat_patched, ["scripts/Shop.dll"]);
        assert_eq!(parts[0].patched_originals, [store_sha]);
        remove(&e, &["shop"]);
        assert!(!dll.exists());
    }

    #[test]
    fn a_failed_patched_install_leaves_the_game_unchanged() {
        use crate::journal::Stage;
        let e = env();
        nightly(&e);
        let key = crate::compat_patch::answer_key("scripts/Shop.dll");
        crate::answers::save(&e.db, "shop", &key, Some("yes")).expect("answer");
        for stage in [Stage::AfterWriteTmp, Stage::AfterRename, Stage::AfterStep] {
            let mut batch = vec![legacy(&e, "shop")];
            annotate(&e.db, &e.game, &mut batch).expect("annotate");
            let work = e.t.path().join("work");
            let p = mod_install::prepare_install(&e.db, &e.game, &work, &batch, &[], 10)
                .expect("prepare");
            let j = Journal::new(&e.db, e.t.path().join("backups"));
            let r = mod_install::commit_install_with(
                &e.db,
                |plan| {
                    j.apply_with_faults(&e.game, plan, &|_, s| {
                        if s == stage {
                            Err(std::io::Error::other("injected"))
                        } else {
                            Ok(())
                        }
                    })
                },
                p,
            );
            assert!(r.is_err(), "{stage:?}");
            assert!(!e.game.join("scripts/Shop.dll").exists(), "{stage:?}");
            assert!(crate::mod_install::installed(&e.db).expect("l").is_empty());
        }
    }

    #[test]
    fn mods_that_need_another_are_listed_on_it() {
        let e = env();
        // Map Editor, then a map that needs it.
        install(
            &e,
            vec![batch_mod(
                &e,
                "editor",
                &[(
                    "scripts/MapEditor.dll",
                    dotnet(("MapEditor", [1, 0, 0, 0]), &[V3]),
                )],
            )],
        )
        .expect("editor");
        let xml = b"<?xml version=\"1.0\"?><Map><Objects><MapObject><Type>Prop</Type><Position><X>1</X><Y>2</Y><Z>3</Z></Position></MapObject></Objects></Map>";
        install(
            &e,
            vec![batch_mod(
                &e,
                "outpost",
                &[("Highway outpost.xml", xml.to_vec())],
            )],
        )
        .expect("map");
        // A library and a script that uses it.
        install(&e, vec![lemon(&e, "ui", [2, 2, 0, 0])]).expect("ui");
        install(&e, vec![script_mod(&e, "menu", "Menu")]).expect("menu");
        let list = mod_install::installed(&e.db).expect("list");
        let get = |id: &str| list.iter().find(|m| m.id == id).expect(id);
        assert_eq!(get("editor").needed_by, ["outpost"]);
        assert!(get("outpost").needed_by.is_empty());
        assert_eq!(get("ui").used_by, ["menu"]);
        assert!(get("menu").needed_by.is_empty() && get("menu").used_by.is_empty());
        // Gone with the map.
        remove(&e, &["outpost"]);
        let list = mod_install::installed(&e.db).expect("list");
        assert!(list.iter().all(|m| m.needed_by.is_empty()));
    }

    fn irrklang_mod(e: &Env, name: &str, flat: bool) -> BatchMod {
        const IRR: (&str, [u16; 4]) = ("irrKlang.NET4", [1, 0, 0, 0]);
        let at = |f: &str| {
            if flat {
                f.to_string()
            } else {
                format!("scripts/{f}")
            }
        };
        batch_mod(
            e,
            name,
            &[
                (
                    &at(&format!("{name}.dll")),
                    dotnet((name, [1, 0, 0, 0]), &[V3, IRR]),
                ),
                (&at("irrKlang.NET4.dll"), dotnet(IRR, &[])),
                (&at("ikpFlac.dll"), native(&[])),
                ("ikpMP3.dll", native(&[])),
            ],
        )
    }

    /// A104: irrKlang is a shared library, its plugins with it.
    #[test]
    fn irrklang_is_shared_and_goes_with_its_last_user() {
        let e = env();
        install(&e, vec![irrklang_mod(&e, "Club", false)]).expect("club");
        for f in [
            "scripts/irrKlang.NET4.dll",
            "scripts/ikpFlac.dll",
            "ikpMP3.dll",
        ] {
            assert!(e.game.join(f).is_file(), "{f}");
        }
        install(&e, vec![irrklang_mod(&e, "Burger", true)]).expect("burger");
        remove(&e, &["Club"]);
        assert!(e.game.join("ikpMP3.dll").is_file(), "Burger still uses it");
        assert!(e.game.join("scripts/irrKlang.NET4.dll").is_file());
        remove(&e, &["Burger"]);
        for f in [
            "scripts/irrKlang.NET4.dll",
            "scripts/ikpFlac.dll",
            "ikpMP3.dll",
        ] {
            assert!(!e.game.join(f).exists(), "{f}");
        }
    }

    /// A104: copies mapped by hand become the shared record at start.
    #[test]
    fn hand_mapped_irrklang_is_linked() {
        let e = env();
        install(&e, vec![irrklang_mod(&e, "Club", false)]).expect("club");
        install(&e, vec![script_mod(&e, "Burger", "Burger")]).expect("burger");
        // As if Burger's part had them mapped by hand and Club did not know.
        let rels = [
            "scripts/ikpFlac.dll",
            "ikpMP3.dll",
            "scripts/irrKlang.NET4.dll",
        ];
        e.db.conn
            .execute("DELETE FROM shared_file", [])
            .expect("del");
        e.db.conn
            .execute(
                "UPDATE installed_part SET files_json = ?1 WHERE mod_id = 'Burger'",
                [
                    serde_json::to_string(&["scripts/Burger.dll", rels[0], rels[1], rels[2]])
                        .expect("json"),
                ],
            )
            .expect("upd");
        assert!(mod_install::link_irrklang(&e.db).expect("link") >= 6);
        assert_eq!(mod_install::link_irrklang(&e.db).expect("again"), 0);
        let list = mod_install::installed(&e.db).expect("list");
        let burger = list.iter().find(|m| m.id == "Burger").expect("burger");
        assert_eq!(burger.libraries.len(), 1, "{:?}", burger.libraries);
        assert_eq!(burger.libraries[0].name, "irrKlang");
        assert_eq!(burger.libraries[0].with, ["Club"]);
        remove(&e, &["Burger"]);
        assert!(e.game.join("ikpMP3.dll").is_file(), "Club still uses it");
        assert!(!e.game.join("scripts/Burger.dll").exists());
        remove(&e, &["Club"]);
        assert!(!e.game.join("ikpMP3.dll").exists());
    }

    /// A137 (owner, 2026-12-20): iFruitAddon2 4.0 (iFruit Jailbreak) over
    /// the installed 3.1.1, the GTA Online Offline Mod 3.0 DLL over 1.0: an
    /// update of an installed mod's file, backed up and put back when the
    /// update goes; the older mod cannot go first; an older build is no
    /// update.
    #[test]
    fn the_same_file_another_mod_brought_is_said_calmly() {
        let e = env();
        let dll = dotnet(("Phone", [4, 0, 0, 0]), &[V3]);
        install(
            &e,
            vec![batch_mod(&e, "big", &[("scripts/Phone.dll", dll.clone())])],
        )
        .expect("big");
        let mut b = vec![batch_mod(&e, "small", &[("scripts/Phone.dll", dll)])];
        annotate(&e.db, &e.game, &mut b).expect("check");
        let n = b[0].analysis.claims[0]
            .blocker
            .as_ref()
            .expect("nothing to do");
        assert_eq!(
            (n.code.as_str(), n.args[0].as_str()),
            ("same_as_installed", "big")
        );
    }

    #[test]
    fn a_newer_build_of_an_installed_file_is_an_update() {
        let e = env();
        let phone = |v: [u16; 4], extra: &[u8]| {
            let mut b = dotnet(("Phone", v), &[V3]);
            b.extend_from_slice(extra);
            b
        };
        install(
            &e,
            vec![batch_mod(
                &e,
                "old",
                &[("scripts/Phone.dll", phone([3, 1, 1, 0], b""))],
            )],
        )
        .expect("old");
        let before = std::fs::read(e.game.join("scripts/Phone.dll")).expect("read");

        let mut b = vec![batch_mod(
            &e,
            "older",
            &[("scripts/Phone.dll", phone([2, 0, 0, 0], b"x"))],
        )];
        annotate(&e.db, &e.game, &mut b).expect("check");
        assert_eq!(
            b[0].analysis.claims[0]
                .blocker
                .as_ref()
                .map(|n| n.code.as_str()),
            Some("taken_by_installed"),
            "an older build is no update"
        );

        let new = phone([4, 0, 0, 0], b"new");
        let mut b = vec![batch_mod(&e, "new", &[("scripts/Phone.dll", new.clone())])];
        annotate(&e.db, &e.game, &mut b).expect("check");
        let c = &b[0].analysis.claims[0];
        assert!(c.blocker.is_none(), "{:?}", c.blocker);
        assert!(
            c.evidence
                .iter()
                .any(|n| n.code == "update_of" && n.args[0] == "old")
        );
        assert!(
            c.infos.iter().any(|n| n.code == "update_of"),
            "shown in the report"
        );
        install(&e, b).expect("update");
        assert_eq!(
            std::fs::read(e.game.join("scripts/Phone.dll")).expect("read"),
            new
        );
        let links = mod_install::update_links(&e.db).expect("links");
        assert_eq!(
            links
                .iter()
                .map(|l| (l.update.as_str(), l.base_name.as_str()))
                .collect::<Vec<_>>(),
            [("new", "old")]
        );

        let backups = e.t.path().join("backups");
        let refused = mod_install::prepare_uninstall_many(
            &e.db,
            &e.game,
            &e.t.path().join("work"),
            &backups,
            &["old".to_string()],
            &|_, _| {},
        );
        assert!(matches!(refused, Err(InstallError::UpdatedBy(ref n)) if n == "new"));

        remove(&e, &["new"]);
        assert_eq!(
            std::fs::read(e.game.join("scripts/Phone.dll")).expect("read"),
            before,
            "the old build is back"
        );
        remove(&e, &["old"]);
        assert!(!e.game.join("scripts/Phone.dll").exists());
    }
}
