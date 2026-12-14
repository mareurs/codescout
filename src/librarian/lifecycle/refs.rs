//! The rule of a `ref` field: its value is the key of an entry (live or archived) of the
//! collection that `to` names, and, when the field lists statuses, that entry has one of them.
//!
//! One rule for every route: the write handlers call [`evaluate`] on the fields a write sets, and
//! `check` calls it on each live entry and [`schema_problems`] on the readme. Both report one
//! [`RefProblem`] text, so the gate and `check` cannot disagree.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::collection::{load_collection, CollectionLoadError, LoadedCollection};
use super::schema::{CollectionSchema, FieldType};

/// Why a `ref` value, or a `ref` field of a readme, does not hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefProblem {
    /// The readme's `to` resolves to no collection, to more than one, or to one that does not
    /// load. `reason` is `<problem>; <remedy>`, names the collection once and holds no checkout
    /// root; `Display` prints `<field>: <reason>`.
    TargetCollection {
        field: String,
        to: String,
        reason: String,
    },
    /// No entry, live or archived, of the target collection has this key.
    NoEntry {
        field: String,
        key: String,
        to: String,
    },
    /// The entry exists and its status is not in the field's `status` list.
    StatusNotAllowed {
        field: String,
        key: String,
        to: String,
        status: String,
        allowed: Vec<String>,
    },
    /// A name in the field's `status` list is no status the target collection declares.
    StatusUndeclared {
        field: String,
        to: String,
        status: String,
    },
}

impl std::fmt::Display for RefProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RefProblem::TargetCollection { reason, field, .. } => write!(f, "{field}: {reason}"),
            RefProblem::NoEntry { field, key, to } => write!(
                f,
                "{field}: {key:?} is no entry of collection {to}; give the key of an entry of {to}, as `codescout box {to} list` shows it"
            ),
            RefProblem::StatusNotAllowed {
                field,
                key,
                to,
                status,
                allowed,
            } => {
                let allowed = allowed.join(" or ");
                write!(
                    f,
                    "{field}: entry {key:?} of {to} has status {status:?}, not {allowed}; give an entry of {to} whose status is {allowed}"
                )
            }
            RefProblem::StatusUndeclared { field, to, status } => write!(
                f,
                "{field}: status {status:?} in the readme is no status of collection {to}; list in `status` of {field} only statuses that {to} declares"
            ),
        }
    }
}

/// The fields of a write after [`evaluate`]: each `ref` value as a bare key, and one line per
/// value that was read as something else.
#[derive(Clone, Debug, PartialEq)]
pub struct Evaluated {
    pub fields: BTreeMap<String, Value>,
    pub understood: Vec<String>,
}

/// The declared value an enum field's `value` means when it is not one: the same value in another
/// case, or the one declared value that starts `value` or that `value` starts (`medium` for `med`).
/// `None` when `value` is declared, or when no declared value, or more than one, fits.
pub(crate) fn enum_meant<'a>(declared: &'a [String], value: &str) -> Option<&'a str> {
    if declared.iter().any(|d| d == value) {
        return None;
    }
    let lower = value.trim().to_lowercase();
    if lower.is_empty() {
        return None;
    }
    let mut fits = declared.iter().filter(|d| {
        let d = d.to_lowercase();
        d == lower || d.starts_with(&lower) || lower.starts_with(&d)
    });
    match (fits.next(), fits.next()) {
        (Some(only), None) => Some(only.as_str()),
        _ => None,
    }
}

/// Judge the `ref` fields of `schema` that `fields` holds. An enum value that is not declared but
/// means one ([`enum_meant`]) is replaced by it and named in `understood`; any other enum value
/// stays for the field-type check to refuse. Every other field, and a `ref` value of
/// the wrong shape (left to the field-type check), passes through untouched. A `[[key]]` wrapper
/// is stripped and named in `understood`; a fragment stays in the key and so names no entry. Each
/// target collection is loaded once per `targets`, and only when a value names it. A name in the
/// field's `status` list that the target does not declare is reported once per field.
pub fn evaluate(
    root: &Path,
    schema: &CollectionSchema,
    fields: &BTreeMap<String, Value>,
    targets: &mut Targets,
) -> Result<Evaluated, Vec<RefProblem>> {
    let mut out = fields.clone();
    let mut understood = Vec::new();
    let mut problems = Vec::new();
    for (field, ty) in &schema.fields {
        if let FieldType::Enum(declared) = ty {
            if let Some(Value::String(value)) = fields.get(field) {
                if let Some(meant) = enum_meant(declared, value) {
                    understood.push(format!("{field}: {value} read as {meant}"));
                    out.insert(field.clone(), Value::String(meant.to_string()));
                }
            }
            continue;
        }
        let FieldType::Ref { to, status, many } = ty else {
            continue;
        };
        let Some(raw) = fields.get(field).and_then(|v| ref_values(v, *many)) else {
            continue;
        };
        let mut keys = Vec::with_capacity(raw.len());
        for value in raw {
            let key = unwrap_citation(value);
            if key != value {
                understood.push(format!("{field}: {value} read as {key}"));
            }
            keys.push(key);
        }
        let bare = if *many {
            Value::Array(keys.iter().map(|k| Value::String(k.to_string())).collect())
        } else {
            Value::String(keys[0].to_string())
        };
        out.insert(field.clone(), bare);
        if keys.is_empty() {
            continue;
        }
        let loaded = match targets.get(root, to) {
            Ok(loaded) => loaded,
            Err(reason) => {
                problems.push(RefProblem::TargetCollection {
                    field: field.clone(),
                    to: to.clone(),
                    reason: reason.clone(),
                });
                continue;
            }
        };
        problems.extend(undeclared_statuses(field, to, status, loaded));
        let mut seen = BTreeSet::new();
        for key in keys {
            if !seen.insert(key) {
                continue;
            }
            match loaded.node().entries.iter().find(|e| e.key.as_str() == key) {
                None => problems.push(RefProblem::NoEntry {
                    field: field.clone(),
                    key: key.to_string(),
                    to: to.clone(),
                }),
                Some(entry) => {
                    if let Some(allowed) = status {
                        if !allowed.contains(&entry.meta.status) {
                            problems.push(RefProblem::StatusNotAllowed {
                                field: field.clone(),
                                key: key.to_string(),
                                to: to.clone(),
                                status: entry.meta.status.clone(),
                                allowed: allowed.clone(),
                            });
                        }
                    }
                }
            }
        }
    }
    if problems.is_empty() {
        Ok(Evaluated {
            fields: out,
            understood,
        })
    } else {
        Err(problems)
    }
}

/// The problems of the `ref` fields of a readme: a `to` that does not load, and a name in
/// `status` that the target does not declare. A schema with no `ref` field reads nothing.
pub fn schema_problems(
    root: &Path,
    schema: &CollectionSchema,
    targets: &mut Targets,
) -> Vec<RefProblem> {
    let mut problems = Vec::new();
    for (field, ty) in &schema.fields {
        let FieldType::Ref { to, status, .. } = ty else {
            continue;
        };
        match targets.get(root, to) {
            Err(reason) => problems.push(RefProblem::TargetCollection {
                field: field.clone(),
                to: to.clone(),
                reason: reason.clone(),
            }),
            Ok(loaded) => problems.extend(undeclared_statuses(field, to, status, loaded)),
        }
    }
    problems
}

/// The values of a `ref` field: one string, or with `many` a list of strings. Any other shape is
/// `None`, left to the field-type check of `entry::validate_entry`.
fn ref_values(value: &Value, many: bool) -> Option<Vec<&str>> {
    if many {
        value.as_array()?.iter().map(Value::as_str).collect()
    } else {
        value.as_str().map(|s| vec![s])
    }
}

/// `key` for a citation `[[key]]`, else the value as it is.
fn unwrap_citation(value: &str) -> &str {
    value
        .strip_prefix("[[")
        .and_then(|rest| rest.strip_suffix("]]"))
        .unwrap_or(value)
}

/// The target collections a caller has loaded, each at most once, a failed load included. A
/// write builds one per write; `check` builds one per run and passes it to every [`evaluate`] and
/// to [`schema_problems`], so a target folder is read once however many entries cite it.
#[derive(Debug, Default)]
pub struct Targets {
    loaded: BTreeMap<(PathBuf, String), Result<LoadedCollection, String>>,
}

impl Targets {
    pub fn new() -> Self {
        Self::default()
    }

    /// The collection `to` names under `root`, or why it does not load: the `reason` of
    /// [`RefProblem::TargetCollection`], with a remedy written for a readme's `to`.
    fn get(&mut self, root: &Path, to: &str) -> &Result<LoadedCollection, String> {
        self.loaded
            .entry((root.to_path_buf(), to.to_string()))
            .or_insert_with(|| load_collection(root, to).map_err(|e| target_reason(to, &e)))
    }
}

/// The `reason` of a target that does not load, naming the collection once.
fn target_reason(to: &str, e: &CollectionLoadError) -> String {
    match e {
        CollectionLoadError::NotFound(_) | CollectionLoadError::BadKey(_) => format!(
            "no collection {to:?} exists; point `to` in the readme at an existing collection, as `codescout box` lists them"
        ),
        CollectionLoadError::Ambiguous { .. } => {
            let text = e.to_string();
            let problem = text.rsplit_once("; ").map_or(text.as_str(), |(p, _)| p);
            format!("{problem}; set `to` in the readme to the address of the one you mean")
        }
        _ => format!("collection {to:?} does not load: {e}"),
    }
}

/// The names in a field's `status` list that the loaded target does not declare.
fn undeclared_statuses(
    field: &str,
    to: &str,
    status: &Option<Vec<String>>,
    loaded: &LoadedCollection,
) -> Vec<RefProblem> {
    status
        .iter()
        .flatten()
        .filter(|name| !loaded.schema().statuses.contains_key(*name))
        .map(|name| RefProblem::StatusUndeclared {
            field: field.to_string(),
            to: to.to_string(),
            status: name.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::schema::parse_schema;
    use crate::librarian::lifecycle::testkit::{entry, fm, LEDGER};
    use serde_json::json;
    use std::fs;

    /// A temp checkout holding `files` (repo-relative path, text).
    fn checkout(files: &[(&str, &str)]) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for (rel, text) in files {
            let path = t.path().join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        t
    }

    /// The target collection's readme: three statuses, one of them terminal.
    const CASES: &str = "---\ntitle: C\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {draft: open, labelled: open, retired: terminal}\ninitial_status: draft\n---\n";

    /// `eval/cases` with a labelled, a draft, an archived labelled and an archived retired entry,
    /// and `eval/runs` with one entry of its own.
    fn repo() -> tempfile::TempDir {
        checkout(&[
            ("docs/boxes/eval/cases/readme.md", CASES),
            (
                "docs/boxes/eval/cases/2026-11-01-a.md",
                &entry("labelled", "", ""),
            ),
            (
                "docs/boxes/eval/cases/2026-11-02-b.md",
                &entry("draft", "", ""),
            ),
            (
                "docs/boxes/eval/cases/2026-11-03-old.md",
                &entry("labelled", "archived: 2026-11-05\n", ""),
            ),
            (
                "docs/boxes/eval/cases/2026-11-04-gone.md",
                &entry("retired", "closed: 2026-11-04\narchived: 2026-11-05\n", ""),
            ),
            ("docs/boxes/eval/runs/readme.md", LEDGER),
            (
                "docs/boxes/eval/runs/2026-11-09-r.md",
                &entry("open", "", ""),
            ),
        ])
    }

    /// The schema of a collection whose `fields:` mapping is `fields` (indented YAML lines).
    fn schema(fields: &str) -> CollectionSchema {
        parse_schema(&fm(&format!(
            "title: S\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {{open: open, fixed: terminal}}\ninitial_status: open\nfields:\n{fields}"
        )))
        .unwrap()
    }

    fn one(field: &str, value: Value) -> BTreeMap<String, Value> {
        BTreeMap::from([(field.to_string(), value)])
    }

    /// [`evaluate`] with a fresh [`Targets`].
    fn eval(
        root: &Path,
        schema: &CollectionSchema,
        fields: &BTreeMap<String, Value>,
    ) -> Result<Evaluated, Vec<RefProblem>> {
        evaluate(root, schema, fields, &mut Targets::new())
    }

    /// [`schema_problems`] with a fresh [`Targets`].
    fn readme_problems(root: &Path, schema: &CollectionSchema) -> Vec<RefProblem> {
        schema_problems(root, schema, &mut Targets::new())
    }

    #[test]
    fn an_enum_value_that_means_a_declared_one_is_read_as_it_and_said() {
        let t = repo();
        let s = schema("  severity: {type: enum, values: [high, med, low]}\n");
        for (given, meant) in [
            ("medium", "med"),
            ("Medium", "med"),
            ("HIGH", "high"),
            ("hi", "high"),
        ] {
            let e = eval(t.path(), &s, &one("severity", json!(given))).unwrap();
            assert_eq!(e.fields["severity"], json!(meant), "{given}");
            assert_eq!(e.understood, [format!("severity: {given} read as {meant}")]);
        }
        // A declared value, a value that fits none and a value that fits two stay as given.
        let two = schema("  size: {type: enum, values: [small, smaller]}\n");
        for (s, field, given) in [
            (&s, "severity", "med"),
            (&s, "severity", "urgent"),
            (&two, "size", "sma"),
        ] {
            let e = eval(t.path(), s, &one(field, json!(given))).unwrap();
            assert_eq!(e.fields[field], json!(given), "{given}");
            assert!(e.understood.is_empty(), "{given}");
        }
    }

    #[test]
    fn one_targets_loads_each_target_once_across_calls_a_failed_load_included() {
        let t = repo();
        let s = schema(CASE_SET);
        let fields = one("case_set", json!("2026-11-01-a"));
        let mut targets = Targets::new();
        assert!(evaluate(t.path(), &s, &fields, &mut targets).is_ok());
        fs::remove_dir_all(t.path().join("docs/boxes/eval/cases")).unwrap();
        // The same `Targets` answers from the first load; a fresh one reads the disk again.
        assert!(evaluate(t.path(), &s, &fields, &mut targets).is_ok());
        assert!(schema_problems(t.path(), &s, &mut targets).is_empty());
        assert!(matches!(
            &eval(t.path(), &s, &fields).unwrap_err()[..],
            [RefProblem::TargetCollection { .. }]
        ));

        // A failed load is kept too: the collection made after it is not seen by the same `Targets`.
        let mut targets = Targets::new();
        assert!(evaluate(t.path(), &s, &fields, &mut targets).is_err());
        let t2 = repo();
        fs::rename(
            t2.path().join("docs/boxes/eval/cases"),
            t.path().join("docs/boxes/eval/cases"),
        )
        .unwrap();
        assert!(evaluate(t.path(), &s, &fields, &mut targets).is_err());
        assert!(eval(t.path(), &s, &fields).is_ok());
    }

    #[test]
    fn evaluate_names_a_status_the_target_does_not_declare_once_per_field() {
        let t = repo();
        let many =
            schema("  case_set: {type: ref, to: cases, status: [labelled, labeled], many: true}\n");
        let problems = eval(
            t.path(),
            &many,
            &one("case_set", json!(["2026-11-01-a", "2026-11-03-old"])),
        )
        .unwrap_err();
        assert_eq!(
            problems,
            [RefProblem::StatusUndeclared {
                field: "case_set".into(),
                to: "cases".into(),
                status: "labeled".into(),
            }]
        );
    }

    #[test]
    fn a_to_that_names_no_collection_says_so_once_and_points_at_an_existing_one() {
        let t = repo();
        let problems = eval(
            t.path(),
            &schema("  case_set: {type: ref, to: nowhere}\n"),
            &one("case_set", json!("2026-11-01-a")),
        )
        .unwrap_err();
        let text = problems[0].to_string();
        assert_eq!(
            text,
            "case_set: no collection \"nowhere\" exists; point `to` in the readme at an existing collection, as `codescout box` lists them"
        );
        assert_eq!(text.matches("nowhere").count(), 1, "{text}");
        assert!(!text.contains("so that it loads"), "{text}");
    }

    const CASE_SET: &str = "  case_set: {type: ref, to: cases}\n";
    const LABELLED: &str = "  case_set: {type: ref, to: cases, status: [labelled]}\n";

    #[test]
    fn a_key_of_the_target_collection_holds() {
        let t = repo();
        let fields = one("case_set", json!("2026-11-01-a"));
        let got = eval(t.path(), &schema(CASE_SET), &fields).unwrap();
        assert_eq!(got.fields, fields);
        assert!(got.understood.is_empty());
    }

    #[test]
    fn a_missing_key_is_no_entry() {
        let t = repo();
        let got = eval(
            t.path(),
            &schema(CASE_SET),
            &one("case_set", json!("2026-11-01-nope")),
        );
        assert_eq!(
            got.unwrap_err(),
            [RefProblem::NoEntry {
                field: "case_set".into(),
                key: "2026-11-01-nope".into(),
                to: "cases".into(),
            }]
        );
        // A blank key is no entry either.
        for blank in ["", "  "] {
            let got = eval(t.path(), &schema(CASE_SET), &one("case_set", json!(blank)));
            assert!(
                matches!(&got.unwrap_err()[..], [RefProblem::NoEntry { key, .. }] if key == blank)
            );
        }
    }

    #[test]
    fn a_key_of_another_collection_is_no_entry() {
        let t = repo();
        let got = eval(
            t.path(),
            &schema(CASE_SET),
            &one("case_set", json!("2026-11-09-r")),
        );
        assert_eq!(
            got.unwrap_err(),
            [RefProblem::NoEntry {
                field: "case_set".into(),
                key: "2026-11-09-r".into(),
                to: "cases".into(),
            }]
        );
    }

    #[test]
    fn a_status_outside_the_list_is_refused_and_one_inside_holds() {
        let t = repo();
        let s = schema(LABELLED);
        assert!(eval(t.path(), &s, &one("case_set", json!("2026-11-01-a"))).is_ok());
        let got = eval(t.path(), &s, &one("case_set", json!("2026-11-02-b")));
        let problems = got.unwrap_err();
        assert_eq!(
            problems,
            [RefProblem::StatusNotAllowed {
                field: "case_set".into(),
                key: "2026-11-02-b".into(),
                to: "cases".into(),
                status: "draft".into(),
                allowed: vec!["labelled".into()],
            }]
        );
        let text = problems[0].to_string();
        for part in ["case_set", "2026-11-02-b", "draft", "labelled", "cases"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(!text.contains('\n'), "{text}");
        assert!(!text.contains(&t.path().display().to_string()), "{text}");
    }

    #[test]
    fn an_archived_target_entry_counts_and_its_status_is_judged() {
        let t = repo();
        assert!(eval(
            t.path(),
            &schema(CASE_SET),
            &one("case_set", json!("2026-11-04-gone"))
        )
        .is_ok());
        let s = schema(LABELLED);
        assert!(eval(t.path(), &s, &one("case_set", json!("2026-11-03-old"))).is_ok());
        let got = eval(t.path(), &s, &one("case_set", json!("2026-11-04-gone")));
        assert!(matches!(
            &got.unwrap_err()[..],
            [RefProblem::StatusNotAllowed { key, status, .. }]
                if key == "2026-11-04-gone" && status == "retired"
        ));
    }

    #[test]
    fn a_wrapped_key_is_stored_bare_and_named_in_understood() {
        let t = repo();
        let got = eval(
            t.path(),
            &schema(CASE_SET),
            &one("case_set", json!("[[2026-11-01-a]]")),
        )
        .unwrap();
        assert_eq!(got.fields, one("case_set", json!("2026-11-01-a")));
        assert_eq!(
            got.understood,
            ["case_set: [[2026-11-01-a]] read as 2026-11-01-a"]
        );

        let many = schema("  case_set: {type: ref, to: cases, many: true}\n");
        let got = eval(
            t.path(),
            &many,
            &one("case_set", json!(["[[2026-11-01-a]]", "2026-11-02-b"])),
        )
        .unwrap();
        assert_eq!(
            got.fields,
            one("case_set", json!(["2026-11-01-a", "2026-11-02-b"]))
        );
        assert_eq!(
            got.understood,
            ["case_set: [[2026-11-01-a]] read as 2026-11-01-a"]
        );
    }

    #[test]
    fn a_fragment_is_no_entry() {
        let t = repo();
        for value in ["2026-11-01-a#notes", "[[2026-11-01-a#notes]]"] {
            let got = eval(t.path(), &schema(CASE_SET), &one("case_set", json!(value)));
            assert!(
                matches!(
                    &got.unwrap_err()[..],
                    [RefProblem::NoEntry { key, .. }] if key == "2026-11-01-a#notes"
                ),
                "{value}"
            );
        }
    }

    #[test]
    fn many_checks_each_key_once_and_an_empty_list_holds() {
        let t = repo();
        let many = schema("  case_set: {type: ref, to: cases, status: [labelled], many: true}\n");
        let got = eval(
            t.path(),
            &many,
            &one(
                "case_set",
                json!([
                    "2026-11-01-a",
                    "2026-11-01-x",
                    "2026-11-02-b",
                    "2026-11-01-x"
                ]),
            ),
        );
        let problems = got.unwrap_err();
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(matches!(&problems[0], RefProblem::NoEntry { key, .. } if key == "2026-11-01-x"));
        assert!(
            matches!(&problems[1], RefProblem::StatusNotAllowed { key, .. } if key == "2026-11-02-b")
        );

        let empty = one("case_set", json!([]));
        assert_eq!(eval(t.path(), &many, &empty).unwrap().fields, empty);
    }

    #[test]
    fn a_value_of_the_wrong_shape_is_left_to_the_field_type_check() {
        let t = repo();
        let one_ref = schema(CASE_SET);
        let many = schema("  case_set: {type: ref, to: cases, many: true}\n");
        for (s, value) in [
            (&one_ref, json!(3)),
            (&one_ref, json!(["2026-11-01-x"])),
            (&one_ref, Value::Null),
            (&many, json!("2026-11-01-x")),
            (&many, json!(["2026-11-01-x", 3])),
            (&many, json!({"k": "v"})),
        ] {
            let fields = one("case_set", value);
            let got = eval(t.path(), s, &fields).unwrap();
            assert_eq!(got.fields, fields);
            assert!(got.understood.is_empty());
        }
    }

    #[test]
    fn an_unresolved_or_ambiguous_to_is_one_target_collection_problem_that_names_the_candidates() {
        let t = checkout(&[
            ("docs/boxes/q/cases/readme.md", CASES),
            ("docs/boxes/w/cases/readme.md", CASES),
        ]);
        let many = schema("  case_set: {type: ref, to: cases, many: true}\n");
        let got = eval(
            t.path(),
            &many,
            &one("case_set", json!(["2026-11-01-a", "2026-11-02-b"])),
        );
        let problems = got.unwrap_err();
        let [RefProblem::TargetCollection { field, to, reason }] = &problems[..] else {
            panic!("{problems:?}")
        };
        assert_eq!((field.as_str(), to.as_str()), ("case_set", "cases"));
        assert!(reason.contains("q/cases, w/cases"), "{reason}");
        let text = problems[0].to_string();
        assert!(
            text.contains("q/cases, w/cases") && text.contains("case_set"),
            "{text}"
        );
        assert!(!text.contains('\n'), "{text}");
        assert!(!text.contains(&t.path().display().to_string()), "{text}");

        let nowhere = schema("  case_set: {type: ref, to: nowhere}\n");
        let got = eval(t.path(), &nowhere, &one("case_set", json!("2026-11-01-a")));
        let problems = got.unwrap_err();
        assert!(
            matches!(&problems[..], [RefProblem::TargetCollection { to, reason, .. }]
                if to == "nowhere" && reason.contains("nowhere")),
            "{problems:?}"
        );
        assert!(!problems[0]
            .to_string()
            .contains(&t.path().display().to_string()));
    }

    #[test]
    fn a_field_that_is_not_a_ref_is_untouched() {
        let t = repo();
        let s = schema(&format!(
            "{CASE_SET}  note: {{type: scalar}}\n  tags2: {{type: list}}\n"
        ));
        let fields = BTreeMap::from([
            ("case_set".to_string(), json!("[[2026-11-01-a]]")),
            ("note".to_string(), json!("[[2026-11-01-nope]]")),
            ("tags2".to_string(), json!(["[[x]]"])),
            ("undeclared".to_string(), json!("[[y]]")),
        ]);
        let got = eval(t.path(), &s, &fields).unwrap();
        let mut want = fields.clone();
        want.insert("case_set".into(), json!("2026-11-01-a"));
        assert_eq!(got.fields, want);
        assert_eq!(got.understood.len(), 1);
    }

    #[test]
    fn a_collection_with_no_ref_field_reads_no_other_collection() {
        let missing = tempfile::tempdir().unwrap().path().join("not-there");
        assert!(!missing.exists());
        let fields = one("note", json!("[[2026-11-01-a]]"));
        let plain = schema("  note: {type: scalar}\n");
        assert_eq!(eval(&missing, &plain, &fields).unwrap().fields, fields);
        // A ref field the write does not set reads nothing either.
        let with_ref = schema(&format!("{CASE_SET}  note: {{type: scalar}}\n"));
        assert_eq!(eval(&missing, &with_ref, &fields).unwrap().fields, fields);
        assert!(readme_problems(&missing, &plain).is_empty());
    }

    #[test]
    fn schema_problems_names_an_undeclared_status() {
        let t = repo();
        assert!(readme_problems(t.path(), &schema(LABELLED)).is_empty());
        let s = schema(
            "  case_set: {type: ref, to: cases, status: [labelled, done]}\n  used_for: {type: ref, to: nowhere}\n",
        );
        let problems = readme_problems(t.path(), &s);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert_eq!(
            problems[0],
            RefProblem::StatusUndeclared {
                field: "case_set".into(),
                to: "cases".into(),
                status: "done".into(),
            }
        );
        assert!(
            matches!(&problems[1], RefProblem::TargetCollection { field, to, .. }
                if field == "used_for" && to == "nowhere")
        );
        let text = problems[0].to_string();
        for part in ["case_set", "done", "cases"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        let text = problems[1].to_string();
        assert!(
            text.contains("used_for") && text.contains("nowhere"),
            "{text}"
        );
    }

    #[test]
    fn a_self_reference_loads_the_own_collection() {
        let t = checkout(&[
            (
                "docs/boxes/eval/cases/readme.md",
                &CASES.replace(
                    "initial_status: draft\n",
                    "initial_status: draft\nfields:\n  parent: {type: ref, to: cases, status: [labelled]}\n",
                ),
            ),
            (
                "docs/boxes/eval/cases/2026-11-01-a.md",
                &entry("labelled", "", ""),
            ),
            (
                "docs/boxes/eval/cases/2026-11-02-b.md",
                &entry("draft", "parent: 2026-11-01-a\n", ""),
            ),
        ]);
        let loaded =
            crate::librarian::lifecycle::collection::load_collection(t.path(), "cases").unwrap();
        let s = loaded.schema();
        assert!(readme_problems(t.path(), s).is_empty());
        assert!(eval(t.path(), s, &one("parent", json!("2026-11-01-a"))).is_ok());
        assert!(matches!(
            &eval(t.path(), s, &one("parent", json!("2026-11-02-b"))).unwrap_err()[..],
            [RefProblem::StatusNotAllowed { key, .. }] if key == "2026-11-02-b"
        ));
    }

    #[test]
    fn every_problem_displays_on_one_line_with_field_value_and_target() {
        let problems = [
            RefProblem::TargetCollection {
                field: "f".into(),
                to: "cases".into(),
                reason: "no collection \"cases\" exists; point `to` in the readme at an existing collection, as `codescout box` lists them".into(),
            },
            RefProblem::NoEntry {
                field: "f".into(),
                key: "k".into(),
                to: "cases".into(),
            },
            RefProblem::StatusNotAllowed {
                field: "f".into(),
                key: "k".into(),
                to: "cases".into(),
                status: "draft".into(),
                allowed: vec!["labelled".into(), "done".into()],
            },
            RefProblem::StatusUndeclared {
                field: "f".into(),
                to: "cases".into(),
                status: "zzz".into(),
            },
        ];
        for p in problems {
            let text = p.to_string();
            assert!(!text.contains('\n'), "{text}");
            assert!(text.starts_with("f: "), "{text}");
            assert!(text.contains("cases"), "{text}");
            assert!(text.contains("; "), "a remedy follows the problem: {text}");
        }
    }
}
