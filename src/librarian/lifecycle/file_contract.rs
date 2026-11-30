//! The evaluation of a `files:` contract of a collection readme: which files an entry of a kind must
//! own, which of them are hidden (hashed in `files/<key>/hidden.sha256`) and which JSON Schema a file
//! must satisfy. `check` calls it, and so does the write gate on every route, with the files it is
//! about to write.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use crate::librarian::read_door::{self as door, ReadError};

use super::hashes;
use super::layout::{FILES_DIR, HIDDEN_DIR};
use super::schema::{CollectionSchema, FileContract};

/// A refusal of the gate: what it refused, and the lines that say how to go on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractRefusal {
    pub reason: String,
    pub hint: Option<String>,
}

/// The hash file of the hidden files of `entry_key`, repo-relative.
pub fn hash_file_rel(collection_dir: &str, entry_key: &str) -> String {
    let dir = collection_dir.trim_matches('/');
    format!(
        "{dir}{}{FILES_DIR}/{entry_key}/{}",
        if dir.is_empty() { "" } else { "/" },
        hashes::HASH_FILE
    )
}

/// The text of the hash file `rel`, empty when there is none. A file that cannot be read, or does
/// not parse, is an error naming why: a line written over it would drop the hashes it holds.
pub fn read_hash_file(root: &Path, rel: &str) -> Result<String, String> {
    // Through the read door: a hash file that links out of the repository is refused (fail
    // closed, the same reason as any unreadable one), never read.
    let text = match door::for_project(root).text(&root.join(rel)) {
        Ok(t) => t,
        Err(ReadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(String::new())
        }
        Err(e) => return Err(format!("cannot read {rel}: {e}")),
    };
    hashes::parse(&text).map_err(|why| format!("{rel} is not a list of hashes ({why})"))?;
    Ok(text)
}

/// What the contract says of one entry.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    /// One line for each way the entry breaks the contract.
    pub problems: Vec<String>,
    /// `<key>/<name>` of each hidden file of the contract that is not on this clone: not a problem,
    /// and neither validated nor hash-checked.
    pub absent_hidden: Vec<String>,
}

/// A file a write is about to put in the entry folder.
pub struct PlannedFile {
    pub name: String,
    pub hidden: bool,
    pub bytes: Vec<u8>,
}

/// Judge the entry `entry_key` of the collection folder `collection_dir` (repo-relative) of the box
/// `box_key` against `contract`. `None` is a new entry: nothing is held, only `planned` counts. A
/// planned file counts as present, in place of the held one of the same name.
pub fn evaluate(
    root: &Path,
    box_key: &str,
    collection_dir: &str,
    entry_key: Option<&str>,
    contract: &FileContract,
    planned: &[PlannedFile],
) -> Verdict {
    evaluate_with(
        root,
        collection_dir,
        entry_key,
        contract,
        planned,
        &|name, hidden| attach_remedy(box_key, entry_key, name, hidden),
    )
}

/// [`evaluate`] with the remedy of a missing file given by `remedy(name, hidden)`: a write that
/// cannot take `--attach` itself (a promote) names the entry the file is attached to instead.
pub fn evaluate_with(
    root: &Path,
    collection_dir: &str,
    entry_key: Option<&str>,
    contract: &FileContract,
    planned: &[PlannedFile],
    remedy: &dyn Fn(&str, bool) -> String,
) -> Verdict {
    let dir = collection_dir.trim_matches('/');
    let key = entry_key.unwrap_or("<new>");
    // A held file is read through the read door. A door refusal (a link out of the repository, a
    // deny-listed path) fails closed: it is `Err`, a problem naming the path and the reason, and
    // the file is never validated or hashed; it does not read as absent. Any other failure to
    // read (missing, not a file we can open) is `Ok(None)`: absent, as before.
    let door = door::for_project(root);
    let held = |top: &str, name: &str| -> Result<Option<Vec<u8>>, String> {
        if entry_key.is_none() {
            return Ok(None);
        }
        match door.bytes(&root.join(at(dir, &format!("{top}/{key}/{name}")))) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e @ ReadError::Refused(_)) => Err(e.to_string()),
            Err(ReadError::Io(_)) => Ok(None),
        }
    };
    let mut v = Verdict::default();
    let is_hidden = |name: &str| contract.hidden.iter().any(|h| h == name);
    let top_of = |name: &str| {
        if is_hidden(name) {
            HIDDEN_DIR
        } else {
            FILES_DIR
        }
    };
    let content = |name: &str| -> Result<Option<Vec<u8>>, String> {
        match planned.iter().find(|p| p.name == name) {
            Some(p) => Ok(Some(p.bytes.clone())),
            None => held(top_of(name), name),
        }
    };
    // A new entry's file is named by its name alone: it has no folder yet.
    let path_of = |name: &str| match entry_key {
        Some(key) => at(dir, &format!("{}/{key}/{name}", top_of(name))),
        None => name.to_string(),
    };

    for p in planned {
        if contract.required.contains(&p.name) && p.hidden != is_hidden(&p.name) {
            v.problems.push(if p.hidden {
                format!(
                    "{}: is not hidden in the contract; attach it without --hidden",
                    p.name
                )
            } else {
                format!(
                    "{}: is hidden in the contract; attach it with --hidden",
                    p.name
                )
            });
        }
    }

    // A hidden file of the contract in the committed folder puts what the contract hides into git.
    let committed_copy = |name: &str| {
        entry_key.is_some()
            && root
                .join(at(dir, &format!("{FILES_DIR}/{key}/{name}")))
                .exists()
    };
    for name in contract.hidden.iter().filter(|n| committed_copy(n)) {
        v.problems.push(format!(
            "{}: committed although the contract hides it; attach it with --hidden, then `git rm` it",
            at(dir, &format!("{FILES_DIR}/{key}/{name}"))
        ));
    }

    let mut present: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    for name in &contract.required {
        match content(name) {
            Ok(Some(bytes)) => {
                present.insert(name, bytes);
            }
            Err(why) => v
                .problems
                .push(format!("{}: cannot be read: {why}", path_of(name))),
            // Reported above as a committed copy, not as a file this clone lacks.
            Ok(None) if is_hidden(name) && committed_copy(name) => {}
            Ok(None) if is_hidden(name) => v.absent_hidden.push(format!("{key}/{name}")),
            Ok(None) => v.problems.push(format!(
                "{}: required by the readme and not there; {}",
                path_of(name),
                remedy(name, false)
            )),
        }
    }

    hash_problems(root, dir, entry_key, contract, &present, planned, &mut v);

    for (name, schema_rel) in &contract.schema {
        if let Some(bytes) = present.get(name.as_str()) {
            schema_problems(root, dir, &path_of(name), schema_rel, bytes, &mut v);
        }
    }
    v
}

/// How to attach the missing `name`: to an entry that exists, with `edit`; to the entry `add` files,
/// in the same call.
fn attach_remedy(box_key: &str, entry_key: Option<&str>, name: &str, hidden: bool) -> String {
    let flag = if hidden { " --hidden" } else { "" };
    match entry_key {
        Some(key) => {
            format!("attach it with `codescout box {box_key} edit {key} --attach {name}{flag}`")
        }
        None => format!("add `--attach {name}{flag}` to this call"),
    }
}

/// The hidden files of the contract of `kind`: the only files whose hash `--attach --hidden`
/// commits. Empty for a kind without a contract.
pub fn hashed_names<'a>(schema: &'a CollectionSchema, kind: &str) -> &'a [String] {
    schema.files.get(kind).map_or(&[], |c| c.hidden.as_slice())
}

/// Whether `contract` holds in `status`: a contract without `statuses` holds in every status.
pub fn binds(contract: &FileContract, status: &str) -> bool {
    contract.statuses.is_empty() || contract.statuses.iter().any(|s| s == status)
}

/// A write that puts an entry of the collection folder `dir` (repo-relative) into `status`.
pub struct StatusWrite<'a> {
    /// The box key and the verb, for the command a refusal in a linked worktree names.
    pub box_key: &'a str,
    pub verb: &'a str,
    pub dir: &'a str,
    /// The entry as the refusal names it: its key, or the quoted title of the entry `add` files.
    pub entry: &'a str,
    /// The key of an entry that exists; `None` for the entry `add` files, which holds nothing yet.
    pub entry_key: Option<&'a str>,
    pub kind: &'a str,
    pub status: &'a str,
    /// The box and the entry key a missing file is attached to, when the write takes no `--attach`
    /// itself: a promote attaches to its source entry. `None`: the write, or the entry it names.
    pub attach_via: Option<(&'a str, &'a str)>,
}

/// The line of a hidden file that the hash file lists and this clone does not hold.
const NOT_ON_THIS_CLONE: &str =
    "is not on this clone: a status that claims the input is complete is set where the input is";

/// The write gate, asked before anything is written: `Err` when `w` puts its entry into a status
/// the contract of its kind binds ([`binds`]) and the entry, with the files `planned`, breaks it
/// ([`evaluate`]). A hidden file absent here refuses too, unlike in `check`: a hash line names it
/// when it was attached on another clone, and the refusal says so; in a linked worktree it names
/// the main checkout, where hidden files are attached and kept.
pub fn gate_status(
    root: &Path,
    schema: &CollectionSchema,
    w: &StatusWrite<'_>,
    planned: &[PlannedFile],
) -> Result<(), ContractRefusal> {
    let Some(contract) = schema.files.get(w.kind) else {
        return Ok(());
    };
    if !binds(contract, w.status) {
        return Ok(());
    }
    let remedy = |name: &str, hidden: bool| match w.attach_via {
        Some((box_key, key)) => attach_remedy(box_key, Some(key), name, hidden),
        None => attach_remedy(w.box_key, w.entry_key, name, hidden),
    };
    let verdict = evaluate_with(root, w.dir, w.entry_key, contract, planned, &remedy);
    let mut lines = verdict.problems;
    let hashed = w
        .entry_key
        .and_then(|key| read_hash_file(root, &hash_file_rel(w.dir, key)).ok())
        .and_then(|text| hashes::parse(&text).ok())
        .unwrap_or_default();
    for absent in &verdict.absent_hidden {
        let name = absent.rsplit_once('/').map_or(absent.as_str(), |(_, n)| n);
        if hashed.contains_key(name) {
            lines.push(format!("{name} {NOT_ON_THIS_CLONE}"));
        } else {
            lines.push(format!(
                "{name}: required by the readme and not attached; {}",
                remedy(name, true)
            ));
        }
    }
    if lines.is_empty() {
        return Ok(());
    }
    // A hidden file is attached and kept in one checkout only: `--attach --hidden` is refused in a
    // linked worktree, so there the remedy of any absent hidden file is the main checkout.
    if !verdict.absent_hidden.is_empty() {
        if let Some((_, main)) = crate::librarian::current_project::linked_checkout(root) {
            let main = crate::util::fs::to_forward_slash(&main);
            lines.push(format!(
                "this checkout is a linked worktree, and hidden files are attached and kept in the main checkout: codescout box --project {main} {} {} …",
                w.attach_via.map_or(w.box_key, |(b, _)| b),
                if w.attach_via.is_some() { "edit" } else { w.verb }
            ));
        }
    }
    Err(ContractRefusal {
        reason: format!(
            "the entry {} cannot take the status {}: it breaks the files contract the readme gives the kind {}",
            w.entry, w.status, w.kind
        ),
        hint: Some(lines.join("\n")),
    })
}

/// Each hidden file present must match its line of `files/<key>/hidden.sha256`; a line must name a
/// hidden file of the contract. A planned hidden file replaces its line, as the write does.
fn hash_problems(
    root: &Path,
    dir: &str,
    entry_key: Option<&str>,
    contract: &FileContract,
    present: &BTreeMap<&str, Vec<u8>>,
    planned: &[PlannedFile],
    v: &mut Verdict,
) {
    let key = entry_key.unwrap_or("<new>");
    let hash_path = hash_file_rel(dir, key);
    let text = if entry_key.is_some() {
        match read_hash_file(root, &hash_path) {
            Ok(text) => text,
            Err(reason) => {
                v.problems.push(reason);
                return;
            }
        }
    } else {
        String::new()
    };
    let Ok(mut lines) = hashes::parse(&text) else {
        return;
    };
    for p in planned.iter().filter(|p| contract.hidden.contains(&p.name)) {
        lines.insert(p.name.clone(), hashes::sha256_hex(&p.bytes));
    }
    for name in &contract.hidden {
        let Some(bytes) = present.get(name.as_str()) else {
            continue;
        };
        let actual = hashes::sha256_hex(bytes);
        let file = match entry_key {
            Some(_) => at(dir, &format!("{HIDDEN_DIR}/{key}/{name}")),
            None => name.clone(),
        };
        match lines.get(name) {
            Some(want) if *want == actual => {}
            Some(want) => v.problems.push(format!(
                "{file}: its hash {} is not the {} of {hash_path}; the file changed after it was attached",
                &actual[..12],
                &want[..12]
            )),
            None => v.problems.push(format!(
                "{file}: {hash_path} has no line for it; attach it again"
            )),
        }
    }
    for name in lines.keys() {
        if !contract.hidden.contains(name) {
            v.problems.push(format!(
                "{hash_path}: a line names {name}, which is not a hidden file of the contract; delete that line by hand"
            ));
        }
    }
}

/// `tail` below the collection folder `dir`, repo-relative; `dir` is empty for a collection at the
/// repository root.
fn at(dir: &str, tail: &str) -> String {
    if dir.is_empty() {
        tail.to_string()
    } else {
        format!("{dir}/{tail}")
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
    let schema_path = at(dir, schema_rel);
    // Through the read door; a refusal (a link out of the repository) fails closed with the same
    // problem as an unreadable file, naming the reason, and the schema is never applied.
    let text = match door::for_project(root).text(&root.join(&schema_path)) {
        Ok(text) => text,
        Err(ReadError::Refused(e)) => {
            v.problems.push(format!(
                "{schema_path}: the schema of {file_path} cannot be read: {e:#}"
            ));
            return;
        }
        Err(ReadError::Io(_)) => {
            v.problems.push(format!(
                "{schema_path}: the schema of {file_path} is not there or cannot be read"
            ));
            return;
        }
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
    let errors: Vec<_> = validator.iter_errors(&instance).collect();
    if errors.is_empty() {
        return;
    }
    // The paths once and three violations at most: the masked message leaves the instance out.
    let shown: Vec<String> = errors
        .iter()
        .take(3)
        .map(|e| {
            let at = e.instance_path.to_string();
            let at = if at.is_empty() { "/" } else { &at };
            format!("at {at}: {}", e.masked())
        })
        .collect();
    let more = match errors.len().saturating_sub(shown.len()) {
        0 => String::new(),
        n => format!("; and {n} more"),
    };
    v.problems.push(format!(
        "{file_path}: breaks the schema {schema_path}: {}{more}",
        shown.join("; ")
    ));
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
        evaluate(root, "c", DIR, Some("k"), c, planned)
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
        assert!(v.absent_hidden.is_empty(), "{v:?}");
        assert!(
            v.problems
                .iter()
                .any(|p| p.contains("files/k/h.txt: committed although the contract hides it")),
            "{v:?}"
        );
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

    fn plan(bytes: &str, h_hidden: bool) -> Vec<PlannedFile> {
        vec![
            PlannedFile {
                name: "h.json".into(),
                hidden: h_hidden,
                bytes: bytes.into(),
            },
            PlannedFile {
                name: "v.txt".into(),
                hidden: false,
                bytes: b"v".to_vec(),
            },
        ]
    }

    #[test]
    fn planned_files_count_as_present_and_are_hashed_from_their_bytes() {
        let c = contract(&["h.json", "v.txt"], &["h.json"], &[]);
        // A new entry, no hash file: the plan alone is whole (the write adds the line).
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            evaluate(d.path(), "c", DIR, None, &c, &plan("new", true)),
            Verdict::default()
        );
        // An existing entry with an old line: new bytes replace it, as the write does.
        let d = tempfile::tempdir().unwrap();
        hash_file(d.path(), "k", &[("h.json", "old")]);
        assert_eq!(eval(d.path(), &c, &plan("new", true)), Verdict::default());
        // A line of a file that is not planned still counts: another name's stray line is a problem.
        hash_file(d.path(), "k", &[("h.json", "old"), ("stray.json", "s")]);
        let v = eval(d.path(), &c, &plan("new", true));
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(v.problems[0].contains("stray.json"), "{v:?}");
        // A new entry that plans only the visible file: h.json is hidden, so absent.
        let d = tempfile::tempdir().unwrap();
        let v = evaluate(d.path(), "c", DIR, None, &c, &plan("x", true)[1..]);
        assert!(v.problems.is_empty(), "{v:?}");
        assert_eq!(v.absent_hidden, ["<new>/h.json"]);
    }

    #[test]
    fn a_planned_file_attached_on_the_wrong_side_of_hidden_is_a_problem() {
        let c = contract(&["h.json", "v.txt"], &["h.json"], &[]);
        let d = tempfile::tempdir().unwrap();
        let v = evaluate(d.path(), "c", DIR, None, &c, &plan("x", false));
        assert!(
            v.problems
                .iter()
                .any(|p| p.contains("h.json") && p.contains("attach it with --hidden")),
            "{v:?}"
        );
        let mut wrong = plan("x", true);
        wrong[1].hidden = true;
        let v = evaluate(d.path(), "c", DIR, None, &c, &wrong);
        assert!(
            v.problems
                .iter()
                .any(|p| p.contains("v.txt") && p.contains("without --hidden")),
            "{v:?}"
        );
    }

    #[test]
    fn a_missing_required_file_names_the_real_verb() {
        let d = tempfile::tempdir().unwrap();
        let v = eval(d.path(), &contract(&["a.txt"], &[], &[]), &[]);
        assert!(
            v.problems[0].contains("`codescout box c edit k --attach a.txt`"),
            "{v:?}"
        );
    }

    // mutation: a new entry's lines name the placeholder `<new>` or send the agent to `edit`.
    #[test]
    fn a_new_entry_names_the_file_alone_and_this_call() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "scripts/s.json", SCHEMA);
        let c = contract(
            &["a.txt", "h.json"],
            &["h.json"],
            &[("h.json", "scripts/s.json")],
        );
        let planned = [PlannedFile {
            name: "h.json".into(),
            hidden: true,
            bytes: br#"[{"other":1}]"#.to_vec(),
        }];
        let v = evaluate(d.path(), "c", DIR, None, &c, &planned);
        assert_eq!(v.problems.len(), 2, "{v:?}");
        assert_eq!(
            v.problems[0],
            "a.txt: required by the readme and not there; add `--attach a.txt` to this call"
        );
        assert!(v.problems[1].starts_with("h.json: "), "{v:?}");
        for p in &v.problems {
            assert!(!p.contains("<new>") && !p.contains(" edit "), "{p}");
        }
    }

    // mutation: a committed copy of a hidden file is left unseen, or reported as not attached.
    #[test]
    fn a_committed_copy_of_a_hidden_file_is_a_problem() {
        let c = contract(&["h.json"], &["h.json"], &[]);
        let want = format!(
            "{DIR}/files/k/h.json: committed although the contract hides it; attach it with --hidden, then `git rm` it"
        );
        // Only the committed copy: a problem, and not an absent hidden file.
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "files/k/h.json", "[]");
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems, std::slice::from_ref(&want), "{v:?}");
        assert!(v.absent_hidden.is_empty(), "{v:?}");
        // Both copies: the hidden one is whole, the committed one is still a problem.
        put(d.path(), ".hidden/k/h.json", "[]");
        hash_file(d.path(), "k", &[("h.json", "[]")]);
        assert_eq!(eval(d.path(), &c, &[]).problems, [want]);
    }

    // mutation: every violation is a line of its own that repeats the paths and the instance.
    #[test]
    fn a_hundred_violations_are_one_short_line() {
        let items = vec![r#"{"other":"a long value that must not be repeated"}"#; 100].join(",");
        let (d, c) = schema_case(&format!("[{items}]"));
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        let p = &v.problems[0];
        assert!(p.len() < 400, "{} bytes: {p}", p.len());
        assert_eq!(
            p.matches("files/k/expected.json").count(),
            1,
            "the file once: {p}"
        );
        assert_eq!(
            p.matches("expected.schema.json").count(),
            1,
            "the schema once: {p}"
        );
        assert!(p.contains("at /0") && p.contains("at /2"), "{p}");
        assert!(!p.contains("at /3"), "{p}");
        assert!(p.ends_with("and 97 more"), "{p}");
        assert!(!p.contains("long value"), "the instance is masked: {p}");
    }

    // mutation: the shared reason of an unparsable hash file says a copy was stopped.
    #[test]
    fn a_corrupt_hash_file_in_check_says_nothing_of_a_copy() {
        let (d, c) = hidden_case("x", None);
        put(d.path(), "files/k/hidden.sha256", "not a line\n");
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(v.problems[0].contains("line 1"), "{v:?}");
        assert!(!v.problems[0].contains("copied"), "{v:?}");
    }

    // mutation: leave the remedy out of the stale-line problem.
    #[test]
    fn a_stale_hash_line_says_to_delete_it_by_hand() {
        let (d, c) = hidden_case("x", None);
        hash_file(d.path(), "k", &[("h.json", "x"), ("old.pdf", "old")]);
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(v.problems[0].contains("old.pdf"), "{v:?}");
        assert!(
            v.problems[0].contains("delete that line"),
            "a line --attach cannot clear names its remedy: {v:?}"
        );
    }

    #[test]
    fn a_collection_at_the_repository_root_reads_below_the_root() {
        let d = tempfile::tempdir().unwrap();
        let w = |rel: &str, text: &str| {
            let p = d.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        w(".hidden/k/h.json", "[]");
        w(
            "files/k/hidden.sha256",
            &format!("{}  h.json\n", hashes::sha256_hex(b"[]")),
        );
        w("s.json", r#"{"type":"array"}"#);
        let c = contract(&["h.json"], &["h.json"], &[("h.json", "s.json")]);
        assert_eq!(
            evaluate(d.path(), "c", "", Some("k"), &c, &[]),
            Verdict::default()
        );
        w(".hidden/k/h.json", "{}");
        let v = evaluate(d.path(), "c", "", Some("k"), &c, &[]);
        assert!(v.problems.iter().all(|p| !p.starts_with('/')), "{v:?}");
    }

    #[test]
    fn an_unreadable_hash_file_is_reported_once() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), ".hidden/k/a.json", "1");
        put(d.path(), ".hidden/k/b.json", "2");
        let p = d.path().join(DIR).join("files/k");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("hidden.sha256"), [0xff, 0xfe, 0x00]).unwrap();
        let c = contract(&["a.json", "b.json"], &["a.json", "b.json"], &[]);
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(v.problems[0].contains("hidden.sha256"), "{v:?}");
        assert!(!v.problems[0].contains("no line"), "{v:?}");
    }

    /// A file at `rel` below the collection folder that is a symlink to a file in another tempdir.
    #[cfg(unix)]
    fn link_out(root: &Path, rel: &str, outside_text: &str) -> tempfile::TempDir {
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("outside.txt");
        std::fs::write(&target, outside_text).unwrap();
        let p = root.join(DIR).join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&target, p).unwrap();
        outside
    }

    #[cfg(unix)]
    #[test]
    fn a_required_file_that_links_outside_the_repository_is_refused_not_read() {
        let (d, c) = schema_case("[]");
        std::fs::remove_file(d.path().join(DIR).join("files/k/expected.json")).unwrap();
        // The outside bytes satisfy the schema: reading through the link would pass.
        let _outside = link_out(d.path(), "files/k/expected.json", r#"[{"name":"a"}]"#);
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(
            v.problems[0].starts_with(&format!("{DIR}/files/k/expected.json: cannot be read")),
            "{v:?}"
        );
        assert!(v.problems[0].contains("refusing to read"), "{v:?}");
        assert!(!v.problems[0].contains("required by the readme"), "{v:?}");
    }

    #[cfg(unix)]
    #[test]
    fn a_hash_file_that_links_outside_the_repository_is_refused_not_read() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), ".hidden/k/h.json", "x");
        let line = format!("{}  h.json\n", hashes::sha256_hex(b"x"));
        let _outside = link_out(d.path(), "files/k/hidden.sha256", &line);
        let c = contract(&["h.json"], &["h.json"], &[]);
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(v.problems[0].contains("cannot read"), "{v:?}");
        assert!(v.problems[0].contains("hidden.sha256"), "{v:?}");
        assert!(read_hash_file(d.path(), &hash_file_rel(DIR, "k")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_schema_file_that_links_outside_the_repository_is_refused_not_read() {
        let (d, c) = schema_case("[]");
        std::fs::remove_file(d.path().join(DIR).join("scripts/expected.schema.json")).unwrap();
        let _outside = link_out(
            d.path(),
            "scripts/expected.schema.json",
            r#"{"type":"object"}"#,
        );
        let v = eval(d.path(), &c, &[]);
        assert_eq!(v.problems.len(), 1, "{v:?}");
        assert!(
            v.problems[0].starts_with(&format!("{DIR}/scripts/expected.schema.json:")),
            "{v:?}"
        );
        assert!(v.problems[0].contains("refusing to read"), "{v:?}");
        // Read through the link, `[]` would break the outside schema (`object`).
        assert!(!v.problems[0].contains("breaks the schema"), "{v:?}");
    }
}
