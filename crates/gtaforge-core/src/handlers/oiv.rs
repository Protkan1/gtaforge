//! OIV install packages (M6a, NaturalVision Evolved).
//!
//! A package GTAForge can install as a whole (`crate::oiv::installable`)
//! becomes one part. Packages the map handler builds as a pack (A39) and
//! packages of model replacements (M5) stay with those handlers. Optional
//! add-ons are listed for now (made selectable in a later M6a step); the
//! author's uninstallers are never used, because Geri Al undoes an install.

use crate::engine::{Choice, Claim, Handler, Note, PartDetail, PartKind, Question};
use crate::modtree::ModTree;
use crate::oiv::{self, Role};

/// Score of an installable package: every step is mapped from its own
/// `assembly.xml`.
const SCORE: u8 = 90;

#[derive(Debug, Default)]
pub struct OivHandler {
    /// The mod's stored answers below `answers::VARIANT` (A89 movies).
    pub choices: std::collections::BTreeMap<String, String>,
}

/// A ReShade build in the mod outside its OIV packages (NVE's `dxgi.asi`).
pub fn reshade_build(tree: &ModTree) -> Option<String> {
    let dirs: Vec<String> = tree
        .oiv_dirs()
        .iter()
        .map(|d| format!("{}/", d.to_ascii_lowercase()))
        .collect();
    tree.files
        .iter()
        .filter(|f| {
            let l = f.rel.to_ascii_lowercase();
            (l.ends_with(".asi") || l.ends_with(".dll"))
                && !dirs.iter().any(|d| l.starts_with(d.as_str()))
                && f.size < 64 << 20
        })
        .find(|f| std::fs::read(tree.path(&f.rel)).is_ok_and(|b| crate::reshade::is_reshade(&b)))
        .map(|f| f.rel.clone())
}

/// `11. White Street Lights` → `white_street_lights`.
fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_string()
}

/// `INSTALL - Darker Nights.oiv` → `Darker Nights`.
fn install_name(name: &str) -> String {
    let stem = name
        .strip_suffix(".oiv")
        .or_else(|| name.strip_suffix(".OIV"))
        .unwrap_or(name);
    let lower = stem.to_ascii_lowercase();
    match lower.strip_prefix("install") {
        Some(rest) => stem[stem.len() - rest.len()..]
            .trim_start_matches([' ', '-', '_'])
            .to_string(),
        None => stem.to_string(),
    }
}

/// `12. Spring Season Pack` → `Spring Season Pack`.
fn without_number(name: &str) -> &str {
    let t = name.trim_start_matches(|c: char| c.is_ascii_digit());
    if t.len() == name.len() {
        return name;
    }
    t.trim_start_matches(['.', ' ', '-', ')'])
}

/// The optional add-ons of the mod, with the user's ticks (M6a).
pub fn addons(
    tree: &ModTree,
    choices: &std::collections::BTreeMap<String, String>,
    layouts: Option<&(Vec<String>, String)>,
) -> Vec<oiv::Addon> {
    let mut list: Vec<(oiv::Addon, std::collections::BTreeSet<String>)> = Vec::new();
    for dir in tree.oiv_dirs() {
        if oiv::role(&dir) != Role::Optional {
            continue;
        }
        let parts: Vec<&str> = dir.split('/').collect();
        let Some(at) = parts
            .iter()
            .position(|p| oiv::is_addon_folder(&p.to_ascii_lowercase()))
        else {
            continue;
        };
        let group = parts.get(at + 1).copied().unwrap_or_default().to_string();
        let file = parts.last().copied().unwrap_or_default();
        let parent = parts[parts.len().saturating_sub(2)];
        let name = install_name(file);
        // A variant in its own folder named like the group's package
        // (`… - Vanilla Sirens/INSTALL - … Sounds Pack.oiv`) goes by its folder.
        let title = if parent != group && name.eq_ignore_ascii_case(without_number(&group)) {
            parent.to_string()
        } else {
            name
        };
        // An add-on for another layout of the mod is not offered (M4.5b).
        if let Some((tags, chosen)) = layouts {
            let for_layouts = addon_layouts(&title, tags);
            if !for_layouts.is_empty() && !for_layouts.contains(chosen) {
                continue;
            }
        }
        let pkg = oiv::read_addon(tree, &dir);
        let blocked = match &pkg {
            None => Some("oiv_addon_unreadable"),
            Some(_) if taken_elsewhere(tree, &dir) => Some("oiv_addon_blocked"),
            Some(p) if p.is_empty() => Some("oiv_addon_empty"),
            Some(p) if !p.blocking().is_empty() => Some("oiv_addon_blocked"),
            // GTAForge manages the gameconfig itself (A32).
            Some(p)
                if p.replacements
                    .iter()
                    .any(|r| r.target.file_name().eq_ignore_ascii_case("gameconfig.xml")) =>
            {
                Some("oiv_addon_gameconfig")
            }
            Some(_) => None,
        };
        let touches = pkg.as_ref().map(oiv::touches).unwrap_or_default();
        list.push((
            oiv::Addon {
                slug: slug(&title),
                title,
                group: group.clone(),
                selected: blocked.is_none()
                    && choices
                        .get(&oiv::addon_key(&dir))
                        .is_some_and(|v| v == "on"),
                conflicts: Vec::new(),
                blocked: blocked.map(str::to_string),
                dir,
            },
            touches,
        ));
    }
    let n = list.len();
    for i in 0..n {
        for j in 0..n {
            if i == j {
                continue;
            }
            let (a, ta) = &list[i];
            let (b, tb) = &list[j];
            if a.group == b.group || !ta.is_disjoint(tb) {
                let d = b.dir.clone();
                list[i].0.conflicts.push(d);
            }
        }
    }
    // Two ticked add-ons that cannot go together: the first one stays.
    let mut chosen: Vec<String> = Vec::new();
    for (a, _) in &mut list {
        if a.selected && a.conflicts.iter().any(|c| chosen.contains(c)) {
            a.selected = false;
        }
        if a.selected {
            chosen.push(a.dir.clone());
        }
    }
    list.into_iter().map(|(a, _)| a).collect()
}

/// Main packages that are layouts of one mod: in one folder, names that
/// start with the same two words, and each changes a game file, game-root
/// file or pack another one changes (parts of one mod, `Part One` and
/// `Part Two`, change different files). M4.5b.
fn variant_groups(mains: &[oiv::Package]) -> Vec<Vec<usize>> {
    let mut buckets: std::collections::BTreeMap<(String, String), Vec<usize>> =
        std::collections::BTreeMap::new();
    for (i, p) in mains.iter().enumerate() {
        let folder = p
            .dir
            .rsplit_once('/')
            .map_or("", |(f, _)| f)
            .to_ascii_lowercase();
        let words: Vec<String> = p
            .title
            .split_whitespace()
            .take(2)
            .map(str::to_ascii_lowercase)
            .collect();
        if words.len() == 2 {
            buckets
                .entry((folder, words.join(" ")))
                .or_default()
                .push(i);
        }
    }
    let touches: Vec<std::collections::BTreeSet<String>> = mains.iter().map(oiv::touches).collect();
    let mut out = Vec::new();
    for list in buckets.into_values().filter(|v| v.len() > 1) {
        let all_overlap = list.iter().all(|&a| {
            list.iter()
                .any(|&b| a != b && !touches[a].is_disjoint(&touches[b]))
        });
        if all_overlap {
            out.push(list);
        }
    }
    out
}

/// `East (V3)` → `east`; `South-East (V1)` → `southeast`.
fn tag_of(s: &str) -> String {
    let mut out = String::new();
    let mut depth = 0u32;
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if depth == 0 && c.is_ascii_alphanumeric() => out.push(c.to_ascii_lowercase()),
            _ => {}
        }
    }
    out
}

/// What tells the layouts apart: each title without the words all of them
/// share, as a tag (`Liberty City V Remix East (V3)` → `east`).
fn variant_tags(options: &[oiv::Variant]) -> Vec<String> {
    let words: Vec<Vec<&str>> = options
        .iter()
        .map(|v| v.title.split_whitespace().collect())
        .collect();
    let shared = (0..)
        .take_while(|&n| {
            words.iter().all(|w| {
                w.len() > n
                    && w[n].eq_ignore_ascii_case(words[0].get(n).copied().unwrap_or_default())
            })
        })
        .count();
    words
        .iter()
        .map(|w| tag_of(&w[shared..].join(" ")))
        .collect()
}

/// The layouts an add-on is for, from its name (`Bridges for Liberty City
/// V Remix East`, `French Riviera for LC South-East or East`): the longest
/// tag each alternative after the last ` for ` ends with. Empty: for any.
fn addon_layouts(title: &str, tags: &[String]) -> Vec<String> {
    let lower = title.to_ascii_lowercase();
    let Some(at) = lower.rfind(" for ") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for alt in lower[at + 5..]
        .split(" or ")
        .flat_map(|a| a.split(['&', ',']))
    {
        let t = tag_of(alt);
        if let Some(best) = tags
            .iter()
            .filter(|g| !g.is_empty() && t.ends_with(g.as_str()))
            .max_by_key(|g| g.len())
            && !out.contains(best)
        {
            out.push(best.clone());
        }
    }
    out
}

/// Whether another handler installs the package in `dir`.
fn taken_elsewhere(tree: &ModTree, dir: &str) -> bool {
    crate::handlers::replace::replace_package(tree, dir)
        || crate::handlers::map::map_package(tree, dir)
}

impl Handler for OivHandler {
    fn id(&self) -> &'static str {
        "oiv"
    }

    fn detect(&self, tree: &ModTree) -> Vec<Claim> {
        let mut mains: Vec<oiv::Package> = Vec::new();
        let mut refused: Vec<Claim> = Vec::new();
        let mut works: Option<bool> = None;
        for dir in tree.oiv_dirs() {
            if oiv::role(&dir) != Role::Main || taken_elsewhere(tree, &dir) {
                continue;
            }
            // Answers come without the `variant:` prefix (`with_prefix`).
            let movies = self
                .choices
                .get(&oiv::movies_key(&dir))
                .is_some_and(|v| v == "install");
            let Some(mut pkg) = oiv::read_with(tree, &dir, movies) else {
                continue;
            };
            if pkg
                .replacements
                .iter()
                .any(|r| oiv::is_shader(r.target.file_name()))
            {
                let known = *works.get_or_insert_with(|| known_to_work(tree));
                let choice = self
                    .choices
                    .get(&oiv::shaders_key(&dir))
                    .map(String::as_str);
                oiv::mark_shaders(&mut pkg, choice, known);
            }
            if pkg.for_enhanced {
                // GTAForge installs for Legacy only.
                let mut c = claim(tree, &dir, pkg);
                c.blocker = Some(Note::new("oiv_for_enhanced", &[]));
                refused.push(c);
                continue;
            }
            if let Some(edits) = data_edits(&pkg) {
                // The package edits the inside of a game data file: not
                // done yet (release blockers); say so plainly, install nothing.
                let mut c = claim(tree, &dir, pkg);
                c.blocker = Some(Note::new("oiv_data_edit", &[&edits]));
                refused.push(c);
                continue;
            }
            if pkg.is_empty() || !pkg.blocking().is_empty() {
                continue;
            }
            mains.push(pkg);
        }
        // M4.5b: layouts of one mod; the user picks one.
        let mut asked: Vec<(usize, Question)> = Vec::new();
        let mut alternatives: Vec<(usize, Vec<crate::engine::Ignored>)> = Vec::new();
        let mut dropped = vec![false; mains.len()];
        let mut tags: Option<(Vec<String>, String)> = None;
        for group in variant_groups(&mains) {
            let key = oiv::variant_key(&mains[group[0]].dir);
            let options: Vec<oiv::Variant> = group
                .iter()
                .map(|&i| oiv::Variant {
                    dir: mains[i].dir.clone(),
                    title: mains[i].title.clone(),
                })
                .collect();
            let chosen = self
                .choices
                .get(&key)
                .and_then(|c| group.iter().copied().find(|&i| mains[i].dir == *c))
                .or_else(|| addon_default(&mains, &group));
            let group_tags = variant_tags(&options);
            match chosen {
                Some(keep) => {
                    let mut extra = Vec::new();
                    for &i in group.iter().filter(|&&i| i != keep) {
                        dropped[i] = true;
                        let prefix = format!("{}/", mains[i].dir.to_ascii_lowercase());
                        extra.extend(
                            tree.files
                                .iter()
                                .filter(|f| f.rel.to_ascii_lowercase().starts_with(&prefix))
                                .map(|f| crate::engine::Ignored {
                                    rel: f.rel.clone(),
                                    reason: Note::new("oiv_variant_other", &[&mains[i].title]),
                                }),
                        );
                    }
                    let at = group.iter().position(|&i| i == keep).unwrap_or_default();
                    tags.get_or_insert((group_tags.clone(), group_tags[at].clone()));
                    mains[keep].variants = options;
                    mains[keep].variant_key = Some(key);
                    alternatives.push((keep, extra));
                }
                None => {
                    for &i in &group {
                        asked.push((
                            i,
                            Question {
                                key: format!("{}{key}", crate::answers::VARIANT),
                                code: "oiv_choose_variant".into(),
                                options: options
                                    .iter()
                                    .map(|v| Choice {
                                        id: v.dir.clone(),
                                        label: Note::new("oiv_variant", &[&v.title]),
                                    })
                                    .collect(),
                                suggested: None,
                            },
                        ));
                    }
                }
            }
        }
        // The chosen layout goes first: the mod's add-ons and settings
        // come with the first package.
        let mut order: Vec<usize> = (0..mains.len()).filter(|&i| !dropped[i]).collect();
        order.sort_by_key(|i| {
            (
                !alternatives.iter().any(|(k, _)| k == i),
                !asked.iter().any(|(k, _)| k == i),
            )
        });
        let mut slots: Vec<Option<oiv::Package>> = mains.into_iter().map(Some).collect();
        let mut out = Vec::new();
        for i in order {
            let Some(mut pkg) = slots[i].take() else {
                continue;
            };
            let dir = pkg.dir.clone();
            // A92: the mod's own ReShade build goes with the first package.
            if out.is_empty()
                && let Some(source) = reshade_build(tree)
            {
                let used = self
                    .choices
                    .get(&oiv::reshade_build_key(&dir))
                    .is_some_and(|v| v == "use");
                pkg.reshade_build = Some(oiv::ReShadeBuild { source, used });
            }
            // A95: a game-root program that names the game's settings file.
            pkg.settings_fields = pkg
                .root_files
                .iter()
                .filter(|f| {
                    let l = f.dest.to_ascii_lowercase();
                    l.ends_with(".asi") || l.ends_with(".dll")
                })
                .filter_map(|f| std::fs::read(tree.path(&f.source)).ok())
                .filter_map(|b| crate::game_settings::fields_named(&b))
                .reduce(|mut a, b| {
                    for f in b {
                        if !a.contains(&f) {
                            a.push(f);
                        }
                    }
                    a
                });
            // The mod's optional add-ons, ticked one by one (M6a); with a
            // chosen layout, only the add-ons for it (M4.5b).
            if out.is_empty() {
                pkg.addons = addons(tree, &self.choices, tags.as_ref());
            }
            // A94: the mod's documents ask for in-game MSAA off.
            if out.is_empty()
                && let Some(document) = crate::game_settings::asks_msaa_off(tree)
            {
                let turn_off = self
                    .choices
                    .get(&oiv::msaa_key(&dir))
                    .is_none_or(|v| v != crate::game_settings::KEEP);
                pkg.msaa_off = Some(oiv::MsaaOff { document, turn_off });
            }
            // A135: ReShade presets among the files for the game folder.
            let presets: Vec<String> = pkg
                .root_files
                .iter()
                .filter(|f| !f.dest.contains('/') && f.dest.to_ascii_lowercase().ends_with(".ini"))
                .filter(|f| {
                    tree.read_text(&f.source, 1 << 20)
                        .is_ok_and(|t| crate::reshade::is_preset(&t))
                })
                .map(|f| f.dest.clone())
                .collect();
            if !presets.is_empty() {
                let chosen = match self.choices.get(&oiv::preset_key(&dir)) {
                    Some(v) if v == oiv::PRESET_KEEP => String::new(),
                    Some(v) if presets.iter().any(|p| p == v) => v.clone(),
                    // The mod's "original" look first, else its first preset.
                    _ => presets
                        .iter()
                        .find(|p| p.to_ascii_lowercase().contains("original"))
                        .unwrap_or(&presets[0])
                        .clone(),
                };
                pkg.reshade_preset = Some(oiv::PresetChoice {
                    options: presets,
                    chosen,
                });
            }
            let mut c = claim(tree, &dir, pkg);
            if let Some((_, q)) = asked.iter().find(|(k, _)| *k == i) {
                c.question = Some(q.clone());
            }
            if let Some((_, extra)) = alternatives.iter_mut().find(|(k, _)| *k == i) {
                c.ignored.append(extra);
            }
            out.push(c);
        }
        out.append(&mut refused);
        // One mod with a package for each game edition (Improved Seminole):
        // the same title twice reads "(Legacy)" / "(Enhanced)".
        let enhanced = |c: &Claim| matches!(&c.detail, PartDetail::Oiv(p) if p.for_enhanced);
        let twins: Vec<String> = out
            .iter()
            .filter(|c| enhanced(c))
            .map(|c| c.title.clone())
            .filter(|t| out.iter().any(|o| !enhanced(o) && o.title == *t))
            .collect();
        for c in &mut out {
            if twins.contains(&c.title) {
                let tag = if enhanced(c) { "Enhanced" } else { "Legacy" };
                c.title = format!("{} ({tag})", c.title);
            }
        }
        // The files of the optional add-ons and of the author's
        // uninstallers belong to the mod, not to "unrecognised" (T1); so do
        // loose files in the mod's add-on folders (`EXTRAS/…`, M4.5b).
        if let Some(first) = out.first_mut() {
            let taken: std::collections::BTreeSet<String> =
                first.files.iter().map(|f| f.to_ascii_lowercase()).collect();
            first.ignored.extend(
                tree.files
                    .iter()
                    .filter(|f| {
                        let l = f.rel.to_ascii_lowercase();
                        oiv::in_addon_folder(&l)
                            && !taken.contains(&l)
                            && !tree
                                .oiv_dirs()
                                .iter()
                                .any(|d| l.starts_with(&format!("{}/", d.to_ascii_lowercase())))
                    })
                    .map(|f| crate::engine::Ignored {
                        rel: f.rel.clone(),
                        reason: Note::new("oiv_extra_file", &[]),
                    }),
            );
            for d in tree.oiv_dirs() {
                let code = match oiv::role(&d) {
                    Role::Optional => "oiv_optional_file",
                    Role::Uninstall => "oiv_uninstall_file",
                    Role::Main => continue,
                };
                let prefix = format!("{}/", d.to_ascii_lowercase());
                first.ignored.extend(
                    tree.files
                        .iter()
                        .filter(|f| f.rel.to_ascii_lowercase().starts_with(&prefix))
                        .map(|f| crate::engine::Ignored {
                            rel: f.rel.clone(),
                            reason: Note::new(code, &[]),
                        }),
                );
            }
        }
        out
    }

    fn notes(&self, tree: &ModTree) -> Vec<Note> {
        let dirs = tree.oiv_dirs();
        let main_taken = dirs.iter().any(|d| {
            oiv::role(d) == Role::Main && !taken_elsewhere(tree, d) && oiv::installable(tree, d)
        });
        if !main_taken {
            return Vec::new();
        }
        let optional = dirs
            .iter()
            .filter(|d| oiv::role(d) == Role::Optional)
            .count();
        let uninstall = dirs
            .iter()
            .filter(|d| oiv::role(d) == Role::Uninstall)
            .count();
        let mut out = Vec::new();
        if optional > 0 {
            out.push(Note::new("oiv_optional_listed", &[&optional.to_string()]));
        }
        if uninstall > 0 {
            out.push(Note::new("oiv_uninstall_unused", &[&uninstall.to_string()]));
        }
        out
    }
}

/// Codes [`annotate`] owns (recomputed on every call).
const GAME_NOTES: &[&str] = &["oiv_root_kept", "oiv_tool_kept", "oiv_settings_kept"];

/// Compares the package's game-root files with the game folder: files the
/// user already has are kept, also the same tool under another name (A90),
/// and the settings of a program that stays out (A99). A package that
/// would install nothing else is left out as a whole.
pub fn annotate(game_root: &std::path::Path, batch: &mut [crate::mod_install::BatchMod]) {
    use crate::tool_family::Kept;
    for m in batch.iter_mut() {
        let tree = &m.tree;
        for c in &mut m.analysis.claims {
            let PartDetail::Oiv(pkg) = &c.detail else {
                continue;
            };
            c.infos.retain(|n| !GAME_NOTES.contains(&n.code.as_str()));
            let files: Vec<(String, std::path::PathBuf)> = pkg
                .root_files
                .iter()
                .map(|f| (f.dest.clone(), tree.path(&f.source)))
                .collect();
            let kept = crate::tool_family::kept_files(game_root, &files);
            let mut same = Vec::new();
            let mut settings = Vec::new();
            let mut notes = Vec::new();
            for (dest, why) in &kept {
                match why {
                    Kept::SameName => same.push(dest.as_str()),
                    Kept::WithKept => settings.push(dest.as_str()),
                    Kept::SameTool(user) => notes.push(Note::new("oiv_tool_kept", &[user, dest])),
                }
            }
            if !same.is_empty() {
                c.infos
                    .push(Note::new("oiv_root_kept", &[&same.join(", ")]));
            }
            c.infos.extend(notes);
            if !settings.is_empty() {
                c.infos
                    .push(Note::new("oiv_settings_kept", &[&settings.join(", ")]));
            }
            let nothing_else = pkg.packs.is_empty()
                && pkg.replacements.is_empty()
                && pkg.deletes.is_empty()
                && !pkg.root_files.is_empty()
                && kept.len() == pkg.root_files.len();
            if nothing_else && c.blocker.is_none() {
                let list: Vec<&str> = kept.iter().map(|(d, _)| d.as_str()).collect();
                c.blocker = Some(Note::new("foreign_kept", &[&list.join(", ")]));
            } else if !nothing_else && c.blocker.as_ref().is_some_and(|b| b.code == "foreign_kept")
            {
                c.blocker = None;
            }
        }
    }
}

/// Is a file of the mod in `known-issues.json` as tested and working?
fn known_to_work(tree: &ModTree) -> bool {
    let list: Vec<crate::compat::KnownIssue> = crate::compat::known_issues()
        .into_iter()
        .filter(|i| i.verdict == crate::compat::Verdict::Works)
        .collect();
    if list.is_empty() {
        return false;
    }
    let mine = crate::compat::tree_hashes_sized(
        tree,
        &crate::compat::sizes_of(list.iter().map(|i| i.size)),
    );
    list.iter()
        .any(|i| mine.iter().any(|h| h.eq_ignore_ascii_case(&i.sha256)))
}

/// Owner rule (2026-12-19, Thor props): when exactly one version of a
/// choice replaces no game file and every other one does, that version is
/// chosen until the user picks another (the replace props crashed with
/// Superman V2, A113). The choice stays visible and can be changed.
fn addon_default(mains: &[oiv::Package], group: &[usize]) -> Option<usize> {
    let clean: Vec<usize> = group
        .iter()
        .copied()
        .filter(|&i| mains[i].replacements.is_empty() && !mains[i].packs.is_empty())
        .collect();
    let [one] = clean.as_slice() else {
        return None;
    };
    group
        .iter()
        .all(|&i| i == *one || !mains[i].replacements.is_empty())
        .then_some(*one)
}

/// The game data files a package edits inside (`<xml>` / `<text>` steps
/// other than `dlclist.xml`), or `None` when it edits none.
pub(crate) fn data_edits(pkg: &oiv::Package) -> Option<String> {
    let mut files: Vec<&str> = pkg
        .skipped
        .iter()
        .filter(|s| s.code == "oiv_skip_xml" || s.code == "oiv_skip_text")
        .map(|s| s.what.rsplit('/').next().unwrap_or(&s.what))
        .collect();
    files.sort_unstable();
    files.dedup();
    (!files.is_empty()).then(|| files.join(", "))
}

fn claim(tree: &ModTree, dir: &str, pkg: oiv::Package) -> Claim {
    let assembly = if dir.is_empty() {
        "assembly.xml".to_string()
    } else {
        format!("{dir}/assembly.xml")
    };
    let mut files: Vec<String> = pkg
        .packs
        .iter()
        .map(|p| p.source.clone())
        .chain(pkg.replacements.iter().map(|r| r.source.clone()))
        .chain(pkg.root_files.iter().map(|r| r.source.clone()))
        .collect();
    files.push(assembly);
    files.sort();
    files.dedup();
    // Files of the package nothing installs (launchers, skipped steps):
    // the package still owns them, so nothing else claims them.
    let inside = |rel: &str| {
        dir.is_empty()
            || rel
                .to_ascii_lowercase()
                .starts_with(&format!("{}/", dir.to_ascii_lowercase()))
    };
    let mut ignored: Vec<crate::engine::Ignored> = tree
        .files
        .iter()
        .filter(|f| inside(&f.rel) && files.binary_search(&f.rel).is_err())
        .map(|f| crate::engine::Ignored {
            rel: f.rel.clone(),
            reason: Note::new("oiv_file_unused", &[]),
        })
        .collect();
    let by_path = pkg
        .replacements
        .iter()
        .filter(|r| matches!(r.target, oiv::Target::GamePath(_)))
        .count();
    let evidence = vec![Note::new(
        "oiv_package_plan",
        &[
            &pkg.packs.len().to_string(),
            &pkg.replacements.len().to_string(),
            &by_path.to_string(),
            &pkg.root_files.len().to_string(),
        ],
    )];
    let mut infos = Vec::new();
    let unregistered: Vec<&str> = pkg
        .registered
        .iter()
        .filter(|r| !pkg.packs.iter().any(|p| p.name.eq_ignore_ascii_case(r)))
        .map(String::as_str)
        .collect();
    if !pkg.registered.is_empty() {
        infos.push(Note::new(
            "oiv_dlclist_as_lml",
            &[&pkg.registered.len().to_string()],
        ));
    }
    if !unregistered.is_empty() {
        infos.push(Note::new(
            "oiv_registered_elsewhere",
            &[&unregistered.join(", ")],
        ));
    }
    for l in &pkg.launchers {
        infos.push(Note::new("oiv_launcher_unused", &[l]));
    }
    if !pkg.deletes.is_empty() {
        infos.push(Note::new(
            "oiv_deletes_set_aside",
            &[&pkg.deletes.join(", ")],
        ));
    }
    // A heavy graphics mod: it replaces the game's shaders. When it also
    // brings DLSS / FSR libraries, the note says where to turn them on.
    let shaders = pkg
        .replacements
        .iter()
        .any(|r| r.target.file_name().to_ascii_lowercase().ends_with(".fxc"));
    let upscaler = pkg.root_files.iter().any(|f| {
        let n = f
            .dest
            .rsplit('/')
            .next()
            .unwrap_or(&f.dest)
            .to_ascii_lowercase();
        n.starts_with("nvngx_dlss") || n.starts_with("amd_fidelityfx") || n.starts_with("libxess")
    });
    if shaders {
        infos.push(Note::new(
            if upscaler {
                "oiv_heavy_graphics_upscaler"
            } else {
                "oiv_heavy_graphics"
            },
            &[],
        ));
    }
    if pkg.settings_fields.is_some() {
        infos.push(Note::new("oiv_changes_game_settings", &[]));
    }
    // A115: sound packs in the package (engine sounds); the mod's other
    // copies of their files (FiveM resource, documentation) stay out.
    let sounds: Vec<String> = pkg
        .packs
        .iter()
        .filter_map(|p| crate::handlers::map::sound_facts_at(&tree.path(&p.source)))
        .flat_map(|d| d.sounds)
        .collect();
    if !sounds.is_empty() {
        infos.push(Note::new("sound_name", &[&sounds.join(", ")]));
        for i in crate::handlers::sound::copies(tree, &sounds, "") {
            if !ignored.iter().any(|x| x.rel == i.rel) {
                ignored.push(i);
            }
        }
    }
    // ReShade looks: the mod's notes may say Home, GTAForge's menu key is End
    // (M5c, Home opens the Rockstar menu).
    if pkg
        .root_files
        .iter()
        .any(|f| f.dest.to_ascii_lowercase().starts_with("reshade-shaders/"))
    {
        infos.push(Note::new("oiv_reshade_menu_end", &[]));
    }
    let mut warnings = Vec::new();
    if let Some(s) = &pkg.shaders {
        if s.known_works {
            infos.push(Note::new("oiv_shaders_known_works", &[]));
        } else {
            warnings.push(Note::new("oiv_shaders_warning", &[]));
        }
    }
    if !pkg.movies.is_empty() {
        let list: Vec<&str> = pkg.movies.iter().map(|m| m.shown.as_str()).collect();
        let code = if pkg.movies.iter().all(|m| m.installed) {
            "oiv_movie_installed"
        } else {
            "oiv_movie_left_out"
        };
        warnings.push(Note::new(code, &[&list.join(", ")]));
    }
    let mut skipped: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
    for s in &pkg.skipped {
        skipped.entry(&s.code).or_default().push(&s.what);
    }
    for (code, what) in skipped {
        let list = if what.len() > 3 {
            format!("{} … (+{})", what[..3].join(", "), what.len() - 3)
        } else {
            what.join(", ")
        };
        warnings.push(Note::new(code, &[&what.len().to_string(), &list]));
    }
    Claim {
        handler: "oiv".into(),
        kind: PartKind::OivPackage,
        title: pkg.title.clone(),
        files,
        ignored,
        score: SCORE,
        evidence,
        warnings,
        infos,
        needs: vec!["lml".into()],
        answered: None,
        question: None,
        blocker: None,
        detail: PartDetail::Oiv(Box::new(pkg)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modtree::{FileKind, ModFile};

    fn tree(files: &[(&str, &str)]) -> (tempfile::TempDir, ModTree) {
        let t = tempfile::tempdir().expect("tmp");
        let mut list = Vec::new();
        for (rel, body) in files {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("dir");
            std::fs::write(&p, body).expect("file");
            let kind = if rel.ends_with("assembly.xml") {
                FileKind::Xml {
                    root: "package".into(),
                }
            } else {
                FileKind::Other
            };
            list.push(ModFile {
                rel: (*rel).into(),
                size: body.len() as u64,
                kind,
            });
        }
        let tree = ModTree::from_files("id", "mod", t.path(), list);
        (t, tree)
    }

    const MAIN: &str = r#"<package><metadata><name>Fake Visual Pack</name></metadata><content>
  <archive path="update\update.rpf" type="RPF7">
    <add source="mod\clouds.xml">\common\data\clouds.xml</add>
    <text path="common\data\dlclist.xml"><insert where="Before" line="*x*">&lt;Item&gt;dlcpacks:/fake_one/&lt;/Item&gt;</insert></text>
  </archive>
  <add source="mod\fake_one\dlc.rpf">update\x64\dlcpacks\fake_one\dlc.rpf</add>
  <add source="mod\Fake.asi">Fake.asi</add>
  <add source="mod\go.bat">Start Fake.bat</add>
  <delete>d3d11.dll</delete>
</content></package>"#;

    #[test]
    fn a_package_that_edits_a_data_file_is_refused_plainly() {
        const EDIT: &str = r#"<package version="2.2" target="Five"><metadata><name>Edit</name></metadata><content>
  <add source="x/dlc.rpf">update/x64/dlcpacks/x/dlc.rpf</add>
  <archive path="update\update.rpf" createIfNotExist="True" type="RPF7">
    <xml path="common/data/levels/gta5/vehicles.meta">
      <replace xpath="/CVehicleModelInfo__InitDataList/InitDatas/Item[modelName='seminole']/audioNameHash">
        <audioNameHash>adder</audioNameHash>
      </replace>
    </xml>
    <text path="common/data/handling.meta"><insert where="Before" line="</HandlingData>">x</insert></text>
  </archive>
</content></package>"#;
        let (_t, tree) = tree(&[
            ("E.oiv/assembly.xml", EDIT),
            ("E.oiv/content/x/dlc.rpf", "p"),
        ]);
        let claims = OivHandler::default().detect(&tree);
        assert_eq!(claims.len(), 1);
        assert_eq!(
            claims[0].blocker,
            Some(Note::new(
                "oiv_data_edit",
                &["handling.meta, vehicles.meta"]
            ))
        );
    }

    #[test]
    fn a_new_pack_with_only_a_dlclist_entry_installs() {
        // The shape of "Improved Seminole" 2.2 (owner archive, 2026-12-18).
        const SEMI: &str = r#"<package version="2.2" target="Five"><metadata><name>Semi</name></metadata><content>
  <add source="sp_semi/dlc.rpf">update/x64/dlcpacks/sp_semi/dlc.rpf</add>
  <archive path="update\update.rpf" createIfNotExist="True" type="RPF7">
    <xml path="common/data/dlclist.xml">
      <add xpath="/SMandatoryPacksData/Paths" append="Last"><item>dlcpacks:/sp_semi/</item></add>
    </xml>
  </archive>
</content></package>"#;
        let enhanced = SEMI.replace(
            "<metadata>",
            "<gameversion>enhanced</gameversion><metadata>",
        );
        let (_t, tree) = tree(&[
            ("Legacy/S.oiv/assembly.xml", SEMI),
            ("Legacy/S.oiv/content/sp_semi/dlc.rpf", "p"),
            ("Enhanced/S.oiv/assembly.xml", &enhanced),
            ("Enhanced/S.oiv/content/sp_semi/dlc.rpf", "q"),
        ]);
        let claims = OivHandler::default().detect(&tree);
        assert_eq!(claims.len(), 2);
        let legacy = claims
            .iter()
            .find(|c| c.files[0].starts_with("Legacy/"))
            .expect("legacy");
        assert_eq!(legacy.blocker, None);
        let enh = claims
            .iter()
            .find(|c| c.files[0].starts_with("Enhanced/"))
            .expect("enhanced");
        assert_eq!(enh.blocker, Some(Note::new("oiv_for_enhanced", &[])));
    }

    /// A39: a `dlclist.xml` step never blocks, whatever its form.
    fn dlclist_package(step: &str) -> String {
        format!(
            r#"<package version="2.1" target="Five"><metadata><name>Hammer</name></metadata><content>
  <add source="nibmods_x/dlc.rpf">update\x64\dlcpacks\nibmods_x\dlc.rpf</add>
  <archive path="update\update.rpf" createIfNotExist="True" type="RPF7">{step}</archive>
</content></package>"#
        )
    }

    fn dlclist_blocker(step: &str) -> Option<Note> {
        let a = dlclist_package(step);
        let (_t, tree) = tree(&[
            ("T.oiv/assembly.xml", &a),
            ("T.oiv/content/nibmods_x/dlc.rpf", "p"),
        ]);
        let claims = OivHandler::default().detect(&tree);
        assert_eq!(claims.len(), 1);
        claims[0].blocker.clone()
    }

    #[test]
    fn a_dlclist_xml_step_with_backslashes_installs() {
        // The shape of "Thor props" by JulioNIB (owner archive, 2026-12-19).
        assert_eq!(
            dlclist_blocker(
                r#"<xml path="common\data\dlclist.xml"><add xpath="/SMandatoryPacksData/Paths" append="Last"><Item>dlcpacks:\nibmods_x\</Item></add></xml>"#
            ),
            None
        );
    }

    #[test]
    fn a_dlclist_text_step_of_any_form_installs() {
        for step in [
            r#"<text path="common\data\dlclist.xml"><insert where="Before" line="</Paths>">&lt;Item&gt;dlcpacks:\nibmods_x\&lt;/Item&gt;</insert></text>"#,
            r#"<text path="common\data\dlclist.xml"><replace line="x">y</replace></text>"#,
            r#"<xml path="common/data/dlclist.xml"><remove xpath="/x"/></xml>"#,
        ] {
            assert_eq!(dlclist_blocker(step), None, "{step}");
        }
    }

    #[test]
    fn other_data_file_steps_still_block() {
        assert_eq!(
            dlclist_blocker(
                r#"<xml path="common\data\handling.meta"><add xpath="/x"><Item>y</Item></add></xml>"#
            ),
            Some(Note::new("oiv_data_edit", &["handling.meta"]))
        );
    }

    #[test]
    fn a_main_package_is_one_part_and_add_ons_wait() {
        let (_t, tree) = tree(&[
            ("files/1. Main.oiv/assembly.xml", MAIN),
            ("files/1. Main.oiv/content/mod/clouds.xml", "c"),
            ("files/1. Main.oiv/content/mod/fake_one/dlc.rpf", "p"),
            ("files/1. Main.oiv/content/mod/Fake.asi", "a"),
            ("files/1. Main.oiv/content/mod/go.bat", "b"),
            (
                "files/Optional Add-Ons/1. X/INSTALL - X.oiv/assembly.xml",
                MAIN,
            ),
            (
                "files/Optional Add-Ons/1. X/UNINSTALL - X.oiv/assembly.xml",
                MAIN,
            ),
        ]);
        let claims = OivHandler::default().detect(&tree);
        assert_eq!(claims.len(), 1);
        let c = &claims[0];
        assert_eq!(c.kind, PartKind::OivPackage);
        assert_eq!(c.title, "Fake Visual Pack");
        assert_eq!(
            c.evidence,
            [Note::new("oiv_package_plan", &["1", "1", "1", "1"])]
        );
        assert!(
            c.files
                .contains(&"files/1. Main.oiv/assembly.xml".to_string())
        );
        let unused = c
            .ignored
            .iter()
            .filter(|i| i.reason.code == "oiv_file_unused")
            .count();
        assert_eq!(unused, 1, "the launcher stays with the package");
        assert!(
            c.ignored
                .iter()
                .any(|i| i.reason.code == "oiv_optional_file"),
            "add-on files belong to the mod"
        );
        let codes: Vec<&str> = c.infos.iter().map(|n| n.code.as_str()).collect();
        assert_eq!(
            codes,
            [
                "oiv_dlclist_as_lml",
                "oiv_launcher_unused",
                "oiv_deletes_set_aside"
            ]
        );
        assert_eq!(
            OivHandler::default().notes(&tree),
            [
                Note::new("oiv_optional_listed", &["1"]),
                Note::new("oiv_uninstall_unused", &["1"]),
            ]
        );
    }

    fn layout(name: &str, bridge: &str) -> String {
        format!(
            r#"<package><metadata><name>Big Map {name}</name></metadata><content>
  <archive path="update\update.rpf" type="RPF7">
    <xml path="common/data/dlclist.xml">
      <add append="Last" xpath="/SMandatoryPacksData/Paths"><Item>dlcpacks:/bigpack/</Item></add>
      <add append="Last" xpath="/SMandatoryPacksData/Paths"><Item>dlcpacks:/{bridge}/</Item></add>
      <add append="Last" xpath="/SMandatoryPacksData/Paths"><Item>dlcpacks:/extrapack/</Item></add>
    </xml>
    <add source="gta5.meta">\common\data\levels\gta5\gta5.meta</add>
    <delete>dlc_patch\mpbattle\content.xml</delete>
  </archive>
  <add source="dlc1.rpf">update\x64\dlcpacks\{bridge}\dlc.rpf</add>
  <add source="Map{name}.asi">Map{name}.asi</add>
  <add source="Menu.dll">Scripts/Menu.dll</add>
  <add source="Rails\a.dat">addonRails/a.dat</add>
  <delete>MapOld.asi</delete>
</content></package>"#
        )
    }

    fn addon(bridge: &str) -> String {
        format!(
            r#"<package><content>
  <add source="dlc.rpf">update/x64/dlcpacks/{bridge}/dlc.rpf</add>
  <add source="Train.asi">Train.asi</add>
</content></package>"#
        )
    }

    fn big_map() -> (tempfile::TempDir, ModTree) {
        let east = layout("East (V3)", "bridgee");
        let centered = layout("Centered", "bridgec");
        let addon_e = addon("bridgee");
        let addon_c = addon("bridgec");
        let timecycle = r#"<package><content><archive path="update\update.rpf" type="RPF7">
  <add source="w_clear.xml">\common\data\timecycle\w_clear.xml</add></archive></content></package>"#;
        let mut files: Vec<(String, String)> = Vec::new();
        for (dir, asm, name) in [
            ("Big Map East (V3).oiv", east.as_str(), "East (V3)"),
            ("Big Map Centered.oiv", centered.as_str(), "Centered"),
        ] {
            files.push((format!("{dir}/assembly.xml"), asm.to_string()));
            for f in ["gta5.meta", "dlc1.rpf", "Menu.dll", "Rails/a.dat"] {
                files.push((format!("{dir}/content/{f}"), format!("{name} {f}")));
            }
            files.push((format!("{dir}/content/Map{name}.asi"), "MZ".into()));
        }
        // The add-on carries East's bridge pack byte for byte.
        for (dir, asm, body) in [
            (
                "EXTRAS/3. Bridges/Bridges for Big Map East.oiv",
                &addon_e,
                "East (V3) dlc1.rpf",
            ),
            (
                "EXTRAS/3. Bridges/Bridges for Big Map Centered.oiv",
                &addon_c,
                "other",
            ),
        ] {
            files.push((format!("{dir}/assembly.xml"), asm.clone()));
            files.push((format!("{dir}/content/dlc.rpf"), body.into()));
            files.push((format!("{dir}/content/Train.asi"), "MZ".into()));
        }
        files.push((
            "EXTRAS/2. Timecycle (for better performance)/Timecycle.oiv/assembly.xml".into(),
            timecycle.into(),
        ));
        files.push((
            "EXTRAS/2. Timecycle (for better performance)/Timecycle.oiv/content/w_clear.xml".into(),
            "t".into(),
        ));
        files.push((
            "EXTRAS/3. Bridges/uninstaller for bridges.oiv/assembly.xml".into(),
            addon_e,
        ));
        files.push(("dlcpacks/bigpack/dlc.rpf".into(), "big".into()));
        files.push(("EXTRAS/7. Extra/extrapack/dlc.rpf".into(), "extra".into()));
        files.push(("EXTRAS/8. Fuel/Fuel.asi".into(), "MZ".into()));
        let refs: Vec<(&str, &str)> = files
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        tree(&refs)
    }

    fn with_layout(dir: &str) -> OivHandler {
        OivHandler {
            choices: [(oiv::variant_key(dir), dir.to_string())].into(),
        }
    }

    #[test]
    fn layouts_of_one_mod_are_one_choice() {
        let (_t, tree) = big_map();
        let claims = OivHandler::default().detect(&tree);
        assert_eq!(claims.len(), 2, "one part per layout until one is chosen");
        for c in &claims {
            let q = c.question.as_ref().expect("asked");
            assert_eq!(q.code, "oiv_choose_variant");
            assert_eq!(q.key, "variant:oiv:layout:");
            let ids: Vec<&str> = q.options.iter().map(|o| o.id.as_str()).collect();
            assert_eq!(ids, ["Big Map Centered.oiv", "Big Map East (V3).oiv"]);
            assert_eq!(
                q.options[0].label,
                Note::new("oiv_variant", &["Big Map Centered"])
            );
        }
        let a = crate::engine::analyze(&[&OivHandler::default()], &tree);
        assert!(
            a.overlaps.is_empty(),
            "the shared loose pack is the question's"
        );
        assert!(a.unclaimed.is_empty(), "{:?}", a.unclaimed);

        let claims = with_layout("Big Map East (V3).oiv").detect(&tree);
        assert_eq!(claims.len(), 1);
        let c = &claims[0];
        assert!(c.question.is_none());
        let PartDetail::Oiv(p) = &c.detail else {
            panic!("oiv")
        };
        assert_eq!(p.variant_key.as_deref(), Some("oiv:layout:"));
        assert_eq!(p.variants.len(), 2);
        // The loose pack it registers is its own; the extra pack in the
        // add-on folder is not.
        let packs: Vec<(&str, &str)> = p
            .packs
            .iter()
            .map(|p| (p.name.as_str(), p.source.as_str()))
            .collect();
        assert_eq!(
            packs,
            [
                ("bridgee", "Big Map East (V3).oiv/content/dlc1.rpf"),
                ("bigpack", "dlcpacks/bigpack/dlc.rpf"),
            ]
        );
        assert_eq!(
            c.infos
                .iter()
                .find(|n| n.code == "oiv_registered_elsewhere")
                .map(|n| n.args.clone()),
            Some(vec!["extrapack".to_string()])
        );
        // Only the add-ons for East, and those for any layout.
        let titles: Vec<&str> = p.addons.iter().map(|a| a.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Timecycle", "Bridges for Big Map East"],
            "{titles:?}"
        );
        // The other layout's files and loose files in EXTRAS belong to it.
        let reason = |rel: &str| {
            c.ignored
                .iter()
                .find(|i| i.rel == rel)
                .map(|i| i.reason.code.clone())
        };
        assert_eq!(
            reason("Big Map Centered.oiv/content/gta5.meta").as_deref(),
            Some("oiv_variant_other")
        );
        assert_eq!(
            reason("EXTRAS/8. Fuel/Fuel.asi").as_deref(),
            Some("oiv_extra_file")
        );
        // Steps it cannot do are listed.
        let skipped: Vec<(&str, &str)> = p
            .skipped
            .iter()
            .map(|s| (s.code.as_str(), s.what.as_str()))
            .collect();
        assert_eq!(
            skipped,
            [
                ("oiv_skip_data_folder", "addonRails"),
                (
                    "oiv_skip_delete",
                    "update/update.rpf/dlc_patch/mpbattle/content.xml"
                ),
            ]
        );
        assert!(p.blocking().is_empty());
        assert_eq!(p.deletes, ["MapOld.asi"]);
        let roots: Vec<&str> = p.root_files.iter().map(|f| f.dest.as_str()).collect();
        assert_eq!(roots, ["MapEast (V3).asi", "Scripts/Menu.dll"]);
    }

    #[test]
    fn an_add_on_leaves_out_a_pack_the_main_package_brings() {
        let (_t, tree) = big_map();
        let same =
            oiv::read_addon(&tree, "EXTRAS/3. Bridges/Bridges for Big Map East.oiv").expect("read");
        assert!(same.packs.is_empty(), "East already brings it");
        let other = oiv::read_addon(&tree, "EXTRAS/3. Bridges/Bridges for Big Map Centered.oiv")
            .expect("read");
        assert_eq!(other.packs.len(), 1, "a different file of that name stays");
    }

    #[test]
    fn parts_of_one_mod_are_not_layouts() {
        let one = r#"<package><metadata><name>Fake Visuals Part One</name></metadata><content>
  <add source="a.asi">A.asi</add></content></package>"#;
        let two = r#"<package><metadata><name>Fake Visuals Part Two</name></metadata><content>
  <add source="b.asi">B.asi</add></content></package>"#;
        let (_t, tree) = tree(&[
            ("1. One.oiv/assembly.xml", one),
            ("1. One.oiv/content/a.asi", "MZ"),
            ("2. Two.oiv/assembly.xml", two),
            ("2. Two.oiv/content/b.asi", "MZ"),
        ]);
        let claims = OivHandler::default().detect(&tree);
        assert_eq!(claims.len(), 2);
        assert!(claims.iter().all(|c| c.question.is_none()));
    }

    #[test]
    fn add_on_names_say_which_layouts_they_are_for() {
        let tags: Vec<String> = [
            "centered2",
            "centeredabove",
            "centered",
            "east",
            "southeast",
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
        let of = |t: &str| addon_layouts(t, &tags);
        assert_eq!(of("Bridges for Liberty City V Remix East"), ["east"]);
        assert_eq!(of("LCtowers for LC Centered2"), ["centered2"]);
        assert_eq!(
            of("Train files for Liberty City V Remix Centered"),
            ["centered"]
        );
        assert_eq!(
            of("French Riviera for LC South-East or East"),
            ["southeast", "east"]
        );
        assert!(of("LCtowers for Liberty Cry or Overhaul").is_empty());
        assert!(of("Timecycle (for better performance)").is_empty());
        let opts: Vec<oiv::Variant> = [
            "Liberty City V Remix Centered 2 (Moved)",
            "Liberty City V Remix East",
            "Liberty City V Remix South-East",
        ]
        .iter()
        .map(|t| oiv::Variant {
            dir: String::new(),
            title: (*t).to_string(),
        })
        .collect();
        assert_eq!(variant_tags(&opts), ["centered2", "east", "southeast"]);
    }

    #[test]
    fn a_gameconfig_edit_is_left_out_and_the_rest_installs() {
        let asm = r#"<package><content>
  <archive path="update\update.rpf" type="RPF7">
    <add source="mod\a.xml">\common\data\a.xml</add>
    <xml path="common\data\gameconfig.xml"><replace xpath="/x">y</replace></xml>
  </archive>
</content></package>"#;
        let (_t, tree) = tree(&[
            ("Edit.oiv/assembly.xml", asm),
            ("Edit.oiv/content/mod/a.xml", "a"),
        ]);
        let claims = OivHandler::default().detect(&tree);
        assert_eq!(claims.len(), 1);
        assert_eq!(claims[0].blocker, None);
        assert!(
            claims[0]
                .warnings
                .iter()
                .any(|n| n.code == "oiv_skip_gameconfig")
        );
    }
}

#[cfg(test)]
mod addon_default_tests {
    use super::*;

    fn tree(files: &[(&str, &str)]) -> (tempfile::TempDir, ModTree) {
        let t = tempfile::tempdir().expect("tmp");
        for (rel, body) in files {
            let p = t.path().join(rel);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
            std::fs::write(p, body).expect("write");
        }
        let tree = ModTree::from_dir("x", "x", t.path()).expect("tree");
        (t, tree)
    }

    /// Owner rule (2026-12-19): Thor's two prop versions; the add-on one is
    /// chosen until the user picks the replace one.
    #[test]
    fn the_add_on_version_of_two_props_is_chosen_by_default() {
        const ADDON: &str = r#"<package version="2.1" target="Five"><metadata><name>Hammer props by JDoe</name></metadata><content>
  <add source="models_replace.txt">Scripts\Hammer files\models_replace.txt</add>
  <add source="dlc.rpf">update\x64\dlcpacks\jdoe_hammer\dlc.rpf</add>
  <archive path="update\update.rpf" createIfNotExist="True" type="RPF7">
    <xml path="common\data\dlclist.xml"><add xpath="/SMandatoryPacksData/Paths" append="Last"><Item>dlcpacks:\jdoe_hammer\</Item></add></xml>
  </archive>
</content></package>"#;
        const REPLACE: &str = r#"<package version="2.1" target="Five"><metadata><name>Hammer props by JDoe (Replace)</name></metadata><content>
  <add source="models_replace.txt">Scripts\Hammer files\models_replace.txt</add>
  <archive path="x64g.rpf" createIfNotExist="True" type="RPF7">
    <archive path="levels\gta5\generic\cutsobjects.rpf" createIfNotExist="True" type="RPF7">
      <add source="p_a_s.ydr">p_a_s.ydr</add>
    </archive>
  </archive>
</content></package>"#;
        let (_t, tree) = tree(&[
            ("Hammer props.oiv/assembly.xml", ADDON),
            ("Hammer props.oiv/content/models_replace.txt", "m"),
            ("Hammer props.oiv/content/dlc.rpf", "p"),
            ("Hammer props (replace).oiv/assembly.xml", REPLACE),
            ("Hammer props (replace).oiv/content/models_replace.txt", "m"),
            ("Hammer props (replace).oiv/content/p_a_s.ydr", "y"),
        ]);
        let claims = OivHandler::default().detect(&tree);
        let titles: Vec<(&str, bool)> = claims
            .iter()
            .map(|c| (c.title.as_str(), c.question.is_some()))
            .collect();
        assert!(
            titles.contains(&("Hammer props by JDoe", false)),
            "{titles:?}"
        );
        assert!(
            !titles.iter().any(|(t, _)| t.ends_with("(Replace)")),
            "{titles:?}"
        );
        // The user can still pick the replace version.
        let pick = OivHandler {
            choices: [(
                oiv::variant_key("Hammer props (replace).oiv"),
                "Hammer props (replace).oiv".to_string(),
            )]
            .into(),
        };
        let claims = pick.detect(&tree);
        assert!(
            claims
                .iter()
                .any(|c| c.title == "Hammer props by JDoe (Replace)" && c.question.is_none())
        );
    }
}
