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
    ("edit_code", &["tools/symbol/edit_code.rs"]),
    ("memory", &["tools/memory"]),
    (
        "search_by_description",
        &[
            "tools/semantic/semantic_search.rs",
            "tools/semantic/limit.rs",
            "tools/semantic/offset.rs",
        ],
    ),
    ("index", &["tools/semantic/index.rs"]),
    ("workspace", &["tools/config", "tools/library.rs"]),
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

/// The files a source-text test cuts at their first `#[cfg(test)]` (`served_text` here, the
/// retired-call-forms scan in `prompts`, `doctor.rs`'s own `row_checks_scoped_by_project…`) and
/// whose production code those tests must see: the final E4d review's table. Relative to `src/`.
const CUT_FILES: &[&str] = &[
    "librarian/tools/audit_doc_refs/mod.rs",
    "librarian/tools/link_scan/mod.rs",
    "librarian/tools/mod.rs",
    "librarian/tools/doctor.rs",
    "librarian/tools/doctor/scope.rs",
    "librarian/tools/derived_read.rs",
    "librarian/tools/audit_doc_refs/resolver.rs",
    "librarian/tools/get_derived.rs",
];

/// The first `#[cfg(test)]` module of `text` (a `mod name;` declaration or a `mod name { … }`
/// block) that sits above a top-level item no `#[cfg(test)]` gates: `(module line, item line)`,
/// 1-based. A test that cuts the file at that module reads none of the items below it.
fn test_mod_above_production(text: &str) -> Option<(usize, usize)> {
    let cfg_test = regex::Regex::new(r"^#\[cfg\((all\()?test\b").unwrap();
    let a_mod = regex::Regex::new(r"^(pub(\([a-z]+\))?\s+)?mod\s").unwrap();
    let mut module: Option<usize> = None;
    // The attribute lines above the current item include `#[cfg(test)]`.
    let mut gated = false;
    // Inside the body of a gated item opened on its first line (`mod tests {`, `fn x() {`).
    let mut in_gated_body = false;
    for (i, line) in text.lines().enumerate() {
        if in_gated_body {
            in_gated_body = !line.starts_with('}');
            continue;
        }
        let closes = line.starts_with(['}', ')', ']']);
        if line.is_empty()
            || line.starts_with(char::is_whitespace)
            || line.starts_with("//")
            || closes
        {
            continue;
        }
        if line.starts_with("#[") || line.starts_with("#![") {
            gated |= cfg_test.is_match(line);
            continue;
        }
        let head = line.trim_end();
        if gated {
            if a_mod.is_match(head) {
                module.get_or_insert(i + 1);
            }
            in_gated_body = head.ends_with('{');
        } else if let Some(at) = module {
            return Some((at, i + 1));
        }
        gated = false;
    }
    None
}

/// The guard's own witness: it finds a test-module declaration above production code, and passes
/// a file whose test modules all come last.
#[test]
fn the_guard_finds_a_test_module_above_production_code() {
    let above =
        "use x;\n\n#[cfg(test)]\nmod legacy_tests;\n\n/// doc\npub fn served() {\n    body();\n}\n";
    assert_eq!(test_mod_above_production(above), Some((4, 7)));
    let last = "pub fn served() {\n}\n\n#[cfg(test)]\nmod a_tests;\n\n#[cfg(test)]\n#[cfg(unix)]\nmod b {\n    fn t() {}\n}\n\n#[cfg(test)]\nfn helper() {}\n";
    assert_eq!(test_mod_above_production(last), None);
    let gated_items = "#[cfg(test)]\nmod a_tests;\n#[cfg(test)]\nstatic S: u8 =\n    1;\n#[cfg(not(test))]\nfn served() {}\n";
    assert_eq!(test_mod_above_production(gated_items), Some((2, 7)));
}

/// No file a source-text test cuts at its first `#[cfg(test)]` holds a test module above its
/// production code, so each cut sees all of it. The class the gate found on 2026-11-21: a
/// `#[cfg(test)] mod …_tests;` written near the top hid the code that reads three schema
/// properties from `every_schema_property_of_every_tool_is_read_by_its_call`.
// mutation (run): move `#[cfg(test)] mod derived_report_tests;` in `link_scan/mod.rs` to the top.
#[test]
fn no_cut_file_declares_a_test_module_above_its_production_code() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut bad = Vec::new();
    for rel in CUT_FILES {
        let text = std::fs::read_to_string(src.join(rel))
            .unwrap_or_else(|e| panic!("CUT_FILES names a file that is gone: {rel}: {e}"));
        if let Some((module, item)) = test_mod_above_production(&text) {
            bad.push(format!(
                "src/{rel}:{module}: a #[cfg(test)] module sits above the non-test item at line \
                 {item}, so a test that cuts this file at its first #[cfg(test)] does not see that \
                 item. Remedy: move the declaration down, next to `mod tests`, below all \
                 production code."
            ));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

// ---- The other direction: a key a tool reads and its schema does not declare ----
//
// docs/boxes/quality/bugs/2026-12-13-an-mcp-tool-call-with-an-argument-the-tool-does-not-have.md

async fn call_text(server: &super::CodeScoutServer, tool: &str, args: serde_json::Value) -> String {
    let req = rmcp::model::CallToolRequestParams::new(tool.to_string())
        .with_arguments(serde_json::from_value(args).expect("arguments are a JSON object"));
    let result = server
        .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
        .await
        .unwrap();
    result
        .content
        .iter()
        .filter_map(|c| c.as_text().map(|t| t.text.as_str()))
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn an_argument_a_real_tool_does_not_have_is_named_in_its_response() {
    // The reproduction of the bug: `tree(path=".", bogus_key=1)` answered with the listing alone.
    let (_dir, server) = make_server().await;
    let text = call_text(
        &server,
        "tree",
        serde_json::json!({ "path": ".", "bogus_key": 1 }),
    )
    .await;
    assert!(
        text.contains("'bogus_key' is not a parameter of tree — not applied."),
        "the response must say the key was not applied: {text}"
    );
}

#[tokio::test]
async fn the_keys_search_by_description_reads_without_declaring_are_not_named() {
    // `include_archived` and `mode` are read (`resolve_archive_mode`, `execute`) and absent from
    // the schema. Naming them "not applied" would tell the caller something false.
    let (_dir, server) = make_server().await;
    for key in ["include_archived", "mode"] {
        let text = call_text(
            &server,
            "search_by_description",
            serde_json::json!({ "query": "x", key: "full" }),
        )
        .await;
        assert!(
            !text.contains("is not a parameter of search_by_description"),
            "`{key}` is read by the tool and must not be named: {text}"
        );
    }
}

#[tokio::test]
async fn the_second_spellings_that_left_the_schema_still_work_without_a_note() {
    // `read_file(offset, limit)` is the native `Read` spelling and `tree(recursive)` the `ls -R`
    // one: an agent guesses both, so the schema names one method and the call takes either.
    let (dir, server) = make_server().await;
    std::fs::write(
        dir.path().join("lines.txt"),
        "zqline1\nzqline2\nzqline3\nzqline4\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("outer/inner")).unwrap();
    std::fs::write(dir.path().join("outer/inner/deep.txt"), "x").unwrap();

    let read = call_text(
        &server,
        "read_file",
        serde_json::json!({ "path": "lines.txt", "offset": 2, "limit": 2 }),
    )
    .await;
    assert!(
        read.contains("zqline2") && read.contains("zqline3"),
        "offset=2, limit=2 is lines 2..3: {read}"
    );
    assert!(
        !read.contains("zqline1") && !read.contains("zqline4"),
        "the range must hold lines 2..3 only: {read}"
    );

    let flat = call_text(&server, "tree", serde_json::json!({ "path": "." })).await;
    assert!(
        !flat.contains("deep.txt"),
        "the default is one level, else the check below proves nothing: {flat}"
    );
    let deep = call_text(
        &server,
        "tree",
        serde_json::json!({ "path": ".", "recursive": true }),
    )
    .await;
    assert!(deep.contains("deep.txt"), "recursive must descend: {deep}");

    for text in [read, deep] {
        assert!(!text.contains("not applied"), "{text}");
    }
}

#[tokio::test]
async fn the_rare_symbols_keys_that_left_the_schema_still_work_without_a_note() {
    let (dir, server) = make_server().await;
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    // The clock starts after the first file, so a cut needs more than one.
    for file in ["a.rs", "b.rs", "c.rs"] {
        std::fs::write(dir.path().join("src").join(file), "pub fn zqfind() {}\n").unwrap();
    }

    let search = |extra: serde_json::Value| {
        let mut input = serde_json::json!({ "name": "zqfind", "path": "src" });
        input
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        input
    };
    let whole = call_text(&server, "symbols", search(serde_json::json!({}))).await;
    assert!(!whole.contains("search cut"), "{whole}");
    let cut = call_text(
        &server,
        "symbols",
        search(serde_json::json!({ "time_budget_ms": 0 })),
    )
    .await;
    assert!(cut.contains("search cut"), "a budget of 0 cuts: {cut}");
    let forced = call_text(
        &server,
        "symbols",
        serde_json::json!({ "path": "src", "force_mode": "symbols" }),
    )
    .await;
    assert!(forced.contains("zqfind"), "{forced}");

    for text in [cut, forced] {
        assert!(!text.contains("not applied"), "{text}");
    }
}

#[tokio::test]
async fn every_accepted_undeclared_key_is_read_and_is_not_declared() {
    // The list is an admission. An entry that the schema declares needs no entry; an entry that
    // no served code reads is a key `call_content` would stop naming for nothing.
    let (_dir, server) = make_server().await;
    let served_by: BTreeMap<_, _> = SERVED_BY.iter().copied().collect();
    let mut wrong: Vec<String> = Vec::new();
    for tool in &server.tools {
        let accepted = tool.accepted_undeclared_params();
        if accepted.is_empty() {
            continue;
        }
        let schema = tool.input_schema();
        let declared = schema["properties"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        let served = text_for(
            served_by
                .get(tool.name())
                .unwrap_or_else(|| panic!("{} has no SERVED_BY entry", tool.name())),
        );
        for key in accepted {
            if declared.contains_key(*key) {
                wrong.push(format!(
                    "{}.{key} is declared: drop it from the list",
                    tool.name()
                ));
            }
            if !names_key(&served, key) {
                wrong.push(format!("{}.{key} is read by no served code", tool.name()));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[tokio::test]
async fn a_tool_that_answers_a_key_by_name_does_not_get_the_generic_note_too() {
    // Measured 2026-12-13: `grep` understands `output_mode` ("understood as mode=\"files\"") and
    // `run_command` interprets `timeout` ("Interpreted 5 as seconds"), so "not applied" was
    // false for both; `references` and `memory` refuse their key, so the note only repeated it.
    let (_dir, server) = make_server().await;
    let calls = [
        (
            "grep",
            "output_mode",
            serde_json::json!({ "pattern": "x", "output_mode": "count" }),
        ),
        (
            "run_command",
            "timeout",
            serde_json::json!({ "command": "echo hi", "timeout": 5 }),
        ),
        (
            "references",
            "detail_level",
            serde_json::json!({ "symbol": "foo", "path": "src/lib.rs", "detail_level": "full" }),
        ),
        (
            "memory",
            "project",
            serde_json::json!({ "action": "list", "project": "x" }),
        ),
    ];
    for (tool, key, args) in calls {
        let text = call_text(&server, tool, args).await;
        assert!(
            text.contains(key),
            "the tool must still answer `{key}` itself: {text}"
        );
        assert!(
            !text.contains(&format!(
                "'{key}' is not a parameter of {tool} — not applied."
            )),
            "`{tool}` answers `{key}` by name; the generic note must stay out: {text}"
        );
    }
}

#[tokio::test]
async fn every_registered_tool_names_an_unknown_key() {
    // The check is silently OFF for a tool whose schema lists no `properties` object, so a new
    // tool that forgets one would drop an unknown key without a word. Every tool must name it.
    let (_dir, server) = make_server().await;
    assert!(
        server.tools.len() >= 10,
        "an empty population proves nothing: {} tools",
        server.tools.len()
    );
    let silent: Vec<String> = server
        .tools
        .iter()
        .filter(|tool| {
            crate::tools::param_alias::undeclared_params(
                &serde_json::json!({ "bogus_key": 1 }),
                &tool.input_schema(),
                tool.accepted_undeclared_params(),
            ) != ["bogus_key"]
        })
        .map(|tool| tool.name().to_string())
        .collect();
    assert!(
        silent.is_empty(),
        "these tools would not name an unknown key (no `properties` in the schema?): {silent:?}"
    );
}
