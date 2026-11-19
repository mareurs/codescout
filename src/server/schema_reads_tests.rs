//! Every property a tool's `input_schema` advertises is read by the code that serves the tool.
//!
//! A property that the schema offers and `call` never reads is a defect of class
//! `accepted-parameter-silently-dropped`: the caller passes it and nothing happens. It happened
//! with `detail_level` on `semantic_search` and `references`, and with `offset` on
//! `semantic_search`. `semantic/tests/detail_level.rs` scans `semantic_search` alone; this scan
//! covers every registered tool.
//!
//! HOW IT READS "READ". For each tool, the source files that serve it are read from disk (test
//! code and the body of every `fn input_schema` are removed first), and each schema property
//! must then appear there, either quoted (`"key"`: a JSON accessor, a refusal, a table entry) or
//! as a serde field (`key: Type`).
//!
//! WHAT THIS DOES NOT COVER, by design:
//! - that a read honours the value (a read that ignores it passes);
//! - that the key is read for the action that advertises it (the action-labelled probes in
//!   `param_probe.rs` speak for that);
//! - a tool whose files are shared with another tool: the key may be read for the other tool.
//!   `SERVED_BY` keeps each list as narrow as the code layout allows.

use super::test_support::make_server;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Where each tool's `call` lives, relative to `src/`. A file or a directory (read recursively).
const SERVED_BY: &[(&str, &[&str])] = &[
    (
        "read_file",
        &[
            "tools/read_file.rs",
            "tools/markdown",
            "tools/file_summary",
            "tools/core/params.rs",
        ],
    ),
    ("tree", &["tools/tree.rs", "tools/output.rs"]),
    (
        "grep",
        &[
            "tools/grep.rs",
            "tools/grep_hidden_note.rs",
            "tools/file_group.rs",
            "tools/file_page.rs",
        ],
    ),
    ("create_file", &["tools/create_file.rs"]),
    ("edit_file", &["tools/edit_file", "tools/markdown"]),
    ("run_command", &["tools/run_command"]),
    ("onboarding", &["tools/onboarding.rs"]),
    ("approve_write", &["tools/approve_write.rs"]),
    (
        "symbols",
        &[
            "tools/symbol/symbols.rs",
            "tools/symbol/list_overview.rs",
            "tools/output.rs",
        ],
    ),
    (
        "references",
        &[
            "tools/symbol/references.rs",
            "tools/symbol/references_page.rs",
            "tools/file_page.rs",
            "tools/output.rs",
        ],
    ),
    ("symbol_at", &["tools/symbol/symbol_at.rs"]),
    ("call_graph", &["tools/symbol/call_graph"]),
    ("edit_code", &["tools/symbol/edit_code.rs"]),
    ("memory", &["tools/memory"]),
    (
        "semantic_search",
        &[
            "tools/semantic/semantic_search.rs",
            "tools/semantic/limit.rs",
            "tools/semantic/offset.rs",
        ],
    ),
    ("index", &["tools/semantic/index.rs"]),
    ("workspace", &["tools/config"]),
    ("library", &["tools/library.rs"]),
    ("get_guide", &["tools/guide.rs"]),
    ("doc", &["librarian/tools", "librarian/adapter.rs"]),
    ("librarian", &["librarian/tools", "librarian/adapter.rs"]),
    ("peer", &["tools/peer.rs"]),
    ("__probe_description_cap__", &["tools/probe.rs"]),
];

/// Properties a tool advertises and does not read, each with the reason it stays. An entry
/// that no longer matches a finding fails the scan, so the list cannot go stale.
const ALLOWED: &[(&str, &str, &str)] = &[];

/// `text` without its `#[cfg(test)]` tail and without the body of every `fn input_schema`.
pub(super) fn served_text(text: &str) -> String {
    // Cut at the first test MODULE only: `#[cfg(test)]` also gates single items mid-file.
    let test_mod =
        regex::Regex::new(r"#\[cfg\(test\)\]\s*(#\[[^\]]*\]\s*)*(pub(\([a-z]+\))?\s+)?mod\s")
            .unwrap();
    let head = test_mod.split(text).next().unwrap_or("");
    let mut out = String::new();
    let mut rest = head;
    while let Some(at) = rest.find("fn input_schema") {
        out.push_str(&rest[..at]);
        let after = &rest[at..];
        let Some(open) = after.find('{') else {
            rest = "";
            break;
        };
        let mut depth = 0usize;
        let mut end = after.len();
        let mut in_str = false;
        let mut prev = ' ';
        for (i, c) in after[open..].char_indices() {
            if in_str {
                if c == '"' && prev != '\\' {
                    in_str = false;
                }
            } else if c == '"' {
                in_str = true;
            } else if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    end = open + i + 1;
                    break;
                }
            }
            prev = if prev == '\\' && c == '\\' { ' ' } else { c };
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn is_test_path(p: &Path) -> bool {
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let stem = name.trim_end_matches(".rs");
    stem == "tests"
        || stem.ends_with("_tests")
        || stem.ends_with("_test")
        || name == "testfixture.rs"
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let mut entries: Vec<_> = std::fs::read_dir(path)
            .unwrap_or_else(|e| panic!("read_dir {}: {e}", path.display()))
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for e in entries {
            collect(&e, out);
        }
    } else if path.extension().is_some_and(|x| x == "rs") && !is_test_path(path) {
        out.push(path.to_path_buf());
    }
}

/// The text that serves one tool: its listed files, test code and schemas removed.
fn text_for(sources: &[&str]) -> String {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    for s in sources {
        let p = src.join(s);
        assert!(p.exists(), "SERVED_BY names a path that is gone: {s}");
        collect(&p, &mut files);
    }
    files.sort();
    files.dedup();
    files
        .iter()
        .map(|f| served_text(&std::fs::read_to_string(f).unwrap()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Does `served` read `key`: quoted, or as a serde field `key: Type`?
pub(super) fn names_key(served: &str, key: &str) -> bool {
    if served.contains(&format!("\"{key}\"")) {
        return true;
    }
    let field = regex::Regex::new(&format!(
        r"(?m)^\s*(pub(\([a-z]+\))?\s+)?{}\s*:\s*(Option<|String|bool|u\d|i\d|usize|Vec<|serde_json|Value|PathBuf|&)",
        regex::escape(key)
    ))
    .unwrap();
    field.is_match(served)
}

/// `(tool, property)` for every schema property no served text names.
pub(super) fn declared_only(tool: &str, schema: &serde_json::Value, served: &str) -> Vec<String> {
    let Some(props) = schema["properties"].as_object() else {
        return Vec::new();
    };
    props
        .keys()
        .filter(|k| !names_key(served, k))
        .map(|k| format!("{tool}.{k}"))
        .collect()
}

#[test]
fn the_scan_sees_an_unread_property_and_a_serde_field() {
    let served = served_text(
        r#"
        fn input_schema(&self) -> Value { json!({"properties": {"ghost": {}, "real": {}}}) }
        fn call(&self, input: Value) { let _ = input["real"]; }
        struct Args {
            pub cursor: Option<u32>,
        }
        #[cfg(test)]
        mod t { fn x() { let _ = "ghost"; } }
        "#,
    );
    let schema = serde_json::json!({"properties": {"ghost": {}, "real": {}, "cursor": {}}});
    assert_eq!(declared_only("t", &schema, &served), vec!["t.ghost"]);
}

#[tokio::test]
async fn every_schema_property_of_every_tool_is_read_by_its_call() {
    let (_dir, server) = make_server().await;
    let served_by: BTreeMap<_, _> = SERVED_BY.iter().copied().collect();

    let mut unmapped: Vec<String> = Vec::new();
    let mut findings: Vec<String> = Vec::new();
    for tool in &server.tools {
        let Some(sources) = served_by.get(tool.name()) else {
            unmapped.push(tool.name().to_string());
            continue;
        };
        let served = text_for(sources);
        findings.extend(declared_only(tool.name(), &tool.input_schema(), &served));
    }
    assert!(
        unmapped.is_empty(),
        "registered tools with no SERVED_BY entry: {unmapped:?}"
    );

    let (allowed, unlisted): (Vec<_>, Vec<_>) = findings.iter().partition(|f| {
        ALLOWED
            .iter()
            .any(|(t, p, _)| format!("{t}.{p}") == f.as_str())
    });
    let stale: Vec<String> = ALLOWED
        .iter()
        .map(|(t, p, _)| format!("{t}.{p}"))
        .filter(|a| !allowed.iter().any(|f| f.as_str() == a))
        .collect();

    assert!(
        unlisted.is_empty(),
        "declared in an input_schema and never read by the code that serves the tool: {unlisted:?}"
    );
    assert!(
        stale.is_empty(),
        "ALLOWED entries that match nothing: {stale:?}"
    );
}
