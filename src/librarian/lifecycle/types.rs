//! The core entry types that ship in the binary: what a collection readme can name instead of
//! declaring its statuses and fields. One file per type under `types/`, frontmatter only:
//! `name`, `version`, `verbs` (natural verb to target status), then keys from [`TYPE_KEYS`].

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::de::DeserializeOwned;
use serde_json::Value;

use super::schema::{
    KEY_ANCHORED_KINDS, KEY_ENTRY_CAP, KEY_ENTRY_KINDS, KEY_FIELDS, KEY_FILES, KEY_HINTS,
    KEY_INITIAL_STATUS, KEY_JUDGED_KINDS, KEY_MEMORY_KINDS, KEY_SHARED_ANCHOR_KINDS, KEY_STATUSES,
};
use crate::markdown::frontmatter;

/// The readme keys that belong to an entry type.
pub const TYPE_KEYS: [&str; 11] = [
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
];

/// The embedded type files, as `(file name, text)`.
const CORE_FILES: [(&str, &str); 4] = [
    ("bug.md", include_str!("types/bug.md")),
    ("decision.md", include_str!("types/decision.md")),
    ("law.md", include_str!("types/law.md")),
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
    use crate::markdown::frontmatter::Frontmatter;

    #[test]
    fn the_four_core_types_load_sorted_and_each_parses_as_a_readme_schema() {
        let names: Vec<&str> = core_types().iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["bug", "decision", "law", "task"]);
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
}
