//! The core entry types that ship in the binary: what a collection readme can name instead of
//! declaring its statuses and fields. One file per type under `types/`, frontmatter only:
//! `name`, `version`, `verbs` (natural verb to target status), then keys from [`TYPE_KEYS`].
//! [`expand_types`] puts the keys of the named types into a readme's frontmatter.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use super::schema::{
    present, string_list, string_of, SchemaError, KEY_ANCHORED_KINDS, KEY_ENTRY_CAP,
    KEY_ENTRY_KINDS, KEY_FIELDS, KEY_FILES, KEY_HINTS, KEY_INITIAL_STATUS, KEY_JUDGED_KINDS,
    KEY_MEMORY_KINDS, KEY_RELATIONS, KEY_SHARED_ANCHOR_KINDS, KEY_STATUSES, KEY_TYPE, KEY_TYPES,
};
use crate::markdown::frontmatter::{self, Frontmatter};

/// The readme keys that belong to an entry type.
pub const TYPE_KEYS: [&str; 12] = [
    KEY_ENTRY_KINDS,
    KEY_STATUSES,
    KEY_INITIAL_STATUS,
    KEY_FIELDS,
    KEY_ANCHORED_KINDS,
    KEY_MEMORY_KINDS,
    KEY_SHARED_ANCHOR_KINDS,
    KEY_JUDGED_KINDS,
    KEY_ENTRY_CAP,
    KEY_FILES,
    KEY_HINTS,
    KEY_RELATIONS,
];

/// The embedded type files, as `(file name, text)`.
const CORE_FILES: [(&str, &str); 5] = [
    ("bug.md", include_str!("types/bug.md")),
    ("decision.md", include_str!("types/decision.md")),
    ("law.md", include_str!("types/law.md")),
    ("memory.md", include_str!("types/memory.md")),
    ("task.md", include_str!("types/task.md")),
];

/// One entry type.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeDef {
    pub name: String,
    pub version: u32,
    /// The schema keys of the type, each one of [`TYPE_KEYS`], valued as a readme declares them.
    pub keys: BTreeMap<String, Value>,
    /// Natural verb to the status it sets.
    pub verbs: BTreeMap<String, String>,
}

/// The core types, sorted by name.
pub fn core_types() -> &'static [TypeDef] {
    static TYPES: OnceLock<Vec<TypeDef>> = OnceLock::new();
    TYPES.get_or_init(|| {
        let mut types: Vec<TypeDef> = CORE_FILES
            .iter()
            .map(|(file, text)| parse_type(file, text))
            .collect();
        types.sort_by(|a, b| a.name.cmp(&b.name));
        types
    })
}

/// The core type called `name`.
pub fn core_type(name: &str) -> Option<&'static TypeDef> {
    core_types().iter().find(|t| t.name == name)
}

/// What the types a readme names say beyond the type keys.
#[derive(Debug, Default)]
pub(crate) struct TypeFacts {
    /// The type names, in the readme's order.
    pub(crate) names: Vec<String>,
    /// Entry kind to the status words of its type.
    pub(crate) kind_statuses: BTreeMap<String, BTreeSet<String>>,
    /// Entry kind to the initial status of its type.
    pub(crate) kind_initial: BTreeMap<String, String>,
    /// Entry kind to the fields its type requires.
    pub(crate) kind_required: BTreeMap<String, BTreeSet<String>>,
    /// Natural verb to the status it sets.
    pub(crate) verbs: BTreeMap<String, String>,
}

/// The frontmatter of a readme with the type keys of the types it names, and what else those types
/// say. A readme with neither `type` nor `types` comes back unchanged, with `None`. A readme that
/// names a type declares none of [`TYPE_KEYS`] itself.
pub(crate) fn expand_types(
    fm: &Frontmatter,
) -> Result<(Frontmatter, Option<TypeFacts>), Vec<SchemaError>> {
    let mut errs = Vec::new();
    let names = match (present(fm, KEY_TYPE), present(fm, KEY_TYPES)) {
        (None, None) => return Ok((fm.clone(), None)),
        (Some(_), Some(_)) => return Err(vec![SchemaError::TypeAndTypes]),
        (Some(v), None) => string_of(v, KEY_TYPE, &mut errs).map(|name| vec![name]),
        (None, Some(v)) => string_list(v, KEY_TYPES, "`types`", &mut errs),
    };
    let Some(mut names) = names else {
        return Err(errs);
    };
    // A type named twice is that type once.
    let mut seen = BTreeSet::new();
    names.retain(|name| seen.insert(name.clone()));

    let mut defs = Vec::new();
    for name in &names {
        match core_type(name) {
            Some(def) => defs.push(def),
            None => errs.push(SchemaError::UnknownType {
                name: name.clone(),
                known: core_types().iter().map(|t| t.name.clone()).collect(),
            }),
        }
    }
    for key in TYPE_KEYS {
        // A collection readme that names a type may still declare collection-specific `relations:`
        // shapes (for example `to_collections` or stricter `min`/`max` bounds), which overlay the
        // type's `relations:`.
        if key != KEY_RELATIONS && present(fm, key).is_some() {
            errs.push(SchemaError::TypeKeyBesideType {
                key: key.to_string(),
                types: names.clone(),
            });
        }
    }
    if !errs.is_empty() {
        return Err(errs);
    }

    let (mut keys, facts) = merge(&defs)?;
    if let Some(readme_rels) = present(fm, KEY_RELATIONS) {
        match (keys.remove(KEY_RELATIONS), readme_rels) {
            (Some(Value::Object(mut base)), Value::Object(overlay)) => {
                for (k, v) in overlay {
                    base.insert(k.clone(), v.clone());
                }
                keys.insert(KEY_RELATIONS.to_string(), Value::Object(base));
            }
            _ => {
                keys.insert(KEY_RELATIONS.to_string(), readme_rels.clone());
            }
        }
    }
    let mut expanded = fm.clone();
    expanded.extra.extend(keys);
    Ok((expanded, Some(facts)))
}

/// The type keys of `defs` as one readme declares them, in the order of `defs`: lists are
/// concatenated, mappings are united, `entry_cap` is the largest and `initial_status` is the first
/// type's. Two types that hold the same entry kind, or give one name two meanings, are refused.
fn merge(defs: &[&TypeDef]) -> Result<(BTreeMap<String, Value>, TypeFacts), Vec<SchemaError>> {
    let mut keys: BTreeMap<String, Value> = BTreeMap::new();
    let mut facts = TypeFacts::default();
    let mut errs = Vec::new();
    // `(what, name)` to the type that gave the name its meaning first.
    let mut owners: BTreeMap<(&str, String), String> = BTreeMap::new();

    for def in defs {
        facts.names.push(def.name.clone());
        let mut clash = |what: &str, name: &str, first: &str| {
            let error = SchemaError::TypeConflict {
                what: what.to_string(),
                name: name.to_string(),
                types: vec![first.to_string(), def.name.clone()],
            };
            if !errs.contains(&error) {
                errs.push(error);
            }
        };

        let statuses: BTreeSet<String> = def
            .keys
            .get(KEY_STATUSES)
            .and_then(Value::as_object)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        let initial = def.keys.get(KEY_INITIAL_STATUS).and_then(Value::as_str);
        let required: BTreeSet<String> = def
            .keys
            .get(KEY_FIELDS)
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter(|(_, spec)| spec.get("required") == Some(&Value::Bool(true)))
            .map(|(name, _)| name.clone())
            .collect();
        for kind in words(def.keys.get(KEY_ENTRY_KINDS)) {
            if let Some(first) = owners.insert(("kind", kind.clone()), def.name.clone()) {
                clash("kind", &kind, &first);
            }
            facts.kind_statuses.insert(kind.clone(), statuses.clone());
            facts.kind_required.insert(kind.clone(), required.clone());
            if let Some(initial) = initial {
                facts.kind_initial.insert(kind, initial.to_string());
            }
        }

        for (key, value) in &def.keys {
            match key.as_str() {
                KEY_ENTRY_KINDS
                | KEY_ANCHORED_KINDS
                | KEY_MEMORY_KINDS
                | KEY_SHARED_ANCHOR_KINDS
                | KEY_JUDGED_KINDS => {
                    let list = keys
                        .entry(key.clone())
                        .or_insert_with(|| Value::Array(Vec::new()));
                    if let (Value::Array(list), Value::Array(more)) = (list, value) {
                        for item in more {
                            if !list.contains(item) {
                                list.push(item.clone());
                            }
                        }
                    }
                }
                KEY_STATUSES | KEY_FIELDS | KEY_HINTS | KEY_FILES | KEY_RELATIONS => {
                    // `files` is keyed by entry kind; `hints` is keyed by status; `relations` by relation name.
                    let what = match key.as_str() {
                        KEY_FIELDS => "field",
                        KEY_FILES => "kind",
                        KEY_HINTS => "hint",
                        KEY_RELATIONS => "relation",
                        _ => "status",
                    };
                    let union = keys
                        .entry(key.clone())
                        .or_insert_with(|| Value::Object(Map::new()));
                    if let (Value::Object(union), Value::Object(more)) = (union, value) {
                        for (name, meaning) in more {
                            let owner = owners
                                .entry((key.as_str(), name.clone()))
                                .or_insert_with(|| def.name.clone());
                            match union.get(name) {
                                Some(held) if held != meaning => clash(what, name, owner),
                                _ => {
                                    union.insert(name.clone(), meaning.clone());
                                }
                            }
                        }
                    }
                }
                KEY_ENTRY_CAP => {
                    if keys.get(key).and_then(Value::as_u64) < value.as_u64() {
                        keys.insert(key.clone(), value.clone());
                    }
                }
                // `initial_status`: the first type's stands.
                _ => {
                    keys.entry(key.clone()).or_insert_with(|| value.clone());
                }
            }
        }

        for (verb, status) in &def.verbs {
            let owner = owners
                .entry(("verb", verb.clone()))
                .or_insert_with(|| def.name.clone());
            match facts.verbs.get(verb) {
                Some(held) if held != status => clash("verb", verb, owner),
                _ => {
                    facts.verbs.insert(verb.clone(), status.clone());
                }
            }
        }
    }

    if errs.is_empty() {
        Ok((keys, facts))
    } else {
        Err(errs)
    }
}

/// The strings of a list value of a type file.
fn words(v: Option<&Value>) -> impl Iterator<Item = String> + '_ {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(String::from)
}

/// Read one embedded type file. The files are part of the binary, so a bad one is a
/// programming error and panics with its name.
fn parse_type(file: &str, text: &str) -> TypeDef {
    let (fm, _) = frontmatter::parse(text).expect(file);
    let mut keys = fm.expect(file).extra;
    TypeDef {
        name: take(&mut keys, "name", file),
        version: take(&mut keys, "version", file),
        verbs: take(&mut keys, "verbs", file),
        keys,
    }
}

/// Remove `key` from a type file's frontmatter and read it as `T`.
fn take<T: DeserializeOwned>(keys: &mut BTreeMap<String, Value>, key: &str, file: &str) -> T {
    let value = keys.remove(key).expect(file);
    serde_json::from_value(value).expect(file)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::librarian::lifecycle::schema::parse_schema;

    #[test]
    fn the_five_core_types_load_sorted_and_each_parses_as_a_readme_schema() {
        let names: Vec<&str> = core_types().iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["bug", "decision", "law", "memory", "task"]);
        for t in core_types() {
            // A type's keys plus a title and a lifetime are a whole legacy readme.
            let mut extra = t.keys.clone();
            extra.insert("lifetime".into(), json!("ledger"));
            let fm = Frontmatter {
                title: Some("T".into()),
                extra,
                ..Frontmatter::default()
            };
            parse_schema(&fm).unwrap_or_else(|e| panic!("{}: {e:?}", t.name));
        }
    }

    #[test]
    fn a_natural_verb_targets_a_status_of_its_type_and_never_a_core_verb_name() {
        for t in core_types() {
            let statuses = t.keys["statuses"].as_object().unwrap();
            for (verb, status) in &t.verbs {
                assert!(
                    statuses.contains_key(status),
                    "{}: {verb} -> {status}",
                    t.name
                );
                assert!(
                    !crate::cli::boxes::core::is_core(verb),
                    "{}: {verb} is a core verb",
                    t.name
                );
            }
        }
    }

    #[test]
    fn a_type_holds_only_type_keys() {
        for t in core_types() {
            assert!(
                t.keys.keys().all(|k| TYPE_KEYS.contains(&k.as_str())),
                "{}",
                t.name
            );
        }
    }

    /// A type made for a test, from the lines a type file holds.
    fn made(name: &str, verbs: &str, keys: &str) -> TypeDef {
        parse_type(
            name,
            &format!("---\nname: {name}\nversion: 1\nverbs: {verbs}\n{keys}---\n"),
        )
    }

    #[test]
    fn two_types_that_clash_are_refused_naming_what_and_both() {
        let a = made(
            "a",
            "{finish: gone}",
            "entry_kinds: [one]\nstatuses: {open: open, wait: blocked, gone: terminal}\ninitial_status: open\nfields: {f: {type: scalar}}\nhints: {gone: look}\n",
        );
        let b = made(
            "b",
            "{finish: open}",
            "entry_kinds: [one]\nstatuses: {open: open, wait: deferred, gone: terminal}\ninitial_status: open\nfields: {f: {type: list}}\nhints: {gone: leave}\n",
        );
        let clash = |what: &str, name: &str| SchemaError::TypeConflict {
            what: what.into(),
            name: name.into(),
            types: vec!["a".into(), "b".into()],
        };
        let errs = merge(&[&a, &b]).unwrap_err();
        for expected in [
            clash("kind", "one"),
            clash("status", "wait"),
            clash("field", "f"),
            clash("hint", "gone"),
            clash("verb", "finish"),
        ] {
            assert!(errs.contains(&expected), "{expected}: {errs:?}");
        }
        assert_eq!(errs.len(), 5, "{errs:?}");
    }

    #[test]
    fn all_core_types_merge_into_one_readme() {
        let defs: Vec<&TypeDef> = core_types().iter().collect();
        let (_, facts) = merge(&defs).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(facts.names, ["bug", "decision", "law", "memory", "task"]);
    }

    #[test]
    fn types_that_agree_merge_in_list_order_with_the_largest_entry_cap() {
        let a = made(
            "a",
            "{finish: gone}",
            "entry_kinds: [one]\nstatuses: {open: open, gone: terminal}\ninitial_status: open\nentry_cap: 200\nanchored_kinds: [one]\n",
        );
        let b = made(
            "b",
            "{finish: gone}",
            "entry_kinds: [two]\nstatuses: {new: open, gone: terminal}\ninitial_status: new\nentry_cap: 100\nanchored_kinds: [two]\n",
        );
        for (defs, kinds, initial) in [
            ([&a, &b], ["one", "two"], "open"),
            ([&b, &a], ["two", "one"], "new"),
        ] {
            let (keys, facts) = merge(&defs).unwrap();
            assert_eq!(keys["entry_kinds"], json!(kinds));
            assert_eq!(keys["anchored_kinds"], json!(kinds));
            assert_eq!(
                keys["statuses"],
                json!({"open": "open", "new": "open", "gone": "terminal"})
            );
            assert_eq!(keys["initial_status"], json!(initial));
            assert_eq!(keys["entry_cap"], json!(200));
            assert!(!keys.contains_key("fields"));
            assert_eq!(facts.names, [defs[0].name.clone(), defs[1].name.clone()]);
            assert_eq!(facts.kind_initial["one"], "open");
            assert_eq!(facts.kind_initial["two"], "new");
            assert!(!facts.kind_statuses["one"].contains("new"));
            assert_eq!(facts.verbs["finish"], "gone");
        }
    }

    #[test]
    fn only_the_bug_kinds_share_an_anchor_alone_or_beside_decisions_and_laws() {
        for types in [
            json!(["bug"]),
            json!(["bug", "decision"]),
            json!(["decision", "bug"]),
            json!(["law", "bug"]),
        ] {
            let fm = Frontmatter {
                title: Some("T".into()),
                extra: BTreeMap::from([
                    ("lifetime".to_string(), json!("ledger")),
                    ("types".to_string(), types.clone()),
                ]),
                ..Frontmatter::default()
            };
            let schema = parse_schema(&fm).unwrap_or_else(|e| panic!("{types}: {e:?}"));
            assert_eq!(schema.shared_anchor_kinds, ["bug", "friction"], "{types}");
        }
        for name in ["decision", "law", "memory", "task"] {
            let keys = &core_type(name).unwrap().keys;
            assert!(!keys.contains_key("shared_anchor_kinds"), "{name}");
        }
    }

    #[test]
    fn no_entry_kind_appears_in_two_core_types() {
        let mut held = BTreeMap::new();
        for t in core_types() {
            for kind in t.keys["entry_kinds"].as_array().unwrap() {
                let kind = kind.as_str().unwrap();
                if let Some(other) = held.insert(kind, &t.name) {
                    panic!("{kind} is a kind of {other} and of {}", t.name);
                }
            }
        }
    }

    #[test]
    fn each_type_file_is_named_after_its_type() {
        for (file, text) in CORE_FILES {
            let name = parse_type(file, text).name;
            assert_eq!(file.strip_suffix(".md"), Some(name.as_str()), "{file}");
        }
    }

    #[test]
    fn type_relations_merge_and_clash_and_allow_collection_overlay() {
        let a = made(
            "a",
            "{finish: gone}",
            "entry_kinds: [one]\nstatuses: {open: open, gone: terminal}\ninitial_status: open\nrelations:\n  provides: {to_types: [feature]}\n",
        );
        let b_ok = made(
            "b",
            "{finish: gone}",
            "entry_kinds: [two]\nstatuses: {open: open, gone: terminal}\ninitial_status: open\nrelations:\n  requires: {to_types: [one]}\n",
        );
        let (keys, _) = merge(&[&a, &b_ok]).unwrap();
        assert_eq!(
            keys["relations"],
            json!({
                "provides": {"to_types": ["feature"]},
                "requires": {"to_types": ["one"]}
            })
        );

        let b_clash = made(
            "b",
            "{finish: gone}",
            "entry_kinds: [two]\nstatuses: {open: open, gone: terminal}\ninitial_status: open\nrelations:\n  provides: {to_types: [two]}\n",
        );
        let errs = merge(&[&a, &b_clash]).unwrap_err();
        assert!(
            errs.contains(&SchemaError::TypeConflict {
                what: "relation".into(),
                name: "provides".into(),
                types: vec!["a".into(), "b".into()],
            }),
            "{errs:?}"
        );

        // A collection readme naming `type: task` may still declare collection-specific `relations:`.
        let fm = Frontmatter {
            title: Some("Tasks".into()),
            extra: BTreeMap::from([
                ("lifetime".to_string(), json!("ledger")),
                ("type".to_string(), json!("task")),
                (
                    "relations".to_string(),
                    json!({"depends_on": {"to_collections": ["work/tasks"]}}),
                ),
            ]),
            ..Frontmatter::default()
        };
        let schema = parse_schema(&fm).unwrap();
        assert_eq!(
            schema.relations["depends_on"].to_collections,
            ["work/tasks"]
        );
    }
}
