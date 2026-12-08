//! Replacements of base-game models (M5a): their LML folders, their order in
//! `lml/mods.xml`, conflicts between them and the "winner" choice.
//!
//! Each replace part is its own folder `lml/gtaforge_rep_<model>` with the
//! files in `replace/` and a name-only `<FileReplacement>` per file (A50,
//! verified A58). Several mods may replace the same game file; LML uses the
//! one of the mod that comes **last** in `<LoadOrder>` (A58, R3). GTAForge
//! gives every replace part a priority (`replace_part.priority`) and keeps
//! its replace folders at the end of `<LoadOrder>` in ascending priority, so
//! the highest priority wins. Other mods' lines keep their order.
//!
//! `mods.xml` is only ever written through the journal (`Op::Put`), like the
//! uninstall pruning in `mod_install`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use rusqlite::params;

use crate::db::Db;
use crate::handlers::replace::{ReplaceCategory, ReplaceDetail};
use crate::journal::{Op, Plan};
use crate::mod_install::{FOLDER_PREFIX, InstallError};

/// Folder name prefix after `gtaforge_`.
pub const REP_PREFIX: &str = "rep_";

/// One installed replace part.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledReplace {
    pub mod_id: String,
    pub mod_name: String,
    pub part_index: usize,
    pub category: ReplaceCategory,
    pub model: String,
    /// `lml/<folder>`.
    pub folder: String,
    /// Game file names (lower case).
    pub targets: Vec<String>,
    pub priority: i64,
}

impl InstalledReplace {
    /// The folder name inside `lml/`.
    pub fn lml_name(&self) -> &str {
        self.folder.trim_start_matches("lml/")
    }
}

/// Every installed replace part, lowest priority first.
pub fn installed_replaces(db: &Db) -> Result<Vec<InstalledReplace>, InstallError> {
    let mut stmt = db.conn.prepare(
        "SELECT r.mod_id, COALESCE(m.display_name, m.name), r.part_index, r.category, r.model,
                r.folder, r.targets_json, r.priority
         FROM replace_part r JOIN installed_mod m ON m.id = r.mod_id
         ORDER BY r.priority, r.mod_id, r.part_index",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, i64>(7)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (mod_id, mod_name, idx, cat, model, folder, targets, priority) = row?;
        out.push(InstalledReplace {
            mod_id,
            mod_name,
            part_index: usize::try_from(idx).unwrap_or(0),
            category: ReplaceCategory::parse(&cat)
                .ok_or_else(|| InstallError::Corrupt(format!("replace category {cat}")))?,
            model,
            folder,
            targets: serde_json::from_str(&targets)
                .map_err(|e| InstallError::Corrupt(e.to_string()))?,
            priority,
        });
    }
    Ok(out)
}

/// A free folder name for `model` (`gtaforge_rep_<model>`, `_` appended
/// while taken).
pub fn folder_name(model: &str, used: &BTreeSet<String>, game_root: &Path) -> String {
    let safe: String = model
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let mut name = format!("{FOLDER_PREFIX}{REP_PREFIX}{safe}");
    while used.contains(&format!("lml/{name}").to_ascii_lowercase())
        || game_root.join("lml").join(&name).exists()
    {
        name.push('_');
    }
    name
}

/// The install.xml of a replace folder: one `<FileReplacement>` per file in
/// `replace/`, name-only (verified R1/R2, A58) or with the `<GamePath>` of a
/// whole data file (verified R4 / R8, A62).
pub fn install_xml(title: &str, targets: &[(String, Option<String>)]) -> String {
    let script: String = title
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase();
    let script = if script.is_empty() {
        "replace".to_string()
    } else {
        script
    };
    let title = escape(title);
    let mut files = String::new();
    for (t, game_path) in targets {
        let gp = game_path
            .as_deref()
            .map(|g| format!("        <GamePath>{}</GamePath>\n", escape(g)))
            .unwrap_or_default();
        files.push_str(&format!(
            "      <FileReplacement>\n{gp}        <FilePath>replace/{}</FilePath>\n      </FileReplacement>\n",
            escape(t)
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<EasyInstall>\n  <Name>{title} (GTAForge)</Name>\n  <Author>GTAForge</Author>\n  <Version>1</Version>\n  <ResourceGroups>\n    <ResourceGroup name=\"{title}\" scriptName=\"{script}group\">\n      <Description>{title}</Description>\n      <Resources>\n        <Resource>{script}</Resource>\n      </Resources>\n    </ResourceGroup>\n  </ResourceGroups>\n  <Resources>\n    <Resource name=\"{title}\" scriptName=\"{script}\">\n{files}    </Resource>\n  </Resources>\n</EasyInstall>\n"
    )
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// One entry of the replace load order: `lml/` folder name, display name in
/// `mods.xml`, priority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderEntry {
    pub folder: String,
    pub name: String,
    pub priority: i64,
}

/// The journal step that writes `lml/mods.xml` with `entries` at the end of
/// `<LoadOrder>` in ascending priority. `None` when the file already has
/// that content.
pub fn mods_xml_op(
    game_root: &Path,
    work: &Path,
    entries: &[OrderEntry],
) -> Result<Option<Op>, InstallError> {
    let path = game_root.join("lml").join("mods.xml");
    let exists = path.is_file();
    let xml = if exists {
        fs::read_to_string(&path)?
    } else {
        crate::lml::EMPTY_MODS_XML.to_string()
    };
    let mut sorted = entries.to_vec();
    sorted.sort_by(|a, b| a.priority.cmp(&b.priority).then(a.folder.cmp(&b.folder)));
    let order: Vec<(String, String)> = sorted.into_iter().map(|e| (e.folder, e.name)).collect();
    let out = crate::lml::order_mods_xml(&xml, &order);
    if exists && out == xml {
        return Ok(None);
    }
    fs::create_dir_all(work)?;
    let p = work.join("mods.xml");
    fs::write(&p, out)?;
    Ok(Some(Op::Put {
        rel: "lml/mods.xml".into(),
        source: p,
        expected_replace: exists,
    }))
}

/// Display name of a replace folder in `mods.xml`.
pub fn order_name(model: &str, mod_name: &str) -> String {
    format!("{model} ({mod_name})")
}

/// A replace part of the batch, as far as conflicts and priorities need it.
#[derive(Debug, Clone)]
pub struct NewReplace<'a> {
    pub mod_id: &'a str,
    pub mod_name: &'a str,
    pub part_index: usize,
    pub detail: &'a ReplaceDetail,
}

/// Priorities for the new replace parts (same order as `new`): the next free
/// one (they win), or, when the user keeps the installed version, one below
/// the lowest installed part it conflicts with.
pub fn priorities(installed: &[InstalledReplace], new: &[NewReplace<'_>]) -> Vec<i64> {
    let mut next = installed.iter().map(|r| r.priority).max().unwrap_or(0) + 1;
    new.iter()
        .map(|n| {
            let targets = n.detail.targets();
            let lowest = installed
                .iter()
                .filter(|r| r.targets.iter().any(|t| targets.contains(t)))
                .map(|r| r.priority)
                .min();
            match lowest {
                Some(low) if n.detail.keep_installed => low - 1,
                _ => {
                    next += 1;
                    next - 1
                }
            }
        })
        .collect()
}

/// A game file replaced by more than one mod (batch or installed).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceConflict {
    pub model: String,
    pub category: ReplaceCategory,
    /// Game files both replace.
    pub files: Vec<String>,
    /// Batch parts: (mod id, mod name, part index).
    pub new_parts: Vec<ConflictPart>,
    /// Installed parts.
    pub installed: Vec<ConflictPart>,
    /// Answer key (stored under `variant:`) for "keep installed".
    pub answer_key: String,
    /// The user keeps the installed version.
    pub keep_installed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictPart {
    pub mod_id: String,
    pub mod_name: String,
    pub part_index: usize,
}

/// Conflicts of the batch's replace parts with installed ones and with each
/// other. Within the batch the later mod wins (the order of the batch).
pub fn conflicts(installed: &[InstalledReplace], new: &[NewReplace<'_>]) -> Vec<ReplaceConflict> {
    let mut by_model: BTreeMap<String, ReplaceConflict> = BTreeMap::new();
    for (i, n) in new.iter().enumerate() {
        let targets = n.detail.targets();
        let inst: Vec<&InstalledReplace> = installed
            .iter()
            .filter(|r| r.targets.iter().any(|t| targets.contains(t)))
            .collect();
        let others: Vec<&NewReplace<'_>> = new
            .iter()
            .enumerate()
            .filter(|(j, o)| *j != i && o.detail.targets().iter().any(|t| targets.contains(t)))
            .map(|(_, o)| o)
            .collect();
        if inst.is_empty() && others.is_empty() {
            continue;
        }
        let mut files: BTreeSet<String> = BTreeSet::new();
        for r in &inst {
            files.extend(r.targets.iter().filter(|t| targets.contains(*t)).cloned());
        }
        for o in &others {
            files.extend(o.detail.targets().intersection(&targets).cloned());
        }
        let c = by_model
            .entry(n.detail.model.clone())
            .or_insert_with(|| ReplaceConflict {
                model: n.detail.model.clone(),
                category: n.detail.category,
                files: Vec::new(),
                new_parts: Vec::new(),
                installed: Vec::new(),
                answer_key: format!(
                    "{}{}",
                    crate::answers::VARIANT,
                    crate::handlers::replace::winner_key(&n.detail.model)
                ),
                keep_installed: false,
            });
        for f in files {
            if !c.files.contains(&f) {
                c.files.push(f);
            }
        }
        let part = ConflictPart {
            mod_id: n.mod_id.to_string(),
            mod_name: n.mod_name.to_string(),
            part_index: n.part_index,
        };
        if !c.new_parts.contains(&part) {
            c.new_parts.push(part);
        }
        c.keep_installed |= n.detail.keep_installed && !inst.is_empty();
        for r in inst {
            let p = ConflictPart {
                mod_id: r.mod_id.clone(),
                mod_name: r.mod_name.clone(),
                part_index: r.part_index,
            };
            if !c.installed.contains(&p) {
                c.installed.push(p);
            }
        }
    }
    by_model.into_values().collect()
}

/// A replaced model as the Garage shows it: every installed mod that
/// replaces it, the winner last.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplacedModel {
    pub model: String,
    pub category: ReplaceCategory,
    /// Lowest priority first; the last one is used in the game.
    pub parts: Vec<InstalledReplace>,
}

/// Installed replacements grouped by model.
pub fn replaced_models(db: &Db) -> Result<Vec<ReplacedModel>, InstallError> {
    let mut by: BTreeMap<(ReplaceCategory, String), Vec<InstalledReplace>> = BTreeMap::new();
    for r in installed_replaces(db)? {
        by.entry((r.category, r.model.clone())).or_default().push(r);
    }
    Ok(by
        .into_iter()
        .map(|((category, model), parts)| ReplacedModel {
            model,
            category,
            parts,
        })
        .collect())
}

/// A prepared "make this the winner" change.
#[derive(Debug)]
pub struct PreparedWinner {
    pub plan: Plan,
    mod_id: String,
    part_index: usize,
    priority: i64,
}

/// Makes the replace part `(mod_id, part_index)` the one the game uses: it
/// gets the highest priority and `mods.xml` is rewritten. `Ok(None)` when it
/// already wins.
pub fn prepare_set_winner(
    db: &Db,
    game_root: &Path,
    work: &Path,
    mod_id: &str,
    part_index: usize,
) -> Result<Option<PreparedWinner>, InstallError> {
    let mut all = installed_replaces(db)?;
    let Some(pos) = all
        .iter()
        .position(|r| r.mod_id == mod_id && r.part_index == part_index)
    else {
        return Err(InstallError::NotInstalled(format!("{mod_id}#{part_index}")));
    };
    let max = all.iter().map(|r| r.priority).max().unwrap_or(0);
    let is_top = all[pos].priority == max && all.iter().filter(|r| r.priority == max).count() == 1;
    if is_top {
        return Ok(None);
    }
    all[pos].priority = max + 1;
    let entries: Vec<OrderEntry> = all
        .iter()
        .map(|r| OrderEntry {
            folder: r.lml_name().to_string(),
            name: order_name(&r.model, &r.mod_name),
            priority: r.priority,
        })
        .collect();
    let ops: Vec<Op> = mods_xml_op(game_root, work, &entries)?
        .into_iter()
        .collect();
    Ok(Some(PreparedWinner {
        plan: Plan {
            kind: "replace-winner".into(),
            label: format!("{} ({})", all[pos].model, all[pos].mod_name),
            ops,
            data_folders: Vec::new(),
        },
        mod_id: mod_id.to_string(),
        part_index,
        priority: max + 1,
    }))
}

/// Applies a prepared winner change through `apply` (the journal) and
/// stores the new priority.
pub fn commit_set_winner(
    db: &Db,
    apply: impl FnOnce(&Plan) -> Result<String, crate::journal::JournalError>,
    p: PreparedWinner,
) -> Result<(), InstallError> {
    if !p.plan.ops.is_empty() {
        apply(&p.plan)?;
    }
    db.conn.execute(
        "UPDATE replace_part SET priority = ?1 WHERE mod_id = ?2 AND part_index = ?3",
        params![p.priority, p.mod_id, p.part_index as i64],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handlers::replace::ReplaceFile;

    fn detail(model: &str, targets: &[&str], keep: bool) -> ReplaceDetail {
        ReplaceDetail {
            category: ReplaceCategory::Vehicle,
            model: model.into(),
            files: targets
                .iter()
                .map(|t| ReplaceFile {
                    rel: format!("x/{t}"),
                    target: (*t).into(),
                    game_path: None,
                    inner: None,
                })
                .collect(),
            keep_installed: keep,
        }
    }

    fn inst(id: &str, model: &str, targets: &[&str], priority: i64) -> InstalledReplace {
        InstalledReplace {
            mod_id: id.into(),
            mod_name: id.into(),
            part_index: 0,
            category: ReplaceCategory::Vehicle,
            model: model.into(),
            folder: format!("lml/gtaforge_rep_{model}"),
            targets: targets.iter().map(|t| (*t).to_string()).collect(),
            priority,
        }
    }

    #[test]
    fn new_parts_win_unless_the_user_keeps_the_installed_one() {
        let installed = [
            inst("a", "adder", &["adder.yft"], 3),
            inst("b", "adder", &["adder.yft"], 5),
        ];
        let wins = detail("adder", &["adder.yft"], false);
        let keeps = detail("adder", &["adder.yft"], true);
        let other = detail("pony2", &["pony2.yft"], true);
        let new = [
            NewReplace {
                mod_id: "n1",
                mod_name: "n1",
                part_index: 0,
                detail: &wins,
            },
            NewReplace {
                mod_id: "n2",
                mod_name: "n2",
                part_index: 0,
                detail: &keeps,
            },
            NewReplace {
                mod_id: "n3",
                mod_name: "n3",
                part_index: 0,
                detail: &other,
            },
        ];
        assert_eq!(priorities(&installed, &new), [6, 2, 7]);
        let c = conflicts(&installed, &new);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].model, "adder");
        assert_eq!(c[0].files, ["adder.yft"]);
        assert_eq!(c[0].new_parts.len(), 2);
        assert_eq!(c[0].installed.len(), 2);
        assert!(c[0].keep_installed);
        assert_eq!(c[0].answer_key, "variant:replace:adder:winner");
    }

    #[test]
    fn batch_parts_conflict_with_each_other() {
        let a = detail("adder", &["adder.yft", "adder.ytd"], false);
        let b = detail("adder", &["adder.ytd"], false);
        let new = [
            NewReplace {
                mod_id: "a",
                mod_name: "A",
                part_index: 0,
                detail: &a,
            },
            NewReplace {
                mod_id: "b",
                mod_name: "B",
                part_index: 1,
                detail: &b,
            },
        ];
        let c = conflicts(&[], &new);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].files, ["adder.ytd"]);
        assert!(c[0].installed.is_empty());
        assert_eq!(priorities(&[], &new), [1, 2], "later in the batch wins");
    }

    #[test]
    fn install_xml_is_name_only() {
        let x = install_xml("w_sb_smgmk2", &[("w_sb_smgmk2.ydr".into(), None)]);
        assert!(x.contains("<FilePath>replace/w_sb_smgmk2.ydr</FilePath>"));
        assert!(!x.contains("<GamePath>"));
        assert!(x.contains("scriptName=\"wsbsmgmk2\""));
        // A whole data file carries its confirmed game path (R4 / R8).
        let x = install_xml(
            "weapons.meta",
            &[(
                "weapons.meta".into(),
                Some("update:/common/data/ai/weapons.meta".into()),
            )],
        );
        assert!(x.contains(
            "<GamePath>update:/common/data/ai/weapons.meta</GamePath>\n        <FilePath>replace/weapons.meta</FilePath>"
        ));
    }

    #[test]
    fn folder_names_are_unique() {
        let dir = tempfile::tempdir().expect("tmp");
        let mut used = BTreeSet::new();
        assert_eq!(
            folder_name("Adder", &used, dir.path()),
            "gtaforge_rep_adder"
        );
        used.insert("lml/gtaforge_rep_adder".into());
        assert_eq!(
            folder_name("adder", &used, dir.path()),
            "gtaforge_rep_adder_"
        );
    }
}
