//! The evaluation of a `files:` contract of a collection readme: which files an entry of a kind must
//! own, which of them are hidden (hashed in `files/<key>/hidden.sha256`) and which JSON Schema a file
//! must satisfy. `check` calls it through `files::file_report`; the write gate calls it with the
//! files it is about to write.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use super::hashes;
use crate::librarian::lifecycle::layout::{FILES_DIR, HIDDEN_DIR};
use crate::librarian::lifecycle::schema::FileContract;

/// What the contract says of one entry.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Verdict {
    /// One line for each way the entry breaks the contract.
    pub problems: Vec<String>,
    /// `<key>/<name>` of each hidden file of the contract that is not on this clone: not a problem,
    /// and neither validated nor hash-checked.
    pub absent_hidden: Vec<String>,
}

/// A file a write is about to put in the entry folder.
// Task 5 (the write gate) is the caller; until then only tests build one.
#[allow(dead_code)]
pub(super) struct PlannedFile {
    pub name: String,
    pub hidden: bool,
    pub bytes: Vec<u8>,
}

/// Judge the entry `entry_key` of the collection folder `collection_dir` (repo-relative) against
/// `contract`. `None` is a new entry: nothing is held, only `planned` counts. A planned file counts
/// as present, in place of the held one of the same name.
pub(super) fn evaluate(
    root: &Path,
    collection_dir: &str,
    entry_key: Option<&str>,
    contract: &FileContract,
    planned: &[PlannedFile],
) -> Verdict {
    let dir = collection_dir.trim_matches('/');
    let key = entry_key.unwrap_or("<new>");
    let held = |top: &str, name: &str| -> Option<Vec<u8>> {
        entry_key?;
        std::fs::read(root.join(dir).join(top).join(key).join(name)).ok()
    };
    let mut v = Verdict::default();
    let is_hidden = |name: &str| contract.hidden.iter().any(|h| h == name);
    let content = |name: &str| -> Option<Vec<u8>> {
        match planned.iter().find(|p| p.name == name) {
            Some(p) => Some(p.bytes.clone()),
            None => held(
                if is_hidden(name) {
                    HIDDEN_DIR
                } else {
                    FILES_DIR
                },
                name,
            ),
        }
    };
    let path_of = |name: &str| {
        let top = if is_hidden(name) {
            HIDDEN_DIR
        } else {
            FILES_DIR
        };
        format!("{dir}/{top}/{key}/{name}")
    };

    let mut present: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    for name in &contract.required {
        match content(name) {
            Some(bytes) => {
                present.insert(name, bytes);
            }
            None if is_hidden(name) => v.absent_hidden.push(format!("{key}/{name}")),
            None => v.problems.push(format!(
                "{}: required by the readme and not there; attach it with codescout box attach",
                path_of(name)
            )),
        }
    }

    hash_problems(
        root,
        dir,
        key,
        entry_key.is_some(),
        contract,
        &present,
        &mut v,
    );

    for (name, schema_rel) in &contract.schema {
        if let Some(bytes) = present.get(name.as_str()) {
            schema_problems(root, dir, &path_of(name), schema_rel, bytes, &mut v);
        }
    }
    v
}

/// Each hidden file present must match its line of `files/<key>/hidden.sha256`; a line must name a
/// hidden file of the contract.
fn hash_problems(
    root: &Path,
    dir: &str,
    key: &str,
    held: bool,
    contract: &FileContract,
    present: &BTreeMap<&str, Vec<u8>>,
    v: &mut Verdict,
) {
    let hash_path = format!("{dir}/{FILES_DIR}/{key}/{}", hashes::HASH_FILE);
    let text = held
        .then(|| std::fs::read_to_string(root.join(&hash_path)).ok())
        .flatten()
        .unwrap_or_default();
    let lines = match hashes::parse(&text) {
        Ok(lines) => lines,
        Err(e) => {
            v.problems.push(format!("{hash_path}: {e}"));
            return;
        }
    };
    for name in &contract.hidden {
        let Some(bytes) = present.get(name.as_str()) else {
            continue;
        };
        let actual = hashes::sha256_hex(bytes);
        match lines.get(name) {
            Some(want) if *want == actual => {}
            Some(want) => v.problems.push(format!(
                "{dir}/{HIDDEN_DIR}/{key}/{name}: its hash {} is not the {} of {hash_path}; the file \
                 changed after it was attached",
                &actual[..12],
                &want[..12]
            )),
            None => v.problems.push(format!(
                "{dir}/{HIDDEN_DIR}/{key}/{name}: {hash_path} has no line for it; attach it again"
            )),
        }
    }
    for name in lines.keys() {
        if !contract.hidden.contains(name) {
            v.problems.push(format!(
                "{hash_path}: a line names {name}, which is not a hidden file of the contract"
            ));
        }
    }
}

/// `bytes` (the file at `file_path`) against the schema file `schema_rel` of the collection folder.
fn schema_problems(
    root: &Path,
    dir: &str,
    file_path: &str,
    schema_rel: &str,
    bytes: &[u8],
    v: &mut Verdict,
) {
    let schema_path = format!("{dir}/{schema_rel}");
    let Ok(text) = std::fs::read_to_string(root.join(&schema_path)) else {
        v.problems.push(format!(
            "{schema_path}: the schema of {file_path} is not there or cannot be read"
        ));
        return;
    };
    let Ok(schema) = serde_json::from_str::<Value>(&text) else {
        v.problems
            .push(format!("{schema_path}: the schema is not valid JSON"));
        return;
    };
    if let Some(r) = file_ref(&schema) {
        v.problems.push(format!(
            "{schema_path}: holds $ref {r}; external refs are not resolved, so {file_path} was not \
             validated; inline the definition"
        ));
        return;
    }
    let validator = match jsonschema::validator_for(&schema) {
        Ok(validator) => validator,
        Err(e) => {
            v.problems
                .push(format!("{schema_path}: not a valid JSON Schema: {e}"));
            return;
        }
    };
    let Ok(instance) = serde_json::from_slice::<Value>(bytes) else {
        v.problems.push(format!("{file_path}: not valid JSON"));
        return;
    };
    for e in validator.iter_errors(&instance) {
        let at = e.instance_path.to_string();
        let at = if at.is_empty() { "/" } else { &at };
        v.problems
            .push(format!("{file_path}: at {at}: {e} (schema {schema_path})"));
    }
}

/// The first `$ref` of `schema` that is not a fragment of the same document (`#...`).
fn file_ref(schema: &Value) -> Option<String> {
    match schema {
        Value::Object(map) => map.iter().find_map(|(k, v)| match v {
            Value::String(s) if k == "$ref" && !s.starts_with('#') => Some(s.clone()),
            _ => file_ref(v),
        }),
        Value::Array(items) => items.iter().find_map(file_ref),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = "docs/boxes/c/c";
    const SCHEMA: &str = r#"{"type":"array","items":{"type":"object","required":["name"]}}"#;

    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(DIR).join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn contract(required: &[&str], hidden: &[&str], schema: &[(&str, &str)]) -> FileContract {
        let strs = |a: &[&str]| a.iter().map(|s| s.to_string()).collect();
        FileContract {
            statuses: vec![],
            required: strs(required),
            hidden: strs(hidden),
            schema: schema
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
        }
    }

    /// A `hidden.sha256` for entry `k` with the lines `(name, content)`.
    fn hash_file(root: &Path, k: &str, lines: &[(&str, &str)]) {
        let m: BTreeMap<String, String> = lines
            .iter()
            .map(|(n, c)| (n.to_string(), hashes::sha256_hex(c.as_bytes())))
            .collect();
        put(
            root,
            &format!("files/{k}/hidden.sha256"),
            &hashes::render(&m),
        );
    }

    fn eval(root: &Path, c: &FileContract, planned: &[PlannedFile]) -> Verdict {
        evaluate(root, DIR, Some("k"), c, planned)
    }

    #[test]
    fn a_required_file_missing_is_a_problem_naming_the_path() {
        let d = tempfile::tempdir().unwrap();
        let v = eval(d.path(), &contract(&["a.txt"], &[], &[]), &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(
            v.problems[0].starts_with(&format!("{DIR}/files/k/a.txt:")),
            "{v:?}"
        );
        assert!(v.absent_hidden.is_empty());
        // Mutation caught: a required file that is present still reported, or never reported.
        put(d.path(), "files/k/a.txt", "x");
        assert!(eval(d.path(), &contract(&["a.txt"], &[], &[]), &[])
            .problems
            .is_empty());
    }

    #[test]
    fn a_hidden_file_is_looked_for_in_hidden_k_and_a_visible_one_in_files_k() {
        let d = tempfile::tempdir().unwrap();
        // h.txt sits where a visible file goes, v.txt where a hidden one goes: both are misplaced.
        put(d.path(), "files/k/h.txt", "h");
        put(d.path(), ".hidden/k/v.txt", "v");
        let c = contract(&["h.txt", "v.txt"], &["h.txt"], &[]);
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.absent_hidden, ["k/h.txt"], "{v:?}");
        assert!(
            v.problems.iter().any(|p| p.contains("files/k/v.txt")),
            "{v:?}"
        );
        // Mutation caught: swapping the two folders makes the correct layout fail.
        let d = tempfile::tempdir().unwrap();
        put(d.path(), ".hidden/k/h.txt", "h");
        put(d.path(), "files/k/v.txt", "v");
        hash_file(d.path(), "k", &[("h.txt", "h")]);
        assert_eq!(eval(d.path(), &c, &[]), Verdict::default());
    }

    fn schema_case(expected: &str) -> (tempfile::TempDir, FileContract) {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "files/k/expected.json", expected);
        put(d.path(), "scripts/expected.schema.json", SCHEMA);
        let c = contract(
            &["expected.json"],
            &[],
            &[("expected.json", "scripts/expected.schema.json")],
        );
        (d, c)
    }

    #[test]
    fn a_schema_violation_names_the_file_and_the_json_pointer() {
        let (d, c) = schema_case(r#"[{"name":"a"},{"other":1}]"#);
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(
            v.problems[0].contains(&format!("{DIR}/files/k/expected.json")),
            "{v:?}"
        );
        assert!(v.problems[0].contains("at /1"), "{v:?}");
        // Mutation caught: validating nothing; and a valid file must not be flagged.
        let (d, c) = schema_case(r#"[{"name":"a"}]"#);
        assert!(eval(d.path(), &c, &[]).problems.is_empty());
    }

    #[test]
    fn a_file_that_is_not_json_is_a_problem() {
        let (d, c) = schema_case("not json");
        let v = eval(d.path(), &c, &[]);
        assert!(
            v.problems.iter().any(|p| p.contains("not valid JSON")),
            "{v:?}"
        );
    }

    #[test]
    fn a_schema_file_that_is_not_json_schema_is_a_problem() {
        let (d, c) = schema_case("[]");
        put(
            d.path(),
            "scripts/expected.schema.json",
            r#"{"type":"nonsense"}"#,
        );
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(
            v.problems[0].contains("scripts/expected.schema.json"),
            "{v:?}"
        );
        assert!(v.problems[0].contains("not a valid JSON Schema"), "{v:?}");
    }

    #[test]
    fn a_schema_path_that_does_not_exist_is_a_problem_naming_the_path() {
        let (d, c) = schema_case("[]");
        std::fs::remove_file(d.path().join(DIR).join("scripts/expected.schema.json")).unwrap();
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(
            v.problems[0].starts_with(&format!("{DIR}/scripts/expected.schema.json:")),
            "{v:?}"
        );
    }

    #[test]
    fn a_file_ref_in_a_schema_is_reported_as_unresolved() {
        let (d, c) = schema_case("[]");
        put(
            d.path(),
            "scripts/expected.schema.json",
            r#"{"type":"array","items":{"$ref":"other.json"}}"#,
        );
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(
            v.problems[0].contains("external refs are not resolved"),
            "{v:?}"
        );
        // Mutation caught: a local `#/` ref must not be taken for a file ref.
        put(
            d.path(),
            "scripts/expected.schema.json",
            r##"{"$defs":{"o":{"type":"object"}},"type":"array","items":{"$ref":"#/$defs/o"}}"##,
        );
        assert!(eval(d.path(), &c, &[]).problems.is_empty());
    }

    fn hidden_case(content: &str, line: Option<&str>) -> (tempfile::TempDir, FileContract) {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), ".hidden/k/h.json", content);
        if let Some(l) = line {
            hash_file(d.path(), "k", &[("h.json", l)]);
        }
        (d, contract(&["h.json"], &["h.json"], &[]))
    }

    #[test]
    fn a_hash_mismatch_names_the_file_and_the_first_12_hex_of_both() {
        let (d, c) = hidden_case("changed", Some("original"));
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        let (a, w) = (
            hashes::sha256_hex(b"changed"),
            hashes::sha256_hex(b"original"),
        );
        assert!(
            v.problems[0].contains(&format!("{DIR}/.hidden/k/h.json")),
            "{v:?}"
        );
        assert!(
            v.problems[0].contains(&a[..12]) && v.problems[0].contains(&w[..12]),
            "{v:?}"
        );
        assert!(!v.problems[0].contains(&a[..13]), "only 12 digits: {v:?}");
        // Mutation caught: comparing nothing; a matching hash must pass.
        let (d, c) = hidden_case("same", Some("same"));
        assert_eq!(eval(d.path(), &c, &[]), Verdict::default());
    }

    #[test]
    fn a_hidden_file_with_no_hash_line_is_a_problem() {
        let (d, c) = hidden_case("x", None);
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(v.problems[0].contains("no line for it"), "{v:?}");
    }

    #[test]
    fn a_hash_line_with_no_file_in_the_contract_is_a_problem() {
        let (d, c) = hidden_case("x", Some("x"));
        hash_file(d.path(), "k", &[("h.json", "x"), ("stray.json", "y")]);
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(v.problems[0].contains("stray.json"), "{v:?}");
    }

    #[test]
    fn an_absent_hidden_file_is_no_problem_and_is_counted_in_absent_hidden() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), ".hidden/k/b.json", "[]");
        hash_file(d.path(), "k", &[("a.json", "A"), ("b.json", "[]")]);
        let c = contract(
            &["a.json", "b.json"],
            &["a.json", "b.json"],
            &[("a.json", "s.json"), ("b.json", "s.json")],
        );
        put(d.path(), "s.json", r#"{"type":"array"}"#);
        let v = eval(d.path(), &c, &[]);
        assert_eq!(
            v,
            Verdict {
                problems: vec![],
                absent_hidden: vec!["k/a.json".into()]
            }
        );
        // A present hidden file still validates (and an absent one is not validated).
        put(d.path(), ".hidden/k/b.json", "{}");
        hash_file(d.path(), "k", &[("a.json", "A"), ("b.json", "{}")]);
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(v.problems[0].contains(".hidden/k/b.json"), "{v:?}");
    }

    #[test]
    fn planned_files_count_as_present_and_are_hashed_from_their_bytes() {
        let d = tempfile::tempdir().unwrap();
        hash_file(d.path(), "k", &[("h.json", "right")]);
        let c = contract(&["h.json", "v.txt"], &["h.json"], &[]);
        let plan = |bytes: &str| {
            vec![
                PlannedFile {
                    name: "h.json".into(),
                    hidden: true,
                    bytes: bytes.into(),
                },
                PlannedFile {
                    name: "v.txt".into(),
                    hidden: false,
                    bytes: b"v".to_vec(),
                },
            ]
        };
        // Nothing on disk but the hash line: the planned files stand in for the held ones.
        assert_eq!(eval(d.path(), &c, &plan("right")), Verdict::default());
        let v = eval(d.path(), &c, &plan("wrong"));
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(
            v.problems[0].contains(&hashes::sha256_hex(b"wrong")[..12]),
            "{v:?}"
        );
        // A new entry holds nothing: only the planned files count.
        let v = evaluate(d.path(), DIR, None, &c, &plan("right")[1..]);
        assert!(v.problems.is_empty(), "h.json is hidden, so absent: {v:?}");
        assert_eq!(v.absent_hidden, ["<new>/h.json"]);
    }
}
