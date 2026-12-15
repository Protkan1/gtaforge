//! Conflicts between vehicle parts of one batch, already installed mods
//! and the base game (spec §5), with suggested resolutions.
//!
//! Checked: model names (also against `vanilla`), texture-dictionary names,
//! handling ids, pack (`nameHash`) names, and the ids a pack defines itself
//! in `carcols.meta` (`Kits`, `Sirens`, `Lights`). Resolutions: rename the
//! token everywhere (`vehicle_rename`), give an id a free value
//! ([`reassign_carcols_id`], A25), or skip the part.

use std::collections::{BTreeMap, BTreeSet};

use crate::handlers::vehicle::VehicleDetail;
use crate::vanilla::is_vanilla_vehicle;
use crate::vehicle_rename::{MAX_MODEL_NAME, replace_token, validate_model_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictKind {
    ModelName,
    TxdName,
    HandlingId,
    PackName,
    ModkitId,
    SirenId,
    LightId,
}

impl ConflictKind {
    fn is_id(self) -> bool {
        matches!(self, Self::ModkitId | Self::SirenId | Self::LightId)
    }

    /// The serialised name (`modelName`, …), used in stored answer keys.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ModelName => "modelName",
            Self::TxdName => "txdName",
            Self::HandlingId => "handlingId",
            Self::PackName => "packName",
            Self::ModkitId => "modkitId",
            Self::SirenId => "sirenId",
            Self::LightId => "lightId",
        }
    }
}

/// How to settle a conflict for one part.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Resolution {
    /// Rename `from` to `to` in the part (paths and text, `vehicle_rename`).
    Rename {
        part: String,
        from: String,
        to: String,
    },
    /// Give a `carcols.meta` id a new value.
    ReassignId {
        part: String,
        kind: ConflictKind,
        from: u32,
        to: u32,
    },
    /// Do not install the part.
    Skip { part: String },
}

impl Resolution {
    /// The part key this resolution is for.
    pub fn part(&self) -> &str {
        match self {
            Self::Rename { part, .. } | Self::ReassignId { part, .. } | Self::Skip { part } => part,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub kind: ConflictKind,
    pub value: String,
    /// Batch parts that use the value (part keys).
    pub parts: Vec<String>,
    pub vanilla: bool,
    /// Names of installed mods that use the value.
    pub installed: Vec<String>,
    /// Suggested resolution per affected part, first one is the default.
    pub suggestions: Vec<Resolution>,
    /// Parts whose resolution is the user's own choice, not the suggestion.
    pub chosen: Vec<String>,
}

impl Conflict {
    /// Key of the user's choice for this conflict (`crate::answers`).
    pub fn answer_key(&self) -> String {
        format!(
            "{}{}:{}",
            crate::answers::CONFLICT,
            self.kind.as_str(),
            self.value
        )
    }
}

/// The user's choice for one part of a conflict, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Keep GTAForge's suggestion.
    Suggested,
    /// Do not install the part.
    Skip,
    /// Rename the model to this name (name conflicts only).
    Rename(String),
}

impl Choice {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "suggested" => Some(Self::Suggested),
            "skip" => Some(Self::Skip),
            _ => s
                .strip_prefix("rename:")
                .map(|n| Self::Rename(n.to_ascii_lowercase())),
        }
    }

    pub fn as_answer(&self) -> String {
        match self {
            Self::Suggested => "suggested".into(),
            Self::Skip => "skip".into(),
            Self::Rename(n) => format!("rename:{n}"),
        }
    }
}

/// Why a custom name cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameProblem {
    /// Not a valid model name (letters, digits, `_`, starts with a letter, length).
    Invalid,
    /// A base-game vehicle has this name.
    Vanilla,
    /// Another car of the batch or an installed mod uses it.
    Taken,
}

impl NameProblem {
    pub fn code(self) -> &'static str {
        match self {
            Self::Invalid => "E_NAME_INVALID",
            Self::Vanilla => "E_NAME_VANILLA",
            Self::Taken => "E_NAME_TAKEN",
        }
    }
}

/// May a car be renamed to `name`?
pub fn check_new_name(
    name: &str,
    parts: &[PartRef<'_>],
    installed: &InstalledIndex,
) -> Result<(), NameProblem> {
    let name = name.to_ascii_lowercase();
    if validate_model_name(&name).is_err() {
        return Err(NameProblem::Invalid);
    }
    if is_vanilla_vehicle(&name) {
        return Err(NameProblem::Vanilla);
    }
    let names = [
        ConflictKind::ModelName,
        ConflictKind::TxdName,
        ConflictKind::HandlingId,
    ];
    let in_batch = parts.iter().any(|p| {
        values(p.detail)
            .iter()
            .any(|(k, v)| names.contains(k) && *v == name)
    });
    let installed_uses = names.iter().any(|k| installed.taken(*k).any(|v| v == name));
    if in_batch || installed_uses {
        return Err(NameProblem::Taken);
    }
    Ok(())
}

/// Applies the user's choice for `part`; a rename is only possible where
/// GTAForge suggested a rename (the name must have passed
/// [`check_new_name`]).
pub fn apply_choice(conflict: &mut Conflict, part: &str, choice: &Choice) -> bool {
    let Some(s) = conflict.suggestions.iter_mut().find(|s| s.part() == part) else {
        return false;
    };
    let ok = match (choice, &*s) {
        (Choice::Suggested, _) => true,
        (Choice::Skip, _) => {
            *s = Resolution::Skip { part: part.into() };
            true
        }
        (Choice::Rename(to), Resolution::Rename { from, .. }) => {
            *s = Resolution::Rename {
                part: part.into(),
                from: from.clone(),
                to: to.clone(),
            };
            true
        }
        (Choice::Rename(_), _) => false,
    };
    if ok && *choice != Choice::Suggested {
        conflict.chosen.push(part.to_string());
    }
    ok
}

/// A batch part to check.
#[derive(Debug, Clone, Copy)]
pub struct PartRef<'a> {
    pub key: &'a str,
    pub detail: &'a VehicleDetail,
}

/// Values used by installed mods: (kind, lower-case value) → mod names.
#[derive(Debug, Clone, Default)]
pub struct InstalledIndex {
    used: BTreeMap<(ConflictKind, String), Vec<String>>,
}

impl InstalledIndex {
    pub fn add(&mut self, owner: &str, detail: &VehicleDetail) {
        for (k, v) in values(detail) {
            self.used.entry((k, v)).or_default().push(owner.to_string());
        }
    }

    fn owners(&self, kind: ConflictKind, value: &str) -> Vec<String> {
        self.used
            .get(&(kind, value.to_string()))
            .cloned()
            .unwrap_or_default()
    }

    fn taken(&self, kind: ConflictKind) -> impl Iterator<Item = &str> {
        self.used
            .keys()
            .filter(move |(k, _)| *k == kind)
            .map(|(_, v)| v.as_str())
    }
}

/// The values of a part that must be unique, lower-cased.
fn values(d: &VehicleDetail) -> BTreeSet<(ConflictKind, String)> {
    let mut out = BTreeSet::new();
    for m in &d.models {
        let model = m.model_name.to_ascii_lowercase();
        out.insert((ConflictKind::ModelName, model.clone()));
        // Equal to the model name: renamed together with it.
        for (kind, v) in [
            (ConflictKind::TxdName, &m.txd_name),
            (ConflictKind::HandlingId, &m.handling_id),
        ] {
            let v = v.to_ascii_lowercase();
            if !v.is_empty() && v != model {
                out.insert((kind, v));
            }
        }
    }
    // Pack names matter only for packs installed as shipped (A19 rule);
    // merged packs get names of their own.
    if let Some(n) = &d.dlc_name
        && (!d.large_resources.is_empty() || d.own_pack || !d.keep_apart.is_empty())
    {
        out.insert((ConflictKind::PackName, n.to_ascii_lowercase()));
    }
    for (kind, ids) in [
        (ConflictKind::ModkitId, &d.modkit_ids),
        (ConflictKind::SirenId, &d.siren_ids),
        (ConflictKind::LightId, &d.light_ids),
    ] {
        for id in ids {
            out.insert((kind, id.to_string()));
        }
    }
    out
}

/// Finds conflicts. The first part using a value keeps it; later parts get
/// a suggestion. A clash with the base game or an installed mod gives every
/// batch part a suggestion.
pub fn find(parts: &[PartRef<'_>], installed: &InstalledIndex) -> Vec<Conflict> {
    let mut users: BTreeMap<(ConflictKind, String), Vec<&str>> = BTreeMap::new();
    for p in parts {
        for kv in values(p.detail) {
            users.entry(kv).or_default().push(p.key);
        }
    }
    // Everything taken anywhere, to pick free names and ids from.
    let mut taken: BTreeMap<ConflictKind, BTreeSet<String>> = BTreeMap::new();
    for (k, v) in users.keys() {
        taken.entry(*k).or_default().insert(v.clone());
    }
    for k in [
        ConflictKind::ModelName,
        ConflictKind::ModkitId,
        ConflictKind::SirenId,
        ConflictKind::LightId,
    ] {
        let t = taken.entry(k).or_default();
        t.extend(installed.taken(k).map(str::to_string));
    }

    let mut out = Vec::new();
    for ((kind, value), keys) in &users {
        let vanilla = *kind == ConflictKind::ModelName && is_vanilla_vehicle(value);
        let owners = installed.owners(*kind, value);
        if keys.len() < 2 && !vanilla && owners.is_empty() {
            continue;
        }
        let affected: Vec<&str> = if vanilla || !owners.is_empty() {
            keys.clone()
        } else {
            keys[1..].to_vec()
        };
        let mut suggestions = Vec::new();
        for part in affected {
            let s = match kind {
                k if k.is_id() => {
                    let set = taken.entry(*k).or_default();
                    let from: u32 = value.parse().unwrap_or(0);
                    let to = free_id(set, from);
                    set.insert(to.to_string());
                    Resolution::ReassignId {
                        part: part.into(),
                        kind: *k,
                        from,
                        to,
                    }
                }
                ConflictKind::PackName => Resolution::Skip { part: part.into() },
                _ => {
                    let set = taken.entry(ConflictKind::ModelName).or_default();
                    match free_name(value, set) {
                        Some(to) => {
                            set.insert(to.clone());
                            Resolution::Rename {
                                part: part.into(),
                                from: value.clone(),
                                to,
                            }
                        }
                        None => Resolution::Skip { part: part.into() },
                    }
                }
            };
            suggestions.push(s);
        }
        out.push(Conflict {
            kind: *kind,
            value: value.clone(),
            parts: keys.iter().map(|k| (*k).to_string()).collect(),
            vanilla,
            installed: owners,
            suggestions,
            chosen: Vec::new(),
        });
    }
    out
}

/// `base_2`, `base_3`, … (shortening `base` to stay within the length limit)
/// that is neither taken nor a base-game name.
pub fn free_name(base: &str, taken: &BTreeSet<String>) -> Option<String> {
    for n in 2..1000u32 {
        let suffix = format!("_{n}");
        let keep = MAX_MODEL_NAME.saturating_sub(suffix.len()).min(base.len());
        let cand = format!("{}{suffix}", &base[..keep]).to_ascii_lowercase();
        if validate_model_name(&cand).is_ok()
            && !taken.contains(&cand)
            && !is_vanilla_vehicle(&cand)
        {
            return Some(cand);
        }
    }
    None
}

/// The next id above `from` that nobody uses. Base-game ids are not known
/// (A25), so the search starts above every id seen.
fn free_id(taken: &BTreeSet<String>, from: u32) -> u32 {
    let max = taken
        .iter()
        .filter_map(|v| v.parse::<u32>().ok())
        .max()
        .unwrap_or(from);
    let mut id = max.max(from) + 1;
    while taken.contains(&id.to_string()) {
        id += 1;
    }
    id
}

/// Gives a `carcols.meta` id a new value in a part's files: the
/// `<id value="from"` inside the matching section (`Kits`, `Sirens`,
/// `Lights`) of `CVehicleModelInfoVarGlobal` documents, and for sirens and
/// lights also `<sirenSettings value=…>` / `<lightSettings value=…>` in
/// `carvariations.meta`. Kit references in `carvariations.meta` are kit
/// *names* and stay as they are. Returns the number of changes. A25.
pub fn reassign_carcols_id(
    files: &mut BTreeMap<String, Vec<u8>>,
    kind: ConflictKind,
    from: u32,
    to: u32,
) -> usize {
    let section = match kind {
        ConflictKind::ModkitId => "Kits",
        ConflictKind::SirenId => "Sirens",
        ConflictKind::LightId => "Lights",
        _ => return 0,
    };
    let variation_attr = match kind {
        ConflictKind::SirenId => Some("sirenSettings"),
        ConflictKind::LightId => Some("lightSettings"),
        _ => None,
    };
    let mut changes = 0;
    for (path, data) in files.iter_mut() {
        let lower = path.to_ascii_lowercase();
        if !(lower.ends_with(".meta") || lower.ends_with(".xml")) {
            continue;
        }
        let Ok(text) = std::str::from_utf8(data) else {
            continue;
        };
        let mut text = text.to_string();
        let mut n = 0;
        if text.contains("CVehicleModelInfoVarGlobal") {
            let open = format!("<{section}>");
            let close = format!("</{section}>");
            if let (Some(a), Some(b)) = (text.find(&open), text.find(&close))
                && a < b
            {
                let (head, rest) = text.split_at(a);
                let (mid, tail) = rest.split_at(b - a);
                let (new_mid, k) = replace_value(mid, "id", from, to);
                n += k;
                text = format!("{head}{new_mid}{tail}");
            }
        }
        if let Some(attr) = variation_attr
            && text.contains("CVehicleModelInfoVariation")
        {
            let (t, k) = replace_value(&text, attr, from, to);
            n += k;
            text = t;
        }
        if n > 0 {
            *data = text.into_bytes();
            changes += n;
        }
    }
    changes
}

/// `<tag value="from"` (any spacing/quotes) → `<tag value="to"`.
fn replace_value(text: &str, tag: &str, from: u32, to: u32) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut n = 0;
    let mut rest = text;
    let open = format!("<{tag}");
    while let Some(i) = rest.find(&open) {
        let (before, at) = rest.split_at(i);
        out.push_str(before);
        let end = at.find('>').map_or(at.len(), |e| e + 1);
        let tag_text = &at[..end];
        let after_name = &tag_text[open.len()..];
        let is_tag = after_name.starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>');
        let replaced = if is_tag {
            let mut t = tag_text.to_string();
            for q in ['"', '\''] {
                let old = format!("value={q}{from}{q}");
                if t.contains(&old) {
                    t = t.replacen(&old, &format!("value={q}{to}{q}"), 1);
                    n += 1;
                    break;
                }
            }
            t
        } else {
            tag_text.to_string()
        };
        out.push_str(&replaced);
        rest = &at[end..];
    }
    out.push_str(rest);
    (out, n)
}

/// Applies a rename to a part's files (`vehicle_rename::rename_pack` for
/// whole model names; a plain token rename for other values).
pub fn rename_token(
    files: &BTreeMap<String, Vec<u8>>,
    from: &str,
    to: &str,
) -> BTreeMap<String, Vec<u8>> {
    files
        .iter()
        .map(|(p, d)| {
            let new_path = p
                .split('/')
                .map(|s| {
                    String::from_utf8_lossy(&replace_token(s.as_bytes(), from, to).0).into_owned()
                })
                .collect::<Vec<_>>()
                .join("/");
            let lower = p.to_ascii_lowercase();
            let data = if lower.ends_with(".meta") || lower.ends_with(".xml") {
                replace_token(d, from, to).0
            } else {
                d.clone()
            };
            (new_path, data)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handlers::vehicle::{VehicleModel, VehicleSource};

    fn detail(model: &str, kit: Option<u32>, dlc: &str) -> VehicleDetail {
        VehicleDetail {
            source: VehicleSource::Loose { dir: String::new() },
            dlc_name: Some(dlc.into()),
            models: vec![VehicleModel {
                model_name: model.into(),
                txd_name: model.into(),
                handling_id: model.into(),
                ..VehicleModel::default()
            }],
            handling_items: 2,
            modkit_ids: kit.into_iter().collect(),
            siren_ids: vec![],
            light_ids: vec![],
            archives: 1,
            large_resources: vec![],
            has_name_text: false,
            pack_refs: Vec::new(),
            own_pack: false,
            keep_apart: Vec::new(),
            peds: Vec::new(),
            ped_label: None,
            weapons: Vec::new(),
        }
    }

    #[test]
    fn user_choices_replace_suggestions_and_new_names_are_checked() {
        let a = detail("m3car", Some(1254), "packa");
        let b = detail("m3car", Some(1254), "packb");
        let parts = [
            PartRef {
                key: "a#0",
                detail: &a,
            },
            PartRef {
                key: "b#0",
                detail: &b,
            },
        ];
        let mut installed = InstalledIndex::default();
        installed.add("Old Mod", &detail("oldcar", None, "x"));
        let mut c = find(&parts, &installed);
        let model = c
            .iter_mut()
            .find(|c| c.kind == ConflictKind::ModelName)
            .expect("model");
        assert_eq!(model.answer_key(), "conflict:modelName:m3car");

        assert_eq!(check_new_name("m3g80", &parts, &installed), Ok(()));
        assert_eq!(
            check_new_name("M3CAR", &parts, &installed),
            Err(NameProblem::Taken)
        );
        assert_eq!(
            check_new_name("oldcar", &parts, &installed),
            Err(NameProblem::Taken)
        );
        assert_eq!(
            check_new_name("adder", &parts, &installed),
            Err(NameProblem::Vanilla)
        );
        assert_eq!(
            check_new_name("9bad name", &parts, &installed),
            Err(NameProblem::Invalid)
        );

        let choice = Choice::parse("rename:M3G80").expect("parse");
        assert_eq!(choice.as_answer(), "rename:m3g80");
        assert!(apply_choice(model, "b#0", &choice));
        assert_eq!(
            model.suggestions[0],
            Resolution::Rename {
                part: "b#0".into(),
                from: "m3car".into(),
                to: "m3g80".into()
            }
        );
        assert_eq!(model.chosen, ["b#0"]);
        assert!(
            !apply_choice(model, "a#0", &Choice::Skip),
            "a keeps its name"
        );

        // An id conflict cannot be "renamed", only skipped.
        let kit = c
            .iter_mut()
            .find(|c| c.kind == ConflictKind::ModkitId)
            .expect("kit");
        assert!(!apply_choice(kit, "b#0", &Choice::Rename("x".into())));
        assert!(apply_choice(kit, "b#0", &Choice::Skip));
        assert_eq!(kit.suggestions[0], Resolution::Skip { part: "b#0".into() });
        assert_eq!(Choice::parse("whatever"), None);
    }

    #[test]
    fn duplicate_model_and_kit_get_suggestions_for_the_second_part() {
        let a = detail("m3car", Some(1254), "packa");
        let b = detail("M3CAR", Some(1254), "packb");
        let parts = [
            PartRef {
                key: "a#0",
                detail: &a,
            },
            PartRef {
                key: "b#0",
                detail: &b,
            },
        ];
        let c = find(&parts, &InstalledIndex::default());
        let model = c
            .iter()
            .find(|c| c.kind == ConflictKind::ModelName)
            .expect("model");
        assert_eq!(model.parts, ["a#0", "b#0"]);
        assert_eq!(
            model.suggestions,
            [Resolution::Rename {
                part: "b#0".into(),
                from: "m3car".into(),
                to: "m3car_2".into()
            }]
        );
        let kit = c
            .iter()
            .find(|c| c.kind == ConflictKind::ModkitId)
            .expect("kit");
        assert_eq!(
            kit.suggestions,
            [Resolution::ReassignId {
                part: "b#0".into(),
                kind: ConflictKind::ModkitId,
                from: 1254,
                to: 1255
            }]
        );
        assert!(!c.iter().any(|c| c.kind == ConflictKind::PackName));
    }

    #[test]
    fn vanilla_and_installed_clashes_affect_every_batch_part() {
        let mut a = detail("sentinel", None, "mypack");
        a.large_resources.push("x.ytd".into());
        let mut old = detail("mypack_car", None, "mypack");
        old.large_resources.push("y.ytd".into());
        let mut inst = InstalledIndex::default();
        inst.add("Old car mod", &old);
        let c = find(
            &[PartRef {
                key: "a#0",
                detail: &a,
            }],
            &inst,
        );
        let v = c
            .iter()
            .find(|c| c.kind == ConflictKind::ModelName)
            .expect("vanilla");
        assert!(v.vanilla);
        assert!(
            matches!(&v.suggestions[0], Resolution::Rename { to, .. } if to == "sentinel2" || to.starts_with("sentinel"))
        );
        let p = c
            .iter()
            .find(|c| c.kind == ConflictKind::PackName)
            .expect("pack");
        assert_eq!(p.installed, ["Old car mod"]);
        assert_eq!(p.suggestions, [Resolution::Skip { part: "a#0".into() }]);
    }

    #[test]
    fn no_conflicts_for_distinct_parts() {
        let a = detail("cara", Some(5001), "pa");
        let b = detail("carb", Some(5002), "pb");
        assert!(
            find(
                &[
                    PartRef {
                        key: "a",
                        detail: &a
                    },
                    PartRef {
                        key: "b",
                        detail: &b
                    }
                ],
                &InstalledIndex::default()
            )
            .is_empty()
        );
    }

    #[test]
    fn free_names_respect_the_length_limit_and_vanilla() {
        let taken: BTreeSet<String> = ["abcdefghijk".to_string(), "abcdefghij2".to_string()].into();
        assert_eq!(
            free_name("abcdefghijk", &taken).as_deref(),
            Some("abcdefghi_2")
        );
        assert_eq!(
            free_name("adder", &BTreeSet::new()).as_deref(),
            Some("adder_2")
        );
    }

    #[test]
    fn reassigning_ids_touches_only_the_right_section() {
        let mut files = BTreeMap::new();
        files.insert(
            "data/carcols.meta".to_string(),
            b"<CVehicleModelInfoVarGlobal><Kits><Item><kitName>1254_car_modkit</kitName><id value=\"1254\" /></Item></Kits><Lights><Item><id value=\"1254\"/></Item></Lights></CVehicleModelInfoVarGlobal>".to_vec(),
        );
        files.insert(
            "data/carvariations.meta".to_string(),
            b"<CVehicleModelInfoVariation><kits><Item>1254_car_modkit</Item></kits><lightSettings value=\"1254\"/><sirenSettings value=\"0\"/></CVehicleModelInfoVariation>".to_vec(),
        );
        assert_eq!(
            reassign_carcols_id(&mut files, ConflictKind::ModkitId, 1254, 9000),
            1
        );
        let cc = String::from_utf8(files["data/carcols.meta"].clone()).expect("utf8");
        assert!(cc.contains("<Kits><Item><kitName>1254_car_modkit</kitName><id value=\"9000\" />"));
        assert!(
            cc.contains("<Lights><Item><id value=\"1254\"/>"),
            "lights untouched"
        );
        let cv = String::from_utf8(files["data/carvariations.meta"].clone()).expect("utf8");
        assert!(
            cv.contains("<Item>1254_car_modkit</Item>"),
            "kit references are names"
        );

        assert_eq!(
            reassign_carcols_id(&mut files, ConflictKind::LightId, 1254, 77),
            2
        );
        let cv = String::from_utf8(files["data/carvariations.meta"].clone()).expect("utf8");
        assert!(
            cv.contains("<lightSettings value=\"77\"/>")
                && cv.contains("<sirenSettings value=\"0\"/>")
        );
    }

    #[test]
    fn token_rename_covers_paths_and_text() {
        let mut files = BTreeMap::new();
        files.insert("stream/shared_txd.ytd".to_string(), b"RSC7".to_vec());
        files.insert(
            "data/vehicles.meta".to_string(),
            b"<txdName>shared_txd</txdName>".to_vec(),
        );
        let out = rename_token(&files, "shared_txd", "shared_txd2");
        assert!(out.contains_key("stream/shared_txd2.ytd"));
        assert_eq!(out["data/vehicles.meta"], b"<txdName>shared_txd2</txdName>");
    }
}
