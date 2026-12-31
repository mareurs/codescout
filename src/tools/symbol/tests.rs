//! Unit tests for helper functions extracted from `mod.rs`.
//!
//! Moved wholesale during Phase 1b.4; imports made explicit in Phase 1b.5.

use super::display::{
    format_goto_definition, format_hover, format_overview_symbols, format_search_symbols,
};
use super::list_overview::{
    ast_class_names_for_dir, class_overview_rows, count_files_by_subdir, find_split_point,
    flat_symbol_count, overview_files, Walks, LIST_SYMBOLS_SINGLE_FILE_FLAT_CAP,
};
use super::symbols::{build_by_file, make_search_symbols_hint};
use super::*;
use crate::agent::Agent;
#[cfg(unix)]
use crate::fs::uri_to_path;
use crate::fs::{
    classify_reference_path, format_library_path, resolve_library_roots, tag_external_path,
};
use crate::symbol::edit::{
    apply_text_edits, blank_follows_insert, clamp_range_to_parent, editing_end_line,
    editing_end_line_strict, editing_start_line, find_insert_before_line, text_sweep, write_lines,
};
use crate::symbol::query::{
    collect_matching, filter_variable_symbols, find_matching_symbol, find_symbol_by_name_path,
    find_unique_symbol_by_name_path, is_lead_in_line, matches_kind_filter, symbol_name_matches,
    symbol_to_json, validate_symbol_position, validate_symbol_range,
};
use crate::symbol_model::SymbolInfo;
use crate::tools::{Tool, ToolContext};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

fn lsp() -> Arc<dyn crate::lsp::LspProvider> {
    crate::lsp::LspManager::new_arc()
}

fn buf() -> Arc<crate::tools::output_buffer::OutputBuffer> {
    Arc::new(crate::tools::output_buffer::OutputBuffer::new(20))
}

/// Substring predicate for `collect_matching` tests: case-insensitive match on name or name_path.
fn substr_pred(pat: &'static str) -> impl Fn(&SymbolInfo) -> bool {
    move |sym: &SymbolInfo| {
        sym.name.to_lowercase().contains(pat) || sym.name_path.to_lowercase().contains(pat)
    }
}

/// Create a test Cargo project and return the context.
async fn rust_project_ctx() -> Option<(tempfile::TempDir, ToolContext)> {
    if !std::process::Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return None;
    }

    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("Cargo.toml"),
        r#"[package]
name = "test-project"
version = "0.1.0"
edition = "2021"
"#,
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    let codescout_dir = dir.path().join(".codescout");
    std::fs::create_dir_all(&codescout_dir).unwrap();
    // Opt out of mux so these unit tests use rust-analyzer directly,
    // without needing the codescout-mux binary on PATH.
    std::fs::write(
        codescout_dir.join("project.toml"),
        "[project]\nname = \"test-project\"\n\n[lsp.rust]\nmux = false\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/main.rs"),
        r#"fn main() {
println!("hello");
}

fn add(a: i32, b: i32) -> i32 {
a + b
}

struct Point {
x: f64,
y: f64,
}

impl Point {
fn new(x: f64, y: f64) -> Self {
    Self { x, y }
}
}
"#,
    )
    .unwrap();

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    Some((
        dir,
        ToolContext {
            agent,
            lsp: lsp(),
            output_buffer: buf(),
            progress: None,
            peer: None,
            section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
            workspace_override: None,
        },
    ))
}

#[tokio::test]
async fn get_symbols_overview_returns_symbols() {
    let Some((_dir, ctx)) = rust_project_ctx().await else {
        eprintln!("Skipping: rust-analyzer not installed");
        return;
    };

    let result = Symbols
        .call(
            json!({
                "path": "src/main.rs",
                "depth": 1
            }),
            &ctx,
        )
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    assert!(!symbols.is_empty(), "should find at least one symbol");

    // Should find main, add, Point
    let names: Vec<&str> = symbols
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"main"),
        "should find main function, got: {:?}",
        names
    );
    assert!(
        names.contains(&"add"),
        "should find add function, got: {:?}",
        names
    );

    ctx.lsp.shutdown_all().await;
}

#[tokio::test]
async fn symbols_project_wide_uses_workspace_symbol() {
    let Some((_dir, ctx)) = rust_project_ctx().await else {
        eprintln!("Skipping: rust-analyzer not installed");
        return;
    };

    // Trigger LSP startup and background indexing via a file-restricted call.
    let _ = Symbols
        .call(json!({ "name": "main", "path": "src/main.rs" }), &ctx)
        .await;

    // Retry project-wide search (no relative_path → workspace/symbol fast path)
    // until rust-analyzer finishes background indexing (typically < 3s).
    let mut found = false;
    for _ in 0..10 {
        let result = Symbols
            .call(json!({ "name": "Point" }), &ctx)
            .await
            .unwrap();
        let symbols = result["symbols"].as_array().unwrap();
        if symbols.iter().any(|s| s["name"].as_str() == Some("Point")) {
            found = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }

    assert!(
        found,
        "should find 'Point' project-wide via workspace/symbol within 5s"
    );

    ctx.lsp.shutdown_all().await;
}

// ── validate_symbol_range tests ──────────────────────────────────────────

/// Degenerate range (start == end) where tree-sitter confirms multi-line →
/// validate_symbol_range must return Err with "suspicious range".
#[test]
fn validate_symbol_range_rejects_degenerate_range() {
    use crate::symbol_model::SymbolKind;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.rs");
    // 3-line function (0-indexed lines 0..2)
    std::fs::write(&file, "fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n").unwrap();

    let sym = SymbolInfo {
        name: "add".to_string(),
        name_path: "add".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 0, // degenerate — only the fn-name line
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let result = validate_symbol_range(&sym);
    assert!(result.is_err(), "degenerate range should be rejected");
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("suspicious range"),
        "error should mention suspicious range; got: {msg}"
    );
}

/// Non-degenerate range (start != end) → validate_symbol_range accepts it.
#[test]
fn validate_symbol_range_accepts_good_range() {
    use crate::symbol_model::SymbolKind;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.rs");
    std::fs::write(&file, "fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n").unwrap();

    // When start != end (LSP returned a real range), accept it.
    let sym = SymbolInfo {
        name: "add".to_string(),
        name_path: "add".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 5, // already a real range
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let result = validate_symbol_range(&sym);
    assert!(result.is_ok(), "good range should be accepted");
}

/// Truncated end_line (end inside body, not at closing `}`) must be rejected.
/// This is the BUG-018 pattern: start != end but end < AST end.
#[test]
fn validate_symbol_range_rejects_truncated_end_line() {
    use crate::symbol_model::SymbolKind;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.rs");
    // 3-line function (0-indexed lines 0..2)
    std::fs::write(&file, "fn target() {\n    old_body();\n}\n").unwrap();

    let sym = SymbolInfo {
        name: "target".to_string(),
        name_path: "target".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 1, // truncated — inside body, misses closing `}` at line 2
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let result = validate_symbol_range(&sym);
    assert!(
        result.is_err(),
        "truncated end_line should be rejected; got Ok"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("suspicious range"),
        "error should mention suspicious range; got: {msg}"
    );
}

// ── validate_symbol_range: multi-language coverage ────────────────────────

#[test]
fn validate_symbol_range_rejects_degenerate_python() {
    use crate::symbol_model::SymbolKind;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.py");
    std::fs::write(
        &file,
        "def add(a, b):\n    result = a + b\n    return result\n",
    )
    .unwrap();

    let sym = SymbolInfo {
        name: "add".to_string(),
        name_path: "add".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 0, // degenerate
        start_col: 4,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let result = validate_symbol_range(&sym);
    assert!(
        result.is_err(),
        "Python degenerate range should be rejected"
    );
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("suspicious range"), "got: {msg}");
}

#[test]
fn validate_symbol_range_rejects_degenerate_typescript() {
    use crate::symbol_model::SymbolKind;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.ts");
    std::fs::write(
        &file,
        "function add(a: number, b: number): number {\n    const result = a + b;\n    return result;\n}\n",
    )
    .unwrap();

    let sym = SymbolInfo {
        name: "add".to_string(),
        name_path: "add".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 0, // degenerate
        start_col: 9,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let result = validate_symbol_range(&sym);
    assert!(
        result.is_err(),
        "TypeScript degenerate range should be rejected"
    );
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("suspicious range"), "got: {msg}");
}

#[test]
fn validate_symbol_range_rejects_degenerate_go() {
    use crate::symbol_model::SymbolKind;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.go");
    std::fs::write(
        &file,
        "package main\n\nfunc Add(a int, b int) int {\n\tresult := a + b\n\treturn result\n}\n",
    )
    .unwrap();

    let sym = SymbolInfo {
        name: "Add".to_string(),
        name_path: "Add".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 2, // "func Add..." is line 2 (0-indexed)
        end_line: 2,   // degenerate
        start_col: 5,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let result = validate_symbol_range(&sym);
    assert!(result.is_err(), "Go degenerate range should be rejected");
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("suspicious range"), "got: {msg}");
}

#[test]
fn validate_symbol_range_rejects_degenerate_rust_with_doc() {
    use crate::symbol_model::SymbolKind;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.rs");
    // Doc comment on line 0; fn keyword on line 1.
    std::fs::write(
        &file,
        "/// Adds two numbers.\nfn add(a: i32, b: i32) -> i32 {\n    let r = a + b;\n    r\n}\n",
    )
    .unwrap();

    let sym = SymbolInfo {
        name: "add".to_string(),
        name_path: "add".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 1, // fn keyword, not the doc comment
        end_line: 1,   // degenerate
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let result = validate_symbol_range(&sym);
    assert!(
        result.is_err(),
        "Rust+doc comment degenerate range should be rejected"
    );
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("suspicious range"), "got: {msg}");
}

#[test]
fn validate_symbol_range_picks_correct_function() {
    use crate::symbol_model::SymbolKind;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.rs");
    // `add` at lines 0-2, `multiply` at lines 4-6.
    std::fs::write(
        &file,
        "fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n\nfn multiply(a: i32, b: i32) -> i32 {\n    a * b\n}\n",
    )
    .unwrap();

    let sym = SymbolInfo {
        name: "multiply".to_string(),
        name_path: "multiply".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 4,
        end_line: 4, // degenerate
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let result = validate_symbol_range(&sym);
    assert!(
        result.is_err(),
        "degenerate multiply range should be rejected"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("multiply"),
        "error should name the symbol; got: {msg}"
    );
    assert!(msg.contains("suspicious range"), "got: {msg}");
}

#[test]
fn validate_symbol_range_accepts_when_ast_unavailable() {
    use crate::symbol_model::SymbolKind;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.rs");
    std::fs::write(&file, "fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n").unwrap();

    let sym = SymbolInfo {
        name: "nonexistent_fn".to_string(),
        name_path: "nonexistent_fn".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 0, // degenerate, but name not in AST
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    // Name not in file — AST can't confirm anything, so we accept the range
    let result = validate_symbol_range(&sym);
    assert!(
        result.is_ok(),
        "unknown name: range should be accepted (no AST confirmation to the contrary)"
    );
}

#[test]
fn validate_symbol_range_recurses_into_children() {
    use crate::symbol_model::SymbolKind;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lib.rs");
    // `distance` is a method inside `impl Point` — it will be a child symbol.
    std::fs::write(
        &file,
        "struct Point { x: f64, y: f64 }\nimpl Point {\n    fn distance(&self) -> f64 {\n        (self.x * self.x + self.y * self.y).sqrt()\n    }\n}\n",
    )
    .unwrap();

    let sym = SymbolInfo {
        name: "distance".to_string(),
        name_path: "Point/distance".to_string(),
        kind: SymbolKind::Method,
        file: file.clone(),
        start_line: 2, // fn distance line (0-indexed)
        end_line: 2,   // degenerate
        start_col: 7,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let result = validate_symbol_range(&sym);
    assert!(
        result.is_err(),
        "method in impl with degenerate range should be rejected"
    );
    let msg = result.unwrap_err().to_string();
    assert!(msg.contains("suspicious range"), "got: {msg}");
}

#[tokio::test]
async fn symbols_by_name() {
    let Some((_dir, ctx)) = rust_project_ctx().await else {
        eprintln!("Skipping: rust-analyzer not installed");
        return;
    };

    let result = Symbols
        .call(
            json!({
                "name": "add",
                "path": "src/main.rs"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    assert!(!symbols.is_empty(), "should find 'add' symbol");
    assert!(symbols.iter().any(|s| s["name"].as_str() == Some("add")));

    ctx.lsp.shutdown_all().await;
}

#[tokio::test]
async fn get_symbols_overview_accepts_detail_level() {
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    // Should error because no project, but NOT because of unknown param
    let err = Symbols
        .call(json!({ "path": "x", "detail_level": "full" }), &ctx)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("project"),
        "should fail on project, not param: {}",
        err
    );
}

#[tokio::test]
async fn path_not_found_is_recoverable_error() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let err = Symbols
        .call(json!({ "path": "nonexistent/file.py" }), &ctx)
        .await
        .unwrap_err();

    assert!(
        err.downcast_ref::<crate::error::RecoverableError>()
            .is_some(),
        "path not found must be RecoverableError, got: {}",
        err
    );
}

#[tokio::test]
async fn path_not_found_hint_mentions_list_dir() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let err = Symbols
        .call(json!({ "path": "missing.rs" }), &ctx)
        .await
        .unwrap_err();

    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("should be RecoverableError");
    assert!(
        rec.hint().unwrap_or("").contains("tree"),
        "hint should mention tree, got: {:?}",
        rec.hint()
    );
}

#[tokio::test]
async fn glob_no_match_is_recoverable_error() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let err = Symbols
        .call(json!({ "path": "src/**/*.nonexistent" }), &ctx)
        .await
        .unwrap_err();

    assert!(
        err.downcast_ref::<crate::error::RecoverableError>()
            .is_some(),
        "empty glob must be RecoverableError, got: {}",
        err
    );
}

#[tokio::test]
async fn tools_error_without_project() {
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    assert!(Symbols.call(json!({"path": "x"}), &ctx).await.is_err());
    assert!(Symbols.call(json!({"name": "x"}), &ctx).await.is_err());
    assert!(References
        .call(json!({"symbol": "x", "path": "y"}), &ctx)
        .await
        .is_err());
}

/// An unknown `kind` used to be dropped, so the answer was the unfiltered result under the
/// caller's filter. Refuse it and list the values that work. Albert's finding A-015.
#[tokio::test]
async fn an_unknown_symbols_kind_is_refused_with_the_valid_list() {
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let err = Symbols
        .call(json!({"name": "Agent", "kind": "bogus"}), &ctx)
        .await
        .expect_err("an unknown kind must be refused");
    let said = err.to_string();
    assert!(said.contains("unrecognized kind 'bogus'"), "got: {said}");
    for valid in [
        "function",
        "class",
        "struct",
        "interface",
        "type",
        "enum",
        "module",
        "constant",
    ] {
        assert!(said.contains(valid), "the list must name {valid}: {said}");
    }
}

/// `limit=0` was read literally, and `0 matches` reads as "the symbol does not exist".
/// Albert's finding A-015.
#[tokio::test]
async fn a_zero_symbols_limit_is_refused_not_answered_as_no_match() {
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let err = Symbols
        .call(json!({"name": "WriteOutcome", "limit": 0}), &ctx)
        .await
        .expect_err("a zero limit must be refused");
    let said = err.to_string();
    assert!(said.contains("limit must be at least 1"), "got: {said}");
}

#[test]
fn apply_text_edits_simple_replacement() {
    let content = "hello world\nfoo bar\nbaz\n";
    let edits = vec![lsp_types::TextEdit {
        range: lsp_types::Range {
            start: lsp_types::Position {
                line: 0,
                character: 6,
            },
            end: lsp_types::Position {
                line: 0,
                character: 11,
            },
        },
        new_text: "rust".to_string(),
    }];
    let result = apply_text_edits(content, &edits);
    assert!(result.starts_with("hello rust"), "got: {}", result);
}

#[cfg(unix)]
#[test]
fn uri_to_path_parses_unix_uri() {
    let p = uri_to_path("file:///home/user/code.rs").unwrap();
    assert_eq!(p, PathBuf::from("/home/user/code.rs"));
}

#[tokio::test]
async fn symbols_project_wide_treesitter_fallback() {
    // No rust-analyzer needed — this test verifies the tree-sitter fallback
    // that kicks in when workspace/symbol returns empty.
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join("src/lib.rs"),
        "pub fn unique_benchmark_fn() -> i32 { 42 }\n\npub struct UniqueTestStruct { x: i32 }\n",
    )
    .unwrap();

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // Project-wide search (no relative_path) — LSP will fail/return empty,
    // so tree-sitter fallback should find the symbol.
    let result = Symbols
        .call(json!({ "name": "unique_benchmark_fn" }), &ctx)
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    assert!(
        !symbols.is_empty(),
        "should find symbol via tree-sitter fallback: {:?}",
        result
    );
    assert!(symbols
        .iter()
        .any(|s| s["name"].as_str().unwrap() == "unique_benchmark_fn"));

    // Also check struct is findable
    let result2 = Symbols
        .call(json!({ "name": "UniqueTestStruct" }), &ctx)
        .await
        .unwrap();
    let symbols2 = result2["symbols"].as_array().unwrap();
    assert!(
        symbols2
            .iter()
            .any(|s| s["name"].as_str().unwrap() == "UniqueTestStruct"),
        "should find struct via tree-sitter fallback: {:?}",
        result2
    );
}

#[tokio::test]
async fn get_symbols_overview_finds_nested_files() {
    // No LSP needed — verifies recursive walk + tree-sitter fallback.
    // Source files ONLY in subdirectories (not at root).
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join("src/lib.rs"),
        "pub fn nested_function() -> i32 { 42 }\n",
    )
    .unwrap();
    // Also one at root for comparison
    std::fs::write(dir.path().join("main.rs"), "fn main() {}\n").unwrap();

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // Project-wide (no path) — should find both root and nested files
    let result = Symbols.call(json!({}), &ctx).await.unwrap();

    let files = result["files"].as_array().unwrap();
    // Normalize separators so the test reads the same on Windows (\) and Unix (/).
    let file_names: Vec<String> = files
        .iter()
        .map(|f| f["file"].as_str().unwrap().replace('\\', "/"))
        .collect();
    assert!(
        files.len() >= 2,
        "should find files in subdirectories, got: {:?}",
        file_names
    );
    assert!(
        file_names.iter().any(|f| f.contains("src/lib.rs")),
        "should find nested src/lib.rs, got: {:?}",
        file_names
    );
    assert!(
        file_names.iter().any(|f| f.contains("main.rs")),
        "should find root main.rs, got: {:?}",
        file_names
    );
}

/// F8 (omnibus 49ee6a03): the single-file branch of `list_overview` echoed the
/// RAW caller path into `"file"`, while every sibling branch normalizes via
/// `to_forward_slash` / `relative_forward_slash`. So `./src/lib.rs` came back as
/// `"./src/lib.rs"`, and an ABSOLUTE input came back absolute — leaking the
/// caller's filesystem layout. Under a `workspace=` pin that composes with the
/// post_process unpinned-root gap (5695424c §2) into a cross-workspace leak.
///
/// The tool must normalize against the resolved (pinned) root itself, rather
/// than relying on `post_process` root-stripping to clean up after it.
#[tokio::test]
async fn symbols_single_file_overview_normalizes_echoed_path() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join("src/lib.rs"),
        "pub fn nested_function() -> i32 { 42 }\n",
    )
    .unwrap();

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // A `./`-prefixed path must come back project-relative, not echoed verbatim.
    let result = Symbols
        .call(json!({ "path": "./src/lib.rs" }), &ctx)
        .await
        .unwrap();
    assert_eq!(
        result["file"].as_str().unwrap(),
        "src/lib.rs",
        "single-file overview must normalize the echoed path, not return the raw input"
    );

    // An ABSOLUTE input must be relativized against the project root, never echoed.
    let abs = dir.path().join("src/lib.rs");
    let result = Symbols
        .call(json!({ "path": abs.to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let file = result["file"].as_str().unwrap();
    assert_eq!(
        file, "src/lib.rs",
        "absolute input must be relativized to the project root, got: {file}"
    );
}

/// 2026-07-18 Bug A: the single-file branch of `list_overview` (and its
/// glob/directory-scan siblings) always derived `include_body` from
/// `guard.should_include_body()`, ignoring an explicit `include_body: true`
/// param from the caller. `symbols(name=..., include_body=true)` honored the
/// explicit param correctly (see `symbols.rs`), but the overview (no
/// name/query/symbol) path did not — so overview-mode body requests were
/// silently dropped.
#[tokio::test]
async fn symbols_overview_honors_explicit_include_body_true() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join("src/lib.rs"),
        "pub fn nested_function() -> i32 { 42 }\n",
    )
    .unwrap();

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // Single-file overview branch (no query/symbol/name) with explicit include_body.
    let result = Symbols
        .call(json!({ "path": "src/lib.rs", "include_body": true }), &ctx)
        .await
        .unwrap();
    let symbols = result["symbols"].as_array().expect("symbols array");
    assert!(!symbols.is_empty(), "expected at least one symbol");
    let body = symbols[0]["body"].as_str();
    assert!(
        body.is_some_and(|b| b.contains("nested_function")),
        "single-file overview must honor explicit include_body=true; got symbols: {symbols:?}"
    );

    // Directory-scan overview branch (targeting "src") with explicit include_body.
    let result = Symbols
        .call(json!({ "path": "src", "include_body": true }), &ctx)
        .await
        .unwrap();
    let files = result["files"].as_array().expect("files array");
    assert!(!files.is_empty(), "expected at least one file entry");
    let first_file_symbols = files[0]["symbols"].as_array().expect("symbols array");
    assert!(
        !first_file_symbols.is_empty(),
        "expected at least one symbol in first file"
    );
    let body = first_file_symbols[0]["body"].as_str();
    assert!(
        body.is_some_and(|b| b.contains("nested_function")),
        "directory-scan overview must honor explicit include_body=true; got files: {files:?}"
    );
}

/// The compact summary is line-oriented and cannot render a body at any size, so for a
/// buffered result this hint is the ONLY thing in the envelope saying `include_body=true`
/// was honored. It used to check the search-mode shape alone, which made a directory
/// overview *with* bodies indistinguishable from one without — the flag was twice reported
/// as silently dropped when the bodies were sitting in the buffer all along, most recently
/// by a verify-open pass on that very bug file.
#[test]
fn symbols_json_path_hint_points_at_a_body_in_both_response_shapes() {
    let search_with_body = json!({"symbols": [{"name": "f", "body": "fn f() {}"}]});
    assert_eq!(
        Symbols.json_path_hint(&search_with_body),
        "$.symbols[0].body"
    );

    let search_no_body = json!({"symbols": [{"name": "f"}]});
    assert_eq!(Symbols.json_path_hint(&search_no_body), "$.symbols");

    let overview_with_body =
        json!({"files": [{"path": "a.rs", "symbols": [{"name": "f", "body": "fn f() {}"}]}]});
    assert_eq!(
        Symbols.json_path_hint(&overview_with_body),
        "$.files[0].symbols[0].body",
        "an overview carrying bodies must advertise one; pointing at $.files reads as 'no bodies'"
    );

    let overview_no_body = json!({"files": [{"path": "a.rs", "symbols": [{"name": "f"}]}]});
    assert_eq!(Symbols.json_path_hint(&overview_no_body), "$.files");
}

/// A directory scan routinely leads with a `mod.rs` of bare re-exports or a file the
/// language detector skipped. Checking only `files[0]` would report "nothing here" for a
/// result that is mostly bodies — the same false negative, one index over.
#[test]
fn symbols_json_path_hint_scans_past_leading_files_without_bodies() {
    let val = json!({"files": [
        {"path": "mod.rs", "symbols": []},
        {"path": "a.rs", "symbols": [{"name": "f", "body": "fn f() {}"}]}
    ]});
    assert_eq!(Symbols.json_path_hint(&val), "$.files[1].symbols[0].body");
}

#[tokio::test]
async fn symbols_overview_small_tree_recurses_fully() {
    // When targeting a specific subdirectory with a small file count (≤ RECURSE_SMALL),
    // the new three-mode dispatch recurses fully to give complete symbol output.
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src/deep/nested")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(dir.path().join("src/top.rs"), "pub fn top_level() {}\n").unwrap();
    std::fs::write(
        dir.path().join("src/deep/nested/hidden.rs"),
        "pub fn deeply_nested() {}\n",
    )
    .unwrap();

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // Target "src" specifically — small tree (2 files) → full recursive symbol mode
    let result = Symbols.call(json!({ "path": "src" }), &ctx).await.unwrap();

    let files = result["files"].as_array().unwrap();
    let file_names: Vec<&str> = files.iter().map(|f| f["file"].as_str().unwrap()).collect();
    assert!(
        file_names.iter().any(|f| f.contains("top.rs")),
        "should find src/top.rs, got: {:?}",
        file_names
    );
    // Small tree (≤ RECURSE_SMALL) → full recursive walk includes deeply nested files
    assert!(
        file_names.iter().any(|f| f.contains("hidden.rs")),
        "small tree should recurse fully and find nested file, got: {:?}",
        file_names
    );
}

#[test]
fn symbols_in_tree() {
    let symbols = vec![SymbolInfo {
        name: "Foo".into(),
        name_path: "Foo".into(),
        kind: crate::symbol_model::SymbolKind::Struct,
        file: PathBuf::from("test.rs"),
        start_line: 0,
        end_line: 5,
        start_col: 0,
        children: vec![SymbolInfo {
            name: "bar".into(),
            name_path: "Foo/bar".into(),
            kind: crate::symbol_model::SymbolKind::Method,
            file: PathBuf::from("test.rs"),
            start_line: 2,
            end_line: 4,
            start_col: 4,
            children: vec![],
            range_start_line: None,
            detail: None,
        }],
        range_start_line: None,
        detail: None,
    }];

    assert!(find_symbol_by_name_path(&symbols, "Foo").is_some());
    assert!(find_symbol_by_name_path(&symbols, "Foo/bar").is_some());
    assert!(find_symbol_by_name_path(&symbols, "nonexistent").is_none());
}

#[test]
fn find_symbol_by_name_path_exact_match() {
    let test_file = std::env::temp_dir().join("test.rs");
    let symbols = vec![SymbolInfo {
        name: "MyStruct".to_string(),
        name_path: "MyStruct".to_string(),
        kind: crate::symbol_model::SymbolKind::Struct,
        file: test_file.clone(),
        start_line: 0,
        end_line: 10,
        start_col: 0,
        children: vec![SymbolInfo {
            name: "my_method".to_string(),
            name_path: "MyStruct/my_method".to_string(),
            kind: crate::symbol_model::SymbolKind::Method,
            file: test_file,
            start_line: 2,
            end_line: 5,
            start_col: 4,
            children: vec![],
            range_start_line: None,
            detail: None,
        }],
        range_start_line: None,
        detail: None,
    }];

    // Exact name_path match for nested symbol
    let found = find_symbol_by_name_path(&symbols, "MyStruct/my_method");
    assert!(found.is_some());
    assert_eq!(found.unwrap().name, "my_method");

    // Exact name_path match for top-level
    let found = find_symbol_by_name_path(&symbols, "MyStruct");
    assert!(found.is_some());
    assert_eq!(found.unwrap().name, "MyStruct");

    // Bare name match (fallback)
    let found = find_symbol_by_name_path(&symbols, "my_method");
    assert!(found.is_some());
    assert_eq!(found.unwrap().name, "my_method");

    // Miss
    let found = find_symbol_by_name_path(&symbols, "nonexistent");
    assert!(found.is_none());
}

#[test]
fn symbol_name_matches_generic_types() {
    let make_sym = |name: &str, name_path: &str| SymbolInfo {
        name: name.to_string(),
        name_path: name_path.to_string(),
        kind: crate::symbol_model::SymbolKind::Struct,
        file: std::env::temp_dir().join("test.ts"),
        start_line: 0,
        end_line: 10,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let sym = make_sym("IRepository<T, ID>", "IRepository<T, ID>");
    // Exact match
    assert!(symbol_name_matches(&sym, "IRepository<T, ID>"));
    // Generic prefix match
    assert!(symbol_name_matches(&sym, "IRepository"));
    // Partial prefix must NOT match (would be "IRepo" → 's' next, not '<'/'('/' ')
    assert!(!symbol_name_matches(&sym, "IRepo"));

    // Parenthesis suffix (callable generic)
    let sym2 = make_sym("createStore()", "createStore()");
    assert!(symbol_name_matches(&sym2, "createStore"));
    assert!(!symbol_name_matches(&sym2, "create"));

    // Space suffix (e.g. "impl Trait for Struct<T>")
    let sym3 = make_sym("impl Tool for MyStruct<T>", "impl Tool for MyStruct<T>");
    assert!(symbol_name_matches(&sym3, "impl Tool for MyStruct<T>"));

    // Exact name still works with no suffix
    let sym4 = make_sym("PlainStruct", "PlainStruct");
    assert!(symbol_name_matches(&sym4, "PlainStruct"));
    assert!(!symbol_name_matches(&sym4, "Plain"));
}

#[test]
fn symbol_name_matches_suffix_at_word_boundary() {
    let make_sym = |name: &str, name_path: &str| SymbolInfo {
        name: name.to_string(),
        name_path: name_path.to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::env::temp_dir().join("test.rs"),
        start_line: 0,
        end_line: 10,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    // Rust trait impl: space boundary
    let s = make_sym("call", "impl Tool for SemanticSearch/call");
    assert!(symbol_name_matches(&s, "SemanticSearch/call"));
    assert!(symbol_name_matches(&s, "call")); // exact name match still works

    // Rust trait impl with qualified path: colon boundary (from ::)
    let s = make_sym(
        "search_text",
        "impl Searchable for crate::models::book::Book/search_text",
    );
    assert!(symbol_name_matches(&s, "Book/search_text"));

    // Nested name_path: slash boundary
    let s = make_sym("method", "OuterClass/InnerClass/method");
    assert!(symbol_name_matches(&s, "InnerClass/method"));

    // Non-boundary: partial suffix must NOT match (letter before suffix)
    let s = make_sym("call", "FooSemanticSearch/call");
    assert!(!symbol_name_matches(&s, "SemanticSearch/call")); // 'o' is not a boundary

    // Partial suffix not at boundary: "ch/call" must NOT match
    let s = make_sym("call", "impl Tool for SemanticSearch/call");
    assert!(!symbol_name_matches(&s, "ch/call")); // 'r' is not a boundary

    // Rust generic impl: `Type/method` reaches it, the arguments are not part of the name
    let s = make_sym("add", "impl Catalog<T>/add");
    assert!(symbol_name_matches(&s, "Catalog/add"));
    assert!(symbol_name_matches(&s, "add")); // bare name still works

    // Java generic class: only `impl` headers drop their arguments — must NOT match
    let s = make_sym("add", "Catalog<T extends Searchable>/add");
    assert!(!symbol_name_matches(&s, "Catalog/add"));
    assert!(symbol_name_matches(&s, "add")); // bare name works
}
#[test]
fn symbol_name_matches_qualifier_elided_in_a_middle_segment() {
    let make_sym = |name: &str, name_path: &str| SymbolInfo {
        name: name.to_string(),
        name_path: name_path.to_string(),
        kind: crate::symbol_model::SymbolKind::Method,
        file: std::env::temp_dir().join("test.rs"),
        start_line: 0,
        end_line: 10,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    // The exact repro: `symbols` prints the AST form (impl named by its type),
    // `edit_code` resolves against LSP's form (impl named `impl Trait for Type`).
    // The query is NOT a suffix of the candidate — `tests/` sits in front of the
    // elided qualifier — so every whole-string rule misses it.
    let s = make_sym(
        "project_index_stats",
        "tests/impl CodeVectorStore for RecordingStore/project_index_stats",
    );
    assert!(symbol_name_matches(
        &s,
        "tests/RecordingStore/project_index_stats"
    ));
    // The un-prefixed form already worked via the suffix rule; it must keep working.
    assert!(symbol_name_matches(
        &s,
        "RecordingStore/project_index_stats"
    ));

    // Qualified path inside the segment: ':' is a boundary too.
    let s2 = make_sym(
        "search_text",
        "outer/impl Searchable for crate::models::Book/search_text",
    );
    assert!(symbol_name_matches(&s2, "outer/Book/search_text"));

    // --- and the three ways it must stay strict ---

    // Wrong type entirely: the elision rule must not degrade into "leaf matches".
    let s3 = make_sym("call", "tests/impl Bar for Baz/call");
    assert!(!symbol_name_matches(&s3, "tests/Foo/call"));

    // Not boundary-anchored: 'o' precedes the match, so this is a different type.
    let s4 = make_sym("call", "tests/FooSemanticSearch/call");
    assert!(!symbol_name_matches(&s4, "tests/SemanticSearch/call"));

    // Arity must match: a shorter query is the suffix rule's business, and letting
    // arity float here would make a bare leaf match anything ending in that leaf.
    let s5 = make_sym("add", "a/b/impl T for C/add");
    assert!(!symbol_name_matches(&s5, "b/C/add"));

    // A generic impl behind a prefix, exactly as the un-prefixed form.
    let s6 = make_sym("add", "tests/impl Catalog<T>/add");
    assert!(symbol_name_matches(&s6, "tests/Catalog/add"));
}

#[test]
fn symbol_name_matches_a_type_method_query_against_a_generic_impl() {
    let make_sym = |name_path: &str| SymbolInfo {
        name: name_path.rsplit('/').next().unwrap().to_string(),
        name_path: name_path.to_string(),
        kind: crate::symbol_model::SymbolKind::Method,
        file: std::env::temp_dir().join("test.rs"),
        start_line: 0,
        end_line: 10,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    for (candidate, query) in [
        // lifetimes, as rust-analyzer prints them
        (
            "impl BuildProvenance<'static>/current",
            "BuildProvenance/current",
        ),
        ("impl Scratch<'_>/promote", "Scratch/promote"),
        // parameters on the `impl` itself and on the type
        ("impl<T> Catalog<T>/add", "Catalog/add"),
        // trait impl with arguments on both sides
        (
            "impl From<&'a str> for BuildProvenance<'a>/from",
            "BuildProvenance/from",
        ),
        // nested arguments, behind a module prefix
        ("tests/impl Catalog<Vec<u8>>/add", "tests/Catalog/add"),
        // the `>` of `->` does not close an argument list
        ("impl Holder<fn() -> u8>/get", "Holder/get"),
    ] {
        assert!(
            symbol_name_matches(&make_sym(candidate), query),
            "{query} should reach {candidate}"
        );
    }

    for (candidate, query) in [
        // a query that spells arguments means those arguments
        ("impl Catalog<u8>/add", "Catalog<u16>/add"),
        // an argument is not the type
        ("impl Catalog<u8>/add", "u8/add"),
        // boundary still holds
        ("impl FooCatalog<T>/add", "Catalog/add"),
        // another method of the same type
        ("impl Catalog<T>/remove", "Catalog/add"),
    ] {
        assert!(
            !symbol_name_matches(&make_sym(candidate), query),
            "{query} must not reach {candidate}"
        );
    }

    // A bare type name does not start to name the impl block: `edit_code` would then
    // have two answers for `Catalog`, the struct and its impl.
    let imp = make_sym("impl Catalog<T>");
    assert!(!symbol_name_matches(&imp, "Catalog"));
}

#[test]
fn find_unique_reports_ambiguity_when_two_generic_impls_hold_the_method() {
    let file = std::env::temp_dir().join("test.rs");
    let make_impl = |header: &str, line: u32| SymbolInfo {
        name: header.to_string(),
        name_path: header.to_string(),
        kind: crate::symbol_model::SymbolKind::Object,
        file: file.clone(),
        start_line: line,
        end_line: line + 4,
        start_col: 0,
        children: vec![SymbolInfo {
            name: "new".to_string(),
            name_path: format!("{header}/new"),
            kind: crate::symbol_model::SymbolKind::Function,
            file: file.clone(),
            start_line: line + 1,
            end_line: line + 3,
            start_col: 0,
            children: vec![],
            range_start_line: None,
            detail: None,
        }],
        range_start_line: None,
        detail: None,
    };
    let symbols = vec![make_impl("impl Foo<u8>", 0), make_impl("impl Foo<u16>", 10)];

    let err = find_unique_symbol_by_name_path(&symbols, "Foo/new")
        .unwrap_err()
        .to_string();
    assert!(err.contains("ambiguous"), "got: {err}");
    assert!(err.contains("impl Foo<u8>/new"), "got: {err}");
    assert!(err.contains("impl Foo<u16>/new"), "got: {err}");
}

#[test]
fn symbol_name_matches_kotlin_backtick_normalization() {
    let make_sym = |name: &str, name_path: &str| SymbolInfo {
        name: name.to_string(),
        name_path: name_path.to_string(),
        kind: crate::symbol_model::SymbolKind::Method,
        file: std::env::temp_dir().join("Test.kt"),
        start_line: 0,
        end_line: 10,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    // LSP strips backticks: stored as "foo bar", queried with "`foo bar`"
    let sym = make_sym(
        "isStage is carried as a constructor value",
        "Stage2LessonTest/isStage is carried as a constructor value",
    );
    assert!(
        symbol_name_matches(&sym, "`isStage is carried as a constructor value`"),
        "bare name with backtick query must match"
    );
    assert!(
        symbol_name_matches(
            &sym,
            "Stage2LessonTest/`isStage is carried as a constructor value`"
        ),
        "name_path with backtick query must match"
    );

    // AST preserves backticks: stored as "`foo bar`", queried without (unusual but safe)
    let sym2 = make_sym("`has spaces and words`", "MyTest/`has spaces and words`");
    assert!(
        symbol_name_matches(&sym2, "has spaces and words"),
        "query without backticks must match backtick-stored name"
    );

    // Exact match (both have backticks) still works
    assert!(
        symbol_name_matches(&sym2, "`has spaces and words`"),
        "exact backtick match must still work"
    );

    // Must NOT match unrelated names just because they share letters
    let sym3 = make_sym("other function", "MyTest/other function");
    assert!(
        !symbol_name_matches(&sym3, "`isStage is carried as a constructor value`"),
        "must not match unrelated name"
    );
}

#[test]
fn find_symbol_by_name_path_generic_types() {
    let test_file = std::env::temp_dir().join("test.ts");
    let symbols = vec![
        SymbolInfo {
            name: "IRepository<T, ID>".to_string(),
            name_path: "IRepository<T, ID>".to_string(),
            kind: crate::symbol_model::SymbolKind::Interface,
            file: test_file.clone(),
            start_line: 0,
            end_line: 20,
            start_col: 0,
            children: vec![SymbolInfo {
                name: "findById".to_string(),
                name_path: "IRepository<T, ID>/findById".to_string(),
                kind: crate::symbol_model::SymbolKind::Method,
                file: test_file.clone(),
                start_line: 2,
                end_line: 3,
                start_col: 4,
                children: vec![],
                range_start_line: None,
                detail: None,
            }],
            range_start_line: None,
            detail: None,
        },
        SymbolInfo {
            name: "IRepositoryExtended".to_string(),
            name_path: "IRepositoryExtended".to_string(),
            kind: crate::symbol_model::SymbolKind::Interface,
            file: test_file,
            start_line: 22,
            end_line: 30,
            start_col: 0,
            children: vec![],
            range_start_line: None,
            detail: None,
        },
    ];

    // Bare query matches the generic type, not the similarly-named one
    let found = find_symbol_by_name_path(&symbols, "IRepository");
    assert!(found.is_some());
    assert_eq!(found.unwrap().name, "IRepository<T, ID>");

    // "IRepositoryExtended" should NOT match query "IRepository" (different suffix char)
    let found_ext = find_symbol_by_name_path(&symbols, "IRepositoryExtended");
    assert!(found_ext.is_some());
    assert_eq!(found_ext.unwrap().name, "IRepositoryExtended");

    // Child method still reachable through generic parent
    let found_method = find_symbol_by_name_path(&symbols, "findById");
    assert!(found_method.is_some());
    assert_eq!(found_method.unwrap().name, "findById");
}

#[test]
fn find_unique_symbol_by_name_path_errors_on_ambiguous_name() {
    let test_file = std::env::temp_dir().join("test.rs");
    let make_method = |parent: &str, name: &str| SymbolInfo {
        name: name.to_string(),
        name_path: format!("{}/{}", parent, name),
        kind: crate::symbol_model::SymbolKind::Function,
        file: test_file.clone(),
        start_line: 0,
        end_line: 5,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let symbols = vec![
        SymbolInfo {
            name: "ToolA".to_string(),
            name_path: "ToolA".to_string(),
            kind: crate::symbol_model::SymbolKind::Struct,
            file: test_file.clone(),
            start_line: 0,
            end_line: 20,
            start_col: 0,
            children: vec![make_method("ToolA", "call")],
            range_start_line: None,
            detail: None,
        },
        SymbolInfo {
            name: "ToolB".to_string(),
            name_path: "ToolB".to_string(),
            kind: crate::symbol_model::SymbolKind::Struct,
            file: test_file.clone(),
            start_line: 25,
            end_line: 45,
            start_col: 0,
            children: vec![make_method("ToolB", "call")],
            range_start_line: None,
            detail: None,
        },
    ];

    // Baseline (the bug): old find_symbol_by_name_path silently returns the first
    // depth-first match for a bare name — caller has no way to know it was ambiguous.
    let old_result = find_symbol_by_name_path(&symbols, "call");
    assert!(
        old_result.is_some(),
        "old function returns Some for ambiguous name — no error, caller is unaware"
    );
    assert_eq!(
        old_result.unwrap().name_path,
        "ToolA/call",
        "old function returns first depth-first match, silently ignoring ToolB/call"
    );

    // Stale → Fixed: find_unique_symbol_by_name_path detects ambiguity and errors,
    // listing all matching name_paths so the caller can supply a more specific query.
    let result = find_unique_symbol_by_name_path(&symbols, "call");
    assert!(result.is_err());
    let err_str = result.unwrap_err().to_string();
    assert!(
        err_str.contains("ToolA/call"),
        "expected ToolA/call in error, got: {err_str}"
    );
    assert!(
        err_str.contains("ToolB/call"),
        "expected ToolB/call in error, got: {err_str}"
    );

    // Fresh: supplying the full name_path resolves the ambiguity unambiguously
    let result = find_unique_symbol_by_name_path(&symbols, "ToolA/call");
    assert!(result.is_ok());
    assert_eq!(result.unwrap().name_path, "ToolA/call");

    // Not found → RecoverableError mentioning the query
    let result = find_unique_symbol_by_name_path(&symbols, "nonexistent");
    assert!(result.is_err());
    let err_str = result.unwrap_err().to_string();
    assert!(
        err_str.contains("nonexistent"),
        "expected symbol name in error, got: {err_str}"
    );
}

#[test]
fn find_unique_symbol_by_name_path_suggests_leaf_matches() {
    let test_file = std::env::temp_dir().join("test.rs");
    let make_child = |parent: &str, name: &str| SymbolInfo {
        name: name.to_string(),
        name_path: format!("{}/{}", parent, name),
        kind: crate::symbol_model::SymbolKind::Function,
        file: test_file.clone(),
        start_line: 1,
        end_line: 5,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let symbols = vec![SymbolInfo {
        name: "impl Catalog<T>".to_string(),
        name_path: "impl Catalog<T>".to_string(),
        kind: crate::symbol_model::SymbolKind::Object,
        file: test_file.clone(),
        start_line: 0,
        end_line: 20,
        start_col: 0,
        children: vec![make_child("impl Catalog<T>", "add")],
        range_start_line: None,
        detail: None,
    }];

    // "Shelf/add" names the wrong type, but the leaf "add" matches, so the error
    // hint should suggest the real name_path.
    let result = find_unique_symbol_by_name_path(&symbols, "Shelf/add");
    assert!(result.is_err());
    let err_str = result.unwrap_err().to_string();
    assert!(
        err_str.contains("impl Catalog<T>/add"),
        "hint should suggest the real name_path, got: {err_str}"
    );
    assert!(
        err_str.contains("did you mean"),
        "message should use 'did you mean' phrasing, got: {err_str}"
    );

    // Bare name with no '/' → no leaf search (would be identical), no suggestion
    let result = find_unique_symbol_by_name_path(&symbols, "nonexistent");
    assert!(result.is_err());
    let err_str = result.unwrap_err().to_string();
    assert!(
        err_str.contains("nonexistent"),
        "bare-name miss should name the query, got: {err_str}"
    );
    assert!(
        !err_str.contains("did you mean"),
        "bare-name miss should not suggest, got: {err_str}"
    );
}
#[test]
fn at_line_breaks_a_tie_no_name_can_break() {
    use crate::symbol::query::find_unique_symbol_by_name_path_at;

    // Two inherent impl-blocks for one type: identical name_paths, different spans.
    // This is the case a "use a more specific name_path" hint cannot answer, because
    // there is no more specific name — which is why remove/replace were both
    // unreachable and the only recovery was reverting the file.
    let test_file = std::env::temp_dir().join("dup.rs");
    let blk = |start: u32, end: u32| SymbolInfo {
        name: "CodeEmbedderAdapter".to_string(),
        name_path: "CodeEmbedderAdapter".to_string(),
        kind: crate::symbol_model::SymbolKind::Object,
        file: test_file.clone(),
        start_line: start,
        end_line: end,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    // 0-based internally; 1-based to the caller. Spans are 11-21 and 31-41 as printed.
    let symbols = vec![blk(10, 20), blk(30, 40)];

    // Without a line, still ambiguous — and the error must carry the SPANS, since
    // with identical paths they are the only thing distinguishing the candidates.
    let err = find_unique_symbol_by_name_path_at(&symbols, "CodeEmbedderAdapter", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("11-21"), "spans must be listed, got: {err}");
    assert!(err.contains("31-41"), "spans must be listed, got: {err}");

    // Declaration line of the second block resolves it.
    let got =
        find_unique_symbol_by_name_path_at(&symbols, "CodeEmbedderAdapter", Some(31)).unwrap();
    assert_eq!(got.start_line, 30);

    // A line in the middle of the FIRST block resolves that one — the match is over
    // the span, not the declaration line, because the number a caller has may have
    // come from anywhere in the printed range.
    let got =
        find_unique_symbol_by_name_path_at(&symbols, "CodeEmbedderAdapter", Some(15)).unwrap();
    assert_eq!(got.start_line, 10);

    // End lines are inclusive on both sides.
    assert_eq!(
        find_unique_symbol_by_name_path_at(&symbols, "CodeEmbedderAdapter", Some(21))
            .unwrap()
            .start_line,
        10
    );
    assert_eq!(
        find_unique_symbol_by_name_path_at(&symbols, "CodeEmbedderAdapter", Some(41))
            .unwrap()
            .start_line,
        30
    );

    // A line in neither span is its own error, not "symbol not found": the name DID
    // resolve. Conflating the two would send the caller hunting for a wrong name.
    let err = find_unique_symbol_by_name_path_at(&symbols, "CodeEmbedderAdapter", Some(99))
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("at_line 99") && err.contains("11-21"),
        "must name the bad line and list the real spans, got: {err}"
    );
    assert!(
        !err.contains("not found"),
        "must not read as a name miss, got: {err}"
    );

    // A line is ignored when the name is already unique — passing one must never
    // turn a working call into a failing one.
    let single = vec![blk(10, 20)];
    assert!(
        find_unique_symbol_by_name_path_at(&single, "CodeEmbedderAdapter", Some(15)).is_ok(),
        "a covering line on an unambiguous name must resolve"
    );
}

#[test]
fn replace_symbol_with_ambiguous_name_path_returns_error() {
    // When name_path matches 2+ symbols, find_unique_symbol_by_name_path must
    // return a RecoverableError about ambiguity.
    let test_file = std::env::temp_dir().join("ambig_test.rs");
    let make_method = |parent: &str, name: &str| SymbolInfo {
        name: name.to_string(),
        name_path: format!("{}/{}", parent, name),
        kind: crate::symbol_model::SymbolKind::Function,
        file: test_file.clone(),
        start_line: 0,
        end_line: 5,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let symbols = vec![
        SymbolInfo {
            name: "ToolA".to_string(),
            name_path: "ToolA".to_string(),
            kind: crate::symbol_model::SymbolKind::Struct,
            file: test_file.clone(),
            start_line: 0,
            end_line: 20,
            start_col: 0,
            children: vec![make_method("ToolA", "call")],
            range_start_line: None,
            detail: None,
        },
        SymbolInfo {
            name: "ToolB".to_string(),
            name_path: "ToolB".to_string(),
            kind: crate::symbol_model::SymbolKind::Struct,
            file: test_file.clone(),
            start_line: 25,
            end_line: 45,
            start_col: 0,
            children: vec![make_method("ToolB", "call")],
            range_start_line: None,
            detail: None,
        },
    ];

    // Current behavior: find_unique_symbol_by_name_path returns ambiguity error.
    let result = find_unique_symbol_by_name_path(&symbols, "call");
    assert!(result.is_err(), "expected error for ambiguous name_path");
    let err_str = result.unwrap_err().to_string();
    assert!(
        err_str.contains("ambiguous"),
        "expected 'ambiguous' in error, got: {err_str}"
    );
    assert!(
        err_str.contains("ToolA/call"),
        "expected ToolA/call in error, got: {err_str}"
    );
    assert!(
        err_str.contains("ToolB/call"),
        "expected ToolB/call in error, got: {err_str}"
    );
}

#[test]
fn find_unique_resolves_trait_impl_method_by_qualified_name_path() {
    // Two trait-impl methods on the same type share the bare name_path
    // "SensitiveString/fmt" but carry DISTINCT trait-qualified name_paths. The
    // resolver already disambiguates via the qualified form — relocating the
    // impl out of the file was never required to make edit_code target it. This
    // pins both halves: the bare form errors with an actionable hint that points
    // at the qualified form; the qualified form resolves to exactly one symbol.
    let f = std::env::temp_dir().join("sensitive_fmt_test.rs");
    let method = |np: &str, line: u32| SymbolInfo {
        name: "fmt".to_string(),
        name_path: np.to_string(),
        kind: crate::symbol_model::SymbolKind::Method,
        file: f.clone(),
        start_line: line,
        end_line: line + 5,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let symbols = vec![
        method("impl fmt::Debug for SensitiveString/fmt", 40),
        method("impl fmt::Display for SensitiveString/fmt", 50),
    ];

    // Bare form is ambiguous — the error must list the qualified alternatives to
    // copy AND hint toward the "impl Trait for Type/method" form (not the bare one).
    let err = find_unique_symbol_by_name_path(&symbols, "SensitiveString/fmt")
        .unwrap_err()
        .to_string();
    assert!(err.contains("ambiguous"), "ambiguity surfaced: {err}");
    assert!(
        err.contains("impl fmt::Display for SensitiveString/fmt"),
        "error lists the qualified paths to copy: {err}"
    );
    assert!(
        err.contains("impl Trait for Type/method"),
        "hint points at the qualified form, not the ambiguous bare form: {err}"
    );

    // Qualified form resolves to exactly the intended sibling — no code move needed.
    let display =
        find_unique_symbol_by_name_path(&symbols, "impl fmt::Display for SensitiveString/fmt")
            .expect("qualified name_path resolves uniquely");
    assert_eq!(
        display.start_line, 50,
        "resolved the Display impl, not Debug"
    );
    let debug =
        find_unique_symbol_by_name_path(&symbols, "impl fmt::Debug for SensitiveString/fmt")
            .expect("qualified name_path resolves uniquely");
    assert_eq!(debug.start_line, 40, "resolved the Debug impl");
}

#[tokio::test]
async fn find_referencing_symbols_returns_references() {
    if !std::process::Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        eprintln!("Skipping: rust-analyzer not installed");
        return;
    }

    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("Cargo.toml"),
        r#"[package]
name = "test-refs"
version = "0.1.0"
edition = "2021"
"#,
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // Write a file where `add` is defined and called twice
    std::fs::write(
        dir.path().join("src/main.rs"),
        r#"fn add(a: i32, b: i32) -> i32 {
a + b
}

fn main() {
let x = add(1, 2);
let y = add(3, 4);
println!("{} {}", x, y);
}
"#,
    )
    .unwrap();

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // rust-analyzer needs time to load the Cargo project and build its index
    // before textDocument/references returns results. Retry with back-off.
    let mut result_value: Option<Value> = None;
    for attempt in 0..10 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(500 * attempt)).await;
        }

        let result = References
            .call(
                json!({
                    "symbol": "add",
                    "path": "src/main.rs"
                }),
                &ctx,
            )
            .await;

        // If LSP startup fails (e.g. cargo not in PATH), skip gracefully
        let value = match result {
            Ok(v) => v,
            Err(e) => {
                eprintln!("Skipping: LSP error: {}", e);
                return;
            }
        };

        let total = value["total"].as_u64().unwrap_or(0);
        if total >= 3 {
            result_value = Some(value);
            break;
        }
        eprintln!(
            "Attempt {}: got {} references, retrying...",
            attempt + 1,
            total
        );
    }

    let result = match result_value {
        Some(v) => v,
        None => {
            eprintln!("Skipping: rust-analyzer did not index in time");
            return;
        }
    };

    let file_groups = result["file_groups"].as_array().unwrap();
    let total = result["total"].as_u64().unwrap();

    // Should find at least 3 references: definition + 2 call sites
    assert!(
        total >= 3,
        "Expected >= 3 references (def + 2 calls), got {}. groups: {:?}",
        total,
        file_groups
    );

    // All references should be in src/main.rs — the single group's file should match
    for group in file_groups {
        let file = group["file"].as_str().unwrap();
        assert!(
            file.contains("main.rs"),
            "Reference group in unexpected file: {}",
            file
        );
        // Each item should have context
        for r in group["items"].as_array().unwrap() {
            let ctx_line = r["context"].as_str().unwrap();
            assert!(!ctx_line.is_empty(), "Context line should not be empty");
        }
    }
}

/// The library `scope` is not advertised: 12 calls in 36 days carried it. The parameter still
/// parses (`Scope::parse` in `library::scope`), so a caller that learned it from the output of
/// `workspace(action="register_library")` keeps working, and this test pins only the schema.
#[test]
fn the_library_scope_is_not_in_the_schema_of_symbols_or_references() {
    for (name, schema) in [
        ("symbols", Symbols.input_schema()),
        ("references", References.input_schema()),
    ] {
        assert!(
            schema["properties"].get("scope").is_none(),
            "`{name}` does not advertise `scope`"
        );
    }
}

/// CAP-19 step 1: the `path` parameter says what a name search costs on each kind of path, and
/// what the slow form is for, so an agent weighs it where it picks the path. The sentence is the
/// only place that says it; a byte trim of the tool surface must not drop it unseen.
#[test]
fn the_path_parameter_of_symbols_states_what_a_name_search_costs() {
    let schema = Symbols.input_schema();
    let text = schema["properties"]["path"]["description"]
        .as_str()
        .expect("`path` has a string description");
    // The numbers are medians of the builds that carry the directory-search fix (usage.db,
    // recipe `tool-cost.py`). Re-measure before you change one, and change this test with it.
    for part in [
        "under 0.1 s on a file",
        "under 1 s on a directory",
        "3 to 5 s with no path",
        "narrowest path you know",
    ] {
        assert!(
            text.contains(part),
            "the `path` description of `symbols` must say `{part}` (the cost of a name search on \
             a file, on a directory and with no path, and to give the narrowest path known); it says: {text}"
        );
    }
}

#[tokio::test]
async fn tag_external_path_returns_project_for_internal() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let root = agent.require_project_root().await.unwrap();
    let internal = root.join("src/main.rs");
    let tag = tag_external_path(&internal, &root, &agent, None).await;
    assert_eq!(tag, "project");
}
/// A language server reports `C:\…` (a `file://` URI cannot carry the `\\?\` marker) while the
/// project root is held canonical (`\\?\C:\…`). `Path::starts_with` compares components, and
/// `VerbatimDisk` != `Disk`, so the project's own file was not "inside the project" and fell
/// through to the library registry
/// (`docs/issues/archive/2026-11-07-symbol-at-tags-a-project-file-with-the-first-path-less-library-in-the-registry.md`).
/// Windows-only: no other platform has the two spellings.
#[cfg(windows)]
#[tokio::test]
async fn tag_external_path_returns_project_for_a_uri_spelled_path_under_a_verbatim_root() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    // Load-bearing: the root carries the verbatim marker and the path does not. With both in
    // the same spelling `starts_with` already holds and the test passes on the broken code.
    let plain = dir.path().to_path_buf();
    let verbatim_root = std::path::PathBuf::from(format!(r"\\?\{}", plain.display()));
    let uri_spelled = plain.join("src").join("app.py");

    let tag = tag_external_path(&uri_spelled, &verbatim_root, &agent, None).await;
    assert_eq!(tag, "project");
}

/// An LSP URI cannot carry Windows' `\\?\` marker, so a definition inside the project arrives as
/// `C:\…` while the project root is held canonical (`\\?\C:\…`). `Path::starts_with` compares
/// components and the two prefixes differ, so the file was taken for an external one and then
/// handed to whichever registered library matched first
/// (`docs/issues/archive/2026-11-07-symbol-at-tags-a-project-file-with-the-first-path-less-library-in-the-registry.md`).
/// Off Windows both spellings are one and this passes without exercising the defect.
#[tokio::test]
async fn tag_external_path_returns_project_for_a_uri_spelled_internal_path() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let root = agent.require_project_root().await.unwrap();

    let uri_spelled = crate::util::fs::strip_verbatim(&root)
        .join("src")
        .join("app.py");
    let tag = tag_external_path(&uri_spelled, &root, &agent, None).await;
    assert_eq!(tag, "project");
}

/// A caller with a root of its own registers a discovered library there, not in the default.
#[tokio::test]
async fn tag_external_path_registers_in_the_callers_root() {
    let (default_dir, other) = (tempdir().unwrap(), tempdir().unwrap());
    for dir in [&default_dir, &other] {
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    }
    let agent = Agent::new(Some(default_dir.path().to_path_buf()))
        .await
        .unwrap();
    let root = std::fs::canonicalize(other.path()).unwrap();
    agent.ensure_resident(root.clone()).await.unwrap();

    let lib_dir = tempdir().unwrap();
    std::fs::write(
        lib_dir.path().join("Cargo.toml"),
        "[package]\nname = \"fake_lib\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(lib_dir.path().join("src")).unwrap();
    let lib_file = lib_dir.path().join("src").join("lib.rs");
    std::fs::write(&lib_file, "pub fn hello() {}").unwrap();

    let tag = tag_external_path(&lib_file, &root, &agent, Some(&root)).await;
    assert_eq!(tag, "lib:fake_lib");

    let registered =
        |pin| agent.with_project_at(pin, |p| Ok(p.library_registry.lookup("fake_lib").is_some()));
    assert!(registered(Some(root.as_path())).await.unwrap());
    assert!(!registered(None).await.unwrap());
}

#[tokio::test]
async fn tag_external_path_discovers_and_registers() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let root = agent.require_project_root().await.unwrap();

    // Create a fake library directory with Cargo.toml
    let lib_dir = tempfile::tempdir().unwrap();
    std::fs::write(
        lib_dir.path().join("Cargo.toml"),
        "[package]\nname = \"fake_lib\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let lib_src = lib_dir.path().join("src");
    std::fs::create_dir_all(&lib_src).unwrap();
    let lib_file = lib_src.join("lib.rs");
    std::fs::write(&lib_file, "pub fn hello() {}").unwrap();

    let tag = tag_external_path(&lib_file, &root, &agent, None).await;
    assert_eq!(tag, "lib:fake_lib");

    // Verify it was registered
    let registry = agent.library_registry().await.unwrap();
    assert!(registry.lookup("fake_lib").is_some());
}

#[tokio::test]
async fn symbols_directory_relative_path() {
    let Some((_dir, ctx)) = rust_project_ctx().await else {
        return; // skip if rust-analyzer not available
    };

    // "src" is a directory — should walk it and find symbols inside
    let result = Symbols
        .call(json!({ "name": "add", "path": "src" }), &ctx)
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    assert!(
        !symbols.is_empty(),
        "symbols with directory relative_path should find symbols"
    );
    assert!(symbols.iter().any(|s| s["name"] == "add"));
}

#[test]
fn collect_matching_matches_name_path() {
    let symbols = vec![SymbolInfo {
        name: "MyStruct".into(),
        name_path: "MyStruct".into(),
        kind: crate::symbol_model::SymbolKind::Struct,
        file: PathBuf::from("test.rs"),
        start_line: 0,
        end_line: 10,
        start_col: 0,
        children: vec![SymbolInfo {
            name: "my_method".into(),
            name_path: "MyStruct/my_method".into(),
            kind: crate::symbol_model::SymbolKind::Method,
            file: PathBuf::from("test.rs"),
            start_line: 2,
            end_line: 5,
            start_col: 4,
            children: vec![],
            range_start_line: None,
            detail: None,
        }],
        range_start_line: None,
        detail: None,
    }];

    // Pattern with "/" should match via name_path
    let mut results = vec![];
    collect_matching(
        &symbols,
        &substr_pred("mystruct/my_method"),
        false,
        None,
        0,
        true,
        &mut results,
        None,
    );
    assert!(
        !results.is_empty(),
        "pattern with '/' should match against name_path"
    );
    assert_eq!(results[0]["name"], "my_method");

    // Pattern without "/" should still match via name as before
    let mut results2 = vec![];
    collect_matching(
        &symbols,
        &substr_pred("my_method"),
        false,
        None,
        0,
        true,
        &mut results2,
        None,
    );
    assert!(
        !results2.is_empty(),
        "pattern without '/' should still match via name"
    );
}

async fn rich_project_ctx() -> (tempfile::TempDir, ToolContext) {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src/utils")).unwrap();
    std::fs::create_dir_all(dir.path().join("src/empty")).unwrap();
    let codescout_dir = dir.path().join(".codescout");
    std::fs::create_dir_all(&codescout_dir).unwrap();
    // Opt out of mux so these unit tests use rust-analyzer directly,
    // without needing the codescout-mux binary on PATH.
    std::fs::write(
        codescout_dir.join("project.toml"),
        "[project]\nname = \"test-project\"\n\n[lsp.rust]\nmux = false\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"test-project\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/main.rs"),
        "fn main() {}\n\nfn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/lib.rs"),
        "pub fn helper() -> bool { true }\n\npub struct Calculator;\n\nimpl Calculator {\n    pub fn compute() -> i32 { 42 }\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/utils/math.rs"),
        "pub fn multiply(a: i32, b: i32) -> i32 { a * b }\n",
    )
    .unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    (
        dir,
        ToolContext {
            agent,
            lsp: lsp(),
            output_buffer: buf(),
            progress: None,
            peer: None,
            section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
            workspace_override: None,
        },
    )
}

#[tokio::test]
async fn symbols_path_type_file() {
    let (_dir, ctx) = rich_project_ctx().await;

    let result = Symbols
        .call(json!({ "name": "add", "path": "src/main.rs" }), &ctx)
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    assert!(
        !symbols.is_empty(),
        "symbols with file relative_path should find symbols"
    );
    assert!(symbols.iter().any(|s| s["name"] == "add"));
}

#[tokio::test]
async fn symbols_path_type_directory() {
    let (_dir, ctx) = rich_project_ctx().await;

    let result = Symbols
        .call(json!({ "name": "helper", "path": "src" }), &ctx)
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    assert!(
        !symbols.is_empty(),
        "symbols with directory relative_path should find symbols: {:?}",
        result
    );
    assert!(symbols.iter().any(|s| s["name"] == "helper"));
}

#[tokio::test]
async fn symbols_path_type_nested_directory() {
    let (_dir, ctx) = rich_project_ctx().await;

    let result = Symbols
        .call(json!({ "name": "multiply", "path": "src/utils" }), &ctx)
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    assert!(
        !symbols.is_empty(),
        "symbols with nested directory relative_path should find symbols: {:?}",
        result
    );
    assert!(symbols.iter().any(|s| s["name"] == "multiply"));
}

#[tokio::test]
async fn symbols_path_type_glob() {
    let (_dir, ctx) = rich_project_ctx().await;

    let result = Symbols
        .call(json!({ "name": "add", "path": "src/**/*.rs" }), &ctx)
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    assert!(
        !symbols.is_empty(),
        "symbols with glob relative_path should find symbols: {:?}",
        result
    );
}

#[tokio::test]
async fn symbols_empty_directory_returns_empty() {
    let (_dir, ctx) = rich_project_ctx().await;

    let result = Symbols
        .call(json!({ "name": "anything", "path": "src/empty" }), &ctx)
        .await
        .unwrap();

    let total = result["total"].as_u64().unwrap();
    assert_eq!(total, 0, "empty directory should return 0 results");
}

#[tokio::test]
async fn symbols_name_path_pattern_in_directory() {
    let (_dir, ctx) = rich_project_ctx().await;

    let result = Symbols
        .call(
            json!({ "name": "impl Calculator/compute", "path": "src" }),
            &ctx,
        )
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    assert!(
        !symbols.is_empty(),
        "symbols with name_path pattern in directory should find symbols: {:?}",
        result
    );
    assert!(symbols.iter().any(|s| s["name"] == "compute"));
}

#[tokio::test]
async fn symbols_name_path_pattern_project_wide() {
    let (_dir, ctx) = rich_project_ctx().await;

    // tree-sitter merges impl methods under the type name directly
    // (no "impl" prefix), so name_path is "Calculator/compute"
    let result = Symbols
        .call(json!({ "name": "Calculator/compute" }), &ctx)
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    assert!(
        !symbols.is_empty(),
        "symbols with name_path pattern project-wide should find symbols via tree-sitter: {:?}",
        result
    );
    assert!(symbols.iter().any(|s| s["name"] == "compute"));
}

#[test]
fn collect_matching_slash_pattern_precision() {
    let symbols = vec![SymbolInfo {
        name: "MyStruct".into(),
        name_path: "MyStruct".into(),
        kind: crate::symbol_model::SymbolKind::Struct,
        file: PathBuf::from("test.rs"),
        start_line: 0,
        end_line: 10,
        start_col: 0,
        children: vec![SymbolInfo {
            name: "my_method".into(),
            name_path: "MyStruct/my_method".into(),
            kind: crate::symbol_model::SymbolKind::Method,
            file: PathBuf::from("test.rs"),
            start_line: 2,
            end_line: 5,
            start_col: 4,
            children: vec![],
            range_start_line: None,
            detail: None,
        }],
        range_start_line: None,
        detail: None,
    }];

    let mut results = vec![];
    collect_matching(
        &symbols,
        &substr_pred("mystruct/my_method"),
        false,
        None,
        0,
        true,
        &mut results,
        None,
    );
    assert_eq!(
        results.len(),
        1,
        "slash pattern should match exactly 1 result (the method), not the parent struct"
    );
    assert_eq!(results[0]["name"], "my_method");
}

#[test]
fn matches_kind_filter_function_group() {
    use crate::symbol_model::SymbolKind;
    assert!(matches_kind_filter(&SymbolKind::Function, "function"));
    assert!(matches_kind_filter(&SymbolKind::Method, "function"));
    assert!(matches_kind_filter(&SymbolKind::Constructor, "function"));
    assert!(!matches_kind_filter(&SymbolKind::Variable, "function"));
    assert!(!matches_kind_filter(&SymbolKind::Class, "function"));
}

#[test]
fn filter_variable_symbols_removes_variables_at_all_levels() {
    let input = json!([
        { "name": "PASS", "kind": "Variable", "start_line": 1, "end_line": 1 },
        {
            "name": "call",
            "kind": "Function",
            "start_line": 5,
            "end_line": 10,
            "children": [
                { "name": "tool", "kind": "Variable", "start_line": 6, "end_line": 6 },
                { "name": "params", "kind": "Variable", "start_line": 6, "end_line": 6 }
            ]
        },
        { "name": "assert_contains", "kind": "Function", "start_line": 12, "end_line": 14 }
    ]);
    let result = filter_variable_symbols(input.as_array().unwrap().to_vec());
    assert_eq!(result.len(), 2, "top-level Variable removed");
    assert_eq!(result[0]["name"], "call");
    assert!(
        !result[0].as_object().unwrap().contains_key("children"),
        "empty children stripped"
    );
    assert_eq!(result[1]["name"], "assert_contains");
}

#[test]
fn filter_variable_symbols_preserves_non_variable_children() {
    let input = json!([
        {
            "name": "outer",
            "kind": "Function",
            "start_line": 1,
            "end_line": 10,
            "children": [
                { "name": "inner", "kind": "Function", "start_line": 3, "end_line": 5 },
                { "name": "local_var", "kind": "Variable", "start_line": 6, "end_line": 6 }
            ]
        }
    ]);
    let result = filter_variable_symbols(input.as_array().unwrap().to_vec());
    assert_eq!(result.len(), 1);
    let children = result[0]["children"].as_array().unwrap();
    assert_eq!(children.len(), 1);
    assert_eq!(children[0]["name"], "inner");
}

#[test]
fn matches_kind_filter_struct_vs_class() {
    use crate::symbol_model::SymbolKind;
    assert!(matches_kind_filter(&SymbolKind::Class, "class"));
    assert!(!matches_kind_filter(&SymbolKind::Struct, "class"));
    assert!(matches_kind_filter(&SymbolKind::Struct, "struct"));
    assert!(!matches_kind_filter(&SymbolKind::Class, "struct"));
}

#[test]
fn matches_kind_filter_module_group() {
    use crate::symbol_model::SymbolKind;
    assert!(matches_kind_filter(&SymbolKind::Module, "module"));
    assert!(matches_kind_filter(&SymbolKind::Namespace, "module"));
    assert!(matches_kind_filter(&SymbolKind::Package, "module"));
    assert!(!matches_kind_filter(&SymbolKind::Function, "module"));
}

#[test]
fn collect_matching_with_kind_filter_class_only() {
    use crate::symbol_model::SymbolKind;
    let symbols = vec![
        SymbolInfo {
            name: "WeeklyGrid".into(),
            name_path: "WeeklyGrid".into(),
            kind: SymbolKind::Class,
            file: PathBuf::from("test.ts"),
            start_line: 0,
            end_line: 10,
            start_col: 0,
            children: vec![],
            range_start_line: None,
            detail: None,
        },
        SymbolInfo {
            name: "weeklyGrid".into(),
            name_path: "weeklyGrid".into(),
            kind: SymbolKind::Variable,
            file: PathBuf::from("test.ts"),
            start_line: 12,
            end_line: 12,
            start_col: 0,
            children: vec![],
            range_start_line: None,
            detail: None,
        },
        SymbolInfo {
            name: "renderWeeklyGrid".into(),
            name_path: "renderWeeklyGrid".into(),
            kind: SymbolKind::Function,
            file: PathBuf::from("test.ts"),
            start_line: 14,
            end_line: 20,
            start_col: 0,
            children: vec![],
            range_start_line: None,
            detail: None,
        },
    ];

    let mut out = vec![];
    collect_matching(
        &symbols,
        &substr_pred("weeklygrid"),
        false,
        None,
        0,
        true,
        &mut out,
        Some("class"),
    );
    assert_eq!(out.len(), 1);
    assert_eq!(out[0]["name"], "WeeklyGrid");
}

#[test]
fn collect_matching_kind_filter_none_returns_all_matching() {
    use crate::symbol_model::SymbolKind;
    let symbols = vec![
        SymbolInfo {
            name: "foo".into(),
            name_path: "foo".into(),
            kind: SymbolKind::Function,
            file: PathBuf::from("test.rs"),
            start_line: 0,
            end_line: 5,
            start_col: 0,
            children: vec![],
            range_start_line: None,
            detail: None,
        },
        SymbolInfo {
            name: "FOO".into(),
            name_path: "FOO".into(),
            kind: SymbolKind::Constant,
            file: PathBuf::from("test.rs"),
            start_line: 7,
            end_line: 7,
            start_col: 0,
            children: vec![],
            range_start_line: None,
            detail: None,
        },
    ];

    let mut out = vec![];
    collect_matching(
        &symbols,
        &substr_pred("foo"),
        false,
        None,
        0,
        true,
        &mut out,
        None,
    );
    assert_eq!(
        out.len(),
        2,
        "no filter → all name-matching symbols returned"
    );
}

#[test]
fn build_by_file_sorts_desc_and_caps_at_15() {
    // 20 distinct files, file_i has (20 - i) matches
    let mut matches: Vec<Value> = vec![];
    for i in 0usize..20 {
        for _ in 0..(20 - i) {
            matches.push(json!({ "file": format!("src/file{i}.rs") }));
        }
    }
    let (by_file, overflow) = build_by_file(&matches);
    assert_eq!(by_file.len(), 15, "cap at 15");
    assert_eq!(overflow, 5, "20 files - 15 = 5 overflow");
    // First entry has highest count
    assert_eq!(by_file[0].0, "src/file0.rs");
    assert_eq!(by_file[0].1, 20);
    // Sorted descending
    for w in by_file.windows(2) {
        assert!(w[0].1 >= w[1].1);
    }
}

#[test]
fn build_by_file_no_overflow_under_cap() {
    let matches: Vec<Value> = (0..3)
        .flat_map(|i| vec![json!({ "file": format!("src/f{i}.rs") }); 5])
        .collect();
    let (by_file, overflow) = build_by_file(&matches);
    assert_eq!(by_file.len(), 3);
    assert_eq!(overflow, 0);
}

#[test]
fn make_search_symbols_hint_contains_top_file_and_kind_and_offset() {
    let by_file = vec![
        ("src/components/WeeklyGrid.tsx".to_string(), 12usize),
        ("src/screens/Home.tsx".to_string(), 3),
    ];
    let hint = make_search_symbols_hint(50, &by_file);
    assert!(
        hint.contains("src/components/WeeklyGrid.tsx"),
        "should show top file path"
    );
    assert!(hint.contains("kind="), "should mention kind filter");
    assert!(
        hint.contains("offset=50"),
        "should show next pagination offset"
    );
}

// ── symbol_to_json field contract ────────────────────────────────────────

fn make_test_sym(name: &str, detail: Option<&str>) -> crate::symbol_model::SymbolInfo {
    crate::symbol_model::SymbolInfo {
        name: name.to_string(),
        name_path: name.to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("src/foo.rs"),
        start_line: 0,
        end_line: 5,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: detail.map(|s| s.to_string()),
    }
}

#[test]
fn symbol_to_json_omits_file_when_show_file_false() {
    let sym = make_test_sym("foo", None);
    let result = symbol_to_json(&sym, false, None, 0, false);
    assert!(
        result.get("file").is_none(),
        "file must be absent when show_file=false, got: {result}"
    );
    assert_eq!(result["name"], "foo");
}

#[test]
fn symbol_to_json_field_order_name_kind_before_line_numbers() {
    // Regression: without preserve_order, serde_json used BTreeMap and sorted keys
    // alphabetically, putting end_line before kind/name. Line numbers must come last
    // as positional metadata, with identity fields (name, kind) first.
    let sym = make_test_sym("my_fn", Some("fn my_fn() -> u32"));
    let result = symbol_to_json(&sym, false, None, 0, false);

    let keys: Vec<&str> = result
        .as_object()
        .unwrap()
        .keys()
        .map(|s| s.as_str())
        .collect();

    // name and name_path come before start_line / end_line
    let name_pos = keys.iter().position(|k| *k == "name").unwrap();
    let start_pos = keys.iter().position(|k| *k == "start_line").unwrap();
    let end_pos = keys.iter().position(|k| *k == "end_line").unwrap();
    assert!(
        name_pos < start_pos,
        "name must appear before start_line, got key order: {keys:?}"
    );
    // start_line comes immediately before end_line
    assert_eq!(
        start_pos + 1,
        end_pos,
        "start_line must immediately precede end_line, got key order: {keys:?}"
    );
    // end_line is the final field
    assert_eq!(
        end_pos,
        keys.len() - 1,
        "end_line must be the last field, got key order: {keys:?}"
    );
}

#[test]
fn symbol_to_json_includes_file_when_show_file_true() {
    let sym = make_test_sym("foo", None);
    let result = symbol_to_json(&sym, false, None, 0, true);
    assert_eq!(result["file"], "src/foo.rs");
}

#[test]
fn symbol_to_json_includes_signature_when_detail_present() {
    let sym = make_test_sym("foo", Some("(x: i32) -> bool"));
    let result = symbol_to_json(&sym, false, None, 0, false);
    assert_eq!(result["signature"], "(x: i32) -> bool");
}

#[test]
fn symbol_to_json_omits_signature_when_detail_absent() {
    let sym = make_test_sym("foo", None);
    let result = symbol_to_json(&sym, false, None, 0, false);
    assert!(
        result.get("signature").is_none(),
        "signature must be absent when detail=None"
    );
}

#[test]
fn symbol_to_json_never_includes_source_field() {
    let sym = make_test_sym("foo", None);
    for show_file in [false, true] {
        let result = symbol_to_json(&sym, false, None, 0, show_file);
        assert!(
            result.get("source").is_none(),
            "source field must never appear (show_file={show_file})"
        );
    }
}

#[test]
fn symbols_overview_flat_cap_triggers_on_symbol_with_many_children() {
    // 20 top-level symbols each with 10 children = 220 flat entries > FLAT_CAP(150).
    // Greedy take: each symbol costs 11 flat entries; 150/11 = 13 symbols fit.
    let symbols: Vec<Value> = (0..20)
        .map(|i| {
            let children: Vec<Value> = (0..10)
                .map(|j| json!({ "name": format!("child_{i}_{j}") }))
                .collect();
            json!({ "name": format!("sym{i}"), "children": children })
        })
        .collect();

    let flat = flat_symbol_count(&symbols);
    assert_eq!(flat, 220); // 20 * (1 + 10)

    // Greedy capping within FLAT_CAP=150
    let budget = LIST_SYMBOLS_SINGLE_FILE_FLAT_CAP;
    let mut remaining = budget;
    let mut capped: Vec<Value> = Vec::new();
    for sym in symbols {
        let cost = 1 + sym["children"].as_array().map(|c| c.len()).unwrap_or(0);
        if cost <= remaining {
            remaining -= cost;
            capped.push(sym);
        } else {
            break;
        }
    }
    // Each symbol costs 11; 13 symbols = 143 flat entries ≤ 150; 14th would be 154.
    assert_eq!(capped.len(), 13);
}

#[test]
fn symbols_overview_flat_cap_not_triggered_for_leaf_heavy_symbols() {
    // 50 top-level leaf symbols (no children) = 50 flat entries — under FLAT_CAP.
    let symbols: Vec<Value> = (0..50)
        .map(|i| json!({ "name": format!("fn{i}") }))
        .collect();
    let flat = flat_symbol_count(&symbols);
    assert_eq!(flat, 50);
    assert!(flat <= LIST_SYMBOLS_SINGLE_FILE_FLAT_CAP);
}

#[test]
fn symbols_overview_single_file_cap_unit() {
    // Unit test: simulate the cap logic on a Vec<Value> of 150 symbol entries.
    use crate::tools::output::OutputGuard;
    let symbols: Vec<Value> = (0..150)
        .map(|i| json!({ "name": format!("sym{i}"), "start_line": i + 1 }))
        .collect();

    // cap-class: NOT_A_CAP — a unit test's own OutputGuard input; it bounds no shipped path
    const SINGLE_FILE_CAP: usize = 100;
    let total = symbols.len();
    let hint = format!(
        "File has {total} symbols. Use depth=1 for top-level overview, \
         or symbols(symbol='ClassName/methodName', include_body=true) for a specific symbol."
    );
    let g = OutputGuard {
        max_results: SINGLE_FILE_CAP,
        ..OutputGuard::default()
    };
    let (kept, overflow) = g.cap_items(symbols, &hint);

    assert_eq!(kept.len(), 100);
    let ov = overflow.expect("overflow must be present");
    assert_eq!(ov.total, 150);
    assert_eq!(ov.shown, 100);
    assert!(ov.hint.contains("symbols"));
    assert!(ov.hint.contains("symbol"));
    assert!(
        ov.by_file.is_none(),
        "single-file overflow must not include by_file"
    );
}

#[test]
fn symbols_overview_single_file_no_overflow_under_cap_unit() {
    use crate::tools::output::OutputGuard;
    let symbols: Vec<Value> = (0..40)
        .map(|i| json!({ "name": format!("sym{i}") }))
        .collect();

    let g = OutputGuard {
        max_results: 100,
        ..OutputGuard::default()
    };
    let (kept, overflow) = g.cap_items(symbols, "hint");

    assert_eq!(kept.len(), 40);
    assert!(
        overflow.is_none(),
        "no overflow for 40 symbols under cap of 100"
    );
}

#[test]
fn text_sweep_finds_matches_in_comments_and_docs() {
    let dir = tempfile::tempdir().unwrap();

    // Source file with a comment mentioning the old name
    std::fs::write(
        dir.path().join("main.rs"),
        "fn bar() {}\n// FooHandler manages connections\n",
    )
    .unwrap();

    // Documentation file
    std::fs::write(
        dir.path().join("README.md"),
        "# Project\nThe FooHandler struct is the entry point.\nSee FooHandler::new() for details.\n",
    )
    .unwrap();

    // Config file
    std::fs::write(
        dir.path().join("config.toml"),
        "[server]\nhandler = \"FooHandler\"\n",
    )
    .unwrap();

    let lsp_files = std::collections::HashSet::new();
    let (matches, _total) = text_sweep(dir.path(), "FooHandler", &lsp_files, 20, 2).unwrap();

    // Should find matches in all 3 files
    assert_eq!(matches.len(), 3);

    // Documentation first, then config, then source
    assert_eq!(matches[0].kind, "documentation");
    assert_eq!(matches[1].kind, "config");
    assert_eq!(matches[2].kind, "source");

    // README has 2 occurrences, both shown as previews
    assert_eq!(matches[0].occurrence_count, 2);
    assert_eq!(matches[0].previews.len(), 2);

    // Config has 1 occurrence
    assert_eq!(matches[1].occurrence_count, 1);

    // Source has 1 occurrence (comment line)
    assert_eq!(matches[2].occurrence_count, 1);
}

#[test]
fn text_sweep_skips_lsp_modified_files() {
    let dir = tempfile::tempdir().unwrap();

    let modified_file = dir.path().join("already.rs");
    std::fs::write(&modified_file, "// FooHandler was here\n").unwrap();
    std::fs::write(dir.path().join("untouched.md"), "FooHandler docs\n").unwrap();

    let mut lsp_files = std::collections::HashSet::new();
    lsp_files.insert(modified_file);

    let (matches, _total) = text_sweep(dir.path(), "FooHandler", &lsp_files, 20, 2).unwrap();

    assert_eq!(matches.len(), 1);
    assert!(matches[0].file.contains("untouched.md"));
}

#[test]
fn text_sweep_respects_max_matches_cap() {
    let dir = tempfile::tempdir().unwrap();

    // Create 30 markdown files, each with one match
    for i in 0..30 {
        std::fs::write(
            dir.path().join(format!("doc{i:02}.md")),
            format!("FooHandler reference in doc {i}\n"),
        )
        .unwrap();
    }

    let lsp_files = std::collections::HashSet::new();
    let (matches, total) = text_sweep(dir.path(), "FooHandler", &lsp_files, 20, 2).unwrap();

    assert_eq!(matches.len(), 20);
    assert_eq!(
        total, 30,
        "pre-cap file total preserved despite the 20-file cap"
    );
}

#[test]
fn text_sweep_limits_previews_per_file() {
    let dir = tempfile::tempdir().unwrap();

    // File with 10 occurrences
    let content = (0..10)
        .map(|i| format!("line {i}: FooHandler usage"))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(dir.path().join("many.rs"), &content).unwrap();

    let lsp_files = std::collections::HashSet::new();
    let (matches, _total) = text_sweep(dir.path(), "FooHandler", &lsp_files, 20, 2).unwrap();

    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].occurrence_count, 10);
    assert_eq!(matches[0].previews.len(), 2); // capped at 2
    assert_eq!(matches[0].lines.len(), 10); // all line numbers kept
}

#[test]
fn text_sweep_uses_word_boundary() {
    let dir = tempfile::tempdir().unwrap();

    std::fs::write(
        dir.path().join("test.rs"),
        "let foo_handler = 1;\n// FooHandler docs\nlet FooHandlerConfig = 2;\n",
    )
    .unwrap();

    let lsp_files = std::collections::HashSet::new();
    let (matches, _total) = text_sweep(dir.path(), "FooHandler", &lsp_files, 20, 2).unwrap();

    assert_eq!(matches.len(), 1);
    // \bFooHandler\b does NOT match inside FooHandlerConfig because
    // there's no word boundary between 'r' and 'C' (both are word chars).
    // So only 1 match: the comment line.
    assert_eq!(matches[0].occurrence_count, 1);
    assert!(matches[0].previews[0].contains("// FooHandler docs"));
}

/// Build a `TextualMatch` with only the fields the under-reach decision reads.
fn sweep_match(file: &str, kind: &'static str) -> crate::symbol::edit::TextualMatch {
    crate::symbol::edit::TextualMatch {
        file: file.to_string(),
        lines: vec![1],
        previews: vec![],
        occurrence_count: 1,
        kind,
    }
}

#[test]
fn rename_under_reach_fires_only_on_the_lsp_disagreement() {
    use crate::tools::symbol::edit_code::EditCode;
    let decl = std::path::PathBuf::from("/p/src/Decl.kt");
    let only_decl: std::collections::HashSet<_> = [decl.clone()].into_iter().collect();
    let cross_file: std::collections::HashSet<_> =
        [decl.clone(), std::path::PathBuf::from("/p/src/Caller.kt")]
            .into_iter()
            .collect();

    // The measured failure: the LSP reached nothing outside the declaration, yet other
    // source files spell the name. That tree does not build, and it used to report `ok`.
    assert!(
        EditCode::rename_under_reached(
            &only_decl,
            &decl,
            &[sweep_match("src/Caller.kt", "source")]
        ),
        "LSP reached only the declaration while source files still name the symbol"
    );

    // Control 1 — the LSP DID resolve cross-file references. A leftover source match here
    // is a comment or an unrelated same-named symbol, not an under-reach. Without this
    // clause the gate would fire on most healthy renames.
    assert!(
        !EditCode::rename_under_reached(
            &cross_file,
            &decl,
            &[sweep_match("src/Other.kt", "source")]
        ),
        "cross-file LSP edits mean the rename reached its callers"
    );

    // Control 2 — genuinely unused symbol. Docs and config naming it are not code, so
    // there is nothing to break and nothing to warn about.
    assert!(
        !EditCode::rename_under_reached(
            &only_decl,
            &decl,
            &[
                sweep_match("README.md", "documentation"),
                sweep_match("app.toml", "config"),
            ]
        ),
        "documentation and config matches are not a broken build"
    );

    // Control 3 — nothing anywhere else.
    assert!(!EditCode::rename_under_reached(&only_decl, &decl, &[]));
}

#[test]
fn rename_compact_output_does_not_add_unrenamed_matches_to_renamed_ones() {
    use crate::tools::symbol::display::format_rename_symbol;

    // `total_edits` counts what the rename REWROTE; `textual_match_count` counts what it
    // did NOT (the sweep excludes every file the LSP edited). Summing them reported the
    // real 2-renamed/45-missed case as `47 sites` — an under-reach rendered as a bigger
    // success, on the surface an agent actually reads.
    let incomplete = serde_json::json!({
        "status": "incomplete",
        "new_name": "SchedulingDateUtils",
        "files_changed": 1,
        "total_edits": 2,
        "textual_match_count": 45,
        "uncovered_source_files": ["a.kt", "b.kt", "c.kt", "d.kt"],
    });
    let out = format_rename_symbol(&incomplete);
    assert!(
        !out.contains("47"),
        "renamed and un-renamed counts must not be summed: {out}"
    );
    assert!(out.contains("2 sites"), "report what was renamed: {out}");
    assert!(
        out.contains("INCOMPLETE"),
        "the state must be legible: {out}"
    );
    assert!(out.contains('4'), "name how many files were missed: {out}");

    // A clean rename stays terse — the warning must not become ambient noise.
    let clean = serde_json::json!({
        "status": "ok",
        "new_name": "Renamed",
        "files_changed": 3,
        "total_edits": 9,
        "textual_match_count": 0,
    });
    let out = format_rename_symbol(&clean);
    assert_eq!(out, "→ Renamed · 9 sites · 3 files");
}

// ── write_lines / splice edge cases ────────────────────────────────────

#[test]
fn write_lines_no_trailing_newline() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.txt");
    let lines: Vec<&str> = vec!["line1", "line2", "line3"];
    write_lines(&file, &lines, false).unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "line1\nline2\nline3"
    );
}

#[test]
fn write_lines_with_trailing_newline() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.txt");
    let lines: Vec<&str> = vec!["line1", "line2", "line3"];
    write_lines(&file, &lines, true).unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "line1\nline2\nline3\n"
    );
}

#[test]
fn write_lines_empty_with_trailing_newline() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.txt");
    let lines: Vec<&str> = vec![];
    write_lines(&file, &lines, true).unwrap();
    // Empty content should not become "\n"
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
}

/// A CRLF file keeps its CRLF endings when lines are written back. `lines()` strips them and
/// the writer joined with "\n", so replacing one function turned all ten endings of a file into
/// LF. Albert's finding A-009.
#[test]
fn write_lines_keeps_the_crlf_endings_of_a_crlf_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("crlf.txt");
    std::fs::write(&file, "one\r\ntwo\r\nthree\r\n").unwrap();
    let lines: Vec<&str> = vec!["one", "TWO", "three"];
    write_lines(&file, &lines, true).unwrap();
    assert_eq!(
        std::fs::read(&file).unwrap(),
        b"one\r\nTWO\r\nthree\r\n".to_vec()
    );
}

/// The dominant ending wins: a file with one stray CRLF among LF endings stays LF.
#[test]
fn write_lines_keeps_lf_when_lf_dominates_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mixed.txt");
    std::fs::write(&file, "a\r\nb\nc\nd\n").unwrap();
    let lines: Vec<&str> = vec!["a", "B", "c", "d"];
    write_lines(&file, &lines, true).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"a\nB\nc\nd\n".to_vec());
}

/// A CRLF file with no trailing newline keeps CRLF between its lines and adds none at the end.
#[test]
fn write_lines_keeps_crlf_without_adding_a_trailing_newline() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("crlf-no-eol.txt");
    std::fs::write(&file, "x\r\ny\r\nz").unwrap();
    let lines: Vec<&str> = vec!["x", "Y", "z"];
    write_lines(&file, &lines, false).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"x\r\nY\r\nz".to_vec());
}

// ── rename and remove: what the language server does not check ──────────

/// Albert's A-007: `class`, `1x` and the empty name were written into a Python file.
#[test]
fn a_python_rename_target_must_be_a_non_keyword_identifier() {
    use super::edit_code::validate_rename_target;
    for bad in [
        "class",
        "def",
        "None",
        "1x",
        "",
        "  ",
        "has space",
        "a-b",
        "x.y",
    ] {
        let err = validate_rename_target(bad, "python")
            .expect_err(&format!("{bad:?} must be refused for python"));
        assert!(
            err.to_string().contains("new_name"),
            "the message names the parameter: {err}"
        );
    }
    for good in ["duty_factor", "_private", "x1", "Größe", "__init__"] {
        assert!(
            validate_rename_target(good, "python").is_ok(),
            "{good:?} is a valid python identifier"
        );
    }
}

/// Rust: rust-analyzer writes a keyword as a raw identifier (`r#fn`), which is valid code,
/// so a keyword stays allowed. A name that is not an identifier at all is still refused.
#[test]
fn a_rust_rename_target_keeps_keywords_but_refuses_non_identifiers() {
    use super::edit_code::validate_rename_target;
    assert!(validate_rename_target("fn", "rust").is_ok());
    assert!(validate_rename_target("r#fn", "rust").is_ok());
    assert!(validate_rename_target("renamed_fn", "rust").is_ok());
    for bad in ["1x", "", "a b", "a-b"] {
        assert!(
            validate_rename_target(bad, "rust").is_err(),
            "{bad:?} must be refused for rust"
        );
    }
}

/// `$` is a letter in JavaScript, TypeScript and Java identifiers.
#[test]
fn a_dollar_prefixed_name_is_valid_for_the_languages_that_allow_it() {
    use super::edit_code::validate_rename_target;
    for lang in ["javascript", "typescript", "java"] {
        assert!(validate_rename_target("$el", lang).is_ok(), "{lang}");
    }
    assert!(validate_rename_target("$el", "python").is_err());
}

/// A language whose identifier rules are not checked here still refuses the empty name and
/// leaves every other name to the language server (Kotlin allows backtick names with spaces).
#[test]
fn an_unchecked_language_refuses_only_the_empty_name() {
    use super::edit_code::validate_rename_target;
    assert!(validate_rename_target("", "kotlin").is_err());
    assert!(validate_rename_target("`my name`", "kotlin").is_ok());
}

/// Albert's A-006: `remove` answered a bare `ok` while a source file still imported the
/// removed function.
#[test]
fn a_removal_that_leaves_a_source_mention_is_reported_incomplete() {
    use super::edit_code::remove_leftover_report;
    use crate::symbol::edit::TextualMatch;
    let left = vec![
        TextualMatch {
            file: "library/pricing/__init__.py".to_string(),
            lines: vec![9],
            previews: vec![
                "from library.pricing.duties import duty_multiplier as apply_duty".to_string(),
            ],
            occurrence_count: 1,
            kind: "source",
        },
        TextualMatch {
            file: "docs/pricing.md".to_string(),
            lines: vec![3],
            previews: vec!["duty_multiplier is the flat rate".to_string()],
            occurrence_count: 1,
            kind: "documentation",
        },
    ];
    let report = remove_leftover_report("duty_multiplier", &left)
        .expect("a source file still names the removed symbol");
    let warning = report["completeness_warning"].as_str().unwrap();
    assert!(warning.contains("duty_multiplier"), "{warning}");
    assert!(warning.contains("library/pricing/__init__.py"), "{warning}");
    assert_eq!(report["remaining_references"].as_array().unwrap().len(), 2);
}

#[test]
fn a_removal_whose_only_mentions_are_documentation_is_not_incomplete() {
    use super::edit_code::remove_leftover_report;
    use crate::symbol::edit::TextualMatch;
    let docs_only = vec![TextualMatch {
        file: "docs/pricing.md".to_string(),
        lines: vec![3],
        previews: vec!["duty_multiplier is the flat rate".to_string()],
        occurrence_count: 1,
        kind: "documentation",
    }];
    assert!(remove_leftover_report("duty_multiplier", &docs_only).is_none());
    assert!(remove_leftover_report("duty_multiplier", &[]).is_none());
}

/// Albert's A-008: the sweep skipped the files the rename edited, so a comment that still
/// held the old name in an edited file was never counted.
#[test]
fn the_sweep_of_named_files_finds_what_a_rename_left_in_an_edited_file() {
    let dir = tempdir().unwrap();
    let edited = dir.path().join("duties.py");
    std::fs::write(
        &edited,
        "def duty_factor():\n    # duty_multiplier returns the flat rate\n    return 1.15\n",
    )
    .unwrap();
    let untouched = dir.path().join("other.py");
    std::fs::write(&untouched, "# duty_multiplier is mentioned here too\n").unwrap();

    let files: std::collections::HashSet<PathBuf> = [edited.clone()].into_iter().collect();
    let found =
        crate::symbol::edit::text_sweep_in_files(dir.path(), "duty_multiplier", &files, 2).unwrap();

    assert_eq!(found.len(), 1, "only the named file is scanned: {found:?}");
    assert_eq!(found[0].file, "duties.py");
    assert_eq!(found[0].lines, vec![2]);
    assert_eq!(found[0].occurrence_count, 1);
    assert!(found[0].previews[0].contains("duty_multiplier returns"));
}

#[test]
fn the_sweep_of_named_files_is_empty_when_the_old_name_is_gone() {
    let dir = tempdir().unwrap();
    let edited = dir.path().join("duties.py");
    std::fs::write(&edited, "def duty_factor():\n    return 1.15\n").unwrap();
    let files: std::collections::HashSet<PathBuf> = [edited].into_iter().collect();
    let found =
        crate::symbol::edit::text_sweep_in_files(dir.path(), "duty_multiplier", &files, 2).unwrap();
    assert!(found.is_empty());
}

/// Simulates the replace_symbol pattern: lines before + multi-line body + lines after.
/// The body should be split into individual lines before inserting.
#[test]
fn splice_multiline_body_no_trailing_newline() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.rs");

    let original = "// before\nfn foo() {\n    old();\n}\n// after\n";
    std::fs::write(&file, original).unwrap();

    let content = std::fs::read_to_string(&file).unwrap();
    let lines: Vec<&str> = content.lines().collect();

    // Simulate replace_symbol: replace lines 1-3 (0-indexed) with new body
    let new_body = "fn foo() {\n    new();\n}";
    let start = 1usize;
    let end = 4usize; // exclusive

    let mut new_lines = Vec::new();
    new_lines.extend_from_slice(&lines[..start]);
    // FIX: split body into lines, don't push as single element
    new_lines.extend(new_body.lines());
    new_lines.extend_from_slice(&lines[end..]);

    write_lines(&file, &new_lines, content.ends_with('\n')).unwrap();

    let result = std::fs::read_to_string(&file).unwrap();
    assert_eq!(result, "// before\nfn foo() {\n    new();\n}\n// after\n");
}

/// When body has trailing newline, the extra \n must NOT create a blank line.
#[test]
fn splice_multiline_body_with_trailing_newline_no_blank_line() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.rs");

    let original = "// before\nfn foo() {\n    old();\n}\n// after\n";
    std::fs::write(&file, original).unwrap();

    let content = std::fs::read_to_string(&file).unwrap();
    let lines: Vec<&str> = content.lines().collect();

    // LLM passes body WITH trailing newline (common)
    let new_body = "fn foo() {\n    new();\n}\n";
    let start = 1usize;
    let end = 4usize;

    let mut new_lines = Vec::new();
    new_lines.extend_from_slice(&lines[..start]);
    new_lines.extend(new_body.lines()); // .lines() strips the trailing \n — correct!
    new_lines.extend_from_slice(&lines[end..]);

    write_lines(&file, &new_lines, content.ends_with('\n')).unwrap();

    let result = std::fs::read_to_string(&file).unwrap();
    // Must NOT have blank line between "}" and "// after"
    assert_eq!(result, "// before\nfn foo() {\n    new();\n}\n// after\n");
}

/// Demonstrates the BUG: pushing multi-line body as single element creates extra blank line
/// when body has trailing newline. This test documents the broken behavior.
#[test]
fn splice_push_single_element_creates_blank_line_bug() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.rs");

    let original = "// before\nfn foo() {\n    old();\n}\n// after\n";
    std::fs::write(&file, original).unwrap();

    let content = std::fs::read_to_string(&file).unwrap();
    let lines: Vec<&str> = content.lines().collect();

    let new_body = "fn foo() {\n    new();\n}\n"; // trailing newline
    let start = 1usize;
    let end = 4usize;

    let mut new_lines = Vec::new();
    new_lines.extend_from_slice(&lines[..start]);
    new_lines.push(new_body); // THE BUG: push as single element
    new_lines.extend_from_slice(&lines[end..]);

    write_lines(&file, &new_lines, content.ends_with('\n')).unwrap();

    let result = std::fs::read_to_string(&file).unwrap();
    // BUG: extra blank line between "}" and "// after"
    assert!(
        result.contains("}\n\n// after"),
        "Expected blank line bug, got: {:?}",
        result
    );
}

#[test]
fn apply_text_edits_preserves_trailing_newline() {
    let content = "hello world\nfoo bar\nbaz\n";
    let edits = vec![lsp_types::TextEdit {
        range: lsp_types::Range {
            start: lsp_types::Position {
                line: 1,
                character: 0,
            },
            end: lsp_types::Position {
                line: 1,
                character: 7,
            },
        },
        new_text: "replaced".to_string(),
    }];
    let result = apply_text_edits(content, &edits);
    assert_eq!(result, "hello world\nreplaced\nbaz\n");
}

#[test]
fn apply_text_edits_multiline_replacement() {
    let content = "aaa\nbbb\nccc\n";
    let edits = vec![lsp_types::TextEdit {
        range: lsp_types::Range {
            start: lsp_types::Position {
                line: 1,
                character: 0,
            },
            end: lsp_types::Position {
                line: 1,
                character: 3,
            },
        },
        new_text: "xxx\nyyy".to_string(),
    }];
    let result = apply_text_edits(content, &edits);
    assert_eq!(result, "aaa\nxxx\nyyy\nccc\n");
}

// ── BUG-002: apply_text_edits uses UTF-16 offsets correctly ─────────────

/// LSP character positions are UTF-16 code units.  A line like
/// `// α foo` has `α` (U+03B1) at byte 3, but at UTF-16 offset 3.
/// `foo` starts at byte 6 but UTF-16 offset 5.
/// The old byte-index code would slice at byte 5, landing mid-codepoint
/// and either panicking or producing garbled text.
#[test]
fn apply_text_edits_utf16_offset() {
    // Line 0: "// α: foo"
    //   byte offsets:  0='/', 1='/', 2=' ', 3..5='α'(2 bytes), 5=':', 6=' ', 7='f', 8='o', 9='o'
    //   UTF-16 offsets: 0='/', 1='/', 2=' ', 3='α'(1 unit),    4=':', 5=' ', 6='f', 7='o', 8='o'
    // Replace "foo" (UTF-16 chars 6..9) with "bar"
    let content = "// \u{03B1}: foo\n";
    let edits = vec![lsp_types::TextEdit {
        range: lsp_types::Range {
            start: lsp_types::Position {
                line: 0,
                character: 6,
            },
            end: lsp_types::Position {
                line: 0,
                character: 9,
            },
        },
        new_text: "bar".to_string(),
    }];
    let result = apply_text_edits(content, &edits);
    assert_eq!(result, "// \u{03B1}: bar\n");
}

/// Surrogate pair: emoji (U+1F600) is 4 UTF-8 bytes but 2 UTF-16 code units.
/// Text after the emoji has a higher UTF-16 offset than byte offset.
#[test]
fn apply_text_edits_utf16_surrogate_pair() {
    // Line: "😀 foo"
    //   bytes: 0..3=😀(4 bytes), 4=' ', 5='f', 6='o', 7='o'
    //   UTF-16: 0..1=😀(2 units), 2=' ', 3='f', 4='o', 5='o'
    // Replace "foo" (UTF-16 3..6) with "bar"
    let content = "\u{1F600} foo\n";
    let edits = vec![lsp_types::TextEdit {
        range: lsp_types::Range {
            start: lsp_types::Position {
                line: 0,
                character: 3,
            },
            end: lsp_types::Position {
                line: 0,
                character: 6,
            },
        },
        new_text: "bar".to_string(),
    }];
    let result = apply_text_edits(content, &edits);
    assert_eq!(result, "\u{1F600} bar\n");
}

// ── find_insert_before_line tests ──────────────────────────────────────

#[test]
fn find_insert_before_line_walks_past_doc_comments() {
    // Blank line between code and docs is NOT consumed (stops at blank line)
    let lines = vec![
        "other code",
        "",
        "/// Doc line 1",
        "/// Doc line 2",
        "fn foo() {}",
    ];
    assert_eq!(find_insert_before_line(&lines, 4), 2);
}

#[test]
fn find_insert_before_line_walks_past_attributes() {
    let lines = vec!["other code", "#[test]", "#[ignore]", "fn foo() {}"];
    assert_eq!(find_insert_before_line(&lines, 3), 1);
}

#[test]
fn find_insert_before_line_stops_at_code() {
    let lines = vec!["let x = 1;", "fn foo() {}"];
    assert_eq!(find_insert_before_line(&lines, 1), 1);
}

#[test]
fn find_insert_before_line_walks_past_kdoc_bare_asterisk_line() {
    // A bare `*` continuation line (KDoc/JSDoc blank doc line) must not stop the walk.
    // Reproduces the root cause of BUG-027: kotlin-language-server reports range.start
    // mid-docstring; the heuristic must walk past bare `*` lines to reach `/**`.
    let lines = vec![
        "other code",             // 0
        "",                       // 1 — blank line: stops the walk
        "    /**",                // 2 — doc opener: expected editing start
        "     * Description.",    // 3
        "     *",                 // 4 — bare asterisk (blank doc continuation)
        "     * @param x ...",    // 5
        "     */",                // 6
        "    fun foo(x: Int) {}", // 7 — symbol_start
    ];
    assert_eq!(find_insert_before_line(&lines, 7), 2);
}

#[test]
fn find_insert_before_line_at_start_of_file() {
    let lines = vec!["/// Doc", "fn foo() {}"];
    assert_eq!(find_insert_before_line(&lines, 1), 0);
}

// mutation: always push the blank line for `before`; accept a body that holds one non-attribute line
// next to attributes; treat `after` like `before`.
#[test]
fn a_body_of_attributes_only_is_not_cut_from_the_symbol_it_precedes() {
    for body in [
        vec!["#[cfg(unix)]"],
        vec!["#[cfg(unix)] // a symbolic link needs the unix `symlink` call"],
        vec!["#[test]", "#[ignore]"],
        vec!["@pytest.fixture"],
        vec!["/// Doc line.", "#[inline]"],
    ] {
        assert!(
            !blank_follows_insert("before", &body, Some("fn foo() {}")),
            "{body:?}"
        );
    }
}

#[test]
fn a_body_with_code_or_nothing_still_gets_a_blank_line_before_the_symbol() {
    for body in [
        vec!["fn extra() {}"],
        vec!["#[test]", "fn extra() {}"],
        vec!["// a note"],
        vec![""],
        vec![],
    ] {
        assert!(
            blank_follows_insert("before", &body, Some("fn foo() {}")),
            "{body:?}"
        );
    }
}

// mutation: drop the trailing-blank check, so a body that ends in a blank line gets a second one.
#[test]
fn a_body_that_ends_with_a_blank_line_has_its_separator_already() {
    let body = ["fn extra() {}", ""];
    assert!(!blank_follows_insert("before", &body, Some("fn foo() {}")));
    assert!(!blank_follows_insert("after", &body, Some("fn next() {}")));
    // Without the trailing blank line the rule is unchanged.
    assert!(blank_follows_insert(
        "before",
        &["fn extra() {}"],
        Some("fn foo() {}")
    ));
}

#[test]
fn after_gets_a_blank_line_only_when_the_next_line_holds_text() {
    let body = ["fn extra() {}"];
    assert!(blank_follows_insert("after", &body, Some("fn next() {}")));
    assert!(!blank_follows_insert("after", &body, Some("   ")));
    assert!(!blank_follows_insert("after", &body, None));
    // A closing delimiter ends the container: the new code is its last member.
    for closer in ["}", "    }", ")", "  ]", "};"] {
        assert!(
            !blank_follows_insert("after", &body, Some(closer)),
            "no blank line before {closer:?}"
        );
    }
    // An attribute body keeps the rule of `after`: it is not an `after` case at all.
    assert!(blank_follows_insert(
        "after",
        &["#[cfg(unix)]"],
        Some("fn next() {}")
    ));
}

// mutation: ask for the blank line on `before` too; ignore an opening delimiter; ignore a body that
// already opens with a blank line; ask for one when there is no previous line.
#[test]
fn after_gets_a_blank_line_before_the_new_code_only_when_the_previous_line_holds_text() {
    use crate::symbol::edit::blank_precedes_insert;
    let body = ["fn extra() {}"];
    assert!(blank_precedes_insert("after", &body, Some("    }")));
    assert!(!blank_precedes_insert("after", &body, Some("   ")));
    assert!(!blank_precedes_insert("after", &body, None));
    // An opening delimiter starts the container: the new code is its first member.
    for opener in ["impl Point {", "fn f(", "let v = ["] {
        assert!(
            !blank_precedes_insert("after", &body, Some(opener)),
            "no blank line after {opener:?}"
        );
    }
    // A body that opens with a blank line already has its separator.
    assert!(!blank_precedes_insert(
        "after",
        &["", "fn extra() {}"],
        Some("}")
    ));
    // `before` is the other rule's case.
    assert!(!blank_precedes_insert("before", &body, Some("}")));
}

#[test]
fn editing_start_line_uses_range_start_line_when_present() {
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".to_string(),
        name_path: "foo".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 8,
        end_line: 12,
        start_col: 0,
        children: vec![],
        range_start_line: Some(5),
        detail: None,
    };
    let lines = vec![
        "other code",
        "",
        "/// doc1",
        "/// doc2",
        "#[test]",
        "#[ignore]", // line 5 — range_start_line
        "// between",
        "// gap",
        "fn foo() {", // line 8 — start_line (selectionRange)
        "    body",
        "}",
    ];
    // Should use range_start_line (5), NOT heuristic or start_line
    assert_eq!(editing_start_line(&sym, &lines), 5);
}

#[test]
fn editing_start_line_falls_back_to_heuristic_when_none() {
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".to_string(),
        name_path: "foo".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 3,
        end_line: 5,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let lines = vec![
        "other code",
        "#[test]",
        "#[ignore]",
        "fn foo() {", // line 3
        "    body",
        "}",
    ];
    // No range_start_line → heuristic walks back past #[test] #[ignore]
    assert_eq!(editing_start_line(&sym, &lines), 1);
}

#[test]
fn editing_start_line_walks_back_to_block_comment_opener_when_lsp_range_is_mid_comment() {
    // Reproduces BUG-027: kotlin-language-server sets range.start at the first @param
    // line inside a KDoc block, not at the `/**` opener. If editing_start_line trusts
    // this blindly, replace_symbol leaves `/**\n * preamble\n *\n` behind — an unclosed
    // block comment that cascades into Kotlin "Unresolved reference" compile errors.
    let sym = crate::symbol_model::SymbolInfo {
        name: "createSolver".to_string(),
        name_path: "Stage1SolverConfigFactory/createSolver".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("Stage1SolverConfigFactory.kt"),
        start_line: 6, // "fun createSolver("
        end_line: 9,
        start_col: 4,
        children: vec![],
        range_start_line: Some(3), // Kotlin LSP lands here: "* @param lessonCount"
        detail: None,
    };
    let lines = vec![
        "    /**",                                 // 0 ← correct editing start
        "     * Create a configured solver.",      // 1
        "     *",                                  // 2 — bare asterisk
        "     * @param lessonCount Number of ...", // 3 ← range_start_line (Kotlin LSP bug)
        "     * @param moveThreadCount Threads",   // 4
        "     */",                                 // 5
        "    fun createSolver(",                   // 6 ← start_line
        "        lessonCount: Int,",               // 7
        "        moveThreadCount: Int = 4,",       // 8
        "    ): Solver<Stage1Solution> { }",       // 9
    ];
    // Must return 0 (the `/**` opener), not 3 (the Kotlin LSP's wrong range.start)
    assert_eq!(editing_start_line(&sym, &lines), 0);
}

#[test]
fn editing_start_line_does_not_walk_back_from_attribute_even_if_lsp_range_set() {
    // Regression: attributes (#[attr]) must NOT trigger the block-comment walk-back.
    // range_start_line = Some(5) pointing to `#[ignore]` must be used as-is.
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".to_string(),
        name_path: "foo".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 8,
        end_line: 12,
        start_col: 0,
        children: vec![],
        range_start_line: Some(5), // `#[ignore]` — NOT inside a block comment
        detail: None,
    };
    let lines = vec![
        "other code", // 0
        "",           // 1
        "/// doc1",   // 2
        "/// doc2",   // 3
        "#[test]",    // 4
        "#[ignore]",  // 5 ← range_start_line — correctly at attribute start
        "// between", // 6
        "// gap",     // 7
        "fn foo() {", // 8 ← start_line
        "    body",   // 9
        "}",          // 10
    ];
    // Must return 5 unchanged — not walk back further into the doc comments
    assert_eq!(editing_start_line(&sym, &lines), 5);
}
/// BUG-031 reproduction: rust-analyzer sets range_start_line to the `pub fn`
/// line, skipping `///` doc comments above. editing_start_line must detect
/// this and walk back to include the doc comments — otherwise replace_symbol
/// leaves the old doc comments orphaned and duplicates them.
#[test]
fn editing_start_line_walks_back_past_doc_comments_when_range_misses_them() {
    let sym = crate::symbol_model::SymbolInfo {
        name: "is_source_path".to_string(),
        name_path: "is_source_path".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 5, // `pub fn is_source_path(...)` — selectionRange
        end_line: 9,
        start_col: 0,
        children: vec![],
        range_start_line: Some(5), // LSP range.start = fn line, missed doc comments
        detail: None,
    };
    let lines = vec![
        "use regex::Regex;",                                          // 0
        "",                                                           // 1
        "/// Returns true if the path refers to a source code file.", // 2
        "/// Used to gate `edit_file` multi-line source edits.",      // 3
        "#[inline]",                                                  // 4
        "pub fn is_source_path(path: &str) -> bool {",                // 5 ← range_start_line
        "    Regex::new(SOURCE_EXTENSIONS)",                          // 6
        "        .map(|re| re.is_match(path))",                       // 7
        "        .unwrap_or(false)",                                  // 8
        "}",                                                          // 9
    ];
    // Must return 2 (first `///` doc comment), not 5 (range_start_line)
    assert_eq!(editing_start_line(&sym, &lines), 2);
}

/// BUG-031 variant: range_start_line correctly includes doc comments (points
/// to first `///` line). editing_start_line should trust it and NOT walk back
/// further past a blank line into unrelated code.
#[test]
fn editing_start_line_trusts_range_when_it_already_covers_docs() {
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".to_string(),
        name_path: "foo".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 5,
        end_line: 7,
        start_col: 0,
        children: vec![],
        range_start_line: Some(3), // Points to first `///` — correct!
        detail: None,
    };
    let lines = vec![
        "fn unrelated() {}", // 0
        "// random comment", // 1
        "",                  // 2 — blank line separates
        "/// Doc for foo",   // 3 ← range_start_line (correct)
        "#[test]",           // 4
        "fn foo() {",        // 5
        "    body",          // 6
        "}",                 // 7
    ];
    // Should stay at 3, not walk back past blank line to 1
    assert_eq!(editing_start_line(&sym, &lines), 3);
}

/// BUG-037 regression: rust-analyzer starts `impl Trait for Type` range at
/// the `impl` keyword, excluding the outer `#[async_trait]` attribute.
/// `editing_start_line` must return the `impl` line unchanged — walking back
/// to include the attribute in the editing range would silently drop it, since
/// the LLM's `new_body` starts at `impl` (matching what `symbols` shows).
#[test]
fn editing_start_line_does_not_walk_back_to_outer_attribute_on_impl_block() {
    let sym = crate::symbol_model::SymbolInfo {
        name: "impl SomeTrait for SomeType".to_string(),
        name_path: "impl SomeTrait for SomeType".to_string(),
        kind: crate::symbol_model::SymbolKind::Object,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 2,
        end_line: 6,
        start_col: 0,
        children: vec![],
        range_start_line: Some(2), // rust-analyzer starts at `impl`, not `#[async_trait]`
        detail: None,
    };
    let lines = vec![
        "}",                             // 0 ← end of a previous impl block
        "#[async_trait::async_trait]",   // 1 ← attribute NOT in LSP range
        "impl SomeTrait for SomeType {", // 2 ← range_start_line
        "    async fn foo(&self) {",     // 3
        "    }",                         // 4
        "}",                             // 5
    ];
    // Must return 2 (the `impl` line) — not 1 (the attribute).
    // Walking back to 1 would include `#[async_trait]` in the deletion range
    // while the LLM's new_body starts at `impl`, silently dropping the attribute.
    assert_eq!(editing_start_line(&sym, &lines), 2);
}

/// BUG-037 corollary: when doc comments ARE present above the attribute+impl,
/// walk-back is still triggered (BUG-031 behaviour) because the LLM is expected
/// to include docs in new_body.
#[test]
fn editing_start_line_walks_back_when_docs_exist_above_attribute_on_impl() {
    let sym = crate::symbol_model::SymbolInfo {
        name: "impl SomeTrait for SomeType".to_string(),
        name_path: "impl SomeTrait for SomeType".to_string(),
        kind: crate::symbol_model::SymbolKind::Object,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 3,
        end_line: 6,
        start_col: 0,
        children: vec![],
        range_start_line: Some(3), // range starts at `impl`
        detail: None,
    };
    let lines = vec![
        "}",                             // 0 ← end of a previous block
        "/// Implements SomeTrait.",     // 1 ← doc comment above the attribute
        "#[async_trait::async_trait]",   // 2
        "impl SomeTrait for SomeType {", // 3 ← range_start_line
        "    async fn foo(&self) {}",    // 4
        "}",                             // 5
    ];
    // Doc comment at line 1 triggers walk-back — returns 1.
    assert_eq!(editing_start_line(&sym, &lines), 1);
}

/// BUG-029 reproduction: editing_end_line uses AST to cap LSP end_line.
/// For async nested functions inside `mod tests`, AST may return a different
/// end_line, causing insert_code "after" to misplace code.
#[test]
fn editing_end_line_nested_fn_returns_closing_brace_line() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.rs");
    // Reproduce the actual BUG-029 scenario: async fn inside mod tests
    let source = "\
use serde_json::json;

pub async fn write_message(writer: &mut Vec<u8>, msg: &str) -> Result<(), std::io::Error> {
writer.extend_from_slice(msg.as_bytes());
Ok(())
}

#[cfg(test)]
mod tests {
use super::*;

#[tokio::test]
async fn write_produces_valid_framing() {
    let msg = json!({\"test\": true});
    let mut buf = Vec::new();
    write_message(&mut buf, &msg.to_string()).await.unwrap();
    assert!(!buf.is_empty());
}

#[tokio::test]
async fn another_test() {
    let x = 42;
    assert_eq!(x, 42);
}
}
";
    std::fs::write(&file, source).unwrap();

    // Simulate what LSP returns for `write_produces_valid_framing`
    let sym = crate::symbol_model::SymbolInfo {
        name: "write_produces_valid_framing".to_string(),
        name_path: "tests/write_produces_valid_framing".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: file.clone(),
        start_line: 12, // `async fn write_produces_valid_framing` (0-indexed)
        end_line: 17,   // closing `}` of write_produces_valid_framing
        start_col: 4,
        children: vec![],
        range_start_line: Some(11), // `#[tokio::test]`
        detail: None,
    };

    let end = editing_end_line(&sym);
    // Must return 17 (the `}` line), NOT something smaller
    assert_eq!(
        end, 17,
        "editing_end_line should return closing brace line (17), got {end}"
    );

    // Verify the insertion point is correct
    let lines: Vec<&str> = source.lines().collect();
    let insert_at = (end as usize + 1).min(lines.len());
    assert!(
        insert_at <= lines.len(),
        "insert point should be within file bounds"
    );
    // Line after closing brace should be empty or start of next function
    if insert_at < lines.len() {
        let next_line = lines[insert_at].trim();
        assert!(
            next_line.is_empty()
                || next_line.starts_with('#')
                || next_line.starts_with("async")
                || next_line.starts_with("fn"),
            "line after insert should be blank or next function start, got: '{next_line}'"
        );
    }
}
/// BUG-029 scenario: LSP reports end_line inside the function body (at last
/// statement, not closing `}`). AST should correct this upward.
#[test]
fn editing_end_line_corrects_lsp_short_end_line_via_ast() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.rs");
    let source = "\
fn foo() {
let x = 1;
let y = 2;
println!(\"{}\", x + y);
}
";
    std::fs::write(&file, source).unwrap();

    // Simulate LSP returning end_line at the last statement (line 3) instead of `}` (line 4)
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".to_string(),
        name_path: "foo".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 3, // WRONG — points to last statement, not `}`
        start_col: 0,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };

    let end = editing_end_line(&sym);
    // AST should find end_line=4 (the `}`) which is > 3, so it won't cap.
    // Current code only caps when ast_end < sym.end_line.
    // This means a short LSP end_line is NOT corrected upward — this IS the bug.
    // We need editing_end_line to also correct UPWARD when AST shows more.
    assert_eq!(
        end, 4,
        "editing_end_line should correct short LSP end to AST end (4), got {end}"
    );
}

/// Regression (2026-07-19-edit-code-insert-after-lands-mid-statement): AST end-line
/// resolution must reach the function's REAL closing brace even when the last
/// statement is a multi-line macro call, not stop at the macro invocation's own
/// last line (which is what the truncated LSP range reports here).
#[test]
fn editing_end_line_strict_multiline_macro_last_statement() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.rs");
    let source = "\
#[cfg(test)]
mod tests {
    #[test]
    fn target_test() {
        let now = 1i64;
        assert_eq!(
            now,
            1i64
        );
    }
}
";
    std::fs::write(&file, source).unwrap();

    // LSP truncates to the assert_eq! call's own last line (`        );`, line 8),
    // one short of the real closing brace (`    }`, line 9).
    let sym = crate::symbol_model::SymbolInfo {
        name: "target_test".to_string(),
        name_path: "tests/target_test".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: file.clone(),
        start_line: 3,
        end_line: 8, // WRONG — points to `);`, not closing `}` (line 9)
        start_col: 4,
        children: vec![],
        range_start_line: Some(3),
        detail: None,
    };

    let end = editing_end_line_strict(&sym).expect("AST must pinpoint target_test's end line");
    assert_eq!(
        end, 9,
        "editing_end_line_strict must resolve to the real closing brace (line 9), got {end}"
    );
}

/// BUG-051 regression: when the file has syntax errors (common mid-session),
/// `editing_end_line` must still use AST rather than falling back to LSP's
/// `end_line` — which often points to the last *statement*, not the closing `}`.
/// Insertion anchored on LSP's short end_line splits multi-line expressions.
#[test]
fn editing_end_line_with_syntax_errors_uses_ast_not_lsp_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.rs");
    // File has a syntax error (incomplete macro in `broken`) but `target` is valid.
    // LSP reports target's end_line=3 (last statement), real `}` is at line 5 (0-indexed).
    let source = "\
fn target() {\n\
let x = 1;\n\
let y = 2;\n\
println!(\"{}\", x + y);\n\
let z = x + y;\n\
}\n\
\n\
fn broken() {\n\
    vec![1, 2,\n\
";
    std::fs::write(&file, source).unwrap();

    let sym = crate::symbol_model::SymbolInfo {
        name: "target".to_string(),
        name_path: "target".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 3, // LSP short-reports: last statement, not `}`
        start_col: 0,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };

    let end = editing_end_line(&sym);
    // AST (tree-sitter) correctly identifies `}` at line 5 (0-indexed) even
    // though `broken` has a syntax error. Must NOT return lsp end_line=3.
    assert_eq!(
        end, 5,
        "editing_end_line must return AST's closing brace line (5), not LSP short-report (3), got {end}"
    );
}

/// BUG-029 + syntax errors: when the file has syntax errors AND LSP over-extends
/// by one line (e.g. rust-analyzer reporting the first line of the next function),
/// `editing_end_line` must still trust AST — not `max(ast, lsp)`, which would
/// return the inflated LSP value and insert after the next symbol's opening line.
#[test]
fn editing_end_line_syntax_errors_do_not_regress_lsp_overextend() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.rs");
    // `target` closes at line 3 (`}`). `broken` has a syntax error.
    // LSP over-reports target's end_line=4 (the `fn broken` line).
    let source = "\
fn target() {\n\
let x = 1;\n\
}\n\
fn broken() {\n\
    vec![1, 2,\n\
";
    std::fs::write(&file, source).unwrap();

    let sym = crate::symbol_model::SymbolInfo {
        name: "target".to_string(),
        name_path: "target".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 4, // LSP over-reports: includes `fn broken()` line
        start_col: 0,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };

    let end = editing_end_line(&sym);
    // AST should return 2 (`}` of target, 0-indexed). We must NOT take
    // max(2, 4)=4, which would anchor insertion inside `broken`.
    assert_eq!(
        end, 2,
        "editing_end_line must trust AST (2) not max with over-extended LSP (4), got {end}"
    );
}

/// BUG-051 residual coverage: `editing_end_line_strict` must return `None`
/// when AST cannot pinpoint the symbol's end line. Callers (notably
/// `do_insert` "after") use this to refuse the operation rather than fall
/// back to LSP's possibly-wrong end_line and silently splice new code
/// mid-function.
#[test]
fn editing_end_line_strict_returns_none_when_ast_cannot_find_symbol() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.rs");
    std::fs::write(&file, "fn other_fn() {\n    do_thing();\n}\n").unwrap();

    // Pretend LSP reported a symbol that the AST cannot find — the dangerous
    // pre-fix path returned `sym.end_line` (LSP's bogus value) silently.
    let sym = crate::symbol_model::SymbolInfo {
        name: "ghost_fn".to_string(),
        name_path: "ghost_fn".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 1,
        start_col: 0,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };

    let result = editing_end_line_strict(&sym);
    assert!(
        result.is_none(),
        "strict variant must refuse when AST cannot find the symbol, got {result:?}"
    );
}

/// Measures WHY `insert position="after"` refuses a method inside an `impl` that
/// is nested in a function body — the shape that made `edit_code` and `edit_file`
/// deadlock while adding a method to a local test fake.
///
/// The refusal itself is correct (BUG-051: falling back to a short LSP end splices
/// mid-body). What was wrong is the diagnosis it reported: *"AST parse failed"*
/// with the hint *"the file likely has syntax errors"*. Both assertions below show
/// that is false — the file parses cleanly, and the LSP resolves the symbol fine.
/// The real cause is that tree-sitter's extractor does not surface methods of an
/// impl nested inside a function body, so there is nothing for the AST end-line
/// resolver to match.
///
/// If a future extractor change starts exposing them, this test fails — and that
/// is the signal to revisit the refusal, because the end would then be knowable.
/// docs/issues/archive/2026-08-11-edit-code-no-disambiguator-for-duplicate-name-path.md
#[test]
fn ast_does_not_expose_methods_of_an_impl_nested_in_a_function() {
    let source = "\
trait Seam {
    fn one(&self) -> u8;
}

fn outer() {
    struct Fake;
    impl Seam for Fake {
        fn one(&self) -> u8 {
            1
        }
    }
}
";
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("nested.rs");
    std::fs::write(&file, source).unwrap();

    // 1. The file is syntactically perfect — so "the file likely has syntax
    //    errors" was never a true explanation.
    assert!(
        !crate::ast::has_syntax_errors(source, "rust"),
        "fixture must parse cleanly, or it would not isolate the real cause"
    );

    // 2. The AST does surface the top-level items...
    let ast = crate::ast::extract_symbols(&file).expect("extraction must succeed");
    let paths = crate::symbol::edit::collect_all_name_paths(&ast);
    assert!(
        paths.iter().any(|p| p == "outer"),
        "the enclosing fn must be in the AST; got {paths:?}"
    );

    // 3. ...but NOT the method of the impl nested inside `outer`. This is the
    //    whole reason the strict end-line resolver returns None here.
    assert!(
        !paths
            .iter()
            .any(|p| p.contains("impl") && p.ends_with("/one")),
        "if the AST now exposes the nested impl's method, revisit the insert \
         refusal — the end is knowable; got {paths:?}"
    );
}

/// Happy path: a clean file with a real symbol — strict and lenient agree.
#[test]
fn editing_end_line_strict_returns_some_when_ast_finds_symbol() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("test.rs");
    std::fs::write(&file, "fn target() {\n    let x = 1;\n    let y = 2;\n}\n").unwrap();

    let sym = crate::symbol_model::SymbolInfo {
        name: "target".to_string(),
        name_path: "target".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 3,
        start_col: 0,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };

    assert_eq!(
        editing_end_line_strict(&sym),
        Some(3),
        "strict variant must return AST-confirmed end line on a clean file"
    );
}

// ── clamp_range_to_parent: T1 unit tests ─────────────────────────────
// These are pure-logic tests (no LSP, no filesystem) that pin down the
// symmetric parent clamp added for BUG-030/034/037/044.

#[test]
fn clamp_range_to_parent_caps_end_at_parent_closer() {
    // Child range overshoots into parent's closer (or beyond).
    // parent body occupies lines 1..20 (exclusive end = 20, the `}` line).
    let (s, e) = clamp_range_to_parent(5, 26, 1, 20);
    assert_eq!((s, e), (5, 20), "end must be capped at parent closer line");
}

#[test]
fn clamp_range_to_parent_lifts_start_to_parent_body_start() {
    // Child range starts above parent body (e.g. stale LSP points at parent's
    // attribute line).
    let (s, e) = clamp_range_to_parent(0, 10, 1, 20);
    assert_eq!((s, e), (1, 10), "start must be lifted to parent body start");
}

#[test]
fn clamp_range_to_parent_passthrough_when_within_bounds() {
    let (s, e) = clamp_range_to_parent(5, 10, 1, 20);
    assert_eq!((s, e), (5, 10), "well-formed ranges must pass through");
}

#[test]
fn clamp_range_to_parent_preserves_start_le_end_invariant_on_collapse() {
    // Pathological input: start > parent body end. Clamp must not produce
    // end < start (would panic on `lines[start..end]`).
    let (s, e) = clamp_range_to_parent(25, 30, 1, 20);
    assert!(s <= e, "start must remain <= end after clamp, got {s}..{e}");
}

#[test]
fn clamp_range_to_parent_exact_fit_is_identity() {
    // Child exactly fills parent body.
    let (s, e) = clamp_range_to_parent(1, 20, 1, 20);
    assert_eq!((s, e), (1, 20));
}

#[test]
fn clamp_range_to_parent_simulates_bug_044_impl_method_overshoot() {
    // BUG-044 repro at the pure-logic layer:
    //   impl LeafOp {        // line 0
    //       fn parse(...)    // lines 1–9
    //       fn sql(...)      // lines 10–18
    //   }                    // line 19 (parent closer)
    //
    // Suppose LSP reports `parse` with range end_line = 18 (overshooting
    // into `sql`). Without the clamp the replacement eats `sql`. With the
    // clamp we stop at the method's own `}` — but that requires an AST
    // correction too. The clamp's role here is to make sure we never
    // *exceed* the parent closer even if AST also misfires.
    //
    // Simulating the worst case: end overshoots past the parent closer.
    let parent_body_start = 1;
    let parent_body_end_exclusive = 19; // `}` of impl LeafOp
    let (s, e) = clamp_range_to_parent(1, 22, parent_body_start, parent_body_end_exclusive);
    assert_eq!(
        e, 19,
        "must not extend past parent closer even under extreme overshoot"
    );
    assert_eq!(s, 1);
}

/// BUG-030 reproduction: replace_symbol on `mod tests` eats the preceding
/// function. editing_start_line with range_start_line pointing to `#[cfg(test)]`
/// should NOT walk back past the blank line into `write_message`'s closing `}`.
#[test]
fn editing_start_line_mod_tests_does_not_eat_preceding_function() {
    let sym = crate::symbol_model::SymbolInfo {
        name: "tests".to_string(),
        name_path: "tests".to_string(),
        kind: crate::symbol_model::SymbolKind::Module,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 7, // `mod tests {`
        end_line: 15,
        start_col: 0,
        children: vec![],
        range_start_line: Some(6), // `#[cfg(test)]`
        detail: None,
    };
    let lines = vec![
        "pub async fn write_message() -> Result<()> {", // 0
        "    let body = serde_json::to_string(msg)?;",  // 1
        "    let header = format!(\"Content-Length: {}\\r\\n\\r\\n\", body.len());", // 2
        "    writer.write_all(header.as_bytes()).await?;", // 3
        "}",                                            // 4
        "",                                             // 5 — blank line
        "#[cfg(test)]",                                 // 6 ← range_start_line
        "mod tests {",                                  // 7 ← start_line
        "    use super::*;",                            // 8
        "    #[test]",                                  // 9
        "    fn test_foo() {}",                         // 10
        "}",                                            // 11
    ];
    // Must return 6 (#[cfg(test)]), NOT walk back past blank line to 4 or earlier
    let result = editing_start_line(&sym, &lines);
    assert_eq!(
        result, 6,
        "editing_start_line should stop at #[cfg(test)] (6), got {result}"
    );
}
/// BUG-030 variant: range_start_line is None (workspace/symbol or tree-sitter).
/// find_insert_before_line must stop at the blank line and not consume
/// the preceding function's closing `}`.
#[test]
fn editing_start_line_mod_tests_no_range_stops_at_blank_line() {
    let sym = crate::symbol_model::SymbolInfo {
        name: "tests".to_string(),
        name_path: "tests".to_string(),
        kind: crate::symbol_model::SymbolKind::Module,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 5, // `mod tests {` (0-indexed)
        end_line: 8,
        start_col: 0,
        children: vec![],
        range_start_line: None, // No range info
        detail: None,
    };
    let lines = vec![
        "pub async fn write_message() -> Result<()> {", // 0
        "    let body = \"hello\";",                    // 1
        "}",                                            // 2
        "",                                             // 3 — blank line
        "#[cfg(test)]",                                 // 4
        "mod tests {",                                  // 5 ← start_line
        "    #[test]",                                  // 6
        "    fn test_foo() {}",                         // 7
        "}",                                            // 8
    ];
    // Heuristic walks back from line 5 past #[cfg(test)] to line 4,
    // stops at blank line 3. Must return 4, NOT 2 or earlier.
    let result = editing_start_line(&sym, &lines);
    assert_eq!(result, 4, "should stop at #[cfg(test)] (4), got {result}");
}

/// BUG-030 variant: NO blank line between preceding function and #[cfg(test)].
/// This is the dangerous case — find_insert_before_line might walk into the
/// preceding function's closing `}`.
#[test]
fn editing_start_line_mod_tests_no_blank_line_between_functions() {
    let sym = crate::symbol_model::SymbolInfo {
        name: "tests".to_string(),
        name_path: "tests".to_string(),
        kind: crate::symbol_model::SymbolKind::Module,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 4, // `mod tests {`
        end_line: 8,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let lines = vec![
        "pub fn write_message() -> Result<()> {", // 0
        "    let body = \"hello\";",              // 1
        "}",                                      // 2
        "#[cfg(test)]",                           // 3 — NO blank line before this
        "mod tests {",                            // 4 ← start_line
        "    #[test]",                            // 5
        "    fn test_foo() {}",                   // 6
        "}",                                      // 7
    ];
    // Walk back from 4 past #[cfg(test)] to 3. Line 2 is `}` — code, must stop.
    let result = editing_start_line(&sym, &lines);
    assert_eq!(
        result, 3,
        "should stop at #[cfg(test)] (3), not eat into write_message; got {result}"
    );
}
/// BUG-032: validate_symbol_position detects stale LSP positions.
/// After removing lines from a file, LSP may return positions from the
/// pre-removal state. The validation catches this mismatch.
#[test]
fn validate_symbol_position_detects_stale_positions() {
    // Original file: enum SourceFilter at lines 0-4, impl SourceFilter at lines 6-11
    let original_lines = vec![
        "pub enum SourceFilter {",                                   // 0
        "    All,",                                                  // 1
        "    SourceOnly,",                                           // 2
        "    NonSourceOnly,",                                        // 3
        "}",                                                         // 4
        "",                                                          // 5
        "impl SourceFilter {",                                       // 6
        "    pub fn as_sql_filter(&self) -> Option<&'static str> {", // 7
        "        None",                                              // 8
        "    }",                                                     // 9
        "}",                                                         // 10
        "",                                                          // 11
        "pub fn project_db_path() {}",                               // 12
    ];

    // Symbol for impl SourceFilter — correct in original file
    let sym_impl = crate::symbol_model::SymbolInfo {
        name: "SourceFilter".to_string(),
        name_path: "impl SourceFilter".to_string(),
        kind: crate::symbol_model::SymbolKind::Struct,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 6, // `impl SourceFilter {` in ORIGINAL file
        end_line: 10,
        start_col: 0,
        children: vec![],
        range_start_line: Some(6),
        detail: None,
    };

    // Validates fine against original file
    assert!(
        validate_symbol_position(&sym_impl, &original_lines).is_ok(),
        "should be valid against original file"
    );

    // Now simulate removing enum (lines 0-5): file shifts up by 6 lines
    let after_removal = vec![
        "impl SourceFilter {",                                       // 0 (was 6)
        "    pub fn as_sql_filter(&self) -> Option<&'static str> {", // 1
        "        None",                                              // 2
        "    }",                                                     // 3
        "}",                                                         // 4
        "",                                                          // 5
        "pub fn project_db_path() {}",                               // 6 (was 12)
    ];

    // LSP still reports start_line=6 (stale) — but line 6 is now project_db_path
    let result = validate_symbol_position(&sym_impl, &after_removal);
    assert!(
        result.is_err(),
        "should detect stale position: 'SourceFilter' not at line 6 in modified file"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("stale"),
        "error should mention stale; got: {msg}"
    );
}
/// BUG-036: validate_symbol_position catches stale start_line inside preceding function.
/// insert_code before: mod tests can land inside the preceding function when the LSP
/// returns a start_line that points inside that function's body (stale after a large
/// insertion above). The old check (name anywhere in [range_start..end_line]) missed
/// this because the name still appeared at the true declaration line later in the window.
/// The tighter [start_line..start_line+3] window catches it.
#[test]
fn validate_symbol_position_catches_start_line_inside_preceding_function() {
    let lines = vec![
        "pub fn read(&self) -> Result<Summary> {", // 0
        "    let data = self.load()?;",            // 1
        "    Ok(Summary { data })",                // 2
        "}",                                       // 3
        "",                                        // 4
        "#[cfg(test)]",                            // 5
        "mod tests {",                             // 6
        "    use super::*;",                       // 7
        "    #[test]",                             // 8
        "    fn test_read() {}",                   // 9
        "}",                                       // 10
    ];

    // Correct position: start_line=6, range_start_line=5
    let sym_correct = crate::symbol_model::SymbolInfo {
        name: "tests".to_string(),
        name_path: "tests".to_string(),
        kind: crate::symbol_model::SymbolKind::Module,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 6,
        end_line: 10,
        start_col: 0,
        children: vec![],
        range_start_line: Some(5),
        detail: None,
    };
    assert!(
        validate_symbol_position(&sym_correct, &lines).is_ok(),
        "correct position should validate"
    );

    // Stale position: start_line=2 (inside preceding function body).
    // Old check: "tests" appears at line 6 which is within [min(5,2)..11] → passes WRONGLY.
    // New check: [2..5] does not contain "tests" → correctly detected as stale.
    let sym_stale = crate::symbol_model::SymbolInfo {
        name: "tests".to_string(),
        name_path: "tests".to_string(),
        kind: crate::symbol_model::SymbolKind::Module,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 2, // stale — points inside `read` method body
        end_line: 10,
        start_col: 0,
        children: vec![],
        range_start_line: Some(2),
        detail: None,
    };
    let result = validate_symbol_position(&sym_stale, &lines);
    assert!(
        result.is_err(),
        "stale start_line inside preceding function should be detected"
    );
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("stale"),
        "error should mention stale; got: {msg}"
    );
}
/// Lead-in case: LSP returns start_line at a closing `})` of preceding macro,
/// real symbol is 3 lines below. Must accept (matches existing
/// `replace_symbol_trusts_lsp_start_with_paren_close` expectation).
#[test]
fn validate_symbol_position_accepts_lead_in_paren_close() {
    let lines = vec![
        "        })",          // 0 — start_line (lead-in: closing paren of preceding macro)
        "    }",               // 1 — closing brace of preceding method
        "",                    // 2 — blank line
        "    fn target() {",   // 3 — actual declaration
        "        old_body();", // 4
        "    }",               // 5
    ];
    let sym = crate::symbol_model::SymbolInfo {
        name: "target".to_string(),
        name_path: "target".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 0,
        end_line: 5,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    assert!(
        validate_symbol_position(&sym, &lines).is_ok(),
        "lead-in `}})` at start_line should be accepted"
    );
}

/// Lead-in case: start_line on a blank line, name a few lines below.
#[test]
fn validate_symbol_position_accepts_lead_in_blank_line() {
    let lines = vec![
        "",              // 0 — start_line (blank)
        "fn target() {", // 1
        "    body();",   // 2
        "}",             // 3
    ];
    let sym = crate::symbol_model::SymbolInfo {
        name: "target".to_string(),
        name_path: "target".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 0,
        end_line: 3,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    assert!(validate_symbol_position(&sym, &lines).is_ok());
}

/// Lead-in case: start_line on a `#[cfg(test)]` attribute, name below.
#[test]
fn validate_symbol_position_accepts_lead_in_rust_attribute() {
    let lines = vec![
        "#[cfg(test)]", // 0 — start_line (attribute)
        "mod tests {",  // 1
        "}",            // 2
    ];
    let sym = crate::symbol_model::SymbolInfo {
        name: "tests".to_string(),
        name_path: "tests".to_string(),
        kind: crate::symbol_model::SymbolKind::Module,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 0,
        end_line: 2,
        start_col: 0,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };
    assert!(validate_symbol_position(&sym, &lines).is_ok());
}

/// Lead-in case: start_line on a Python `@decorator`, name on def line below.
#[test]
fn validate_symbol_position_accepts_lead_in_python_decorator() {
    let lines = vec![
        "@decorator",     // 0 — start_line (decorator)
        "def my_func():", // 1
        "    pass",       // 2
    ];
    let sym = crate::symbol_model::SymbolInfo {
        name: "my_func".to_string(),
        name_path: "my_func".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.py"),
        start_line: 0,
        end_line: 2,
        start_col: 0,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };
    assert!(validate_symbol_position(&sym, &lines).is_ok());
}

/// Lead-in case: KDoc continuation line (Kotlin LSP BUG-027 quirk where
/// range.start lands on a `* @param` line inside a `/** */` block).
/// `start_line` could land on a `*` continuation line — name on the actual
/// `fun` declaration a few lines below.
#[test]
fn validate_symbol_position_accepts_lead_in_kdoc_continuation() {
    let lines = vec![
        "/**",                   // 0
        " * @param x the param", // 1 — start_line (KDoc continuation)
        " */",                   // 2
        "fun target() {}",       // 3
    ];
    let sym = crate::symbol_model::SymbolInfo {
        name: "target".to_string(),
        name_path: "target".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.kt"),
        start_line: 1,
        end_line: 3,
        start_col: 0,
        children: vec![],
        range_start_line: Some(1),
        detail: None,
    };
    assert!(validate_symbol_position(&sym, &lines).is_ok());
}

/// BUG-036 variant: lead-in claim but name not within window — still stale.
/// start_line on a blank line, but the actual symbol is 10+ lines below
/// (way beyond the lead-in window).
#[test]
fn validate_symbol_position_catches_lead_in_with_distant_name() {
    let lines = vec![
        "",                     // 0 — start_line (lead-in)
        "fn unrelated_one() {", // 1
        "    do_thing();",      // 2
        "}",                    // 3
        "",                     // 4
        "fn unrelated_two() {", // 5
        "    do_other();",      // 6
        "}",                    // 7
        "",                     // 8
        "fn target() {}",       // 9 — too far for the 6-line window
    ];
    let sym = crate::symbol_model::SymbolInfo {
        name: "target".to_string(),
        name_path: "target".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 0,
        end_line: 9,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let result = validate_symbol_position(&sym, &lines);
    assert!(
        result.is_err(),
        "name 9 lines below lead-in should be detected as stale"
    );
    assert!(result.unwrap_err().to_string().contains("stale"));
}

/// Multi-line Rust signature: name on start_line, args wrapped below.
#[test]
fn validate_symbol_position_accepts_multiline_signature() {
    let lines = vec![
        "pub fn long_name(", // 0 — start_line, name here
        "    arg1: T,",      // 1
        "    arg2: U,",      // 2
        ") -> R {",          // 3
        "    body()",        // 4
        "}",                 // 5
    ];
    let sym = crate::symbol_model::SymbolInfo {
        name: "long_name".to_string(),
        name_path: "long_name".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 0,
        end_line: 5,
        start_col: 0,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };
    assert!(validate_symbol_position(&sym, &lines).is_ok());
}

/// `is_lead_in_line` unit cases — boundary behaviour.
#[test]
fn is_lead_in_line_classification() {
    // True (lead-in)
    assert!(is_lead_in_line(""));
    assert!(is_lead_in_line("    "));
    assert!(is_lead_in_line("}"));
    assert!(is_lead_in_line("    }"));
    assert!(is_lead_in_line("})"));
    assert!(is_lead_in_line("        })"));
    assert!(is_lead_in_line("});"));
    assert!(is_lead_in_line("})?;"));
    assert!(is_lead_in_line("},"));
    assert!(is_lead_in_line("// a comment"));
    assert!(is_lead_in_line("/// doc comment"));
    assert!(is_lead_in_line("/* block */"));
    assert!(is_lead_in_line(" * KDoc continuation"));
    assert!(is_lead_in_line("*/"));
    assert!(is_lead_in_line("@decorator"));
    assert!(is_lead_in_line("@Override"));
    assert!(is_lead_in_line("#[cfg(test)]"));
    assert!(is_lead_in_line("#![allow(unused)]"));

    // False (real code)
    assert!(!is_lead_in_line("fn foo() {"));
    assert!(!is_lead_in_line("    let x = 1;"));
    assert!(!is_lead_in_line("class Foo {"));
    assert!(!is_lead_in_line("def bar():"));
    assert!(!is_lead_in_line("    return value"));
    assert!(!is_lead_in_line("pub mod tests;"));
}

/// validate_symbol_position accepts valid positions within ±2 line window.
#[test]
fn validate_symbol_position_accepts_valid_position() {
    let lines = vec!["/// doc comment", "pub fn my_function() {", "    body", "}"];
    let sym = crate::symbol_model::SymbolInfo {
        name: "my_function".to_string(),
        name_path: "my_function".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 1,
        end_line: 3,
        start_col: 0,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };
    assert!(validate_symbol_position(&sym, &lines).is_ok());
}

#[test]
fn editing_start_line_discards_walkback_when_no_block_comment_opener() {
    // Validate the safety net: if range_start_line points to a `*`-prefixed line
    // that is NOT inside a /** */ block (e.g. a Rust dereference or raw pointer),
    // the walk-back should be discarded and the original range_start_line returned.
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".to_string(),
        name_path: "foo".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("test.rs"),
        start_line: 3,
        end_line: 5,
        start_col: 0,
        children: vec![],
        range_start_line: Some(2), // points to `*mut u8` — NOT a doc comment
        detail: None,
    };
    let lines = vec![
        "use std::ptr;", // 0
        "",              // 1 — blank line stops heuristic walk-back
        "*mut u8",       // 2 ← range_start_line (hypothetical: `*`-prefixed non-comment)
        "fn foo() {",    // 3 ← start_line
        "    body",      // 4
        "}",             // 5
    ];
    // Walk-back reaches line 2, doesn't find /** or /*, so discards and returns 2
    assert_eq!(editing_start_line(&sym, &lines), 2);
}

// ── symbol_to_json body extraction: full-range (includes attributes) ─────

#[test]
fn symbol_to_json_body_includes_attributes_when_range_start_line_set() {
    let source = "#[test]\n/// A doc comment\nfn foo() {\n    body();\n}\n";
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".into(),
        name_path: "foo".into(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("src/lib.rs"),
        start_line: 2, // fn keyword (0-indexed)
        end_line: 4,   // closing }
        start_col: 0,
        children: vec![],
        range_start_line: Some(0), // #[test] line
        detail: None,
    };
    let json = symbol_to_json(&sym, true, Some(source), 0, false);
    let body = json["body"].as_str().unwrap();
    assert!(
        body.contains("#[test]"),
        "body should include #[test] attribute; got:\n{body}"
    );
    assert!(
        body.contains("/// A doc comment"),
        "body should include doc comment; got:\n{body}"
    );
    assert!(
        body.contains("fn foo()"),
        "body should include fn declaration; got:\n{body}"
    );
}

#[test]
fn symbol_to_json_includes_body_start_line() {
    let source = "#[test]\nfn foo() {}\n";
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".into(),
        name_path: "foo".into(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("src/lib.rs"),
        start_line: 1,
        end_line: 1,
        start_col: 0,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };
    let json = symbol_to_json(&sym, true, Some(source), 0, false);
    // body_start_line should be 1 (1-indexed, the #[test] line)
    assert_eq!(
        json["body_start_line"].as_u64(),
        Some(1),
        "body_start_line should be 1-indexed line where body begins (the attribute line)"
    );
}

#[test]
fn symbol_to_json_body_uses_heuristic_when_range_start_line_none() {
    let source = "#[test]\nfn foo() {\n    body();\n}\n";
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".into(),
        name_path: "foo".into(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("src/lib.rs"),
        start_line: 1, // fn keyword
        end_line: 3,
        start_col: 0,
        children: vec![],
        range_start_line: None, // tree-sitter / workspace/symbol path
        detail: None,
    };
    let json = symbol_to_json(&sym, true, Some(source), 0, false);
    let body = json["body"].as_str().unwrap();
    assert!(
        body.contains("#[test]"),
        "body should include #[test] via heuristic fallback; got:\n{body}"
    );
}

#[test]
fn symbol_to_json_body_start_line_equals_start_line_when_no_attributes() {
    let source = "fn foo() {\n    body();\n}\n";
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".into(),
        name_path: "foo".into(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("src/lib.rs"),
        start_line: 0,
        end_line: 2,
        start_col: 0,
        children: vec![],
        range_start_line: Some(0), // same as start_line — no attributes
        detail: None,
    };
    let json = symbol_to_json(&sym, true, Some(source), 0, false);
    assert_eq!(
        json["body_start_line"].as_u64(),
        Some(1),
        "body_start_line should equal start_line when no attributes"
    );
    assert_eq!(
        json["start_line"].as_u64(),
        Some(1),
        "start_line should be 1 (1-indexed)"
    );
}

#[test]
fn symbol_to_json_no_body_start_line_when_include_body_false() {
    let source = "#[test]\nfn foo() {}\n";
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".into(),
        name_path: "foo".into(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("src/lib.rs"),
        start_line: 1,
        end_line: 1,
        start_col: 0,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };
    let json = symbol_to_json(&sym, false, Some(source), 0, false);
    assert!(
        json.get("body").is_none(),
        "body should not be present when include_body=false"
    );
    assert!(
        json.get("body_start_line").is_none(),
        "body_start_line should not be present when include_body=false"
    );
}

#[test]
fn symbol_to_json_body_includes_only_doc_comments() {
    // Symbol with only doc comments (no attributes)
    let source = "/// Doc line 1\n/// Doc line 2\nfn foo() {}\n";
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".into(),
        name_path: "foo".into(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("src/lib.rs"),
        start_line: 2, // fn keyword
        end_line: 2,
        start_col: 0,
        children: vec![],
        range_start_line: Some(0), // includes doc comments
        detail: None,
    };
    let json = symbol_to_json(&sym, true, Some(source), 0, false);
    let body = json["body"].as_str().unwrap();
    assert!(
        body.contains("/// Doc line 1"),
        "body should include first doc line; got:\n{body}"
    );
    assert!(
        body.contains("/// Doc line 2"),
        "body should include second doc line; got:\n{body}"
    );
    assert!(
        body.contains("fn foo()"),
        "body should include fn declaration; got:\n{body}"
    );
    assert_eq!(json["body_start_line"].as_u64(), Some(1));
    assert_eq!(json["start_line"].as_u64(), Some(3)); // fn keyword is line 3 (1-indexed)
}

#[test]
fn symbol_to_json_body_includes_multiline_attribute() {
    let source = "#[cfg(\n    target_os = \"linux\"\n)]\nfn foo() {}\n";
    let sym = crate::symbol_model::SymbolInfo {
        name: "foo".into(),
        name_path: "foo".into(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("src/lib.rs"),
        start_line: 3, // fn keyword
        end_line: 3,
        start_col: 0,
        children: vec![],
        range_start_line: Some(0), // includes #[cfg(
        detail: None,
    };
    let json = symbol_to_json(&sym, true, Some(source), 0, false);
    let body = json["body"].as_str().unwrap();
    assert!(
        body.contains("#[cfg("),
        "body should include multiline attribute opener; got:\n{body}"
    );
    assert!(
        body.contains("target_os"),
        "body should include attribute content; got:\n{body}"
    );
    assert!(
        body.contains(")]"),
        "body should include attribute closer; got:\n{body}"
    );
    assert_eq!(json["body_start_line"].as_u64(), Some(1));
}

#[test]
fn symbol_to_json_child_body_also_uses_full_range() {
    // Parent with a child that has its own attributes
    let source = "impl Foo {\n    #[test]\n    fn bar() {}\n}\n";
    let child = crate::symbol_model::SymbolInfo {
        name: "bar".into(),
        name_path: "Foo/bar".into(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: std::path::PathBuf::from("src/lib.rs"),
        start_line: 2, // fn bar
        end_line: 2,
        start_col: 0,
        children: vec![],
        range_start_line: Some(1), // #[test]
        detail: None,
    };
    let parent = crate::symbol_model::SymbolInfo {
        name: "Foo".into(),
        name_path: "Foo".into(),
        kind: crate::symbol_model::SymbolKind::Struct,
        file: std::path::PathBuf::from("src/lib.rs"),
        start_line: 0,
        end_line: 3,
        start_col: 0,
        children: vec![child],
        range_start_line: Some(0),
        detail: None,
    };
    // depth=1 to include children
    let json = symbol_to_json(&parent, true, Some(source), 1, false);
    let child_body = json["children"][0]["body"].as_str().unwrap();
    assert!(
        child_body.contains("#[test]"),
        "child body should include its attribute; got:\n{child_body}"
    );
    assert!(
        child_body.contains("fn bar()"),
        "child body should include fn declaration; got:\n{child_body}"
    );
}

#[test]
fn find_insert_before_line_walks_past_multiline_attribute() {
    // #[cfg(
    //     target_os = "linux"
    // )]
    // fn foo() {}
    let lines = vec![
        "other code",
        "#[cfg(",
        "    target_os = \"linux\"",
        ")]",
        "fn foo() {}",
    ];
    assert_eq!(find_insert_before_line(&lines, 4), 1);
}

#[test]
fn find_insert_before_line_walks_past_nested_multiline_attributes() {
    // #[cfg(all(
    //     target_os = "linux",
    //     feature = "nightly"
    // ))]
    // #[inline]
    // fn foo() {}
    let lines = vec![
        "other code",
        "#[cfg(all(",
        "    target_os = \"linux\",",
        "    feature = \"nightly\"",
        "))]",
        "#[inline]",
        "fn foo() {}",
    ];
    assert_eq!(find_insert_before_line(&lines, 6), 1);
}

#[test]
fn find_insert_before_line_walks_past_python_multiline_decorator() {
    // @app.route(
    //     "/api/v1/users",
    //     methods=["GET"]
    // )
    // def get_users():
    let lines = vec![
        "other code",
        "@app.route(",
        "    \"/api/v1/users\",",
        "    methods=[\"GET\"]",
        ")",
        "def get_users():",
    ];
    // The `)` on line 4 is recognized as a bracket closer, triggering
    // upward scanning through the multi-line decorator.
    assert_eq!(find_insert_before_line(&lines, 5), 1);
}

#[test]
fn find_references_format_compact_shows_count() {
    use serde_json::json;
    let tool = References;
    let result = json!({
        "file_groups": [{"file": "a.rs", "count": 1, "items": [{"line": 10, "column": 0, "context": "foo()"}]}],
        "total": 1,
        "files": 1
    });
    let text = tool.format_compact(&result).unwrap();
    // Single-file result: render_grouped emits "file (count)\n  line  context"
    // The global "N references" header is suppressed for single-file results.
    assert!(text.contains("a.rs"), "got: {text}");
    assert!(text.contains("10"), "got: {text}");
}

#[tokio::test]
async fn references_returns_grouped_shape() {
    if !std::process::Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        eprintln!("Skipping: rust-analyzer not installed");
        return;
    }

    let dir = tempdir().unwrap();
    let lib_rs = dir.path().join("src").join("lib.rs");
    std::fs::create_dir_all(lib_rs.parent().unwrap()).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        &lib_rs,
        "pub fn greet() {}\nfn main() { greet(); greet(); }\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"t\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let tool = crate::tools::symbol::references::References;
    let mut result_value: Option<Value> = None;
    for attempt in 0..10 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(500 * attempt)).await;
        }
        let value = match tool
            .call(json!({ "symbol": "greet", "path": "src/lib.rs" }), &ctx)
            .await
        {
            Ok(v) => v,
            Err(e) => {
                eprintln!("Skipping: LSP error: {}", e);
                return;
            }
        };
        if value["total"].as_u64().unwrap_or(0) >= 1 {
            result_value = Some(value);
            break;
        }
    }

    let result = match result_value {
        Some(v) => v,
        None => {
            eprintln!("Skipping: rust-analyzer did not index in time");
            return;
        }
    };

    let groups = result["file_groups"].as_array().unwrap();
    assert!(!groups.is_empty());
    for group in groups {
        assert!(group["file"].is_string());
        assert!(group["count"].is_u64());
        let items = group["items"].as_array().unwrap();
        for item in items {
            assert!(
                item.get("file").is_none(),
                "per-item file should be stripped: {item}"
            );
            assert!(item.get("line").is_some());
        }
    }
    assert!(result["total"].is_u64());
    assert!(result["files"].is_u64());
}

#[test]
fn rename_symbol_format_compact_shows_sites() {
    use serde_json::json;
    let tool = EditCode;
    let result = json!({ "total_edits": 5, "textual_match_count": 1, "files_changed": 2, "new_name": "bar" });
    let text = tool.format_compact(&result).unwrap();
    assert!(text.contains("bar"), "got: {text}");
}

#[test]
fn insert_code_format_compact_shows_location() {
    use serde_json::json;
    let tool = EditCode;
    let result = json!({ "status": "ok", "inserted_at_line": 42, "position": "after" });
    let text = tool.format_compact(&result).unwrap();
    assert!(text.contains("42"), "got: {text}");
}

#[test]
fn replace_symbol_format_compact_shows_range() {
    let tool = EditCode;
    let r = json!({ "status": "ok", "replaced_lines": "124-145" });
    let t = tool.format_compact(&r).unwrap();
    assert!(t.contains("L124"), "got: {t}");
}

/// BUG fe2de4189ce2abbd: a `replace` whose body also redefines a sibling adds a second copy of
/// it. The response used to say `status: ok` and `replaced_lines` only.
#[tokio::test]
async fn edit_code_replace_reports_a_symbol_the_body_added_outside_the_target() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let file = root.join("src").join("lib.rs");
    std::fs::write(
        &file,
        "fn a() -> u8 {\n    1\n}\nfn b() -> u8 {\n    2\n}\n",
    )
    .unwrap();
    let target = SymbolInfo {
        name: "a".to_string(),
        name_path: "a".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 2,
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&file, vec![target]));
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let out = EditCode
        .call(
            json!({
                "action": "replace", "symbol": "a", "path": "src/lib.rs",
                "body": "fn a() -> u8 {\n    3\n}\nfn b() -> u8 {\n    2\n}",
            }),
            &ctx,
        )
        .await
        .expect("the edit itself is allowed");

    assert_eq!(
        out["also_defined"],
        json!(["b"]),
        "the surplus copy of `b` must be reported: {out}"
    );
    let compact = EditCode.format_compact(&out).unwrap();
    assert!(
        compact.contains("also defined outside the target: b"),
        "the compact form must carry it too: {compact}"
    );
}

#[test]
fn remove_symbol_format_compact_shows_range() {
    let tool = EditCode;
    let r = json!({ "status": "ok", "removed_lines": "201-215", "line_count": 14 });
    let t = tool.format_compact(&r).unwrap();
    assert!(t.contains("201"), "got: {t}");
    assert!(t.contains("14"), "got: {t}");
}

#[test]
fn symbol_at_requires_lsp() {
    let off = crate::tools::ToolCapabilities {
        has_lsp: false,
        has_embeddings: false,
        has_git_remote: false,
        has_libraries: false,
        shell_enabled: false,
    };
    let on = crate::tools::ToolCapabilities {
        has_lsp: true,
        ..off
    };
    let t = SymbolAt;
    assert!(!t.availability(&off).is_available(&off));
    assert!(t.availability(&on).is_available(&on));
}

// --- format_goto_definition tests ---

#[test]
fn goto_single_project_definition() {
    let val = serde_json::json!({
        "definitions": [{
            "file": "src/tools/output.rs",
            "line": 35,
            "end_line": 41,
            "context": "pub struct OutputGuard {",
            "source": "project"
        }],
        "from": "symbol.rs:120"
    });
    let result = format_goto_definition(&val);
    assert_eq!(
        result,
        "src/tools/output.rs:35\n\n  pub struct OutputGuard {"
    );
}

#[test]
fn goto_single_external_definition() {
    let val = serde_json::json!({
        "definitions": [{
            "file": "/home/user/.rustup/toolchains/stable/lib.rs",
            "line": 100,
            "end_line": 110,
            "context": "pub enum Option<T> {",
            "source": "external"
        }],
        "from": "main.rs:5"
    });
    let result = format_goto_definition(&val);
    assert!(result.contains("(external)"));
    assert!(result.contains(":100"));
    assert!(result.contains("pub enum Option<T> {"));
}

#[test]
fn goto_multiple_definitions() {
    let val = serde_json::json!({
        "definitions": [
            { "file": "src/a.rs", "line": 10, "end_line": 15, "context": "fn foo()", "source": "project" },
            { "file": "src/b.rs", "line": 20, "end_line": 25, "context": "fn foo()", "source": "project" }
        ],
        "from": "main.rs:1"
    });
    let result = format_goto_definition(&val);
    assert!(result.starts_with("2 definitions"));
    assert!(result.contains("src/a.rs:10"));
    assert!(result.contains("src/b.rs:20"));
}

#[test]
fn goto_empty_definitions() {
    let val = serde_json::json!({ "definitions": [] });
    assert_eq!(format_goto_definition(&val), "");
}

#[test]
fn goto_empty_definitions_with_hint() {
    let val = serde_json::json!({
        "definitions": [],
        "from": "main.rs:42",
        "hint": "no definition resolvable at this position",
    });
    let out = format_goto_definition(&val);
    assert_eq!(out, "no definition resolvable at this position");
}

#[test]
fn goto_no_context() {
    let val = serde_json::json!({
        "definitions": [{
            "file": "src/lib.rs",
            "line": 1,
            "end_line": 1,
            "context": "",
            "source": "project"
        }],
        "from": "main.rs:1"
    });
    let result = format_goto_definition(&val);
    assert_eq!(result, "src/lib.rs:1");
}

#[test]
fn goto_multiple_with_external() {
    let val = serde_json::json!({
        "definitions": [
            { "file": "src/a.rs", "line": 10, "end_line": 10, "context": "fn foo()", "source": "project" },
            { "file": "/ext/lib.rs", "line": 20, "end_line": 20, "context": "fn foo()", "source": "lib:serde" }
        ],
        "from": "main.rs:1"
    });
    let result = format_goto_definition(&val);
    assert!(result.contains("2 definitions"));
    assert!(result.contains("src/a.rs:10"));
    assert!(result.contains("(lib:serde)"));
}

// --- format_hover tests ---

#[test]
fn hover_with_code_fence() {
    let val = serde_json::json!({
        "content": "```rust\npub struct OutputGuard {\n    mode: OutputMode,\n}\n```\n\nProgressive disclosure guard.",
        "location": "output.rs:35"
    });
    let result = format_hover(&val);
    assert!(result.starts_with("output.rs:35"));
    assert!(result.contains("  pub struct OutputGuard {"));
    assert!(result.contains("  Progressive disclosure guard."));
    assert!(!result.contains("```"));
}

#[test]
fn hover_plain_text_no_fences() {
    let val = serde_json::json!({
        "content": "Some plain documentation.",
        "location": "lib.rs:10"
    });
    let result = format_hover(&val);
    assert_eq!(result, "lib.rs:10\n\n  Some plain documentation.");
}

#[test]
fn hover_no_location() {
    let val = serde_json::json!({
        "content": "```rust\nfn main() {}\n```"
    });
    let result = format_hover(&val);
    assert!(!result.contains("```"));
    assert!(result.contains("  fn main() {}"));
}

#[test]
fn hover_empty_content() {
    let val = serde_json::json!({});
    assert_eq!(format_hover(&val), "");
}

#[test]
fn hover_null_content_with_hint_surfaces_hint() {
    let val = serde_json::json!({
        "content": null,
        "location": "lib.rs:10",
        "hint": "no hover info at this position",
    });
    let out = format_hover(&val);
    assert!(out.starts_with("lib.rs:10"));
    assert!(out.contains("no hover info at this position"));
}

#[test]
fn hover_null_content_hint_only() {
    let val = serde_json::json!({
        "content": null,
        "hint": "lone hint",
    });
    assert_eq!(format_hover(&val), "lone hint");
}

#[test]
fn hover_multiline_doc() {
    let val = serde_json::json!({
        "content": "```rust\nfn add(a: i32, b: i32) -> i32\n```\n\nAdds two numbers.\n\nReturns the sum.",
        "location": "math.rs:5"
    });
    let result = format_hover(&val);
    assert!(result.contains("  fn add(a: i32, b: i32) -> i32"));
    assert!(result.contains("  Adds two numbers."));
    assert!(result.contains("  Returns the sum."));
    assert!(!result.contains("```"));
}

// --- format_search_symbols tests ---

#[test]
fn symbols_no_body() {
    let val = serde_json::json!({
        "symbols": [
            {
                "name": "OutputGuard", "symbol": "OutputGuard",
                "kind": "Struct", "file": "src/tools/output.rs",
                "start_line": 35, "end_line": 50
            },
            {
                "name": "cap_items", "symbol": "OutputGuard/cap_items",
                "kind": "Function", "file": "src/tools/output.rs",
                "start_line": 55, "end_line": 80
            }
        ],
        "total": 2
    });
    let result = format_search_symbols(&val);
    // Single-file: header is the file path, no global "N matches" line
    assert!(result.starts_with("src/tools/output.rs (2)\n"));
    assert!(result.contains("Struct"));
    assert!(result.contains("Function"));
    assert!(result.contains("OutputGuard"));
    assert!(result.contains("OutputGuard/cap_items"));
    // Rows show range only, not full path
    assert!(result.contains("35-50"));
    assert!(result.contains("55-80"));
    assert!(
        !result.contains("src/tools/output.rs:35-50"),
        "file path must not repeat in rows"
    );
}

#[test]
fn symbols_with_body() {
    let val = serde_json::json!({
        "symbols": [
            {
                "name": "cap_items", "symbol": "OutputGuard/cap_items",
                "kind": "Function", "file": "src/tools/output.rs",
                "start_line": 55, "end_line": 80,
                "body": "pub fn cap_items(&self) -> Option<OverflowInfo> {\n    // impl\n}"
            }
        ],
        "total": 1
    });
    let result = format_search_symbols(&val);
    // Single-file: header is the file path, no global "1 match" line
    assert!(result.starts_with("src/tools/output.rs (1)\n"));
    assert!(result.contains("Function"));
    assert!(result.contains("OutputGuard/cap_items"));
    assert!(result.contains("      pub fn cap_items(&self) -> Option<OverflowInfo> {"));
    assert!(result.contains("      // impl"));
    assert!(result.contains("      }"));
}

#[test]
fn symbols_with_long_body_inlines_full_content() {
    // Bodies > 500 bytes must be inlined verbatim in compact text form.
    // Path 2 (`OutputForm::Text`, JSON ≤ 10 KB) returns this text directly with no
    // buffering — eliding the body here strands the agent because no `@tool_*` ref
    // is created for `json_path` to address. Path 1 (buffered, JSON > 10 KB)
    // truncates this summary at `COMPACT_SUMMARY_HARD_MAX_BYTES` with a
    // `… (truncated)` marker AND emits a `read_file("@tool_xxx", json_path=...)`
    // hint via call_content — so the truncation is recoverable in the buffered
    // case while the inline case stays self-sufficient.
    // Regression for docs/issues/archive/2026-05-18-symbols-body-hint-unreachable.md.
    // (Test name kept for git history; previous behavior was the bug.)
    let long_body = "fun convert() {\n".to_string() + &"    val x = 1\n".repeat(50) + "}";
    assert!(long_body.len() > 500, "test body should be > 500 bytes");
    let val = serde_json::json!({
        "symbols": [
            {
                "name": "convert", "symbol": "Stage1ToStage2Converter/convert",
                "kind": "Method", "file": "src/Converter.kt",
                "start_line": 160, "end_line": 490,
                "body": long_body
            }
        ],
        "total": 1
    });
    let result = format_search_symbols(&val);
    // Body lines must appear inline — the agent can read them without a json_path hop.
    assert!(
        result.contains("      fun convert() {"),
        "expected first body line inlined, got:\n{result}"
    );
    assert!(
        result.contains("      val x = 1"),
        "expected repeated body content inlined, got:\n{result}"
    );
    // The misleading "use json_path" elision hint must be gone.
    assert!(
        !result.contains("use json_path"),
        "compact text must not reference json_path — the outer call_content hint owns that, \
         got:\n{result}"
    );
}

#[test]
fn symbols_with_overflow() {
    let val = serde_json::json!({
        "symbols": [
            {
                "name": "foo", "symbol": "foo",
                "kind": "Function", "file": "src/a.rs",
                "start_line": 10, "end_line": 10
            }
        ],
        "total": 100,
        "overflow": {
            "shown": 20, "total": 100,
            "hint": "narrow with path=",
            "by_file": [["src/a.rs", 50], ["src/b.rs", 30]]
        }
    });
    let result = format_search_symbols(&val);
    // Overflow hint line is appended regardless of single/multi-file layout
    assert!(result.contains("20 of 100"), "got:\n{result}");
    assert!(result.contains("narrow with path="), "got:\n{result}");
    // Symbol itself is rendered
    assert!(result.contains("foo"), "got:\n{result}");
}

/// `by_file_overflow` (BY_FILE_CAP = 15 in `build_by_file`) is computed and JSON-embedded
/// at `$.overflow.by_file_overflow`, but until this test's fix no text renderer read it
/// back — the file-distribution hint above is built from a capped top-15 breakdown and
/// nothing said so. `symbols_with_overflow` above already covers `by_file` present with
/// no overflow (must stay silent, asserted by its absence there); this covers the count
/// crossing the cap.
/// docs/issues/archive/2026-09-03-symbols-by-file-overflow-is-an-unrecorded-ic-13-member.md
#[test]
fn symbols_with_overflow_names_the_capped_file_breakdown() {
    let val = serde_json::json!({
        "symbols": [
            {
                "name": "foo", "symbol": "foo",
                "kind": "Function", "file": "src/a.rs",
                "start_line": 10, "end_line": 10
            }
        ],
        "total": 100,
        "overflow": {
            "shown": 20, "total": 100,
            "hint": "narrow with path=",
            "by_file": [["src/a.rs", 50], ["src/b.rs", 30]],
            "by_file_overflow": 4
        }
    });
    let result = format_search_symbols(&val);
    assert!(
        result.contains('4'),
        "the omitted-file count must be named, got:\n{result}"
    );
    assert!(
        result.contains("breakdown"),
        "must name what was capped, not just a bare number, got:\n{result}"
    );
}

/// Over-match guard for the test above: `by_file` with NO overflow (the common case,
/// already covered by `symbols_with_overflow`) must not gain a spurious note. Confirms
/// the marker is conditional on `by_file_overflow > 0`, not glued on whenever `by_file`
/// is present.
#[test]
fn symbols_with_overflow_stays_silent_when_the_file_breakdown_is_not_capped() {
    let val = serde_json::json!({
        "symbols": [
            {
                "name": "foo", "symbol": "foo",
                "kind": "Function", "file": "src/a.rs",
                "start_line": 10, "end_line": 10
            }
        ],
        "total": 100,
        "overflow": {
            "shown": 20, "total": 100,
            "hint": "narrow with path=",
            "by_file": [["src/a.rs", 50], ["src/b.rs", 30]]
        }
    });
    let result = format_search_symbols(&val);
    assert!(
        !result.contains("breakdown capped"),
        "no by_file_overflow key means no note, got:\n{result}"
    );
}

/// The header's file count must be RESULT-scoped, matching `total`, not PAGE-scoped —
/// docs/issues/2026-09-11-symbols-search-header-pairs-a-result-scoped-total-with-a-page-scoped-file-count.md.
/// `groups.len()` only ever counts distinct files among the SERVED page (`val["symbols"]`),
/// so a query whose 57 matches span 11 files reads "57 matches in 4 files" once anything
/// pages. `files_count`, when present, is computed over the FULL match set
/// (`finalize_search_results`, before `OutputGuard::cap_items` truncates) and must win.
#[test]
fn symbols_with_overflow_names_the_true_file_count_not_the_page_one() {
    let val = serde_json::json!({
        "symbols": [
            { "kind": "Function", "file": "a.rs", "start_line": 1, "end_line": 1, "name": "f1", "symbol": "f1" },
            { "kind": "Function", "file": "b.rs", "start_line": 1, "end_line": 1, "name": "f2", "symbol": "f2" }
        ],
        "total": 57,
        "files_count": 11,
        "overflow": { "shown": 2, "total": 57, "hint": "narrow with path=" }
    });
    let result = format_search_symbols(&val);
    assert!(
        result.starts_with("57 matches in 11 files\n"),
        "the file count beside a result-scoped total must itself be result-scoped, got:\n{result}"
    );
    assert!(
        !result.contains("in 2 files"),
        "must not fall back to the page's own distinct-file count when the true one is \
         available, got:\n{result}"
    );
}

/// Over-match guard: when `files_count` is absent (the shape every pre-existing test in this
/// file uses), the renderer must fall back to the page's own count exactly as before — proving
/// the fix is additive, not a silent behavior change for callers that never send the field.
#[test]
fn symbols_without_files_count_falls_back_to_the_page_count() {
    let val = serde_json::json!({
        "symbols": [
            { "kind": "Function", "file": "a.rs", "start_line": 1, "end_line": 1, "name": "f1", "symbol": "f1" },
            { "kind": "Function", "file": "b.rs", "start_line": 1, "end_line": 1, "name": "f2", "symbol": "f2" }
        ],
        "total": 2
    });
    let result = format_search_symbols(&val);
    assert!(
        result.starts_with("2 matches in 2 files\n"),
        "no files_count field means fall back to groups.len(), got:\n{result}"
    );
}

#[test]
fn symbols_empty() {
    let val = serde_json::json!({
        "symbols": [],
        "total": 0
    });
    assert_eq!(format_search_symbols(&val), "0 matches");
}

#[test]
fn symbols_missing_symbols_key() {
    let val = serde_json::json!({});
    assert_eq!(format_search_symbols(&val), "");
}

#[test]
fn symbols_alignment() {
    let val = serde_json::json!({
        "symbols": [
            {
                "name": "Foo", "symbol": "Foo",
                "kind": "Struct", "file": "src/a.rs",
                "start_line": 1, "end_line": 5
            },
            {
                "name": "bar_baz", "symbol": "bar_baz",
                "kind": "Function", "file": "src/very/long/path.rs",
                "start_line": 100, "end_line": 200
            }
        ],
        "total": 2
    });
    let result = format_search_symbols(&val);
    // Multi-file: file paths appear as group headers, not embedded in rows
    assert!(result.contains("src/a.rs (1)"), "got:\n{result}");
    assert!(
        result.contains("src/very/long/path.rs (1)"),
        "got:\n{result}"
    );
    assert!(result.contains("Struct"));
    assert!(result.contains("Function"));
    // Ranges appear in the rows
    assert!(result.contains("1-5"));
    assert!(result.contains("100-200"));
    // File paths must not repeat inside rows
    assert!(
        !result.contains("src/a.rs:1-5"),
        "file path must not be in rows: {result}"
    );
    assert!(
        !result.contains("src/very/long/path.rs:100-200"),
        "file path must not be in rows: {result}"
    );
}

#[test]
fn symbols_single_line_location() {
    let val = serde_json::json!({
        "symbols": [
            {
                "name": "X", "symbol": "X",
                "kind": "Constant", "file": "src/lib.rs",
                "start_line": 42, "end_line": 42
            }
        ],
        "total": 1
    });
    let result = format_search_symbols(&val);
    // Single-file: file is in the group header
    assert!(result.contains("src/lib.rs (1)"), "got:\n{result}");
    // Row shows the single line number without a range
    assert!(result.contains("42"));
    assert!(!result.contains("42-42"));
}

// --- format_overview_symbols tests ---

#[test]
fn symbols_overview_file_mode() {
    let val = serde_json::json!({
        "file": "src/tools/output.rs",
        "symbols": [
            {
                "name": "OutputMode", "symbol": "OutputMode",
                "kind": "Enum", "start_line": 10, "end_line": 15,
                "children": [
                    { "name": "Exploring", "kind": "EnumMember", "start_line": 11, "end_line": 11 },
                    { "name": "Focused", "kind": "EnumMember", "start_line": 12, "end_line": 12 }
                ]
            },
            {
                "name": "OutputGuard", "symbol": "OutputGuard",
                "kind": "Struct", "start_line": 35, "end_line": 50
            }
        ]
    });
    let result = format_overview_symbols(&val);
    assert!(result.starts_with("src/tools/output.rs — 2 symbols\n"));
    assert!(result.contains("Enum"));
    assert!(result.contains("OutputMode"));
    assert!(result.contains("L10-15"));
    assert!(result.contains("Exploring"));
    assert!(result.contains("L11"));
    assert!(result.contains("Focused"));
    assert!(result.contains("L12"));
    assert!(result.contains("Struct"));
    assert!(result.contains("OutputGuard"));
    assert!(result.contains("L35-50"));
    assert!(!result.contains("EnumMember"));
}

#[test]
fn symbols_overview_directory_mode() {
    let val = serde_json::json!({
        "directory": "src/tools",
        "files": [
            {
                "file": "src/tools/config.rs",
                "symbols": [
                    { "name": "GetConfig", "symbol": "GetConfig", "kind": "Struct", "start_line": 5, "end_line": 15 }
                ]
            },
            {
                "file": "src/tools/grep.rs",
                "symbols": [
                    { "name": "Grep", "symbol": "Grep", "kind": "Struct", "start_line": 20, "end_line": 30 },
                    { "name": "SearchFiles", "symbol": "SearchFiles", "kind": "Struct", "start_line": 35, "end_line": 45 }
                ]
            }
        ]
    });
    let result = format_overview_symbols(&val);
    assert!(result.starts_with("src/tools\n"));
    assert!(result.contains("src/tools/config.rs — 1 symbol\n"));
    assert!(result.contains("src/tools/grep.rs — 2 symbols\n"));
    assert!(result.contains("GetConfig"));
    assert!(result.contains("Grep"));
    assert!(result.contains("SearchFiles"));
}

#[test]
fn symbols_overview_pattern_mode() {
    let val = serde_json::json!({
        "pattern": "src/**/*.rs",
        "files": [
            {
                "file": "src/main.rs",
                "symbols": [
                    { "name": "main", "symbol": "main", "kind": "Function", "start_line": 1, "end_line": 10 }
                ]
            }
        ]
    });
    let result = format_overview_symbols(&val);
    assert!(result.starts_with("src/**/*.rs\n"));
    assert!(result.contains("src/main.rs — 1 symbol\n"));
    assert!(result.contains("main"));
}

#[test]
fn symbols_overview_empty_file() {
    let val = serde_json::json!({
        "file": "src/empty.rs",
        "symbols": []
    });
    let result = format_overview_symbols(&val);
    assert!(result.contains("0 symbols"));
}

#[test]
fn symbols_overview_empty_directory() {
    let val = serde_json::json!({
        "directory": "src/empty",
        "files": []
    });
    let result = format_overview_symbols(&val);
    assert_eq!(result, "src/empty — 0 symbols");
}

#[tokio::test]
async fn symbols_overview_falls_back_to_treesitter_when_lsp_returns_empty() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::tools::symbol::Symbols;

    // BUG-054 regression: rust-analyzer can return Ok(vec![]) during cold-start
    // indexing. The single-file branch of `list_overview` must fall over to
    // tree-sitter so the agent gets a usable result instead of empty `[]`.
    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let file = src_dir.join("modlike.rs");
    std::fs::write(&file, "pub mod alpha;\npub mod beta;\nfn helper() {}\n").unwrap();

    // No symbols registered for the path → MockLspClient returns Ok(empty Vec),
    // mirroring rust-analyzer's cold-start behavior.
    let mock = MockLspClient::new();
    let lsp = MockLspProvider::with_client(mock);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = Symbols
        .call(json!({"path": "src/modlike.rs"}), &ctx)
        .await
        .expect("call must succeed");

    let syms = result["symbols"].as_array().expect("symbols array");
    assert!(
        !syms.is_empty(),
        "expected tree-sitter fallback to populate symbols when LSP returns empty for non-empty file, got: {result}"
    );
    let names: Vec<&str> = syms.iter().filter_map(|s| s["name"].as_str()).collect();
    assert!(
        names.contains(&"alpha") || names.contains(&"helper"),
        "expected at least one of the source symbols, got names: {names:?}"
    );
}

#[tokio::test]
async fn symbols_overview_returns_empty_for_empty_file_via_treesitter() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::tools::symbol::Symbols;

    // BUG-054 negative case: an actually-empty file should NOT trigger the
    // tree-sitter fallback (would still return empty), and must not regress
    // into a hang or error. Asserts the fallback is gated on file content.
    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let file = src_dir.join("blank.rs");
    std::fs::write(&file, "// just a comment\n").unwrap();

    let mock = MockLspClient::new();
    let lsp = MockLspProvider::with_client(mock);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = Symbols
        .call(json!({"path": "src/blank.rs"}), &ctx)
        .await
        .expect("call must succeed");

    let syms = result["symbols"].as_array().expect("symbols array");
    assert!(
        syms.is_empty(),
        "comment-only file should return empty symbols (no fallback needed), got: {result}"
    );
}

#[tokio::test]
async fn symbols_overview_serves_treesitter_with_warming_hint_during_lsp_cold_start() {
    use crate::lsp::{LspClientOps, LspProvider};
    use crate::tools::symbol::Symbols;

    // Task 6: when the LSP hasn't started yet, `client_within_budget` waits at
    // most `LSP_FIRST_CALL_BUDGET` (2s) before giving up. The single-file
    // overview must then fall back to tree-sitter and mark the response
    // `"lsp": "warming"` instead of blocking the whole call on the cold start.
    // `get_or_start` never resolves here, so this test genuinely exercises the
    // production 2s budget (the single-file arm hardcodes the const — it
    // cannot be injected) rather than a shortened one; ~2s runtime is expected.
    struct NeverReady;

    #[async_trait::async_trait]
    impl LspProvider for NeverReady {
        async fn get_or_start(
            &self,
            _language: &str,
            _workspace_root: &std::path::Path,
            _mux_override: Option<bool>,
        ) -> anyhow::Result<Arc<dyn LspClientOps>> {
            std::future::pending().await
        }
        async fn notify_file_changed(&self, _path: &std::path::Path) {}
        async fn shutdown_all(&self) {}
        // is_ready defaults to `false`, matching a genuinely cold LSP.
    }

    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let file = src_dir.join("warming.rs");
    std::fs::write(&file, "pub fn alpha() {}\npub fn beta() {}\n").unwrap();

    let lsp: Arc<dyn LspProvider> = Arc::new(NeverReady);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = Symbols
        .call(json!({"path": "src/warming.rs"}), &ctx)
        .await
        .expect("call must succeed");

    assert_eq!(
        result["lsp"].as_str(),
        Some("warming"),
        "expected warming marker when LSP budget elapses, got: {result}"
    );
    let syms = result["symbols"].as_array().expect("symbols array");
    assert!(
        !syms.is_empty(),
        "expected tree-sitter fallback to populate symbols during LSP cold start, got: {result}"
    );
}

#[tokio::test]
async fn symbols_overview_single_file_grammarless_language_errors_recoverably_on_lsp_cold_start() {
    use crate::lsp::{LspClientOps, LspProvider};
    use crate::tools::symbol::Symbols;

    // C2: languages with an LSP but no tree-sitter fallback (c/cpp/csharp/ruby)
    // have nowhere to fall back to when the LSP budget elapses. A budget miss
    // must surface as a RecoverableError (isError: false, retryable) rather
    // than a hard error or a silently missing file. Real 2s
    // LSP_FIRST_CALL_BUDGET applies here (the single-file arm hardcodes the
    // const — it cannot be injected), so ~2s runtime is expected.
    struct NeverReady;

    #[async_trait::async_trait]
    impl LspProvider for NeverReady {
        async fn get_or_start(
            &self,
            _language: &str,
            _workspace_root: &std::path::Path,
            _mux_override: Option<bool>,
        ) -> anyhow::Result<Arc<dyn LspClientOps>> {
            std::future::pending().await
        }
        async fn notify_file_changed(&self, _path: &std::path::Path) {}
        async fn shutdown_all(&self) {}
    }

    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let file = src_dir.join("legacy.c");
    std::fs::write(&file, "int main(void) { return 0; }\n").unwrap();

    let lsp: Arc<dyn LspProvider> = Arc::new(NeverReady);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let start = std::time::Instant::now();
    let err = Symbols
        .call(json!({"path": "src/legacy.c"}), &ctx)
        .await
        .expect_err("expected a RecoverableError for a grammar-less language on cold LSP start");
    let elapsed = start.elapsed();

    assert!(
        err.downcast_ref::<crate::error::RecoverableError>()
            .is_some(),
        "grammar-less budget miss must be RecoverableError, got: {err}"
    );
    let msg = err.to_string();
    assert!(
        msg.contains("'c'"),
        "expected the language name in the error: {msg}"
    );
    assert!(
        msg.to_lowercase().contains("starting") || msg.to_lowercase().contains("warming"),
        "expected a starting/warming message, got: {msg}"
    );
    assert!(
        elapsed < std::time::Duration::from_secs(10),
        "budget-bound error should resolve well within the 2s budget window, took {elapsed:?}"
    );
}

#[tokio::test]
async fn symbols_overview_glob_marks_grammarless_language_warming_instead_of_dropping_file() {
    use crate::lsp::{LspClientOps, LspProvider};
    use crate::tools::symbol::Symbols;

    // C2 (glob path): a .c file with a still-cold LSP and no tree-sitter
    // fallback must stay visible in the aggregated glob overview — empty
    // symbols, marked "lsp": "warming" — rather than being silently dropped
    // from `files`. Real 2s LSP_FIRST_CALL_BUDGET applies here too.
    struct NeverReady;

    #[async_trait::async_trait]
    impl LspProvider for NeverReady {
        async fn get_or_start(
            &self,
            _language: &str,
            _workspace_root: &std::path::Path,
            _mux_override: Option<bool>,
        ) -> anyhow::Result<Arc<dyn LspClientOps>> {
            std::future::pending().await
        }
        async fn notify_file_changed(&self, _path: &std::path::Path) {}
        async fn shutdown_all(&self) {}
    }

    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(src_dir.join("legacy.c"), "int main(void) { return 0; }\n").unwrap();

    let lsp: Arc<dyn LspProvider> = Arc::new(NeverReady);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = Symbols
        .call(json!({"path": "src/*.c"}), &ctx)
        .await
        .expect("glob overview must succeed even when the language has no grammar fallback");

    let files = result["files"].as_array().expect("files array");
    let entry = files
        .iter()
        .find(|f| f["file"].as_str() == Some("src/legacy.c"))
        .expect("legacy.c must remain visible in the glob overview");
    assert_eq!(entry["lsp"].as_str(), Some("warming"));
    assert_eq!(
        entry["symbols"].as_array().map(|a| a.len()),
        Some(0),
        "grammar-less warming entry must carry an empty symbols array, got: {entry}"
    );
}

/// A provider whose server never starts. It records every language it was asked to start, so a
/// test can count start attempts.
struct FailingStartRecorder {
    asked: std::sync::Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl crate::lsp::LspProvider for FailingStartRecorder {
    async fn get_or_start(
        &self,
        language: &str,
        _workspace_root: &std::path::Path,
        _mux_override: Option<bool>,
    ) -> anyhow::Result<Arc<dyn crate::lsp::LspClientOps>> {
        self.asked.lock().unwrap().push(language.to_string());
        Err(anyhow::anyhow!("server failed to start"))
    }
    async fn notify_file_changed(&self, _path: &std::path::Path) {}
    async fn shutdown_all(&self) {}
}

/// Branch A of `symbols` asked the manager for a client once per FILE. A server that cannot start
/// then paid a failed start for every file in the directory: one `symbols` call on a Kotlin
/// directory ran 104.6 s, with about 58 failed starts recorded in `lsp_events`
/// (docs/boxes/quality/bugs/2026-11-22-an-expired-kotlin-lsp-build-is-retried-58-times-in-one.md).
/// A language whose start failed once must not be started again inside the same call, and the
/// files it could not read must still be listed, so a zero is not read as an absence.
#[tokio::test]
async fn a_restricted_search_starts_a_failing_server_once_per_language_not_once_per_file() {
    use crate::lsp::LspProvider;
    use crate::tools::symbol::Symbols;

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    // Each file holds the text `foo`, so none is ruled out by its text before the server is asked.
    for i in 0..3 {
        std::fs::write(src.join(format!("a{i}.rs")), "fn foo() {}\n").unwrap();
    }
    for i in 0..2 {
        std::fs::write(src.join(format!("b{i}.py")), "def foo():\n    pass\n").unwrap();
    }

    let provider = Arc::new(FailingStartRecorder {
        asked: std::sync::Mutex::new(Vec::new()),
    });
    let lsp: Arc<dyn LspProvider> = provider.clone();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = Symbols
        .call(json!({"name": "Foo", "path": "src"}), &ctx)
        .await
        .unwrap();

    // The files that were not attempted are still reported as unread: 5 files, 1 named, 4 more.
    let warning = result["completeness_warning"]
        .as_str()
        .unwrap_or_else(|| panic!("a zero with unread files must carry a warning: {result}"));
    assert!(warning.contains("and 4 more files"), "{warning}");

    let mut asked = provider.asked.lock().unwrap().clone();
    asked.sort();
    assert_eq!(
        asked,
        vec!["python".to_string(), "rust".to_string()],
        "one start attempt per language, not one per file"
    );
}

/// A client that answers every file with no symbols and counts the requests, behind a provider
/// that always starts. `n` Rust files are written under `src/`, each holding the text `foo`, so a
/// search for `Foo` must ask the server for every one of them (a file whose text lacks the name is
/// skipped before the server is asked).
async fn restricted_search_fixture(
    n: usize,
) -> (
    tempfile::TempDir,
    Arc<crate::lsp::mock::MockLspClient>,
    ToolContext,
) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    for i in 0..n {
        std::fs::write(src.join(format!("f{i}.rs")), "fn foo() {}\n").unwrap();
    }
    let client = Arc::new(crate::lsp::mock::MockLspClient::new());
    let ctx = ctx_with_client(dir.path(), client.clone()).await;
    (dir, client, ctx)
}

/// A context for the project at `root` whose every language is served by `client`.
async fn ctx_with_client(
    root: &std::path::Path,
    client: Arc<crate::lsp::mock::MockLspClient>,
) -> ToolContext {
    ctx_with_provider(
        root,
        crate::lsp::mock::MockLspProvider::with_shared_client(client),
    )
    .await
}

/// A context for the project at `root` whose language servers come from `lsp`.
async fn ctx_with_provider(
    root: &std::path::Path,
    lsp: Arc<dyn crate::lsp::ops::LspProvider>,
) -> ToolContext {
    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    }
}

/// Branch A of `symbols` had no wall-clock budget: it sent one `documentSymbol` per file until the
/// directory ran out, so a directory search ran 104.6 s on 2026-11-03 and 61.9 s on
/// 2026-11-07 (usage.db, edproj-backend). A spent budget must stop the search AND say so, because a
/// partial result that reads as complete is the failure. Budget 0 is the deterministic stand-in for
/// a directory too slow to finish: the first file is always searched, the clock starts once it is
/// done, so a cold server's first answer is never charged to the budget.
#[tokio::test]
async fn a_spent_search_budget_cuts_a_path_search_and_names_it() {
    use crate::tools::symbol::Symbols;

    let (_dir, client, ctx) = restricted_search_fixture(3).await;
    let result = Symbols
        .call(
            json!({"name": "Foo", "path": "src", "time_budget_ms": 0}),
            &ctx,
        )
        .await
        .unwrap();

    let warning = result["completeness_warning"]
        .as_str()
        .unwrap_or_else(|| panic!("a cut search must say so: {result}"));
    assert!(warning.contains("search cut"), "{warning}");
    assert!(warning.contains("1 of 3"), "{warning}");
    assert!(warning.contains("time_budget_ms"), "{warning}");
    assert_eq!(
        client
            .document_symbols_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        1,
        "the first file is searched, the rest are cut"
    );
    let text = Symbols.format_compact(&result).unwrap();
    assert!(text.contains("search cut"), "{text}");
}

#[tokio::test]
async fn an_ordinary_path_search_carries_no_search_cut() {
    use crate::tools::symbol::Symbols;

    let (_dir, client, ctx) = restricted_search_fixture(3).await;
    let result = Symbols
        .call(json!({"name": "Foo", "path": "src"}), &ctx)
        .await
        .unwrap();

    assert_eq!(
        client
            .document_symbols_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        3,
        "every file is searched when the budget is not spent"
    );
    assert!(
        result.get("completeness_warning").is_none(),
        "a complete search must not carry a cut notice: {result}"
    );
}

/// A file ruled out by its text was looked at, so a cut notice counts it as searched; without that,
/// the notice told the agent a file was left unsearched that its text had already ruled out. The
/// glob gives a sorted order: `f0` (no `foo` in its text), `f1` (searched), then the cut at `f2`.
#[tokio::test]
async fn a_cut_notice_counts_a_file_ruled_out_by_its_text_as_searched() {
    use crate::tools::symbol::Symbols;

    let (dir, _client, ctx) = restricted_search_fixture(3).await;
    std::fs::write(dir.path().join("src/f0.rs"), "fn bar() {}\n").unwrap();
    let result = Symbols
        .call(
            json!({"name": "Foo", "path": "src/*.rs", "time_budget_ms": 0}),
            &ctx,
        )
        .await
        .unwrap();

    let warning = result["completeness_warning"]
        .as_str()
        .unwrap_or_else(|| panic!("a cut search must say so: {result}"));
    assert!(warning.contains("after 2 of 3"), "{warning}");
    assert!(
        warning.contains("the remaining 1 were not searched"),
        "{warning}"
    );
}

/// The project-wide search waited on one language server for 0.67 to 2.7 s on 2026-12-13, and the
/// log could not say which: the `lsp response` line names no language
/// (runtime/residuals 2026-12-13-the-8-s-workspace-symbol-budget-fix-of-95e240ad522e54b8). Each
/// language's `workspace/symbol` leg must log its language, its time and its outcome.
#[tokio::test]
async fn a_project_wide_search_logs_each_language_leg_with_its_time_and_outcome() {
    use crate::logging::test_support::LogCapture;
    use crate::tools::symbol::Symbols;

    let (_dir, _client, ctx) = restricted_search_fixture(1).await;
    // A current-thread test runtime runs the spawned legs on this thread, inside the guard.
    let (capture, guard) = LogCapture::start(tracing::Level::DEBUG);
    // Control: a line logged from a spawned task must reach the capture, or an absent leg line
    // would read the same as a capture that sees nothing.
    tokio::spawn(async { tracing::debug!("capture control") })
        .await
        .unwrap();
    Symbols.call(json!({"name": "foo"}), &ctx).await.unwrap();
    drop(guard);

    let log = capture.text();
    assert!(
        log.contains("capture control"),
        "the capture saw nothing:\n{log}"
    );
    let leg = log
        .lines()
        .find(|l| l.contains("workspace/symbol leg") && l.contains("language=\"rust\""))
        .unwrap_or_else(|| panic!("no rust leg line in the log:\n{log}"));
    assert!(leg.contains("elapsed_ms="), "{leg}");
    assert!(leg.contains("outcome=\"answered\""), "{leg}");
}

/// The project-wide search spent 1.8 to 4.5 s per call on the `java` and `kotlin` servers on
/// 2026-12-13, and the only files of those languages were under `tests/fixtures`
/// (runtime/residuals 2026-12-13-the-8-s-workspace-symbol-budget-fix-of-95e240ad522e54b8). A language
/// whose files all lie under `tests/fixtures` is not asked `workspace/symbol` while the project has a
/// language of its own; tree-sitter still reads those files. A project made only of fixtures asks
/// every language, as before.
#[tokio::test]
async fn a_project_wide_search_does_not_start_a_server_for_a_language_found_only_under_fixtures() {
    use crate::logging::test_support::LogCapture;
    use crate::tools::symbol::Symbols;

    let (dir, _client, ctx) = restricted_search_fixture(1).await;
    let fixture = dir.path().join("tests/fixtures/k");
    std::fs::create_dir_all(&fixture).unwrap();
    std::fs::write(fixture.join("Foo.kt"), "class Foo {\n    fun foo() {}\n}\n").unwrap();

    let (capture, guard) = LogCapture::start(tracing::Level::DEBUG);
    tokio::spawn(async { tracing::debug!("capture control") })
        .await
        .unwrap();
    let out = Symbols.call(json!({"name": "foo"}), &ctx).await.unwrap();
    drop(guard);

    let log = capture.text();
    assert!(
        log.contains("capture control"),
        "the capture saw nothing:\n{log}"
    );
    assert!(
        log.lines()
            .any(|l| l.contains("workspace/symbol leg") && l.contains("language=\"rust\"")),
        "the project's own language is still asked:\n{log}"
    );
    assert!(
        !log.lines()
            .any(|l| l.contains("workspace/symbol leg") && l.contains("language=\"kotlin\"")),
        "a language found only under tests/fixtures must not be asked:\n{log}"
    );
    assert!(
        out.to_string().contains("Foo.kt"),
        "tree-sitter must still find the fixture symbol: {out}"
    );
}

/// Control for the test above: with no language of its own, a project made only of fixtures
/// keeps asking its languages, so the rule cannot empty a search.
#[tokio::test]
async fn a_project_made_only_of_fixtures_still_asks_its_language_servers() {
    use crate::logging::test_support::LogCapture;
    use crate::tools::symbol::Symbols;

    let (dir, _client, ctx) = restricted_search_fixture(0).await;
    let fixture = dir.path().join("tests/fixtures/k");
    std::fs::create_dir_all(&fixture).unwrap();
    std::fs::write(fixture.join("Foo.kt"), "class Foo {\n    fun foo() {}\n}\n").unwrap();

    let (capture, guard) = LogCapture::start(tracing::Level::DEBUG);
    tokio::spawn(async { tracing::debug!("capture control") })
        .await
        .unwrap();
    Symbols.call(json!({"name": "foo"}), &ctx).await.unwrap();
    drop(guard);

    let log = capture.text();
    assert!(
        log.contains("capture control"),
        "the capture saw nothing:\n{log}"
    );
    assert!(
        log.lines()
            .any(|l| l.contains("workspace/symbol leg") && l.contains("language=\"kotlin\"")),
        "a fixtures-only project must ask its language:\n{log}"
    );
}

/// The `html` and `css` servers answered `workspace/symbol` with an error on every one of the 8 legs
/// in the log of 2026-12-13, 0.2 to 0.45 s each, and `scss` and `less` run the same server binary
/// as `css`. Such a language is asked `documentSymbol` per file straight away; its
/// `workspace/symbol` leg buys nothing, and an answer from a server that does implement the method
/// would hide the language from that per-file pass.
#[tokio::test]
async fn a_project_wide_search_does_not_ask_workspace_symbol_of_a_server_that_lacks_it() {
    use crate::logging::test_support::LogCapture;
    use crate::symbol_model::{SymbolInfo, SymbolKind};
    use crate::tools::symbol::Symbols;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let css = dir.path().join("a.css");
    std::fs::write(&css, ".card-grid { display: grid; }\n").unwrap();
    // A plain mock answers `workspace/symbol` with no symbols: were the leg asked, it would
    // count as answered and the per-file pass would never read `a.css`.
    let client = Arc::new(crate::lsp::mock::MockLspClient::new().with_symbols(
        &css,
        vec![SymbolInfo {
            name: ".card-grid".to_string(),
            name_path: ".card-grid".to_string(),
            kind: SymbolKind::Class,
            file: css.clone(),
            start_line: 0,
            end_line: 0,
            start_col: 0,
            children: vec![],
            range_start_line: None,
            detail: None,
        }],
    ));
    let ctx = ctx_with_client(dir.path(), client.clone()).await;

    let (capture, guard) = LogCapture::start(tracing::Level::DEBUG);
    tokio::spawn(async { tracing::debug!("capture control") })
        .await
        .unwrap();
    let out = Symbols
        .call(json!({"name": "card-grid"}), &ctx)
        .await
        .unwrap();
    drop(guard);

    let log = capture.text();
    assert!(
        log.contains("capture control"),
        "the capture saw nothing:\n{log}"
    );
    assert!(
        !log.lines()
            .any(|l| l.contains("workspace/symbol leg") && l.contains("language=\"css\"")),
        "a server without workspace/symbol must not be asked:\n{log}"
    );
    assert!(
        out.to_string().contains(".card-grid") && out.to_string().contains("a.css"),
        "the per-file pass must find the selector: {out}"
    );
}

/// Records when each language's server is asked for, and keeps `slow` waiting 300 ms before it is
/// ready. Every language is served by the same mock client.
struct StartOrderProvider {
    client: Arc<crate::lsp::mock::MockLspClient>,
    slow: &'static str,
    log: Arc<std::sync::Mutex<Vec<String>>>,
}

#[async_trait::async_trait]
impl crate::lsp::ops::LspProvider for StartOrderProvider {
    async fn get_or_start(
        &self,
        language: &str,
        _workspace_root: &std::path::Path,
        _mux_override: Option<bool>,
    ) -> anyhow::Result<Arc<dyn crate::lsp::ops::LspClientOps>> {
        self.log.lock().unwrap().push(format!("asked {language}"));
        if language == self.slow {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        self.log.lock().unwrap().push(format!("ready {language}"));
        Ok(Arc::clone(&self.client) as Arc<dyn crate::lsp::ops::LspClientOps>)
    }

    async fn notify_file_changed(&self, _path: &std::path::Path) {}

    async fn shutdown_all(&self) {}
}

/// On a cold start the first call after a restart paid the `css` and `html` server starts one
/// after the other, after every `workspace/symbol` leg had ended (2450 ms on 2026-12-13, the legs
/// done at 1.03 s). A language whose server lacks `workspace/symbol` gets its server asked for
/// together with the legs, so its start overlaps theirs.
#[tokio::test]
async fn a_project_wide_search_starts_the_css_server_while_the_legs_run() {
    use crate::tools::symbol::Symbols;

    let (dir, client, _ctx) = restricted_search_fixture(1).await;
    std::fs::create_dir_all(dir.path().join("static")).unwrap();
    std::fs::write(
        dir.path().join("static/a.css"),
        ".card-grid { display: grid; }\n",
    )
    .unwrap();
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let ctx = ctx_with_provider(
        dir.path(),
        Arc::new(StartOrderProvider {
            client,
            slow: "rust",
            log: log.clone(),
        }),
    )
    .await;

    Symbols
        .call(json!({"name": "card-grid"}), &ctx)
        .await
        .unwrap();

    let log = log.lock().unwrap().clone();
    let position = |entry: &str| {
        log.iter()
            .position(|l| l == entry)
            .unwrap_or_else(|| panic!("no `{entry}` in {log:?}"))
    };
    assert!(
        position("asked css") < position("ready rust"),
        "the css server must be asked for while the rust leg waits: {log:?}"
    );
}

/// A project-wide search answered `0 matches` for `card-grid` on 2026-12-13, while
/// `path="src/dashboard"` found it in two files. The HTML and CSS servers answer
/// `workspace/symbol` with `-32601`, and tree-sitter extracts no symbol from either language, so
/// no part of the search covered those files. Such a language's files must be asked with
/// `documentSymbol`, each only when its text holds the name.
#[tokio::test]
async fn a_project_wide_search_asks_document_symbols_where_workspace_symbol_cannot_answer() {
    use crate::symbol_model::{SymbolInfo, SymbolKind};
    use crate::tools::symbol::Symbols;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let css_dir = dir.path().join("static");
    std::fs::create_dir_all(&css_dir).unwrap();
    let css = css_dir.join("a.css");
    std::fs::write(&css, ".card-grid { display: grid; }\n").unwrap();
    std::fs::write(css_dir.join("b.css"), ".other { color: red; }\n").unwrap();
    let client = Arc::new(
        crate::lsp::mock::MockLspClient::new()
            .with_workspace_symbols_error("Method not found")
            .with_symbols(
                &css,
                vec![SymbolInfo {
                    name: ".card-grid".to_string(),
                    name_path: ".card-grid".to_string(),
                    kind: SymbolKind::Class,
                    file: css.clone(),
                    start_line: 0,
                    end_line: 0,
                    start_col: 0,
                    children: vec![],
                    range_start_line: None,
                    detail: None,
                }],
            ),
    );
    let ctx = ctx_with_client(dir.path(), client.clone()).await;

    let out = Symbols
        .call(json!({"name": "card-grid"}), &ctx)
        .await
        .unwrap();
    let text = out.to_string();
    assert!(
        text.contains(".card-grid") && text.contains("a.css"),
        "the CSS selector must be found: {text}"
    );
    assert_eq!(
        client
            .document_symbols_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        1,
        "only a.css holds the name, so only a.css is asked: {text}"
    );
}

/// A directory search asked the server for every file, so `path="src"` (629 files) took 5629 ms
/// where the project-wide search, which skips a file whose text lacks the name, took 1212 ms
/// (2026-12-13, quality/bugs 2026-12-13-a-symbols-name-search-under-a-directory-path-asks). Only
/// the file whose text holds the name may reach the server.
#[tokio::test]
async fn a_directory_search_asks_the_server_only_for_files_whose_text_holds_the_name() {
    use crate::tools::symbol::Symbols;

    let (dir, client, ctx) = restricted_search_fixture(3).await;
    std::fs::write(dir.path().join("src/f1.rs"), "fn wanted() {}\n").unwrap();
    Symbols
        .call(json!({"name": "wanted", "path": "src"}), &ctx)
        .await
        .unwrap();

    assert_eq!(
        client
            .document_symbols_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        1,
        "the two files whose text lacks `wanted` cannot hold it and must not be asked"
    );
}

/// The text test holds only for a name made of identifier characters: a pattern with spaces
/// (`impl Foo for Bar`) can match a name the text spells differently, so every file is asked.
#[tokio::test]
async fn a_directory_search_for_a_pattern_with_spaces_asks_every_file() {
    use crate::tools::symbol::Symbols;

    let (_dir, client, ctx) = restricted_search_fixture(3).await;
    Symbols
        .call(json!({"name": "impl Wanted for X", "path": "src"}), &ctx)
        .await
        .unwrap();

    assert_eq!(
        client
            .document_symbols_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        3,
        "no file can be ruled out by its text for a pattern that is not an identifier"
    );
}

#[test]
fn symbols_overview_with_overflow() {
    let val = serde_json::json!({
        "directory": "src",
        "files": [
            {
                "file": "src/a.rs",
                "symbols": [
                    { "name": "Foo", "symbol": "Foo", "kind": "Struct", "start_line": 1, "end_line": 5 }
                ]
            }
        ],
        "overflow": { "shown": 10, "total": 50, "hint": "Narrow with a more specific glob or file path" }
    });
    let result = format_overview_symbols(&val);
    assert!(result.contains("10 of 50"));
    assert!(result.contains("Narrow with a more specific glob"));
}

#[test]
fn symbols_overview_children_with_fields() {
    let val = serde_json::json!({
        "file": "src/model.rs",
        "symbols": [
            {
                "name": "Config", "symbol": "Config",
                "kind": "Struct", "start_line": 1, "end_line": 10,
                "children": [
                    { "name": "port", "kind": "Field", "start_line": 2, "end_line": 2 },
                    { "name": "host", "kind": "Field", "start_line": 3, "end_line": 3 }
                ]
            }
        ]
    });
    let result = format_overview_symbols(&val);
    assert!(!result.contains("Field"));
    assert!(result.contains("port"));
    assert!(result.contains("host"));
    assert!(result.contains("L2"));
    assert!(result.contains("L3"));
}

#[test]
fn symbols_overview_children_with_methods() {
    let val = serde_json::json!({
        "file": "src/service.rs",
        "symbols": [
            {
                "name": "Server", "symbol": "Server",
                "kind": "Struct", "start_line": 1, "end_line": 50,
                "children": [
                    { "name": "new", "kind": "Function", "start_line": 5, "end_line": 10 },
                    { "name": "run", "kind": "Function", "start_line": 12, "end_line": 40 }
                ]
            }
        ]
    });
    let result = format_overview_symbols(&val);
    assert!(result.contains("Function  new"));
    assert!(result.contains("Function  run"));
}

#[test]
fn symbols_overview_missing_symbols_key() {
    let val = serde_json::json!({});
    assert_eq!(format_overview_symbols(&val), "");
}

#[test]
fn symbols_overview_singular_symbol_word() {
    let val = serde_json::json!({
        "file": "src/single.rs",
        "symbols": [
            { "name": "main", "symbol": "main", "kind": "Function", "start_line": 1, "end_line": 5 }
        ]
    });
    let result = format_overview_symbols(&val);
    assert!(result.contains("1 symbol\n"));
    assert!(!result.contains("1 symbols"));
}

// --- references format_compact tests ---

#[test]
fn find_references_basic() {
    use crate::tools::symbol::references::References;
    use crate::tools::Tool;
    let tool = References;
    let result = serde_json::json!({
        "file_groups": [
            {"file": "src/foo.rs", "count": 2, "items": [
                {"line": 10, "column": 0, "context": ""},
                {"line": 30, "column": 0, "context": ""}
            ]},
            {"file": "src/bar.rs", "count": 1, "items": [
                {"line": 20, "column": 0, "context": ""}
            ]}
        ],
        "total": 3,
        "files": 2
    });
    let text = tool.format_compact(&result).unwrap();
    assert!(text.contains("3"), "should mention count");
    assert!(
        text.contains("references") || text.contains("refs"),
        "should say refs or reference(s)"
    );
}

#[test]
fn references_declares_output_form_text() {
    // Pinned wire contract: small `references` results render as the compact
    // ripgrep-style text via Tool::call_content (not pretty JSON). Full
    // integration through call_content needs an LSP fixture; asserting the
    // declared OutputForm is the cheap, durable contract check.
    use crate::tools::symbol::references::References;
    use crate::tools::{OutputForm, Tool};
    assert_eq!(References.output_form(), OutputForm::Text);
}

#[test]
fn references_completeness_hint_warns_only_when_calls_exceed_refs() {
    use crate::tools::symbol::references::references_completeness_hint;
    // The pathological case: references undercounts (3) vs call sites (17).
    assert!(references_completeness_hint(3, 17).is_some());
    // Worst silent failure: references returns 0 but callers exist.
    assert!(references_completeness_hint(0, 5).is_some());
    // references complete: it counts non-call refs too, so refs >= call sites.
    assert!(references_completeness_hint(198, 109).is_none());
    assert!(references_completeness_hint(12, 11).is_none());
    // Equal counts are not proof of incompleteness.
    assert!(references_completeness_hint(5, 5).is_none());
}

#[test]
fn contains_word_respects_identifier_boundaries() {
    use crate::tools::symbol::references::contains_word;
    assert!(contains_word("a = getLabel();", "getLabel"));
    assert!(contains_word("getLabel", "getLabel"));
    assert!(!contains_word("getLabelExtra()", "getLabel"));
    assert!(!contains_word("myGetLabel()", "getLabel"));
    assert!(!contains_word("", "getLabel"));
}

/// Bug 2026-08-25-references-dead-ends-at-renaming-re-export: `references`
/// resolves its `symbol` by name against document symbols, and a language
/// server does not emit an import alias as one — so the alias is unaddressable
/// even though the LSP answers at that position perfectly well.
/// `ident_positions` is how the fallback recovers the position.
///
/// The exact fixture line is the one measured in the bug file; `apply_duty`
/// starts at 0-based column 47, which is the 1-based column 48 that
/// `symbol_at` resolved.
#[test]
fn ident_positions_finds_an_import_alias_binding() {
    use crate::tools::symbol::references::ident_positions;
    let text = concat!(
        "from src.intl.duties import duty_multiplier as apply_duty\n",
        "\n",
        "__all__ = [\"apply_duty\"]\n",
    );
    assert_eq!(
        ident_positions(text, "apply_duty"),
        vec![(0, 47), (2, 12)],
        "both word-boundary occurrences, in source order — the binding first and \
         the string literal second. That order is what the goto_definition probe \
         relies on: it takes the first occurrence that actually resolves, so a \
         name appearing only inside a string yields no position at all rather \
         than a quiet, wrong answer."
    );
}

#[test]
fn ident_positions_respects_identifier_boundaries() {
    use crate::tools::symbol::references::ident_positions;
    assert!(ident_positions("apply_duty_extra()", "apply_duty").is_empty());
    assert!(ident_positions("x_apply_duty()", "apply_duty").is_empty());
    assert_eq!(
        ident_positions("v = apply_duty()", "apply_duty"),
        vec![(0, 4)]
    );
    assert!(
        ident_positions("apply_duty", "").is_empty(),
        "an empty needle must match nothing, not every position"
    );
}

#[test]
fn ident_positions_reports_utf16_columns_not_byte_offsets() {
    use crate::tools::symbol::references::ident_positions;
    // 'é' is one UTF-16 code unit but two UTF-8 bytes, so a byte offset would
    // report 13 here. LSP positions are UTF-16, and probing the wrong column
    // lands on a neighbouring token — which resolves to something plausible.
    assert_eq!(
        ident_positions("# café ---- apply_duty\n", "apply_duty"),
        vec![(0, 12)],
        "column must be counted in UTF-16 code units, not bytes"
    );
}

#[test]
fn corroborate_zero_references_finds_callers_via_text_scan() {
    // BUG 2026-06-09: the LSP-independent corroboration for a false 0-callers
    // result must find callers in OTHER files, exclude the definition file, and
    // honour word boundaries (not match a superstring).
    use crate::tools::symbol::references::corroborate_zero_references;
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    std::fs::write(root.join("def.rs"), "pub fn getStudentGroupLabel() {}").unwrap();
    std::fs::write(root.join("a.rs"), "fn x() { getStudentGroupLabel(); }").unwrap();
    std::fs::write(
        root.join("b.rs"),
        "fn y() { let _ = getStudentGroupLabel; }",
    )
    .unwrap();
    std::fs::write(root.join("c.rs"), "fn z() { getStudentGroupLabelExtra(); }").unwrap();
    let def = root.join("def.rs");
    let hits = corroborate_zero_references(root, &def, "getStudentGroupLabel", "rust").hits;
    let names: std::collections::HashSet<String> = hits
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.contains("a.rs"),
        "should find caller a.rs; got {names:?}"
    );
    assert!(
        names.contains("b.rs"),
        "should find caller b.rs; got {names:?}"
    );
    assert!(
        !names.contains("def.rs"),
        "must exclude the definition file"
    );
    assert!(
        !names.contains("c.rs"),
        "must not match superstring; got {names:?}"
    );
}
/// Build a `references` call whose LSP answer is the declaration alone, over a project
/// of `filler` same-language files none of which names `helper`. The shared fixture for
/// the scan-cap tests below.
async fn declaration_only_references(filler: usize) -> serde_json::Value {
    use crate::tools::symbol::references::References;

    let (_dir, ctx) = declaration_only_ctx(filler, 0).await;
    References
        .call(json!({ "symbol": "helper", "path": "src/lib.rs" }), &ctx)
        .await
        .unwrap()
}

/// The project behind [`declaration_only_references`]: the language server answers the
/// declaration of `helper` plus `extra_refs` further references INSIDE the definition
/// file (so the result is still "no references outside the definition file" but can be
/// made as large as a test needs).
async fn declaration_only_ctx(
    filler: usize,
    extra_refs: usize,
) -> (tempfile::TempDir, ToolContext) {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let file = src.join("lib.rs");
    let mut body = String::from("fn helper() {}\n");
    for i in 0..extra_refs {
        body.push_str(&format!(
            "// a use of helper, number {i}, padded for size\n"
        ));
    }
    std::fs::write(&file, body).unwrap();
    for i in 0..filler {
        std::fs::write(src.join(format!("filler_{i}.rs")), "fn other() {}\n").unwrap();
    }
    let helper = SymbolInfo {
        name: "helper".to_string(),
        name_path: "helper".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 0,
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let uri: lsp_types::Uri = url::Url::from_file_path(&file)
        .unwrap()
        .as_str()
        .parse()
        .unwrap();
    let at = |line: u32| lsp_types::Location {
        uri: uri.clone(),
        range: lsp_types::Range {
            start: lsp_types::Position { line, character: 3 },
            end: lsp_types::Position { line, character: 9 },
        },
    };
    let locations: Vec<lsp_types::Location> = (0..=extra_refs as u32).map(at).collect();
    let mock = MockLspClient::new().with_symbols(&file, vec![helper]);
    mock.references_results
        .lock()
        .unwrap()
        .insert(file.clone(), locations);
    let ctx = path_scoped_ctx(dir.path(), MockLspProvider::with_client(mock)).await;
    (dir, ctx)
}

/// BUG 2026-10-16 references-corroboration-scan-cap-yields-a-false-zero: the corroboration
/// scan exists to refuse a bare zero, and past its 5,000-file cap it used to manufacture
/// one — an empty hit list from a stopped walk looked the same as one from a finished
/// walk, so the warning was withheld. One file more than the cap leaves exactly one
/// candidate unexamined; none of the files names `helper`, so the hit list is empty either
/// way and only the cut-short marker can tell the caller the zero is unproven.
#[tokio::test]
async fn references_zero_from_a_corroboration_scan_that_hit_its_cap_is_warned() {
    // The cap is 5,000 same-language files other than the definition file.
    let result = declaration_only_references(5_001).await;

    let warning = result["completeness_warning"].as_str().unwrap_or_default();
    assert!(
        warning.contains("stopped after 5000"),
        "a zero from a walk that never reached every file must say so: {result}"
    );
}

/// The other half of the contract (ADR 2026-08-27 clause 2): a walk that covered every
/// file and found nothing is a trustworthy zero and stays bare, so the warning above is
/// not noise on every empty result.
#[tokio::test]
async fn references_zero_from_a_completed_corroboration_scan_stays_bare() {
    let result = declaration_only_references(3).await;

    assert!(
        result.get("completeness_warning").is_none(),
        "a finished scan that found nothing is a real zero: {result}"
    );
}

/// The cap is a parameter of the primitive so the boundary can be driven without
/// thousands of files: a walk that ends exactly on its cap examined everything and is
/// not cut short; one candidate more and it is.
#[test]
fn corroborate_scan_reports_cut_short_only_when_a_candidate_was_left_unexamined() {
    use crate::tools::symbol::references::corroborate_with_cap;
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    let def = root.join("def.rs");
    std::fs::write(&def, "pub fn target() {}").unwrap();
    for name in ["a.rs", "b.rs", "c.rs"] {
        std::fs::write(root.join(name), "fn x() {}").unwrap();
    }

    let exact = corroborate_with_cap(root, &def, "target", "rust", 3);
    assert!(exact.hits.is_empty());
    assert_eq!(
        exact.coverage.cut_short_at, None,
        "3 candidates, cap 3: all examined"
    );

    let short = corroborate_with_cap(root, &def, "target", "rust", 2);
    assert!(short.hits.is_empty());
    assert_eq!(
        short.coverage.cut_short_at,
        Some(2),
        "3 candidates, cap 2: one left"
    );
}
/// The warning must survive the overflow path. A result over the inline budget is stored
/// in a buffer and the caller reads `truncate_compact(format_compact(..), 2000, 3000)`,
/// which cuts at the last newline in range, so a warning appended as the last line of
/// `format_compact` is exactly the line a large result loses. "No references outside the
/// definition file" does not mean a small result: this symbol has 250 uses in its own file.
#[tokio::test]
async fn references_warning_survives_the_overflow_summary_of_a_large_result() {
    use crate::tools::symbol::references::References;

    let (_dir, ctx) = declaration_only_ctx(5_001, 250).await;
    let blocks = References
        .call_content(json!({ "symbol": "helper", "path": "src/lib.rs" }), &ctx)
        .await
        .unwrap();
    let text = blocks[0].as_text().expect("a text block").text.clone();
    let envelope: serde_json::Value =
        serde_json::from_str(&text).expect("the buffered envelope is JSON");

    assert!(
        envelope.get("output_id").is_some(),
        "fixture check: the result must be big enough to be buffered, or this test proves \
         nothing about the overflow path: {text}"
    );
    let summary = envelope["summary"].as_str().unwrap_or_default();
    assert!(
        summary.contains("(truncated)"),
        "fixture check: the summary must actually have been truncated: {summary}"
    );
    assert!(
        summary.contains("stopped after 5000"),
        "the warning must be in what the caller reads, not only in the buffer: {summary}"
    );
}

/// A project whose `node_modules/` (or `target/`, `vendor/`, ...) is not gitignored must
/// not spend the file budget on vendored files: the LSP results `references` returns are
/// already filtered through `path_in_excluded_dir`, and the corroboration walk used to
/// count every vendored same-language file toward its 5,000-file cap and then report the
/// walk as cut short. Cap 2 over three vendored files and nothing else.
#[test]
fn corroborate_scan_does_not_spend_its_budget_on_vendored_directories() {
    use crate::tools::symbol::references::corroborate_with_cap;
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    let def = root.join("def.rs");
    std::fs::write(&def, "pub fn target() {}").unwrap();
    let vendored = root.join("node_modules").join("pkg");
    std::fs::create_dir_all(&vendored).unwrap();
    for name in ["a.rs", "b.rs", "c.rs"] {
        std::fs::write(vendored.join(name), "fn x() {}").unwrap();
    }

    let scan = corroborate_with_cap(root, &def, "target", "rust", 2);

    assert!(scan.hits.is_empty());
    assert_eq!(
        scan.coverage.cut_short_at, None,
        "vendored files are not candidates, so nothing was left unexamined"
    );
}

/// The prune applies to the path BELOW the project root: a project that merely lives under a
/// directory called `node_modules` must still be scanned.
#[test]
fn corroborate_scan_filters_below_the_project_root_not_above_it() {
    use crate::tools::symbol::references::corroborate_with_cap;
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path().join("node_modules").join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let def = root.join("def.rs");
    std::fs::write(&def, "pub fn target() {}").unwrap();
    std::fs::write(root.join("user.rs"), "fn caller() { target(); }").unwrap();

    let scan = corroborate_with_cap(&root, &def, "target", "rust", 10);

    assert_eq!(
        scan.hits.len(),
        1,
        "a project under a `node_modules/` parent directory must still be scanned: {scan:?}"
    );
}

/// The prune is deliberately short: `build/`, `out/`, `dist/`, `vendor/` and `target/` are
/// legitimate source directories in some ecosystems, and a pruned directory is invisible
/// to the coverage, so a use living only there would leave a clean zero.
#[test]
fn corroborate_scan_reads_a_use_living_in_a_build_directory() {
    use crate::tools::symbol::references::corroborate_with_cap;
    for dir_name in ["build", "out", "dist", "vendor", "target"] {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        let def = root.join("def.rs");
        std::fs::write(&def, "pub fn target() {}").unwrap();
        std::fs::create_dir(root.join(dir_name)).unwrap();
        std::fs::write(root.join(dir_name).join("ci.rs"), "fn c() { target(); }").unwrap();

        let scan = corroborate_with_cap(root, &def, "target", "rust", 10);

        assert_eq!(scan.hits.len(), 1, "a use under {dir_name}/ must be found");
    }
}

/// `tsc` writes `foo.js` next to `foo.ts` and nothing gitignores it. The twin contains the
/// identifier it was compiled from, so a family-wide scan found a "use" of every `.ts`
/// symbol in its own build output and raised a false "index may still be warming" warning
/// on every zero-reference TypeScript symbol; it also spent the file budget twice.
#[test]
fn corroborate_scan_ignores_a_compiled_twin_of_the_definition_file() {
    use crate::tools::symbol::references::corroborate_with_cap;
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    let def = root.join("foo.ts");
    std::fs::write(&def, "export function foo() {}").unwrap();
    std::fs::write(
        root.join("foo.js"),
        "function foo() {}\nexports.foo = foo;\n",
    )
    .unwrap();
    std::fs::write(root.join("bar.tsx"), "export const bar = 1;").unwrap();
    std::fs::write(root.join("bar.jsx"), "export const bar = 1;").unwrap();

    let scan = corroborate_with_cap(root, &def, "foo", "typescript", 2);

    assert!(scan.hits.is_empty(), "the twin is not a use: {scan:?}");
    assert!(
        scan.coverage.describe().is_none(),
        "and the twins must not spend the file budget (cap 2, one real candidate): {scan:?}"
    );
    // A `.js` with no `.ts` source is real source and still corroborates.
    std::fs::write(root.join("lone.js"), "foo();").unwrap();
    let scan = corroborate_with_cap(root, &def, "foo", "typescript", 10);
    assert_eq!(scan.hits.len(), 1, "{scan:?}");
}

/// A symlink to a file outside the project is not followed (the repo's other walkers do not
/// either) and not silent: a bare zero would hide the use behind it.
#[cfg(unix)]
#[test]
fn corroborate_scan_counts_a_symlinked_candidate_outside_the_project() {
    use crate::tools::symbol::references::corroborate_with_cap;
    let outside = tempfile::TempDir::new().unwrap();
    std::fs::write(outside.path().join("user.rs"), "fn c() { target(); }").unwrap();
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    let def = root.join("def.rs");
    std::fs::write(&def, "pub fn target() {}").unwrap();
    std::os::unix::fs::symlink(outside.path().join("user.rs"), root.join("user.rs")).unwrap();
    // A link whose target is inside the project is reached by its own path: no gap.
    std::fs::write(root.join("real.rs"), "fn other() {}").unwrap();
    std::os::unix::fs::symlink(root.join("real.rs"), root.join("alias.rs")).unwrap();

    let scan = corroborate_with_cap(root, &def, "target", "rust", 10);

    assert!(scan.hits.is_empty(), "the link is not followed: {scan:?}");
    assert_eq!(
        scan.coverage.symlinks, 1,
        "the outward link counts, the inward one does not: {scan:?}"
    );
}
/// The file cap must still BOUND the scan, not merely disclose that it bit (the disclosure
/// lives in `ScanBudget::admit`): a walk that read on, or `continue`d past each refused file
/// instead of stopping, would still report a cut-short walk. Six files name the identifier,
/// cap 2: exactly two are read, and once the third is refused the walk stops pulling
/// entries (the root, the definition file and three files at most; all eight if it kept
/// going).
#[test]
fn corroborate_scan_stops_reading_at_its_file_cap() {
    use crate::tools::symbol::references::corroborate_with_cap;
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    let def = root.join("def.rs");
    std::fs::write(&def, "pub fn target() {}").unwrap();
    for name in ["a.rs", "b.rs", "c.rs", "d.rs", "e.rs", "f.rs"] {
        std::fs::write(root.join(name), "fn x() { target(); }").unwrap();
    }

    let scan = corroborate_with_cap(root, &def, "target", "rust", 2);

    assert_eq!(scan.hits.len(), 2, "a cap of 2 admits exactly two files");
    assert_eq!(scan.coverage.cut_short_at, Some(2));
    assert!(
        (4..=5).contains(&scan.coverage.entries_visited),
        "the walk pulls the root, three candidates up to the refusal and the definition file \
         only if it came first, then stops; more means it kept going after the cap, fewer \
         that the counter is dead: visited {}",
        scan.coverage.entries_visited
    );
}

/// TypeScript, TSX, JavaScript and JSX are one population for the corroboration scan, for
/// the reason the `call_graph` walk groups them: one language server serves all four and
/// `.tsx` components import from `.ts` modules. A `.ts` definition used only from a `.tsx`
/// file is exactly the stale-graph case this scan exists to catch, and a same-extension
/// filter never looked there.
#[test]
fn corroborate_scan_treats_the_typescript_family_as_one_population() {
    use crate::tools::symbol::references::corroborate_with_cap;
    for (def_name, def_lang, user_name) in [
        ("def.ts", "typescript", "user.tsx"),
        ("def.tsx", "tsx", "user.ts"),
        ("def.js", "javascript", "user.jsx"),
        ("def.jsx", "jsx", "user.js"),
    ] {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        let def = root.join(def_name);
        std::fs::write(&def, "export function target() {}").unwrap();
        std::fs::write(root.join(user_name), "target();").unwrap();

        let scan = corroborate_with_cap(root, &def, "target", def_lang, 10);

        assert_eq!(
            scan.hits.len(),
            1,
            "a {def_lang} definition used only from {user_name} must corroborate: {scan:?}"
        );
    }
}

/// The family is not "every language": a Rust definition is not corroborated by a
/// TypeScript file that happens to name the identifier, and files of other languages
/// (TypeScript, Markdown, Python) are not unexamined candidates either — they were never
/// candidates, so the walk is COMPLETE and a bare zero stays bare.
#[test]
fn corroborate_scan_does_not_cross_into_another_language_family() {
    use crate::tools::symbol::references::corroborate_with_cap;
    let tmp = tempfile::TempDir::new().unwrap();
    let root = tmp.path();
    let def = root.join("def.rs");
    std::fs::write(&def, "pub fn target() {}").unwrap();
    std::fs::write(root.join("user.ts"), "target();").unwrap();
    std::fs::write(root.join("notes.md"), "target\n").unwrap();
    std::fs::write(root.join("script.py"), "target()\n").unwrap();

    let scan = corroborate_with_cap(root, &def, "target", "rust", 10);

    assert!(scan.hits.is_empty(), "{scan:?}");
    assert!(
        scan.coverage.describe().is_none(),
        "other-language files are not unexamined candidates, so nothing is left unexamined: \
         {scan:?}"
    );
    assert_eq!(scan.coverage.describe(), None, "and no warning is produced");
}

/// ADR 2026-08-27: a candidate file the scan could not read is a file nobody looked at, so
/// "0 references outside the definition file" is unconfirmed. `latin1.rs` is not valid
/// UTF-8 and is the only other file that could use `helper`. Without the fix the result is
/// a bare zero, indistinguishable from `references_zero_from_a_completed_corroboration_scan_stays_bare`.
#[tokio::test]
async fn references_zero_with_an_unreadable_candidate_file_is_warned() {
    use crate::tools::symbol::references::References;

    let (dir, ctx) = declaration_only_ctx(3, 0).await;
    std::fs::write(
        dir.path().join("src").join("latin1.rs"),
        b"// caf\xe9\nfn caller() { helper(); }\n".as_slice(),
    )
    .unwrap();

    let result = References
        .call(json!({ "symbol": "helper", "path": "src/lib.rs" }), &ctx)
        .await
        .unwrap();

    let warning = result["completeness_warning"].as_str().unwrap_or_default();
    assert!(
        warning.contains("could not read or parse 1 same-language file"),
        "an unreadable candidate must not leave a clean zero: {result}"
    );
}

/// A directory the walker cannot enter is a part of the tree nobody looked at. Says so on
/// stderr and returns when the process can read a `chmod 000` directory anyway (root), and
/// restores the mode even if an assertion fails.
#[cfg(unix)]
#[tokio::test]
async fn references_zero_with_an_unenterable_directory_is_warned() {
    use crate::tools::symbol::references::References;

    let (dir, ctx) = declaration_only_ctx(3, 0).await;
    let locked = dir.path().join("src").join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::write(locked.join("user.rs"), "fn c() { helper(); }\n").unwrap();
    let Some(_guard) = crate::tools::symbol::scan_budget::test_support::lock(
        &locked,
        "references_zero_with_an_unenterable_directory_is_warned",
    ) else {
        return;
    };

    let result = References
        .call(json!({ "symbol": "helper", "path": "src/lib.rs" }), &ctx)
        .await
        .unwrap();

    let warning = result["completeness_warning"].as_str().unwrap_or_default();
    assert!(
        warning.contains("could not enter 1 path"),
        "a directory that could not be entered must not leave a clean zero: {result}"
    );
}

#[test]
fn references_format_compact_appends_completeness_warning() {
    use crate::tools::symbol::references::References;
    use crate::tools::Tool;
    let result = serde_json::json!({
        "file_groups": [
            {"file": "src/a.rs", "count": 1, "items": [{"line": 1, "column": 0, "context": ""}]}
        ],
        "total": 1,
        "files": 1,
        "completeness_warning": "references found 1, but call-hierarchy found 9 call sites — use call_graph"
    });
    let text = References.format_compact(&result).unwrap();
    assert!(
        text.contains("call-hierarchy found 9"),
        "warning must render in normal branch: {text}"
    );
}

#[test]
fn references_format_compact_appends_warning_on_zero_refs() {
    use crate::tools::symbol::references::References;
    use crate::tools::Tool;
    // The dangerous case: references returns 0 but there ARE callers — the
    // warning must still surface so the 0 isn't taken at face value.
    let result = serde_json::json!({
        "file_groups": [],
        "total": 0,
        "files": 0,
        "completeness_warning": "references found 0, but call-hierarchy found 4 call sites — use call_graph"
    });
    let text = References.format_compact(&result).unwrap();
    assert!(text.contains('0'), "should still say 0 references: {text}");
    assert!(
        text.contains("call-hierarchy found 4"),
        "warning must render even on zero refs: {text}"
    );
}

#[test]
fn symbols_declares_output_form_text() {
    // Pinned wire contract: small `symbols` results render via the compact
    // text form (file overview / search result tree), not pretty JSON.
    use crate::tools::symbol::symbols::Symbols;
    use crate::tools::{OutputForm, Tool};
    assert_eq!(Symbols.output_form(), OutputForm::Text);
}

#[test]
fn symbol_at_declares_output_form_text() {
    // Pinned wire contract: small `symbol_at` results (def + hover) render via
    // the compact text form, not pretty JSON. format_compact is lossless
    // (full def context + hover content), so the small path is safe to flip.
    use crate::tools::symbol::symbol_at::SymbolAt;
    use crate::tools::{OutputForm, Tool};
    assert_eq!(SymbolAt.output_form(), OutputForm::Text);
}

#[test]
fn symbol_at_format_compact_preserves_def_and_hover() {
    use crate::tools::symbol::symbol_at::SymbolAt;
    use crate::tools::Tool;
    use serde_json::json;
    let result = json!({
        "def": { "definitions": [{ "file": "src/a.rs", "line": 42, "context": "fn alpha()" }] },
        "hover": { "content": "fn alpha() -> i32", "location": "src/a.rs:42" },
    });
    let text = SymbolAt
        .format_compact(&result)
        .expect("def+hover should render");
    assert!(text.contains("src/a.rs:42"), "def location lost: {text}");
    assert!(text.contains("fn alpha()"), "def context lost: {text}");
    assert!(
        text.contains("fn alpha() -> i32"),
        "hover content lost: {text}"
    );
}

#[test]
fn find_references_empty() {
    use crate::tools::symbol::references::References;
    use crate::tools::Tool;
    let tool = References;
    let result = serde_json::json!({ "file_groups": [], "total": 0, "files": 0 });
    let text = tool.format_compact(&result).unwrap();
    assert!(text.contains("0"), "should mention zero, got: {}", text);
}

#[test]
fn format_find_references_shows_locations() {
    use crate::tools::symbol::references::References;
    use crate::tools::Tool;
    let tool = References;
    let result = serde_json::json!({
        "total": 8,
        "files": 5,
        "file_groups": [
            {"file": "src/tools/symbol.rs", "count": 2, "items": [
                {"line": 142, "column": 0, "context": ""},
                {"line": 198, "column": 0, "context": ""}
            ]},
            {"file": "src/server.rs", "count": 1, "items": [
                {"line": 87, "column": 0, "context": ""}
            ]},
            {"file": "src/agent.rs", "count": 1, "items": [
                {"line": 210, "column": 0, "context": ""}
            ]},
            {"file": "src/main.rs", "count": 1, "items": [
                {"line": 45, "column": 0, "context": ""}
            ]},
            {"file": "src/config.rs", "count": 1, "items": [
                {"line": 12, "column": 0, "context": ""}
            ]}
        ]
    });
    let out = tool.format_compact(&result).unwrap();
    // render_grouped emits "N references in F files\n\nfile (count)\n  line  context"
    assert!(out.contains("8"), "should show total");
    assert!(out.contains("references"), "should use references noun");
    assert!(out.contains("src/tools/symbol.rs"), "should show file");
    assert!(out.contains("142"), "should show line numbers");
    assert!(out.contains("src/server.rs"), "should show other files");
    assert!(
        out.contains("src/config.rs"),
        "format_compact shows all refs, no cap"
    );
}

#[test]
fn format_find_references_five_or_fewer_no_trailer() {
    use crate::tools::symbol::references::References;
    use crate::tools::Tool;
    let tool = References;
    let result = serde_json::json!({
        "total": 3,
        "files": 3,
        "file_groups": [
            {"file": "src/a.rs", "count": 1, "items": [{"line": 1, "column": 0, "context": ""}]},
            {"file": "src/b.rs", "count": 1, "items": [{"line": 2, "column": 0, "context": ""}]},
            {"file": "src/c.rs", "count": 1, "items": [{"line": 3, "column": 0, "context": ""}]}
        ]
    });
    let out = tool.format_compact(&result).unwrap();
    // render_grouped emits file headers; all files shown, no truncation trailer
    assert!(out.contains("src/a.rs"), "should show first file");
    assert!(out.contains("src/b.rs"), "should show second file");
    assert!(out.contains("src/c.rs"), "should show third file");
    assert!(!out.contains("more"), "no trailer when all refs fit");
}

#[tokio::test]
async fn symbols_falls_back_to_document_symbols_on_bad_workspace_range() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let file = src_dir.join("lib.rs");
    std::fs::write(
        &file,
        "fn helper(x: i32) -> i32 {\n    let y = x + 1;\n    y * 2\n}\n",
    )
    .unwrap();

    // workspace/symbol returns degenerate range (start == end)
    let degenerate = SymbolInfo {
        name: "helper".to_string(),
        name_path: "helper".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 0,
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    // document_symbols returns correct range
    let correct = SymbolInfo {
        name: "helper".to_string(),
        name_path: "helper".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 3,
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let mock = MockLspClient::new()
        .with_workspace_symbols(vec![degenerate])
        .with_symbols(&file, vec![correct]);
    let lsp = MockLspProvider::with_client(mock);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = Symbols
        .call(
            json!({
                "name": "helper",
                "include_body": true,
            }),
            &ctx,
        )
        .await;

    let val = result.expect("symbols should recover via document_symbols fallback");
    let symbols = val["symbols"].as_array().expect("symbols array");
    assert_eq!(symbols.len(), 1, "should find exactly one symbol");

    let body = symbols[0]["body"].as_str().expect("body should be present");
    assert!(
        body.contains("let y = x + 1"),
        "body should contain function contents; got: {body}"
    );
}

#[tokio::test]
async fn symbol_at_def_uses_col_param_over_identifier() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::tools::symbol::SymbolAt;

    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let file = src_dir.join("lib.rs");
    // line 0: `fn helper(x: i32) {}` — identifier `helper` at byte col 3
    std::fs::write(&file, "fn helper(x: i32) {}\n").unwrap();

    // Register definition keyed at (line=0, col=3) only.
    // Caller passes col=4 (1-indexed) → 3 (0-indexed) plus a bogus identifier
    // that doesn't exist on the line. With col-priority, identifier is ignored.
    let target = lsp_types::Location {
        uri: url::Url::from_file_path(&file)
            .unwrap()
            .as_str()
            .parse()
            .unwrap(),
        range: lsp_types::Range {
            start: lsp_types::Position {
                line: 5,
                character: 0,
            },
            end: lsp_types::Position {
                line: 5,
                character: 6,
            },
        },
    };
    let mock = MockLspClient::new().with_definitions(0, 3, vec![target]);
    let lsp = MockLspProvider::with_client(mock);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = SymbolAt
        .call(
            json!({
                "path": "src/lib.rs",
                "line": 1,
                "col": 4,
                "identifier": "DOES_NOT_EXIST_ON_LINE",
                "fields": ["def"],
            }),
            &ctx,
        )
        .await
        .expect("col should win over identifier and resolve");
    let defs = result["def"]["definitions"].as_array().unwrap();
    assert_eq!(defs.len(), 1, "exactly one definition expected");
    assert_eq!(defs[0]["line"].as_u64(), Some(6)); // 5 + 1 (1-indexed)
}

#[tokio::test]
async fn symbol_at_hover_returns_ok_with_null_content_when_lsp_empty() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::tools::symbol::SymbolAt;

    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let file = src_dir.join("lib.rs");
    std::fs::write(&file, "fn x() {}\n").unwrap();

    // MockLspClient::hover always returns Ok(None) — exercises empty-result path.
    let mock = MockLspClient::new();
    let lsp = MockLspProvider::with_client(mock);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = SymbolAt
        .call(
            json!({
                "path": "src/lib.rs",
                "line": 1,
                "col": 4,
                "fields": ["hover"],
            }),
            &ctx,
        )
        .await
        .expect("empty hover must be Ok, not Err (no misclassification)");
    assert!(
        result["hover"]["content"].is_null(),
        "content should be null on empty"
    );
    assert!(
        result["hover"]["hint"].as_str().is_some(),
        "hint should be present to guide caller"
    );
}

#[tokio::test]
async fn symbol_at_hover_col_zero_rejected() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::tools::symbol::SymbolAt;

    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let file = src_dir.join("lib.rs");
    std::fs::write(&file, "fn x() {}\n").unwrap();

    let lsp = MockLspProvider::with_client(MockLspClient::new());
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let err = SymbolAt
        .call(
            json!({"path": "src/lib.rs", "line": 1, "col": 0, "fields": ["hover"]}),
            &ctx,
        )
        .await
        .unwrap_err();
    assert!(err.to_string().contains("'col' must be >= 1"), "got: {err}");
}

#[tokio::test]
async fn symbol_at_hover_retries_once_on_mux_disconnect() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::tools::symbol::SymbolAt;

    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let file = src_dir.join("lib.rs");
    std::fs::write(&file, "fn x() {}\n").unwrap();

    // First hover errors with the magic mux-disconnect string; helper retries
    // and the second call succeeds with real content.
    let mock = MockLspClient::new().with_hover_responses(vec![
        Err(anyhow::anyhow!("Mux connection lost")),
        Ok(Some("```rust\nfn x()\n```".to_string())),
    ]);
    let lsp = MockLspProvider::with_client(mock);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = SymbolAt
        .call(
            json!({"path": "src/lib.rs", "line": 1, "col": 4, "fields": ["hover"]}),
            &ctx,
        )
        .await
        .expect("transient mux disconnect should be retried, not surfaced");
    assert_eq!(
        result["hover"]["content"].as_str(),
        Some("```rust\nfn x()\n```"),
        "second-attempt content should be returned"
    );
}

#[tokio::test]
async fn symbol_at_hover_does_not_retry_non_disconnect_errors() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::tools::symbol::SymbolAt;

    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let file = src_dir.join("lib.rs");
    std::fs::write(&file, "fn x() {}\n").unwrap();

    let mock = MockLspClient::new()
        .with_hover_responses(vec![Err(anyhow::anyhow!("some unrelated LSP error"))]);
    let lsp = MockLspProvider::with_client(mock);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let err = SymbolAt
        .call(
            json!({"path": "src/lib.rs", "line": 1, "col": 4, "fields": ["hover"]}),
            &ctx,
        )
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("some unrelated LSP error"),
        "non-disconnect errors must surface immediately, got: {err}"
    );
}

#[tokio::test]
async fn symbol_at_returns_both_fields_by_default() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::tools::symbol::SymbolAt;

    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let file = src_dir.join("lib.rs");
    std::fs::write(&file, "fn helper(x: i32) {}\n").unwrap();

    // Hover returns Some(...), goto_definition returns one location.
    let target = lsp_types::Location {
        uri: url::Url::from_file_path(&file)
            .unwrap()
            .as_str()
            .parse()
            .unwrap(),
        range: lsp_types::Range {
            start: lsp_types::Position {
                line: 0,
                character: 3,
            },
            end: lsp_types::Position {
                line: 0,
                character: 9,
            },
        },
    };
    let mock = MockLspClient::new()
        .with_definitions(0, 3, vec![target])
        .with_hover_responses(vec![Ok(Some(
            "```rust\nfn helper(x: i32)\n```".to_string(),
        ))]);
    let lsp = MockLspProvider::with_client(mock);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = SymbolAt
        .call(json!({"path": "src/lib.rs", "line": 1, "col": 4}), &ctx)
        .await
        .expect("symbol_at with default fields should succeed");
    assert!(
        result.get("def").is_some(),
        "default fields should include def; got: {result:?}"
    );
    assert!(
        result.get("hover").is_some(),
        "default fields should include hover; got: {result:?}"
    );
}

#[test]
fn find_matching_symbol_finds_top_level() {
    use crate::symbol_model::SymbolKind;
    let symbols = vec![SymbolInfo {
        name: "foo".to_string(),
        name_path: "foo".to_string(),
        kind: SymbolKind::Function,
        file: PathBuf::from("lib.rs"),
        start_line: 10,
        end_line: 20,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    }];
    let result = find_matching_symbol(&symbols, "foo", 10);
    assert!(result.is_some());
    assert_eq!(result.unwrap().end_line, 20);
}

#[test]
fn find_matching_symbol_finds_nested_child() {
    use crate::symbol_model::SymbolKind;
    let child = SymbolInfo {
        name: "bar".to_string(),
        name_path: "Foo/bar".to_string(),
        kind: SymbolKind::Function,
        file: PathBuf::from("lib.rs"),
        start_line: 15,
        end_line: 18,
        start_col: 4,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let parent = SymbolInfo {
        name: "Foo".to_string(),
        name_path: "Foo".to_string(),
        kind: SymbolKind::Struct,
        file: PathBuf::from("lib.rs"),
        start_line: 10,
        end_line: 20,
        start_col: 0,
        children: vec![child],
        range_start_line: None,
        detail: None,
    };
    let result = find_matching_symbol(&[parent], "bar", 15);
    assert!(result.is_some());
    assert_eq!(result.unwrap().end_line, 18);
}

#[test]
fn find_matching_symbol_returns_none_on_name_mismatch() {
    use crate::symbol_model::SymbolKind;
    let symbols = vec![SymbolInfo {
        name: "foo".to_string(),
        name_path: "foo".to_string(),
        kind: SymbolKind::Function,
        file: PathBuf::from("lib.rs"),
        start_line: 10,
        end_line: 20,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    }];
    let result = find_matching_symbol(&symbols, "bar", 10);
    assert!(result.is_none());
}

#[test]
fn find_matching_symbol_returns_none_when_line_too_far() {
    use crate::symbol_model::SymbolKind;
    let symbols = vec![SymbolInfo {
        name: "foo".to_string(),
        name_path: "foo".to_string(),
        kind: SymbolKind::Function,
        file: PathBuf::from("lib.rs"),
        start_line: 10,
        end_line: 20,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    }];
    // lsp_start=13 → abs_diff(10, 13) = 3 > 1 → no match
    let result = find_matching_symbol(&symbols, "foo", 13);
    assert!(result.is_none());
}

#[cfg_attr(
    target_os = "windows",
    ignore = "Windows path/canon shape differs from Linux; needs investigation. See docs/issues/archive/2026-05-24-ci-windows-test-portability-rot.md"
)]
#[cfg_attr(
    target_os = "macos",
    ignore = "fallback succeeds on macOS where Linux fails — needs investigation, see docs/issues/archive/2026-05-24-ci-macos-tempdir-canonicalization.md"
)]
#[tokio::test]
async fn symbols_propagates_error_when_fallback_also_fails() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    let file = src_dir.join("lib.rs");
    std::fs::write(
        &file,
        "fn helper(x: i32) -> i32 {\n    let y = x + 1;\n    y * 2\n}\n",
    )
    .unwrap();

    // workspace/symbol returns degenerate range
    let degenerate = SymbolInfo {
        name: "helper".to_string(),
        name_path: "helper".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 0,
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    // document_symbols returns NOTHING — fallback will fail
    let mock = MockLspClient::new().with_workspace_symbols(vec![degenerate]);
    // Note: NOT calling .with_symbols() — document_symbols will return empty vec
    let lsp = MockLspProvider::with_client(mock);

    // Use the same ToolContext setup pattern as the other test
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = Symbols
        .call(
            json!({
                "name": "helper",
                "include_body": true,
            }),
            &ctx,
        )
        .await;

    // Should fail with the original RecoverableError
    let err = result.expect_err("should propagate error when fallback fails");
    let msg = err.to_string();
    assert!(
        msg.contains("suspicious range"),
        "error should mention suspicious range; got: {msg}"
    );
}

/// fb330855: rust-analyzer can report a truncated (even degenerate) range for a
/// method inside an `impl` block. The suspicious-range guard used to REFUSE the
/// edit, leaving edit_code unusable for that symbol and pushing callers to
/// `edit_file` on a definition body — a worse corruption risk (BUG-027).
///
/// `validate_symbol_position` has already confirmed the symbol's START is
/// correct, so the tree-sitter AST end belongs to the same symbol and is
/// authoritative for the file on disk. Repair the end from the AST, splice
/// correctly, and REPORT the repair (never silently).
#[tokio::test]
async fn edit_code_replace_repairs_truncated_lsp_range_from_ast() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // `Agent::new` canonicalizes the project root (so home_root is always
    // absolute — see `src/agent/mod.rs`), which on Windows can rewrite the
    // path to the extended-length `\\?\` verbatim form. The mock's
    // `document_symbols` does an exact `PathBuf` lookup, so the key stored
    // here must match what the tool will actually resolve and pass at call
    // time — build it from the CANONICALIZED root, not the raw tempdir path
    // (2026-07-13: mismatched forms made this test see zero symbols on
    // Windows and never reach the range-repair path it exists to guard).
    let canonical_root = std::fs::canonicalize(dir.path()).unwrap();
    let file = canonical_root.join("src").join("lib.rs");
    std::fs::write(
        &file,
        "struct Point { x: f64, y: f64 }\nimpl Point {\n    fn distance(&self) -> f64 {\n        (self.x * self.x + self.y * self.y).sqrt()\n    }\n}\n",
    )
    .unwrap();

    // document_symbols reports a DEGENERATE range for the impl method: start ==
    // end on the `fn` line, though the method really spans lines 2..=4.
    let truncated = SymbolInfo {
        name: "distance".to_string(),
        name_path: "Point/distance".to_string(),
        kind: SymbolKind::Method,
        file: file.clone(),
        start_line: 2,
        end_line: 2, // truncated — the real end is line 4 (the method's `}`)
        start_col: 7,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let mock = MockLspClient::new().with_symbols(&file, vec![truncated]);
    let lsp = MockLspProvider::with_client(mock);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = EditCode
        .call(
            json!({
                "action": "replace",
                "symbol": "Point/distance",
                "path": "src/lib.rs",
                "body": "    fn distance(&self) -> f64 {\n        42.0\n    }",
            }),
            &ctx,
        )
        .await
        .expect("replace must repair the truncated range instead of refusing");

    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        content.contains("42.0"),
        "new body missing; got:\n{content}"
    );
    assert!(
        !content.contains("sqrt()"),
        "old body should be replaced; got:\n{content}"
    );
    // The enclosing impl must survive intact — splicing with the truncated
    // end_line (2) would have left the orphaned body lines and a stray `}`.
    assert!(
        content.contains("impl Point {"),
        "impl header lost; got:\n{content}"
    );
    assert_eq!(
        content.matches('{').count(),
        content.matches('}').count(),
        "braces must balance after the splice; got:\n{content}"
    );

    // The repair must be REPORTED, not silent.
    let warning = result
        .get("warning")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    assert!(
        warning.contains("truncated") && warning.contains("AST"),
        "repair must be reported in the response; got warning: {warning:?}"
    );
}
/// The refusal a `replace` gets when its body declares a DIFFERENT name must name the
/// action that actually works. Pins the REMEDY, not the predicate.
///
/// `CLAUDE.md` § *Testing Discipline*: "a suite tests a guard's PREDICATE and never its
/// REMEDY TEXT ... every assertion is about who is refused; nobody writes one about where
/// the refusal sends you." Before this test, the guard refused correctly and told the
/// caller their body was "not just body statements" — false, and with no route to
/// `action="rename"`. Two sessions followed it on 2026-09-13, one of them twice in an hour.
///
/// This cannot check the remedy is CORRECT, only that it still routes somewhere a caller
/// can act on — which is exactly the regression that happened. Asserting on `rename` reds
/// on deletion and survives rewording, which is the whole trade.
#[tokio::test]
async fn a_replace_whose_body_renames_is_told_to_use_rename() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let canonical_root = std::fs::canonicalize(dir.path()).unwrap();
    let file = canonical_root.join("src").join("lib.rs");
    // `keeper` is here so the post-edit AST is non-empty for a reason unrelated to the
    // target: without it, "one name appeared" and "the file is now just one symbol" are
    // the same observation.
    std::fs::write(&file, "fn keeper() {}\nfn foo() {\n    let _ = 1;\n}\n").unwrap();

    let target = SymbolInfo {
        name: "foo".to_string(),
        name_path: "foo".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 1,
        end_line: 3,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    };

    let lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&file, vec![target]));
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    // A COMPLETE declaration — signature, braces, the lot — under a different name.
    // That is the whole point: the old message blamed an incomplete body.
    let err = EditCode
        .call(
            json!({
                "action": "replace",
                "symbol": "foo",
                "path": "src/lib.rs",
                "body": "fn bar() {\n    let _ = 2;\n}",
            }),
            &ctx,
        )
        .await
        .expect_err("replace must refuse to rename")
        .to_string();

    // ASSERT ON THE CALLABLE FORM, NOT THE WORD. `rename` alone also appears in the
    // diagnosis ("`replace` cannot rename"), so `err.contains("rename")` is satisfied
    // whether or not the remedy survives — measured 2026-09-13 by deleting the routing
    // from the hint, which left that assertion GREEN. That is
    // `cluster/assertion-satisfiable-by-accident` occurring inside the test written to
    // guard remedy text. `action="rename"` appears only where the caller is told what to
    // run.
    assert!(
        err.contains(r#"action="rename""#),
        "the refusal must route the caller to the action that works, in callable form; got: {err}"
    );
    assert!(
        err.contains("bar"),
        "the refusal must name the name the body actually declares; got: {err}"
    );
    assert!(
        !err.contains("not just body statements"),
        "the old message diagnosed an incomplete body, which is false here; got: {err}"
    );

    // The predicate is unchanged: refusing still rolls back.
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        content.contains("fn foo()") && !content.contains("fn bar()"),
        "a refused replace must restore the file; got:\n{content}"
    );
}
/// The hint of the rename refusal is two calls the caller can send as they stand, with
/// this call's `path`, `symbol` and `new_name` filled in. `symbol=..., new_name=...` made the
/// caller work out the arguments it had just sent; 18 of the 46 refusals in the 2026-10-13
/// to 2026-11-11 `usage.db` were followed by `edit_code rename` within 73 seconds.
///
/// Asserts the WHOLE call, not the word `rename`: a hint that kept the placeholders still
/// contains `action="rename"` (the lesson of the test above).
#[test]
fn the_rename_refusal_hint_carries_both_calls_ready_to_send() {
    use super::edit_code::replace_would_rename_reason;

    let (_message, hint) = replace_would_rename_reason("foo", "src/lib.rs", "bar");
    assert!(
        hint.contains(
            r#"edit_code(action="rename", symbol="foo", path="src/lib.rs", new_name="bar")"#
        ),
        "the first call must be sendable as it stands; got: {hint}"
    );
    assert!(
        hint.contains(r#"edit_code(action="replace", symbol="bar", path="src/lib.rs", body="#),
        "the second call must target the NEW name; got: {hint}"
    );
    assert!(
        !hint.contains("symbol=..."),
        "a placeholder left in the hint makes the caller rebuild the call; got: {hint}"
    );
}

/// `CorruptionVerdict::TargetRenamed` carries a NAME PATH for a nested symbol
/// (`collect_all_name_paths`): `Agent/new`, not `new`. `rename` wants the last segment only,
/// and the second call's `symbol` must not gain the parent twice (`Agent/Agent/new`).
/// Found by scouting before the edit — see `bug-fix-session-log` W-159.
#[test]
fn the_rename_refusal_hint_for_a_nested_symbol_does_not_double_the_parent() {
    use super::edit_code::replace_would_rename_reason;

    let (_message, hint) = replace_would_rename_reason("Agent/old", "src/agent.rs", "Agent/new");
    assert!(
        hint.contains(
            r#"edit_code(action="rename", symbol="Agent/old", path="src/agent.rs", new_name="new")"#
        ),
        "`new_name` is the last segment only; got: {hint}"
    );
    assert!(
        hint.contains(
            r#"edit_code(action="replace", symbol="Agent/new", path="src/agent.rs", body="#
        ),
        "the second call addresses the renamed symbol; got: {hint}"
    );
    assert!(
        !hint.contains("Agent/Agent"),
        "the parent segment must appear once; got: {hint}"
    );

    // The caller's own addressing is kept: the second `symbol` is the caller's name path
    // with its last segment swapped, whatever form the post-edit AST gave the new path.
    let (_message, hint) =
        replace_would_rename_reason("impl Agent/old", "src/agent.rs", "Agent/new");
    assert!(
        hint.contains(
            r#"edit_code(action="rename", symbol="impl Agent/old", path="src/agent.rs", new_name="new")"#
        ) && hint.contains(r#"symbol="impl Agent/new""#),
        "the caller's name-path form must survive into the second call; got: {hint}"
    );
}

/// The usage log files a refusal by its stored text, which is the message plus its hint.
/// A hint that carries the call's own arguments puts data in that text: a symbol or path
/// that contains another family's phrase must not move the refusal out of
/// `replace_would_rename`.
#[test]
fn the_rename_refusal_stays_in_its_telemetry_family_whatever_the_names_say() {
    use super::edit_code::replace_would_rename_reason;

    let (message, hint) = replace_would_rename_reason(
        "symbol not found",
        "src/index is locked.rs",
        "index is locked",
    );
    let stored = format!("{message} — hint: {hint}");
    assert_eq!(
        crate::usage::db::normalize_err_family("edit_code", &stored),
        Some("replace_would_rename"),
        "stored text: {stored}"
    );
}
/// The hint of the several-symbols refusal is also calls the caller can send as they stand.
/// It kept `symbol=...` placeholders after the rename refusal's hint lost its own
/// (`the_rename_refusal_hint_carries_both_calls_ready_to_send`), so one file spoke two styles.
///
/// Three calls, in the order the caller needs them: `replace` the target with only its own
/// declaration, `insert` the other declarations after it, or `rename` it. The data the tool
/// cannot know (the declaration text, the new name) stays a `<...>` slot; `symbol` and `path`
/// are this call's own and are filled in.
#[test]
fn the_several_symbols_refusal_hint_carries_its_calls_ready_to_send() {
    use super::edit_code::replace_by_several_reason;

    let names = vec!["a".to_string(), "b".to_string()];
    let (_message, hint) = replace_by_several_reason("foo", "src/lib.rs", &names);
    assert!(
        hint.contains(r#"edit_code(action="replace", symbol="foo", path="src/lib.rs", body="#),
        "the first call keeps the target's own name; got: {hint}"
    );
    assert!(
        hint.contains(
            r#"edit_code(action="insert", symbol="foo", path="src/lib.rs", position="after", body="#
        ),
        "the other declarations go after the target; got: {hint}"
    );
    assert!(
        hint.contains(r#"edit_code(action="rename", symbol="foo", path="src/lib.rs", new_name="#),
        "a rename of the target stays reachable; got: {hint}"
    );
    assert!(
        !hint.contains("symbol=..."),
        "a placeholder left in the hint makes the caller rebuild the call; got: {hint}"
    );

    // A nested target is addressed as the caller addressed it, in all three calls.
    let (_message, hint) = replace_by_several_reason("Agent/old", "src/agent.rs", &names);
    assert_eq!(
        hint.matches(r#"symbol="Agent/old", path="src/agent.rs""#)
            .count(),
        3,
        "all three calls address the caller's own name path; got: {hint}"
    );
}

/// FR-13: one Python METHOD replaced by a body that holds SEVERAL methods, none under the
/// target's name. Two rows (2026-10-28 and 2026-10-29) were told "dropped the symbol
/// definition ... not just body statements", which is false: the body was all declarations.
/// A single renamed method already gets the rename message (pinned for Rust above and
/// checked for Python while reproducing this); the several-names shape did not.
#[tokio::test]
async fn a_python_replace_whose_body_declares_several_methods_is_told_so() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("tests")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let canonical_root = std::fs::canonicalize(dir.path()).unwrap();
    let file = canonical_root.join("tests").join("test_integrity.py");
    std::fs::write(
        &file,
        "class IntegrityTest:\n    def test_keeper(self):\n        assert True\n\n    def test_errored_run_is_invalid(self):\n        assert 1 == 1\n",
    )
    .unwrap();

    let target = SymbolInfo {
        name: "test_errored_run_is_invalid".to_string(),
        name_path: "IntegrityTest/test_errored_run_is_invalid".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 4,
        end_line: 5,
        start_col: 4,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let keeper = SymbolInfo {
        name: "test_keeper".to_string(),
        name_path: "IntegrityTest/test_keeper".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 1,
        end_line: 2,
        start_col: 4,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let class = SymbolInfo {
        name: "IntegrityTest".to_string(),
        name_path: "IntegrityTest".to_string(),
        kind: SymbolKind::Class,
        file: file.clone(),
        start_line: 0,
        end_line: 5,
        start_col: 0,
        children: vec![keeper, target],
        range_start_line: None,
        detail: None,
    };

    let lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&file, vec![class]));
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let err = EditCode
        .call(
            json!({
                "action": "replace",
                "symbol": "IntegrityTest/test_errored_run_is_invalid",
                "path": "tests/test_integrity.py",
                "body": "    def test_errored_run_with_no_model_work_is_invalid(self):\n        assert 2 == 2\n\n    def test_errored_run_after_real_work_is_scored(self):\n        assert 3 == 3",
            }),
            &ctx,
        )
        .await
        .expect_err("replace must refuse a body that never declares the target")
        .to_string();

    assert!(
        err.contains("declares 2 symbols")
            && err.contains("test_errored_run_with_no_model_work_is_invalid")
            && err.contains("test_errored_run_after_real_work_is_scored"),
        "the refusal must say how many symbols the body declares and name them; got: {err}"
    );
    assert!(
        err.contains(r#"position=\"after\""#) || err.contains(r#"position="after""#),
        "the refusal must route the extra methods to insert, in callable form; got: {err}"
    );
    assert!(
        !err.contains("not just body statements"),
        "the old message diagnosed an incomplete body, which is false here; got: {err}"
    );
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        content.contains("test_errored_run_is_invalid") && !content.contains("with_no_model_work"),
        "a refused replace must restore the file; got:\n{content}"
    );
}

/// gap 2 of `docs/issues/archive/2026-08-11-edit-code-cannot-remove-nonempty-module.md`:
/// removing a non-empty module reported the module's OWN children as "dropped
/// sibling symbols … the range overshot into adjacent code (likely a stale LSP
/// range)" and rolled the removal back — a wrong diagnosis of a correct operation,
/// and it made removing a non-empty module impossible through the tool.
///
/// The sibling check asks whether the range overshot into ADJACENT code. A symbol
/// nested inside the target is not adjacent to it; it is part of it.
#[tokio::test]
async fn edit_code_remove_deletes_a_non_empty_module_and_names_its_children() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // Canonicalized root: the mock's document_symbols does an exact PathBuf lookup
    // and `Agent::new` canonicalizes, so both sides must agree (see the sibling test).
    let canonical_root = std::fs::canonicalize(dir.path()).unwrap();
    let file = canonical_root.join("src").join("lib.rs");
    std::fs::write(
        &file,
        "fn keep_me() -> u8 {\n    1\n}\n\nmod doomed {\n    pub fn inner() -> u8 {\n        2\n    }\n}\n",
    )
    .unwrap();

    let inner = SymbolInfo {
        name: "inner".to_string(),
        name_path: "doomed/inner".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        // 0-indexed, like every other SymbolInfo in these tests: `pub fn inner`
        // is the 6th line of the fixture.
        start_line: 5,
        end_line: 7,
        start_col: 11,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let doomed = SymbolInfo {
        name: "doomed".to_string(),
        name_path: "doomed".to_string(),
        kind: SymbolKind::Module,
        file: file.clone(),
        start_line: 4,
        end_line: 8,
        start_col: 4,
        children: vec![inner],
        range_start_line: None,
        detail: None,
    };

    let mock = MockLspClient::new().with_symbols(&file, vec![doomed]);
    let lsp = MockLspProvider::with_client(mock);

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = EditCode
        .call(
            json!({
                "action": "remove",
                "symbol": "doomed",
                "path": "src/lib.rs",
            }),
            &ctx,
        )
        .await
        .expect("removing a non-empty module must not be refused as a sibling drop");

    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        !content.contains("mod doomed"),
        "the module must be gone; got:\n{content}"
    );
    assert!(
        !content.contains("inner"),
        "the module's contents go with it; got:\n{content}"
    );
    assert!(
        content.contains("fn keep_me"),
        "the true sibling must survive; got:\n{content}"
    );

    // Expected, but not silent: the caller learns the scope of their own removal
    // without re-reading the file.
    let descendants = result
        .get("removed_descendants")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    assert!(
        descendants
            .iter()
            .any(|d| d.as_str().unwrap_or_default().contains("inner")),
        "the removed child must be reported; got: {result:?}"
    );
}

/// Shared fixture for the impl-block removal tests: a trait, a struct, one impl
/// block, and a true sibling below it. The trait method and the impl method
/// share a name deliberately — that is the realistic shape, and it exercises the
/// start-line disambiguation in `find_ast_name_path`.
#[cfg(test)]
fn impl_block_fixture() -> &'static str {
    // 0: trait Greet {
    // 1:     fn hello(&self) -> u8;
    // 2: }
    // 3:
    // 4: struct Thing;
    // 5:
    // 6: impl Greet for Thing {
    // 7:     fn hello(&self) -> u8 {
    // 8:         1
    // 9:     }
    // 10: }
    // 11:
    // 12: fn keep_me() -> u8 {
    // 13:     2
    // 14: }
    "trait Greet {\n    fn hello(&self) -> u8;\n}\n\nstruct Thing;\n\nimpl Greet for Thing {\n    fn hello(&self) -> u8 {\n        1\n    }\n}\n\nfn keep_me() -> u8 {\n    2\n}\n"
}

/// docs/issues/archive/2026-08-27-edit-code-remove-cannot-remove-an-impl-block.md
///
/// `edit_code(remove, symbol="impl Trait for Type")` could never succeed. The AST
/// extractor emits NO symbol for an impl block (it hoists methods to
/// `Type/method`), so `find_ast_name_path` had nothing to return, the descendant
/// split was skipped entirely, and the block's own methods came back as "dropped
/// sibling symbols … likely a stale LSP range" — a wrong diagnosis that rolled the
/// removal back every time. Both escapes the hint offered were closed: refreshing
/// ranges changes nothing (they were already correct) and `edit_file` is refused by
/// the IL-2 structural gate for exactly this edit.
#[tokio::test]
async fn edit_code_remove_deletes_an_impl_block_and_names_its_methods() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let canonical_root = std::fs::canonicalize(dir.path()).unwrap();
    let file = canonical_root.join("src").join("lib.rs");
    std::fs::write(&file, impl_block_fixture()).unwrap();

    // rust-analyzer's shape: methods NEST under an `impl Trait for Type` node.
    let hello = SymbolInfo {
        name: "hello".to_string(),
        name_path: "impl Greet for Thing/hello".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 7,
        end_line: 9,
        start_col: 7,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let imp = SymbolInfo {
        name: "impl Greet for Thing".to_string(),
        name_path: "impl Greet for Thing".to_string(),
        kind: SymbolKind::Class,
        file: file.clone(),
        start_line: 6,
        end_line: 10,
        start_col: 0,
        children: vec![hello],
        range_start_line: None,
        detail: None,
    };

    let mock = MockLspClient::new().with_symbols(&file, vec![imp]);
    let lsp = MockLspProvider::with_client(mock);
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = EditCode
        .call(
            json!({
                "action": "remove",
                "symbol": "impl Greet for Thing",
                "path": "src/lib.rs",
            }),
            &ctx,
        )
        .await
        .expect("removing an impl block must not be refused as a sibling drop");

    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        !content.contains("impl Greet for Thing"),
        "the impl block must be gone; got:\n{content}"
    );
    assert!(
        content.contains("fn keep_me"),
        "the true sibling below it must survive; got:\n{content}"
    );
    assert!(
        content.contains("trait Greet"),
        "the trait above it must survive; got:\n{content}"
    );

    let descendants = result
        .get("removed_descendants")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    assert!(
        descendants
            .iter()
            .any(|d| d.as_str().unwrap_or_default() == "Thing/hello"),
        "the method removed with the block must be reported, under its AST name \
         path; got: {result:?}"
    );
}

/// The other half, and the reason the descendant set is keyed on the target's LSP
/// CHILD LIST rather than on its span.
///
/// A span test reads as the obvious fix and is subtly wrong: it must trust the very
/// range the guard exists to doubt. Here the LSP reports an impl block ending at
/// line 14 when it really ends at 10 — the classic stale/overshooting range — and
/// the removal would swallow `keep_me` whole. Under span containment `keep_me` lies
/// inside the reported target span, so it would be reclassified as a descendant and
/// the guard would go silent on a genuine over-delete. Under a child list it cannot:
/// `keep_me` is not a child of the impl block however far the range runs.
#[tokio::test]
async fn edit_code_remove_still_refuses_when_an_overshooting_range_swallows_a_sibling() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let canonical_root = std::fs::canonicalize(dir.path()).unwrap();
    let file = canonical_root.join("src").join("lib.rs");
    std::fs::write(&file, impl_block_fixture()).unwrap();

    let hello = SymbolInfo {
        name: "hello".to_string(),
        name_path: "impl Greet for Thing/hello".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 7,
        end_line: 9,
        start_col: 7,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let imp = SymbolInfo {
        name: "impl Greet for Thing".to_string(),
        name_path: "impl Greet for Thing".to_string(),
        kind: SymbolKind::Class,
        file: file.clone(),
        // The lie under test: the block really ends at 10.
        start_line: 6,
        end_line: 14,
        start_col: 0,
        children: vec![hello],
        range_start_line: None,
        detail: None,
    };

    let mock = MockLspClient::new().with_symbols(&file, vec![imp]);
    let lsp = MockLspProvider::with_client(mock);
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let err = EditCode
        .call(
            json!({
                "action": "remove",
                "symbol": "impl Greet for Thing",
                "path": "src/lib.rs",
            }),
            &ctx,
        )
        .await
        .expect_err("an overshoot that swallows a true sibling must still be refused");

    let msg = err.to_string();
    assert!(
        msg.contains("keep_me"),
        "the refusal must name the sibling it saved; got: {msg}"
    );

    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        content.contains("fn keep_me"),
        "the file must be rolled back with the sibling intact; got:\n{content}"
    );
}

// ── resolve_library_roots ────────────────────────────────────────────────

#[tokio::test]
async fn resolve_library_roots_empty_when_no_libraries() {
    let dir = tempdir().unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let roots = resolve_library_roots(&crate::library::scope::Scope::Libraries, &agent, None)
        .await
        .unwrap();
    assert!(roots.is_empty());
}

#[tokio::test]
async fn resolve_library_roots_returns_registered_libraries() {
    let dir = tempdir().unwrap();
    let lib_dir = tempdir().unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    {
        let mut inner = agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "mylib".to_string(),
            lib_dir.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
    }
    let roots = resolve_library_roots(&crate::library::scope::Scope::Libraries, &agent, None)
        .await
        .unwrap();
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].0, "mylib");
    assert_eq!(roots[0].1, lib_dir.path().to_path_buf());
}

#[tokio::test]
async fn resolve_library_roots_filters_by_name() {
    let dir = tempdir().unwrap();
    let lib1 = tempdir().unwrap();
    let lib2 = tempdir().unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    {
        let mut inner = agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "alpha".to_string(),
            lib1.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
        project.library_registry.register(
            "beta".to_string(),
            lib2.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
    }
    let roots = resolve_library_roots(
        &crate::library::scope::Scope::Library("alpha".to_string()),
        &agent,
        None,
    )
    .await
    .unwrap();
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].0, "alpha");
}

#[tokio::test]
async fn resolve_library_roots_project_scope_returns_empty() {
    let dir = tempdir().unwrap();
    let lib_dir = tempdir().unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    {
        let mut inner = agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "mylib".to_string(),
            lib_dir.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
    }
    let roots = resolve_library_roots(&crate::library::scope::Scope::Project, &agent, None)
        .await
        .unwrap();
    assert!(roots.is_empty());
}

#[tokio::test]
async fn resolve_library_roots_all_scope_returns_all() {
    let dir = tempdir().unwrap();
    let lib1 = tempdir().unwrap();
    let lib2 = tempdir().unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    {
        let mut inner = agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "alpha".to_string(),
            lib1.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
        project.library_registry.register(
            "beta".to_string(),
            lib2.path().to_path_buf(),
            "python".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
    }
    let roots = resolve_library_roots(&crate::library::scope::Scope::All, &agent, None)
        .await
        .unwrap();
    assert_eq!(roots.len(), 2);
}

#[tokio::test]
async fn resolve_library_roots_excludes_source_unavailable() {
    let dir = tempdir().unwrap();
    let lib_dir = tempdir().unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    {
        let mut inner = agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "available".to_string(),
            lib_dir.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
        project.library_registry.register(
            "unavailable".to_string(),
            PathBuf::new(),
            "java".to_string(),
            crate::library::registry::DiscoveryMethod::ManifestScan,
            false,
        );
    }
    // Explicit library scope for unavailable lib should error
    let result = resolve_library_roots(
        &crate::library::scope::Scope::Library("unavailable".to_string()),
        &agent,
        None,
    )
    .await;
    assert!(
        result.is_err(),
        "should return error for source-unavailable library"
    );
    let err = result.unwrap_err().to_string();
    assert!(err.contains("source code is not available"), "error: {err}");

    // All scope should silently skip unavailable
    let roots = resolve_library_roots(&crate::library::scope::Scope::All, &agent, None)
        .await
        .unwrap();
    assert_eq!(
        roots.len(),
        1,
        "All scope should only return available libs"
    );
    assert_eq!(roots[0].0, "available");
}

// ── format_library_path ──────────────────────────────────────────────────

#[test]
fn format_library_path_strips_root() {
    let lib_root = PathBuf::from("/home/user/.cargo/registry/src/serde-1.0");
    let file = PathBuf::from("/home/user/.cargo/registry/src/serde-1.0/src/lib.rs");
    let result = format_library_path("serde", &lib_root, &file);
    assert_eq!(result, "lib:serde/src/lib.rs");
}

#[test]
fn format_library_path_fallback_for_outside_root() {
    let lib_root = PathBuf::from("/home/user/.cargo/registry/src/serde-1.0");
    let file = PathBuf::from("/somewhere/else/lib.rs");
    let result = format_library_path("serde", &lib_root, &file);
    assert_eq!(result, "/somewhere/else/lib.rs");
}

// ── classify_reference_path ──────────────────────────────────────────────

#[test]
fn classify_reference_path_project() {
    let root = PathBuf::from("/project");
    let libs = vec![("mylib".to_string(), PathBuf::from("/libs/mylib"))];
    let path = PathBuf::from("/project/src/main.rs");
    let (classification, display) = classify_reference_path(&path, &root, &libs);
    assert_eq!(classification, "project");
    assert_eq!(display, "src/main.rs");
}

#[test]
fn classify_reference_path_library() {
    let root = PathBuf::from("/project");
    let libs = vec![("mylib".to_string(), PathBuf::from("/libs/mylib"))];
    let path = PathBuf::from("/libs/mylib/src/lib.rs");
    let (classification, display) = classify_reference_path(&path, &root, &libs);
    assert_eq!(classification, "lib:mylib");
    assert_eq!(display, "lib:mylib/src/lib.rs");
}

#[test]
fn classify_reference_path_external() {
    let root = PathBuf::from("/project");
    let libs = vec![("mylib".to_string(), PathBuf::from("/libs/mylib"))];
    let path = PathBuf::from("/somewhere/else.rs");
    let (classification, display) = classify_reference_path(&path, &root, &libs);
    assert_eq!(classification, "external");
    assert_eq!(display, "/somewhere/else.rs");
}

/// Regression (issues/2026-06-11-lsp-tools-ignore-workspace-pin-path): the
/// LSP-position tools must resolve a relative `path` against the per-request
/// `workspace=` pin, not the session-default project. Before the fix they
/// called the unpinned `resolve_read_path` and returned `path not found` for a
/// file that exists only in the pinned workspace. Each test pins workspace A
/// (which holds the marker) while the default project is B (which does not),
/// and asserts resolution gets PAST the path stage — never `path not found`.
#[tokio::test]
async fn references_honors_workspace_override_for_relative_path() {
    use crate::tools::symbol::references::References;

    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir_b.path().join(".codescout")).unwrap();
    // Marker exists ONLY in pinned workspace A, NOT in default workspace B.
    std::fs::write(dir_a.path().join("pin_marker.txt"), "x").unwrap();
    let root_a = std::fs::canonicalize(dir_a.path()).unwrap();

    // Default (unpinned) project is B; pin THIS request to A.
    let agent = Agent::new(Some(dir_b.path().to_path_buf())).await.unwrap();
    let mut ctx = test_ctx_with_agent(agent);
    ctx.workspace_override = Some(root_a);

    let err = References
        .call(
            json!({ "symbol": "Whatever", "path": "pin_marker.txt" }),
            &ctx,
        )
        .await
        .unwrap_err()
        .to_string();

    assert!(
        !err.contains("path not found"),
        "pinned relative path must resolve against workspace A, not default B; got: {err}"
    );
    assert!(
        err.contains("unsupported language"),
        "resolution should reach the language guard on the .txt marker; got: {err}"
    );
}

#[tokio::test]
async fn symbol_at_honors_workspace_override_for_relative_path() {
    use crate::tools::symbol::symbol_at::SymbolAt;

    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir_b.path().join(".codescout")).unwrap();
    std::fs::write(dir_a.path().join("pin_marker.txt"), "x").unwrap();
    let root_a = std::fs::canonicalize(dir_a.path()).unwrap();

    let agent = Agent::new(Some(dir_b.path().to_path_buf())).await.unwrap();
    let mut ctx = test_ctx_with_agent(agent);
    ctx.workspace_override = Some(root_a);

    let err = SymbolAt
        .call(json!({ "path": "pin_marker.txt", "line": 1 }), &ctx)
        .await
        .unwrap_err()
        .to_string();

    assert!(
        !err.contains("path not found"),
        "pinned relative path must resolve against workspace A, not default B; got: {err}"
    );
    assert!(
        err.contains("unsupported language"),
        "resolution should reach the language guard on the .txt marker; got: {err}"
    );
}

/// A path the position tools cannot read as source is an expected, input-driven failure: a
/// `RecoverableError` that names the path and says what to do instead, not a bare fatal
/// "unsupported language". A directory gets the pointer to `grep` / `symbols`.
#[tokio::test]
async fn position_tools_say_what_to_do_for_a_directory_or_a_non_source_path() {
    use crate::error::RecoverableError;
    use crate::tools::symbol::references::References;
    use crate::tools::symbol::symbol_at::SymbolAt;
    use crate::tools::symbol::Symbols;

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("some_dir")).unwrap();
    std::fs::write(dir.path().join("notes.txt"), "x").unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);

    let calls = [
        (
            "references",
            References
                .call(json!({ "symbol": "Whatever", "path": "some_dir" }), &ctx)
                .await,
        ),
        (
            "references",
            References
                .call(json!({ "symbol": "Whatever", "path": "notes.txt" }), &ctx)
                .await,
        ),
        (
            "symbol_at",
            SymbolAt
                .call(json!({ "path": "some_dir", "line": 1 }), &ctx)
                .await,
        ),
        (
            "symbol_at",
            SymbolAt
                .call(json!({ "path": "notes.txt", "line": 1 }), &ctx)
                .await,
        ),
    ];
    // `fetch_hover` and `list_overview` carry their own call of the helper: the default
    // `symbol_at` call above reaches only `fetch_definition`.
    let hover = SymbolAt
        .call(
            json!({ "path": "notes.txt", "line": 1, "fields": ["hover"] }),
            &ctx,
        )
        .await;
    let overview = Symbols.call(json!({ "path": "notes.txt" }), &ctx).await;
    let calls = calls
        .into_iter()
        .chain([("symbol_at hover", hover), ("symbols", overview)])
        .collect::<Vec<_>>();
    let expected_path = [
        "some_dir",
        "notes.txt",
        "some_dir",
        "notes.txt",
        "notes.txt",
        "notes.txt",
    ];

    for (i, (tool, res)) in calls.into_iter().enumerate() {
        let err = res.unwrap_err();
        let rec = err.downcast_ref::<RecoverableError>().unwrap_or_else(|| {
            panic!(
                "{tool} on {} must be a RecoverableError; got: {err}",
                expected_path[i]
            )
        });
        assert!(
            rec.message.contains("unsupported language") && rec.message.contains(expected_path[i]),
            "{tool}: message must keep 'unsupported language' and name the path; got: {}",
            rec.message
        );
        let hint = rec.hint().unwrap_or_else(|| panic!("{tool} needs a hint"));
        if expected_path[i] == "some_dir" {
            assert!(
                hint.contains("directory") && hint.contains("symbols"),
                "{tool}: a directory hint points at symbols/grep; got: {hint}"
            );
        } else {
            assert!(
                hint.contains(".txt") && hint.contains(".rs"),
                "{tool}: a non-source hint names the extension and the supported ones; got: {hint}"
            );
        }
    }
}

#[tokio::test]
async fn symbols_search_honors_workspace_override_for_glob_path() {
    // BUG: `search_files_restricted`'s glob branch resolved via the unpinned
    // `resolve_glob` (== `resolve_glob_for(agent, None, ...)`), while the
    // non-glob branch right next to it (and the `Symbols::call` caller) both
    // correctly pin via `require_project_root_for`/`resolve_glob_for`. Pin
    // workspace A (which has the marker) while the default project is B
    // (which does not), and assert the glob resolves against A rather than
    // erroring "no files matched" against B.
    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir_b.path().join(".codescout")).unwrap();
    // Marker exists ONLY in pinned workspace A, NOT in default workspace B.
    std::fs::write(dir_a.path().join("pin_marker.txt"), "x").unwrap();
    let root_a = std::fs::canonicalize(dir_a.path()).unwrap();

    // Default (unpinned) project is B; pin THIS request to A.
    let agent = Agent::new(Some(dir_b.path().to_path_buf())).await.unwrap();
    let mut ctx = test_ctx_with_agent(agent);
    ctx.workspace_override = Some(root_a);

    let result = Symbols
        .call(json!({ "name": "Whatever", "path": "*.txt" }), &ctx)
        .await;

    assert!(
        result.is_ok(),
        "glob path pinned to workspace A must resolve against A (which has \
         pin_marker.txt), not the session-default B (which has none); got: {:?}",
        result.err()
    );
}

fn test_ctx_with_agent(agent: Agent) -> ToolContext {
    ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    }
}

/// Every `(action, param)` pair `edit_code` refuses at runtime must be advertised as
/// required in the schema — and every pair listed here must really still be refused.
///
/// Both halves are asserted, separately and in that order. The first loop **executes**
/// the runtime rather than reading a constant, so this table cannot quietly drift from
/// `call()`: delete a check there and the assertion fails rather than the table silently
/// describing a rule that no longer exists.
///
/// The second half is the one that was wrong. `body` was described only by what it
/// *means* per action ("replace: new body; insert: code to inject"), which reads as an
/// optional convenience; `new_name` said `"rename only"` — a phrase this same tool uses
/// for `attributes` and `position`, both genuinely optional. The phrase marks scope, not
/// obligation, so it could not tell a reader which kind they had.
///
/// Measured 2026-08-15 over the live call log: params that are required but advertised
/// optional are **41% of all schema errors**, the largest single class.
/// See `docs/issues/archive/2026-08-15-conditionally-required-params-advertised-optional.md`.
///
/// Incidental guarantee worth keeping: the `requires '<param>'` substring asserted below
/// is what `usage::db::normalize_err_family` keys on to classify this family, so the
/// measurement that found the bug keeps working.
#[tokio::test]
async fn edit_code_advertises_every_conditionally_required_param() {
    const PAIRS: &[(&str, &str)] = &[
        ("rename", "new_name"),
        ("replace", "body"),
        ("insert", "body"),
    ];

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);
    let schema = EditCode.input_schema();

    for (action, param) in PAIRS {
        let err = EditCode
            .call(
                json!({"symbol": "f", "path": "src/lib.rs", "action": action}),
                &ctx,
            )
            .await
            .expect_err("omitting a conditionally-required param must be refused");
        assert!(
            err.to_string().contains(&format!("requires '{param}'")),
            "runtime must still refuse action='{action}' without `{param}`; got: {err}"
        );

        let desc = schema["properties"][param]["description"]
            .as_str()
            .unwrap_or_else(|| panic!("`{param}` has no description to check"));
        assert!(
            desc.contains("REQUIRED"),
            "`{param}` is a precondition and the schema must say so, not merely describe \
             what it means: {desc}"
        );
        assert!(
            desc.contains(action),
            "`{param}`'s description must name action '{action}' as one that requires it: \
             {desc}"
        );
    }
}

/// The two sibling-vocabulary aliases, asserted without needing a live LSP edit.
///
/// `symbols` — the tool Iron Law 1 routes discovery through — calls the symbol
/// address `name_path`, while `edit_code` calls it `symbol`; `edit_file`'s markdown grammar and
/// `doc(update)` call the payload `content`, while `edit_code` calls it `body`.
/// Callers copy a whole call shape from one tool to the next, so each mismatch cost a
/// refused call on the prescribed find-then-edit path.
///
/// The trick here is to assert on WHICH precondition fails: a call carrying
/// `name_path` must get past address resolution and complain about the *body*
/// instead. That proves the alias resolved without depending on a successful
/// language-server round-trip.
/// docs/issues/archive/2026-08-17-symbol-addressing-and-replacement-params-differ-across-sibling-edit-tools.md
#[tokio::test]
async fn edit_code_accepts_the_sibling_tools_names_for_symbol_and_body() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);

    // `name_path` fills the symbol slot.
    let msg = EditCode
        .call(
            json!({"name_path": "f", "path": "src/lib.rs", "action": "replace"}),
            &ctx,
        )
        .await
        .expect_err("no body was passed, so the call must still be refused")
        .to_string();
    assert!(
        !msg.contains("missing 'symbol'"),
        "`name_path` must be accepted as an alias for `symbol`; got: {msg}"
    );
    assert!(
        msg.contains("requires 'body'"),
        "with the address resolved, the call should reach the NEXT precondition — \
         that is what shows the alias took effect rather than the call failing \
         earlier for its own reasons; got: {msg}"
    );

    // ...and `content` fills the body slot, so that precondition stops firing.
    let msg = EditCode
        .call(
            json!({"symbol": "f", "path": "src/lib.rs", "action": "replace",
                   "content": "pub fn f() { let _unused = 1; }"}),
            &ctx,
        )
        .await
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(
        !msg.contains("requires 'body'"),
        "`content` must be accepted as an alias for `body`; got: {msg}"
    );
}

/// A refusal has to teach the alias, or the alias only helps callers who already
/// know it exists — which is nobody, since the mistake is made by callers reasoning
/// from the sibling tool.
///
/// This test used to also assert that the SCHEMA prose (the `symbol` and `body`
/// property descriptions) named `name_path` / `content` — "so a caller can
/// discover them without first triggering a refusal." Amendment 2026-09-10 to
/// `docs/boxes/knowledge/adr/2026-11-23-a-tool-repairs-an-input-with-one-correct-reading-runs-it-and.md` did not FORBID that
/// mention — the alias name sat in a trailing sentence inside the canonical
/// property's OWN description, never as a separate schema property, so
/// `required: ["symbol", "action"]` stayed true throughout and no top-level
/// `anyOf` pressure ever existed here (unlike the path family the amendment was
/// written about). `body` itself appears in no `required` array at all — its
/// obligation is prose, via `required_for(BODY_REQUIRED_ACTIONS)`. The mention
/// was simply out of scope for Amendment 2 (which scopes itself to the path
/// family) and was deleted for consistency with its one-name-per-concept rule,
/// not because the amendment reached this file and forbade it.
///
/// Those two assertions are deleted, not weakened — discovery now happens
/// through the `corrections` advisory `call_content` attaches when
/// `param_aliases()` rewrites `name_path` or `content` onto the canonical key.
/// That is a DIFFERENT teaching channel for a different audience, not a
/// strictly-better replacement for the same one: the advisory fires only on a
/// call that already sent the alias, so it never helps a caller who has not yet
/// guessed one; the (deleted) schema mention only ever helped a caller reading
/// the schema cold, before making any call at all. Each covers a moment the
/// other does not.
///
/// The two refusal assertions below stay, but not for the reason a prior version
/// of this comment claimed. **That claim was false and has been corrected**: it
/// said these assertions "check what `require_str_param_or_hint` itself names as
/// its own accept-list at the layer that emits it" and therefore "cannot go
/// stale relative to the thing it describes." Checked against the function
/// (`src/tools/core/params.rs:139-159`): `require_str_param_or_hint` never reads
/// its `aliases` slice to build either the error or the hint. The error is the
/// generic `format!("missing '{name}' parameter", ...)`, naming nothing from
/// `aliases`; the hint is whatever literal string the CALLER passed in, verbatim
/// — here, a hand-written sentence in `edit_code.rs`'s `call()` (naming
/// `name_path`) and the separate `BODY_PARAM_HINT` const (naming `content`).
/// Both merely agree with the real accept-lists (`&["name_path"]`, the alias
/// driving `content`) TODAY. Nothing ties them together: shrinking either
/// accept-list to `&[]` would leave the hand-written hint still naming the old
/// alias, and both assertions below would stay green regardless.
///
/// The rule this comment now follows, replacing the false one above:
/// **a refusal may MENTION an alias; it may not ENUMERATE the alias set.** A hint
/// string is free to name one specific alias by hand, same as any other prose,
/// and that is all these two assertions verify — that the two hand-written hints
/// still contain the words `name_path` and `content`. Neither assertion, and
/// nothing in `require_str_param_or_hint`, derives that mention from the live
/// accept-list, so neither can catch the accept-list and the hint drifting apart.
#[tokio::test]
async fn edit_code_refusals_name_the_accepted_aliases() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);

    let msg = EditCode
        .call(json!({"path": "src/lib.rs", "action": "remove"}), &ctx)
        .await
        .expect_err("omitting the symbol must be refused")
        .to_string();
    assert!(
        msg.contains("name_path"),
        "the missing-symbol refusal must name the accepted alias; got: {msg}"
    );

    let msg = EditCode
        .call(
            json!({"symbol": "f", "path": "src/lib.rs", "action": "insert"}),
            &ctx,
        )
        .await
        .expect_err("omitting the body must be refused")
        .to_string();
    assert!(
        msg.contains("content"),
        "the missing-body refusal must name the accepted alias; got: {msg}"
    );
}

#[tokio::test]
async fn symbols_overview_scope_libraries_includes_library_files() {
    let project_dir = tempdir().unwrap();
    std::fs::create_dir_all(project_dir.path().join(".codescout")).unwrap();
    let lib_dir = tempdir().unwrap();
    let lib_src = lib_dir.path().join("src");
    std::fs::create_dir_all(&lib_src).unwrap();
    std::fs::write(lib_src.join("lib.rs"), "pub fn hello() {}\n").unwrap();

    let agent = Agent::new(Some(project_dir.path().to_path_buf()))
        .await
        .unwrap();
    {
        let mut inner = agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "testlib".to_string(),
            lib_dir.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
    }

    let ctx = test_ctx_with_agent(agent);
    let tool = Symbols;
    let result = tool
        .call(json!({"scope": "libraries"}), &ctx)
        .await
        .unwrap();

    let files = result["files"].as_array().unwrap();
    assert!(!files.is_empty(), "should find library files");
    let first_file = files[0]["file"].as_str().unwrap();
    assert!(
        first_file.starts_with("lib:testlib/"),
        "library file should have lib: prefix, got: {}",
        first_file
    );
}

#[tokio::test]
async fn symbols_overview_scope_project_excludes_libraries() {
    let project_dir = tempdir().unwrap();
    std::fs::create_dir_all(project_dir.path().join(".codescout")).unwrap();
    let lib_dir = tempdir().unwrap();
    std::fs::create_dir_all(lib_dir.path().join("src")).unwrap();
    std::fs::write(lib_dir.path().join("src/lib.rs"), "pub fn hello() {}\n").unwrap();
    std::fs::write(project_dir.path().join("main.rs"), "fn main() {}\n").unwrap();

    let agent = Agent::new(Some(project_dir.path().to_path_buf()))
        .await
        .unwrap();
    {
        let mut inner = agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "testlib".to_string(),
            lib_dir.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
    }

    let ctx = test_ctx_with_agent(agent);
    let tool = Symbols;
    let result = tool.call(json!({"scope": "project"}), &ctx).await.unwrap();

    let empty = vec![];
    let files = result["files"].as_array().unwrap_or(&empty);
    for f in files {
        let path = f["file"].as_str().unwrap();
        assert!(
            !path.starts_with("lib:"),
            "project scope should not include library files: {}",
            path
        );
    }
}

#[tokio::test]
async fn symbols_scope_libraries_searches_library_dirs() {
    let project_dir = tempdir().unwrap();
    std::fs::create_dir_all(project_dir.path().join(".codescout")).unwrap();
    let lib_dir = tempdir().unwrap();
    std::fs::create_dir_all(lib_dir.path().join("src")).unwrap();
    std::fs::write(
        lib_dir.path().join("src/lib.rs"),
        "pub fn library_unique_symbol_xyz() {}\n",
    )
    .unwrap();

    let agent = Agent::new(Some(project_dir.path().to_path_buf()))
        .await
        .unwrap();
    {
        let mut inner = agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "testlib".to_string(),
            lib_dir.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
    }

    let ctx = test_ctx_with_agent(agent);
    let tool = Symbols;
    let result = tool
        .call(
            json!({
                "name": "library_unique_symbol_xyz",
                "scope": "libraries"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    assert!(!symbols.is_empty(), "should find symbol in library");
    let file = symbols[0]["file"]
        .as_str()
        .or_else(|| result["file"].as_str())
        .unwrap();
    assert!(
        file.starts_with("lib:testlib/"),
        "file path should have lib: prefix: {}",
        file
    );
}

#[tokio::test]
async fn symbols_scope_all_searches_both() {
    let project_dir = tempdir().unwrap();
    std::fs::create_dir_all(project_dir.path().join(".codescout")).unwrap();
    let lib_dir = tempdir().unwrap();
    std::fs::write(project_dir.path().join("main.rs"), "fn project_func() {}\n").unwrap();
    std::fs::create_dir_all(lib_dir.path().join("src")).unwrap();
    std::fs::write(lib_dir.path().join("src/lib.rs"), "pub fn lib_func() {}\n").unwrap();

    let agent = Agent::new(Some(project_dir.path().to_path_buf()))
        .await
        .unwrap();
    {
        let mut inner = agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "testlib".to_string(),
            lib_dir.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
    }

    let ctx = test_ctx_with_agent(agent);
    let tool = Symbols;
    let result = tool
        .call(
            json!({
                "name": "func",
                "scope": "all"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    let files: Vec<&str> = symbols.iter().filter_map(|s| s["file"].as_str()).collect();
    assert!(
        files.iter().any(|f| f.starts_with("lib:testlib/")),
        "should include library symbol"
    );
    assert!(
        files.iter().any(|f| !f.starts_with("lib:")),
        "should include project symbol"
    );
}

#[tokio::test]
async fn symbols_scope_project_default_excludes_libraries() {
    let project_dir = tempdir().unwrap();
    std::fs::create_dir_all(project_dir.path().join(".codescout")).unwrap();
    let lib_dir = tempdir().unwrap();
    std::fs::write(project_dir.path().join("main.rs"), "fn my_func() {}\n").unwrap();
    std::fs::create_dir_all(lib_dir.path().join("src")).unwrap();
    std::fs::write(lib_dir.path().join("src/lib.rs"), "pub fn my_func() {}\n").unwrap();

    let agent = Agent::new(Some(project_dir.path().to_path_buf()))
        .await
        .unwrap();
    {
        let mut inner = agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "testlib".to_string(),
            lib_dir.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
    }

    let ctx = test_ctx_with_agent(agent);
    let tool = Symbols;
    let result = tool
        .call(
            json!({
                "name": "my_func",
                "scope": "project"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    let top_file = result["file"].as_str();
    for s in symbols {
        let file = s["file"].as_str().or(top_file).unwrap();
        assert!(
            !file.starts_with("lib:"),
            "project scope should not include library: {}",
            file
        );
    }
}

/// symbols with multiple matches returns all of them.
#[tokio::test]
async fn symbols_with_multiple_matches_returns_all() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src/a")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // Three files each defining a function named `process_*` — guarantees 3+ matches.
    std::fs::write(
        dir.path().join("src/a/alpha.rs"),
        "pub fn process_alpha() -> i32 { 1 }\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/a/beta.rs"),
        "pub fn process_beta() -> i32 { 2 }\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/a/gamma.rs"),
        "pub fn process_gamma() -> i32 { 3 }\n",
    )
    .unwrap();

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None, // no elicitation peer
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = Symbols
        .call(json!({ "name": "process" }), &ctx)
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    // With no peer, ALL matches must be returned (no disambiguation prompt).
    assert!(
        symbols.len() >= 3,
        "should return all matches when peer=None, got {} symbols: {:?}",
        symbols.len(),
        result
    );
    // The total field must also reflect >= 3 results.
    let total = result["total"].as_u64().unwrap_or(0);
    assert!(total >= 3, "total should be >= 3 with no peer, got {total}");
}

#[tokio::test]
async fn symbols_rejects_regex_alternation() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);

    let err = Symbols
        .call(json!({"name": "foo|bar"}), &ctx)
        .await
        .unwrap_err();

    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("should be RecoverableError");
    assert!(
        rec.message.contains("regex"),
        "message should mention regex, got: {}",
        rec.message
    );
    assert!(
        rec.hint().unwrap_or("").contains("grep"),
        "hint should mention grep, got: {:?}",
        rec.hint()
    );
}

#[tokio::test]
async fn symbols_rejects_regex_wildcard() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);

    let err = Symbols
        .call(json!({"name": "foo.*bar"}), &ctx)
        .await
        .unwrap_err();

    assert!(
        err.downcast_ref::<crate::error::RecoverableError>()
            .is_some(),
        "should be RecoverableError, got: {}",
        err
    );
}

#[tokio::test]
async fn symbols_allows_plain_pattern() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(dir.path().join("test.rs"), "fn my_function() {}\n").unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);

    let result = Symbols.call(json!({"name": "my_function"}), &ctx).await;
    assert!(result.is_ok(), "plain pattern should not be rejected");
}

/// The regex refusal is a property of SUBSTRING mode, so both ways of leaving
/// that mode must skip it. `exact=true` is the interesting one: it is the only
/// route to an exact lookup on a value the shape rule would otherwise read as
/// a substring pattern, and `foo|bar` has no `/` to infer from.
#[tokio::test]
async fn symbols_allows_regex_chars_in_an_exact_lookup() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);

    let via_flag = Symbols
        .call(json!({"name": "foo|bar", "exact": true}), &ctx)
        .await;
    assert!(
        via_flag.is_ok(),
        "exact=true must skip the regex check, got err: {:?}",
        via_flag.err()
    );

    // The inferred route to the same mode, so a mutation that honoured only the
    // explicit flag (or only the `/` rule) reds here rather than half-passing.
    let via_shape = Symbols.call(json!({"name": "foo|bar/baz"}), &ctx).await;
    assert!(
        via_shape.is_ok(),
        "a value containing '/' is a name-path and must skip the regex check \
         too, got err: {:?}",
        via_shape.err()
    );

    // Control: without either, the same characters ARE refused — otherwise both
    // assertions above are satisfied by a build that never refuses anything.
    let refused = Symbols.call(json!({"name": "foo|bar"}), &ctx).await;
    assert!(
        refused.is_err(),
        "control: plain substring mode must still refuse regex syntax, else the \
         two assertions above discriminate nothing: {refused:?}"
    );
}

// ── the mode selector: pattern and mode resolve in ONE step ───────────────

/// Fixture project for the four mode-selector regressions below.
///
/// FIXTURE — three load-bearing details, none of them cosmetic:
///   * `Widget` and `Widget_new` SHARE A PREFIX, which is the only reason
///     substring mode (both) and exact-name-path mode (only `Widget`) return
///     DIFFERENT answers. Rename either one and every assertion below still
///     passes while discriminating nothing.
///   * they are DIFFERENT KINDS — struct vs function — which is what lets
///     `kind="function"` name exactly one of the two. Make both functions and
///     the `kind` assertions go vacuous.
///   * there is deliberately NO `Cargo.toml`, so `workspace/symbol` yields
///     nothing and the tree-sitter fallback answers. Add one and these tests
///     start depending on whether rust-analyzer is installed and warm.
async fn widget_project_ctx() -> (tempfile::TempDir, ToolContext) {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join("src/lib.rs"),
        "pub struct Widget {}\n\npub fn Widget_new() -> Widget { Widget {} }\n",
    )
    .unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);
    (dir, ctx)
}

/// `(name, kind)` pairs from a search response, sorted — the discriminator the
/// assertions below read. Names ALONE would not separate "the struct came back"
/// from "the function came back" once a mutation drops the `kind` filter.
fn name_kind_pairs(result: &Value) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = result["symbols"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| {
                    (
                        s["name"].as_str().unwrap_or_default().to_string(),
                        s["kind"].as_str().unwrap_or_default().to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    pairs.sort();
    pairs
}

/// Baseline, and the reason the three tests after it are not vacuous: the two
/// modes must actually disagree on this fixture. Without this, a mutation that
/// made BOTH modes substring (or both exact) would leave the mode-confusion
/// tests below green — they assert about ONE mode each, and neither can see
/// that the other one moved to meet it.
#[tokio::test]
async fn the_two_modes_return_different_symbol_sets_on_this_fixture() {
    let (_dir, ctx) = widget_project_ctx().await;

    let substring = Symbols
        .call(json!({ "name": "Widget" }), &ctx)
        .await
        .unwrap();
    assert_eq!(
        name_kind_pairs(&substring),
        vec![
            ("Widget".to_string(), "Struct".to_string()),
            ("Widget_new".to_string(), "Function".to_string()),
        ],
        "name= is a substring search and must return BOTH: {substring:?}"
    );

    let exact = Symbols
        .call(json!({ "name": "Widget", "exact": true }), &ctx)
        .await
        .unwrap();
    assert_eq!(
        name_kind_pairs(&exact),
        vec![("Widget".to_string(), "Struct".to_string())],
        "exact=true is an exact name-path lookup and must return ONLY the struct: {exact:?}"
    );
}

/// The defect: the mode used to be read off which keys were PRESENT, while the
/// pattern came from a separate precedence chain — so a key that lost the race
/// still flipped the mode. `name` supplies the pattern here, so the call is a
/// substring search and the regex refusal must fire; the `symbol` key
/// contributes no value and must therefore contribute no behaviour either.
///
/// Before the fix this returned `Ok` with zero matches — a plausible answer,
/// not an error, which is why nothing downstream noticed.
///
/// `symbol` is now a declared ALIAS of `name`, so reaching `call()` raw it is
/// an unread key rather than a losing contender — which is what the test pins:
/// no key other than `name` may reach the mode.
#[tokio::test]
async fn a_stray_symbol_key_cannot_suppress_the_regex_refusal() {
    let (_dir, ctx) = widget_project_ctx().await;

    let err = Symbols
        .call(json!({ "name": "Widget|Gadget", "symbol": "x" }), &ctx)
        .await
        .expect_err(
            "`name` supplied the pattern, so this is a substring search and the regex \
             alternation must be refused; a stray `symbol` key must not flip the mode",
        );

    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("should be RecoverableError");
    assert!(
        rec.message.contains("regex"),
        "message should mention regex, got: {}",
        rec.message
    );
}

/// Same defect, second consequence: the stray key used to silently discard the
/// `kind` filter. Before the fix this returned the STRUCT — `kind="function"`
/// dropped on the floor and the predicate switched to exact matching — for a
/// call whose pattern came from `name`.
#[tokio::test]
async fn a_stray_symbol_key_cannot_discard_the_kind_filter() {
    let (_dir, ctx) = widget_project_ctx().await;

    let result = Symbols
        .call(
            json!({ "name": "Widget", "kind": "function", "symbol": "zzz-no-such-symbol" }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(
        name_kind_pairs(&result),
        vec![("Widget_new".to_string(), "Function".to_string())],
        "`name` supplied the pattern, so this is a substring search with kind=function \
         applied; a stray `symbol` key must neither flip the mode nor drop `kind`. \
         Got: {result:?}"
    );
}

/// `kind` now applies in BOTH modes. It used to be discarded outright whenever
/// exact-name-path mode was active, which is what made the mode flip above a
/// SILENT filter drop rather than a visible one.
///
/// Both directions in one test on purpose: the negative alone is monotone under
/// "the filter rejects everything", and the positive alone is monotone under
/// "the filter is ignored". Neither fires in the other's direction.
#[tokio::test]
async fn kind_filters_an_exact_name_path_lookup_in_both_directions() {
    let (_dir, ctx) = widget_project_ctx().await;

    let matching_kind = Symbols
        .call(
            json!({ "name": "Widget", "exact": true, "kind": "struct" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(
        name_kind_pairs(&matching_kind),
        vec![("Widget".to_string(), "Struct".to_string())],
        "a kind that MATCHES must not filter the symbol out: {matching_kind:?}"
    );

    let wrong_kind = Symbols
        .call(
            json!({ "name": "Widget", "exact": true, "kind": "function" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(
        name_kind_pairs(&wrong_kind),
        Vec::<(String, String)>::new(),
        "`Widget` is a struct, so kind=function must filter it out rather than being \
         silently ignored: {wrong_kind:?}"
    );
}

/// The alias layer's half of the collapse, seen from `call()`'s side: after
/// `call_content`'s rewrite the tool can only observe `name`, so a raw
/// `query`/`symbol`/`name_path` key reaching `call()` directly — which every
/// test that drives `Symbols.call` does — is NOT a name argument and falls
/// through to the path OVERVIEW.
///
/// The discriminator is deliberately a pattern that matches NOTHING, because the
/// shape keys do not separate the two: single-file overview and single-file
/// search both return `file` and `symbols`. What separates them is that a search
/// FILTERS and an overview does not — which is also precisely the silent failure
/// mode this pins. A test that forgot the rename would keep passing while
/// measuring a directory listing, since the overview returns the symbols it was
/// looking for no matter what it asked for.
#[tokio::test]
async fn a_raw_alias_key_reaching_call_directly_is_not_a_name_argument() {
    let (_dir, ctx) = widget_project_ctx().await;

    // Control: the canonical key filters, so a pattern matching nothing yields
    // nothing. Without this the assertions below separate nothing.
    let search = Symbols
        .call(
            json!({ "name": "zzz-no-such-symbol", "path": "src/lib.rs" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(
        name_kind_pairs(&search),
        Vec::<(String, String)>::new(),
        "control: `name` is a SEARCH and must filter everything out here: {search:?}"
    );

    for alias in ["query", "symbol", "name_path"] {
        let result = Symbols
            .call(
                json!({ alias: "zzz-no-such-symbol", "path": "src/lib.rs" }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            name_kind_pairs(&result),
            vec![
                ("Widget".to_string(), "Struct".to_string()),
                ("Widget_new".to_string(), "Function".to_string()),
            ],
            "`{alias}` is an alias `call_content` rewrites, not a parameter `call()` \
             reads; reaching `call()` raw it must dispatch to the unfiltered path \
             OVERVIEW. Got: {result:?}"
        );
    }
}

// ── exact matches lead the result list ────────────────────────────────────

/// Fixture for the exact-match ranking, ONE file so the pre-sort order is the
/// deterministic declaration order of a single tree-sitter walk (several files
/// are collected from a `JoinSet` and arrive in whatever order they finish).
///
/// FIXTURE — three load-bearing details:
///   * `Widget` is declared **LAST**. Scan order and rank order therefore
///     DISAGREE, which is the only reason these assertions can see the sort at
///     all. Move `Widget` to the top of the file and every assertion below
///     still passes with the ranking deleted.
///   * `GadgetWidget` and `WidgetFactory` carry `Widget` as a SUFFIX and a
///     PREFIX respectively, so a rule that ranked by match position rather
///     than by exactness could not masquerade as this one.
///   * no `Cargo.toml`, so `workspace/symbol` yields nothing and the
///     tree-sitter fallback answers — same reason as `widget_project_ctx`.
///
/// **Why a synthetic project rather than this repo, and it is not fastidiousness.**
/// `search_project_symbols` gates its tree-sitter fallback on
/// `if matches.is_empty()` — ALL-or-nothing, evaluated after `name_ok` filtering —
/// so a WARM rust-analyzer suppresses the fallback and a COLD one does not, and
/// the two see different file sets (rust-analyzer indexes workspace members only;
/// the walk covers every `ignore`-walked source file, `tests/fixtures/*`'s own
/// cargo projects included). A project-wide ordering assertion therefore depends
/// on indexing state at call time and reads as a flake when it moves. Here the
/// LSP branch is empty by construction, so exactly one population can answer.
/// The `names.len() == 3` control below is what turns a violated assumption into
/// a RED that names it, rather than a silent pass on a narrower population.
async fn ranking_project_ctx() -> (tempfile::TempDir, ToolContext) {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join("src/lib.rs"),
        "pub struct GadgetWidget {}\n\npub struct WidgetFactory {}\n\npub struct Widget {}\n",
    )
    .unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);
    (dir, ctx)
}

/// Names in the order the response lists them — NOT sorted, unlike
/// `name_kind_pairs`. The order is the whole claim here.
fn names_in_order(result: &Value) -> Vec<String> {
    result["symbols"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| s["name"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// `symbol` collapsing into `name` turns every exact `symbols(symbol="Tool")`
/// lookup into a substring search, so the exact hits have to LEAD or the
/// collapse is a silent quality regression for callers who never asked for a
/// substring search. Measured on the live tree before this landed:
/// `symbols(symbol="Tool")` returned 2 hits, both named exactly `Tool`;
/// `symbols(name="Tool")` returned 26 across 15 files with neither exact hit
/// first.
///
/// The ordering claim is stated RELATIVELY — every exact match precedes every
/// substring-only match — rather than as a member list, so it survives the
/// population moving underneath it. The absolute count sits beside it as a
/// control, where a population change reds with a message instead of quietly
/// satisfying a narrower claim.
///
/// Both halves are needed, because each alone is monotone in a direction the
/// other is not: the ordering property survives a sort that drops everything
/// else, and the count survives the sort being deleted entirely.
#[tokio::test]
async fn an_exact_name_match_leads_the_substring_results() {
    let (_dir, ctx) = ranking_project_ctx().await;

    let result = Symbols
        .call(json!({ "name": "Widget" }), &ctx)
        .await
        .unwrap();

    let names = names_in_order(&result);
    assert_eq!(
        names.len(),
        3,
        "control: all three substring matches must still be returned — a ranking \
         that also FILTERS is not what is being asked for, and a count other than \
         3 means the population moved (see `ranking_project_ctx`) rather than that \
         the sort broke: {result:?}"
    );
    let last_exact = names.iter().rposition(|n| n == "Widget");
    let first_substring = names.iter().position(|n| n != "Widget");
    assert!(
        last_exact < first_substring,
        "every exact name match must precede every substring-only match; got \
         {names:?}"
    );
}

/// The ranking's load-bearing consequence, and the one an agent can actually
/// observe: `OutputGuard::cap_items` truncates, so an unranked exact match that
/// sorts below the cap is EVICTED from the response entirely — the answer the
/// caller asked for, dropped in favour of substring noise.
///
/// `limit=1` is the cap. Without the sort the served row is the first-declared
/// substring match; with it, the exact one.
#[tokio::test]
async fn a_capped_result_serves_the_exact_match_rather_than_evicting_it() {
    let (_dir, ctx) = ranking_project_ctx().await;

    let result = Symbols
        .call(json!({ "name": "Widget", "limit": 1 }), &ctx)
        .await
        .unwrap();

    assert_eq!(
        result["total"].as_u64(),
        Some(3),
        "control: the cap must be TRUNCATING, not filtering the pool — if total \
         is not 3 this test is measuring a search that found less, not a cap: \
         {result:?}"
    );
    assert_eq!(
        names_in_order(&result),
        vec!["Widget".to_string()],
        "one row survives the cap and it must be the exact match, not the \
         first-declared substring hit: {result:?}"
    );
}

/// A directory of `files` Rust files, each with 30 functions named `probe_…`.
fn write_probe_functions(dir: &std::path::Path, files: usize) {
    std::fs::create_dir_all(dir).unwrap();
    for f in 0..files {
        let text: String = (0..30)
            .map(|i| format!("pub fn probe_{f}_{i}() {{}}\n"))
            .collect();
        std::fs::write(dir.join(format!("f{f}.rs")), text).unwrap();
    }
}

/// The walks stop once the search pool is full, so `total` and `by_file` then count the pool. They
/// were printed as exact: `limit=2` said 55 matches where `limit=500` said 1378.
// mutation: drop the flag of the project walk, or set it when the walk read every file.
#[tokio::test]
async fn a_total_from_a_project_walk_cut_at_the_pool_cap_is_a_floor() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    write_probe_functions(&dir.path().join("src"), 4);
    let ctx = test_ctx_with_agent(Agent::new(Some(dir.path().to_path_buf())).await.unwrap());
    let search = |limit: usize| {
        let ctx = &ctx;
        async move {
            Symbols
                .call(json!({ "name": "probe", "limit": limit }), ctx)
                .await
                .unwrap()
        }
    };

    let cut = search(2).await;
    assert_eq!(cut["total"], 60, "two of the four files fill the pool");
    assert_eq!(cut["overflow"]["total_is_lower_bound"], true, "{cut}");
    let text = Symbols.format_compact(&cut).unwrap();
    assert!(text.contains("showing 2 of at least 60"), "{text}");

    // The control: a pool that holds every match gives an exact total, with an overflow too.
    let whole = search(119).await;
    assert_eq!(whole["total"], 120);
    assert!(
        whole["overflow"].is_object() && whole["overflow"].get("total_is_lower_bound").is_none(),
        "{}",
        whole["overflow"]
    );
}

/// A project-wide search whose per-file pass ran out of its time budget holds a part of the matches.
/// It said so only for a zero.
// mutation: drop the flag of the per-file pass, or say it only when the result is paged.
#[tokio::test]
async fn a_project_wide_search_cut_by_its_budget_says_so_with_matches() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let mut client = MockLspClient::new().with_workspace_symbols_error("Method not found");
    for name in ["a.css", "b.css"] {
        let file = root.join(name);
        std::fs::write(&file, ".card-1 {}\n.card-2 {}\n").unwrap();
        let rule = |line: u32| crate::symbol_model::SymbolInfo {
            name: format!(".card-{}", line + 1),
            name_path: format!(".card-{}", line + 1),
            kind: crate::symbol_model::SymbolKind::Class,
            file: file.clone(),
            start_line: line,
            end_line: line,
            start_col: 0,
            children: vec![],
            range_start_line: None,
            detail: None,
        };
        client = client.with_symbols(&file, vec![rule(0), rule(1)]);
    }
    let ctx = path_scoped_ctx(dir.path(), MockLspProvider::with_client(client)).await;
    let search = |limit: usize| {
        let ctx = &ctx;
        async move {
            Symbols
                .call(json!({ "name": "card", "limit": limit }), ctx)
                .await
                .unwrap()
        }
    };

    // The control: within its budget the count is exact.
    let whole = search(1).await;
    assert_eq!(whole["total"], 4, "{whole}");
    assert!(
        whole["overflow"].get("total_is_lower_bound").is_none(),
        "{whole}"
    );
    assert!(whole.get("completeness_warning").is_none(), "{whole}");

    // A budget of 0 searches exactly one file.
    super::symbols::PER_FILE_PASS_BUDGET_MS.set(Some(0));
    for (limit, paged) in [(1, true), (50, false)] {
        let cut = search(limit).await;
        assert_eq!(cut["total"], 2, "limit={limit}: {cut}");
        assert_eq!(
            cut["overflow"]["total_is_lower_bound"] == true,
            paged,
            "limit={limit}: {cut}"
        );
        let text = Symbols.format_compact(&cut).unwrap();
        assert!(
            text.contains("ran out of its time budget") && text.contains("more matches"),
            "limit={limit}: {text}"
        );
    }
}

/// The pointer after a zero counts the same pool, so its counts are floors too.
// mutation: drop the flag in `found_elsewhere`, or print it without the mark.
#[tokio::test]
async fn the_counts_of_a_pointer_elsewhere_are_floors_when_the_pool_is_cut() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    write_probe_functions(&dir.path().join("src"), 4);
    std::fs::create_dir_all(dir.path().join("other")).unwrap();
    std::fs::write(dir.path().join("other/o.rs"), "fn beta() {}\n").unwrap();
    let client = crate::lsp::mock::MockLspClient::new();
    let ctx = path_scoped_ctx(
        dir.path(),
        crate::lsp::mock::MockLspProvider::with_client(client),
    )
    .await;
    for (limit, floor) in [(2, true), (119, false)] {
        let result = Symbols
            .call(
                json!({ "name": "probe", "path": "other", "limit": limit }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(result["total"], 0, "{result}");
        let text = Symbols.format_compact(&result).unwrap();
        assert_eq!(text.contains("(30+)"), floor, "limit={limit}: {text}");
        assert_eq!(text.contains("(30)"), !floor, "limit={limit}: {text}");
        assert_eq!(
            text.contains("maybe others"),
            floor,
            "limit={limit}: {text}"
        );
    }
}

/// The library walk has its own stop at twice the pool cap.
// mutation: drop the flag of the library walk.
#[tokio::test]
async fn a_total_from_a_library_walk_cut_at_the_pool_cap_is_a_floor() {
    let project_dir = tempdir().unwrap();
    std::fs::create_dir_all(project_dir.path().join(".codescout")).unwrap();
    let lib_dir = tempdir().unwrap();
    write_probe_functions(&lib_dir.path().join("src"), 5);
    let agent = Agent::new(Some(project_dir.path().to_path_buf()))
        .await
        .unwrap();
    {
        let mut inner = agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "testlib".to_string(),
            lib_dir.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
    }
    let ctx = test_ctx_with_agent(agent);
    for (limit, total, floor) in [(2, 120, true), (149, 150, false)] {
        let result = Symbols
            .call(
                json!({ "name": "probe", "scope": "libraries", "limit": limit }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(result["total"], total, "limit={limit}");
        assert_eq!(
            result["overflow"]["total_is_lower_bound"] == true,
            floor,
            "limit={limit}: {}",
            result["overflow"]
        );
    }
}

/// The header is the line a reader anchors on, so it carries the marker as `grep`'s does.
// mutation: print the plain noun, or the bare count of the files past the breakdown.
#[test]
fn a_floor_total_is_marked_in_the_header_and_the_file_breakdown() {
    let mut result = json!({
        "symbols": [
            { "name": "a", "kind": "Function", "file": "a.rs", "start_line": 1, "end_line": 1 }
        ],
        "total": 55,
        "files_count": 19,
        "overflow": {
            "shown": 1, "total": 55, "hint": "h", "by_file": [["a.rs", 4]],
            "by_file_overflow": 4, "total_is_lower_bound": true
        }
    });
    let text = format_search_symbols(&result);
    assert!(
        text.starts_with("55 matches (capped) in 19 files"),
        "{text}"
    );
    assert!(text.contains("4+ more file(s)"), "{text}");
    result["overflow"]
        .as_object_mut()
        .unwrap()
        .remove("total_is_lower_bound");
    let text = format_search_symbols(&result);
    assert!(text.starts_with("55 matches in 19 files"), "{text}");
    assert!(text.contains("4 more file(s)"), "{text}");
}

/// The ranking is a REORDER, never a filter: a search whose pattern matches
/// nothing exactly must still return every substring hit, in scan order.
///
/// Without this, a `relevance_rank` that dropped non-exact matches — or a sort
/// keyed on something that panics on a missing `name` — would be invisible to
/// the two tests above, both of which contain an exact match by construction.
#[tokio::test]
async fn a_search_with_no_exact_match_is_unchanged_by_the_ranking() {
    let (_dir, ctx) = ranking_project_ctx().await;

    let result = Symbols
        .call(json!({ "name": "idget" }), &ctx)
        .await
        .unwrap();

    assert_eq!(
        names_in_order(&result),
        vec![
            "GadgetWidget".to_string(),
            "WidgetFactory".to_string(),
            "Widget".to_string(),
        ],
        "no exact match: every hit keeps its scan position — declaration order \
         in the single fixture file: {result:?}"
    );
}

#[test]
fn find_split_point_collapses_single_child_chain() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    // a/ → b/ → c/ (three files directly in c/) — should collapse to c/
    std::fs::create_dir_all(root.join("a/b/c")).unwrap();
    for i in 0..3 {
        std::fs::write(root.join(format!("a/b/c/file{i}.rs")), "").unwrap();
    }
    let split = find_split_point(root, &Walks::new(&CancellationToken::new()));
    assert_eq!(split, root.join("a/b/c"));
}

#[test]
fn find_split_point_stops_at_branch() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("a/b")).unwrap();
    std::fs::create_dir_all(root.join("a/c")).unwrap();
    std::fs::write(root.join("a/b/file.rs"), "").unwrap();
    std::fs::write(root.join("a/c/file.rs"), "").unwrap();
    let split = find_split_point(root, &Walks::new(&CancellationToken::new()));
    assert_eq!(split, root.join("a"), "should stop at branching dir");
}

#[test]
fn find_split_point_stops_when_dir_has_direct_files() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    // a/ has one child b/ but also a direct source file — stop here
    std::fs::create_dir_all(root.join("a/b")).unwrap();
    std::fs::write(root.join("a/root.rs"), "").unwrap();
    std::fs::write(root.join("a/b/file.rs"), "").unwrap();
    let split = find_split_point(root, &Walks::new(&CancellationToken::new()));
    assert_eq!(split, root.join("a"), "mixed dir stops descent");
}

#[test]
fn count_files_by_subdir_groups_and_sorts() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("sub_a")).unwrap();
    for i in 0..3 {
        std::fs::write(root.join(format!("sub_a/file{i}.rs")), "").unwrap();
    }
    std::fs::create_dir_all(root.join("sub_b")).unwrap();
    for i in 0..5 {
        std::fs::write(root.join(format!("sub_b/file{i}.rs")), "").unwrap();
    }
    // 1 file directly in root (counted in total, not in subdirs)
    std::fs::write(root.join("root.rs"), "").unwrap();

    let (total, subdirs) =
        count_files_by_subdir(root, root, &Walks::new(&CancellationToken::new()));

    assert_eq!(total, 9);
    assert_eq!(subdirs.len(), 2);
    assert!(subdirs[0].0.contains("sub_b"), "largest subdir first");
    assert_eq!(subdirs[0].1, 5);
    assert!(subdirs[1].0.contains("sub_a"));
    assert_eq!(subdirs[1].1, 3);
}

#[test]
fn count_files_by_subdir_collapses_passthrough() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    // kotlin/ → edu/ → planner/ → [api/(3), domain/(2)]
    for (sub, n) in &[("api", 3usize), ("domain", 2)] {
        std::fs::create_dir_all(root.join(format!("kotlin/edu/planner/{sub}"))).unwrap();
        for i in 0..*n {
            std::fs::write(root.join(format!("kotlin/edu/planner/{sub}/f{i}.rs")), "").unwrap();
        }
    }
    let (total, subdirs) = count_files_by_subdir(
        root,
        &root.join("kotlin"),
        &Walks::new(&CancellationToken::new()),
    );
    assert_eq!(total, 5);
    assert_eq!(subdirs.len(), 2, "collapsed to planner/ children, not edu/");
    assert!(subdirs[0].0.contains("api"), "api (3) before domain (2)");
    assert_eq!(subdirs[0].1, 3);
}

#[test]
fn count_files_by_subdir_flat_dir_returns_empty_subdirs() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for i in 0..4 {
        std::fs::write(root.join(format!("file{i}.rs")), "").unwrap();
    }
    let (total, subdirs) =
        count_files_by_subdir(root, root, &Walks::new(&CancellationToken::new()));
    assert_eq!(total, 4);
    assert!(subdirs.is_empty());
}

#[test]
fn count_files_by_subdir_ignores_non_source_files() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("sub/README.md"), "").unwrap(); // ignored
    std::fs::write(root.join("sub/build.rs"), "").unwrap(); // counted
    let (total, _subdirs) =
        count_files_by_subdir(root, root, &Walks::new(&CancellationToken::new()));
    assert_eq!(total, 1, "markdown should not be counted as source");
}

#[test]
fn ast_class_names_for_dir_extracts_class_like_symbols() {
    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("types.rs"),
        r#"
struct Foo { x: i32 }
struct Bar;
enum Baz { A, B }
fn not_a_class() {}
const SKIP: i32 = 1;
"#,
    )
    .unwrap();
    std::fs::write(dir.path().join("README.md"), "# hi").unwrap();

    let names = ast_class_names_for_dir(dir.path(), &Walks::new(&CancellationToken::new()));

    assert!(names.contains(&"Foo".to_string()));
    assert!(names.contains(&"Bar".to_string()));
    assert!(names.contains(&"Baz".to_string()));
    assert!(!names.contains(&"not_a_class".to_string()));
    assert!(!names.contains(&"SKIP".to_string()));
    // sorted
    assert_eq!(names, {
        let mut v = names.clone();
        v.sort();
        v
    });
}

#[test]
fn ast_class_names_for_dir_does_not_recurse_into_subdirs() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/deep.rs"), "struct DeepClass;").unwrap();
    std::fs::write(dir.path().join("top.rs"), "struct TopClass;").unwrap();

    let names = ast_class_names_for_dir(dir.path(), &Walks::new(&CancellationToken::new()));

    assert!(names.contains(&"TopClass".to_string()));
    assert!(!names.contains(&"DeepClass".to_string()));
}

/// Each step of the directory overview looks at its token: the first half shows what the same call
/// finds when nothing cancelled it.
// mutation: `walker.flatten()` in place of `walks.entries(walker)`, at each of its uses.
#[test]
fn each_step_of_the_directory_overview_reads_nothing_after_a_cancel() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("a/b")).unwrap();
    std::fs::write(root.join("a/b/f.rs"), "struct Foo;").unwrap();
    let libs = [("lib".to_string(), root.join("a/b"))];
    let stop = CancellationToken::new();
    let walks = Walks::new(&stop);
    let run = || {
        (
            find_split_point(root, &walks),
            count_files_by_subdir(root, &root.join("a/b"), &walks).0,
            ast_class_names_for_dir(&root.join("a/b"), &walks).len(),
            overview_files(root, Some(root), &[], &walks).len(),
            overview_files(root, None, &libs, &walks).len(),
        )
    };
    assert_eq!(run(), (root.join("a/b"), 1, 1, 1, 1));
    stop.cancel();
    assert_eq!(run(), (root.to_path_buf(), 0, 0, 0, 0));
}

/// The full listing keeps source files only. Git ignore rules hold for the project and not for a
/// library.
// mutation: in `overview_files`, swap either `git_ignore` value, or drop the language filter.
#[test]
fn overview_files_obeys_git_ignore_in_the_project_only() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join(".git")).unwrap();
    std::fs::write(root.join(".gitignore"), "skipped.rs\n").unwrap();
    for name in ["kept.rs", "skipped.rs", "data.bin"] {
        std::fs::write(root.join(name), "").unwrap();
    }
    let shown = |dir, libs: &[(String, PathBuf)]| {
        let files = overview_files(root, dir, libs, &Walks::new(&CancellationToken::new()));
        let mut shown: Vec<String> = files.into_iter().map(|(shown, _)| shown).collect();
        shown.sort();
        shown
    };
    assert_eq!(shown(Some(root), &[]), ["kept.rs"]);
    let libs = [("lib".to_string(), root.to_path_buf())];
    assert_eq!(
        shown(None, &libs),
        ["lib:lib/kept.rs", "lib:lib/skipped.rs"]
    );
}

/// The overview parses the files of each subdirectory off the async worker, and stops with the
/// call. Its own test: in `list_overview` the count walks the same tree first.
// mutation: run `class_overview_rows` inline, or with a token of its own.
#[test]
fn a_dropped_class_overview_stops_its_walk() {
    let dir = tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    for sub in ["a", "b"] {
        std::fs::create_dir(root.join(sub)).unwrap();
        for i in 0..3 {
            std::fs::write(root.join(format!("{sub}/f{i}.rs")), "struct Foo;").unwrap();
        }
    }
    let rows = class_overview_rows(root.clone(), vec![("a".into(), 3), ("b".into(), 3)]);
    let entries = crate::tools::blocking::held_walk::entries_after_a_drop(&root, rows);
    assert_eq!(entries, 1, "the walk went on after the drop");
}

/// The overview that `input` asks for: its JSON, its text, and the cause that the call recorded.
#[cfg(unix)]
async fn overview_with_cause(
    ctx: &ToolContext,
    input: Value,
) -> (
    Value,
    String,
    Option<crate::usage::completeness_cause::Cause>,
) {
    use crate::usage::completeness_cause::CAUSE_SINK;
    CAUSE_SINK
        .scope(std::cell::RefCell::new(None), async move {
            let got = Symbols.call(input, ctx).await.unwrap();
            let text = Symbols.format_compact(&got).unwrap();
            (got, text, CAUSE_SINK.with(|s| *s.borrow()))
        })
        .await
}

/// Each form of the overview says below its header how many entries it could not read, a source file
/// that it opens included, and records the cause. It is quiet while everything was read, and then a
/// malformed pattern in an ignore file above the project is no unread entry.
// mutation: drop one call of `warn_of_unread`, or its `record`; in `warn_of_unread`, drop the early
// return; drop one use of `can_read`; in the listing, count the unread files in a number; in
// `format_overview_symbols`, put `overflow_head` in place of `overview_head`.
#[cfg(unix)]
#[tokio::test]
async fn each_form_of_the_overview_says_what_its_walk_could_not_read() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};
    use crate::tools::symbol::scan_budget::test_support::lock;
    use crate::usage::completeness_cause::Cause;

    let dir = tempdir().unwrap();
    let outer = std::fs::canonicalize(dir.path()).unwrap();
    let root = outer.join("project");
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    std::fs::write(outer.join(".ignore"), "foo{\n").unwrap();
    // The number of files picks the form.
    for (top, files) in [("small", 1), ("classes", 20), ("map", 50)] {
        for sub in ["a", "b"] {
            std::fs::create_dir_all(root.join(top).join(sub)).unwrap();
            for i in 0..files {
                let file = root.join(format!("{top}/{sub}/f{i}.rs"));
                std::fs::write(file, "pub struct S;").unwrap();
            }
        }
        std::fs::create_dir(root.join(top).join("locked")).unwrap();
        std::fs::write(root.join(top).join("a/closed.rs"), "pub struct S;").unwrap();
    }
    std::fs::create_dir(root.join("map/locked_too")).unwrap();
    std::fs::create_dir_all(root.join("none/locked")).unwrap();
    // An ignored directory is no part of the overview, so it hides nothing.
    std::fs::create_dir(root.join("small/ignored")).unwrap();
    std::fs::write(root.join("small/.ignore"), "ignored\n").unwrap();
    let ctx = path_scoped_ctx(&root, MockLspProvider::with_client(MockLspClient::new())).await;

    let forms = [
        ("small", None, "2 entries"),
        ("small/**/*.rs", None, "2 entries"),
        ("classes", Some("class_overview"), "2 entries"),
        // It opens no file.
        ("map", Some("directory_map"), "2 entries"),
        ("none", None, "1 entry"),
    ];
    for (path, mode, _) in forms {
        let (got, text, cause) = overview_with_cause(&ctx, json!({ "path": path })).await;
        assert_eq!(got["mode"].as_str(), mode, "{got}");
        assert!(got.get("completeness_warning").is_none(), "{path}: {got}");
        assert!(!text.contains("warning"), "{path}: {text}");
        assert_eq!(cause, None, "{path}");
    }

    let closed = [
        "small/locked",
        "small/ignored",
        "classes/locked",
        "map/locked",
        "map/locked_too",
        "none/locked",
        "small/a/closed.rs",
        "classes/a/closed.rs",
        "map/a/closed.rs",
    ];
    let test = "each_form_of_the_overview_says_what_its_walk_could_not_read";
    let locks: Option<Vec<_>> = closed.iter().map(|d| lock(&root.join(d), test)).collect();
    let Some(_locks) = locks else {
        return;
    };
    for (path, mode, unread) in forms {
        let (got, text, cause) = overview_with_cause(&ctx, json!({ "path": path })).await;
        assert_eq!(got["mode"].as_str(), mode, "{got}");
        let below_header = text.lines().nth(1).unwrap_or_default();
        let said = format!("warning: could not read {unread}, ");
        assert!(below_header.starts_with(&said), "{path}: {text}");
        assert!(!text.contains("closed.rs"), "{path}: {text}");
        assert_eq!(cause, Some(Cause::WalkIncomplete), "{path}");
    }

    // The project is no part of this answer, so what is unread in it does not matter.
    let input = json!({ "path": "small", "scope": "libraries" });
    let (got, _, cause) = overview_with_cause(&ctx, input).await;
    assert_eq!(got["files"], json!([]), "{got}");
    assert!(got.get("completeness_warning").is_none(), "{got}");
    assert_eq!(cause, None);

    // A library inside the project lists its files a second time, and each still counts once.
    {
        let mut inner = ctx.agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "inner".to_string(),
            root.join("small"),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
    }
    let input = json!({ "path": "small", "scope": "all" });
    let (got, text, _) = overview_with_cause(&ctx, input).await;
    assert_eq!(got["files"].as_array().unwrap().len(), 4, "{got}");
    assert!(text.contains("could not read 2 entries, so"), "{text}");
}

/// A directory that several steps of one overview could not read counts once, and the listing of a
/// library and the rows of a class overview report theirs too.
// mutation: in `Walks::entries`, keep the unread entries in a `Vec`; in `class_overview_rows`,
// return an empty set.
#[cfg(unix)]
#[tokio::test]
async fn an_unread_directory_counts_once_in_each_step_of_the_overview() {
    use crate::tools::symbol::scan_budget::test_support::lock;

    let dir = tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let locked = root.join("only/locked");
    std::fs::create_dir_all(&locked).unwrap();
    let test = "an_unread_directory_counts_once_in_each_step_of_the_overview";
    let Some(_lock) = lock(&locked, test) else {
        return;
    };
    let want = std::collections::BTreeSet::from([locked]);
    let stop = CancellationToken::new();

    // The split point reads the directory twice, and the count reads it again.
    let walks = Walks::new(&stop);
    count_files_by_subdir(&root, &root.join("only"), &walks);
    assert_eq!(walks.into_unread(), want);

    let walks = Walks::new(&stop);
    let libs = [("lib".to_string(), root.join("only"))];
    overview_files(&root, None, &libs, &walks);
    assert_eq!(walks.into_unread(), want);

    let rows = class_overview_rows(root.clone(), vec![("only/locked".into(), 3)]);
    let (rows, unread) = rows.await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(unread, want);
}

#[tokio::test]
async fn symbols_overview_nested_dir_returns_overview_mode() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    // sub_a and sub_b each with 20 Rust files (total=40 > RECURSE_SMALL=30)
    for sub in &["sub_a", "sub_b"] {
        std::fs::create_dir_all(root.join(sub)).unwrap();
        for i in 0..20 {
            std::fs::write(root.join(format!("{sub}/f{i}.rs")), "pub struct S;").unwrap();
        }
    }
    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);
    let result = Symbols.call(json!({ "path": "." }), &ctx).await.unwrap();

    // 40 files in two subdirs → class_overview (31–80 range)
    assert_eq!(result["mode"].as_str(), Some("class_overview"));
    let subdirs = result["subdirectories"].as_array().unwrap();
    assert_eq!(subdirs.len(), 2);
    assert_eq!(result["total_files"].as_u64(), Some(40));
    let sub_a = subdirs
        .iter()
        .find(|s| s["path"].as_str().unwrap_or("").contains("sub_a"))
        .unwrap();
    assert!(
        sub_a["classes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c.as_str() == Some("S")),
        "AST class names extracted"
    );

    // The call that the hint offers must list the files: it is `./**/*` for the root.
    // An empty path is the root too, and so is `sub_a/..`, which is no use in a glob.
    for path in [".", "", "sub_a/.."] {
        let result = Symbols.call(json!({ "path": path }), &ctx).await.unwrap();
        let hint = result["hint"].as_str().unwrap();
        let offered = hint.split("symbols(path=").last().unwrap();
        let glob: String = serde_json::Deserializer::from_str(offered)
            .into_iter()
            .next()
            .unwrap()
            .unwrap();
        assert!(glob.contains('*'), "{hint}");
        let all = Symbols.call(json!({ "path": glob }), &ctx).await.unwrap();
        assert_eq!(all["files"].as_array().unwrap().len(), 40, "{hint}");
    }
}

/// A glob matches below the project root only, so for a directory outside it the hint of the
/// overview offers no scan of the full tree. The subdirectories that it lists are readable paths.
#[tokio::test]
async fn the_overview_of_a_directory_outside_the_project_offers_only_calls_that_run() {
    let dir = tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let (root, other) = (base.join("project"), base.join("other"));
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    let ctx = test_ctx_with_agent(Agent::new(Some(root)).await.unwrap());
    // 20 files in each subdirectory give a class overview, 50 give a directory map.
    for (files, mode) in [(20, "class_overview"), (50, "directory_map")] {
        for sub in ["sub_a", "sub_b"] {
            std::fs::create_dir_all(other.join(sub)).unwrap();
            for i in 0..files {
                std::fs::write(other.join(format!("{sub}/f{i}.rs")), "pub struct S;").unwrap();
            }
        }
        for path in [other.to_str().unwrap(), "../other"] {
            let result = Symbols.call(json!({ "path": path }), &ctx).await.unwrap();
            assert_eq!(result["mode"], mode, "{path}: {result}");
            let hint = result["hint"].as_str().unwrap();
            assert!(!hint.contains('*'), "{path}: {hint}");
            assert_eq!(hint.matches("symbols(path=").count(), 1, "{path}: {hint}");
            for sub in result["subdirectories"].as_array().unwrap() {
                let drilled = Symbols
                    .call(json!({ "path": sub["path"] }), &ctx)
                    .await
                    .unwrap();
                assert!(
                    !drilled["files"].as_array().unwrap().is_empty(),
                    "{path}: {drilled}"
                );
            }
        }
    }
}

#[tokio::test]
async fn symbols_overview_force_mode_symbols_bypasses_threshold() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    for sub in &["sub_a", "sub_b"] {
        std::fs::create_dir_all(root.join(sub)).unwrap();
        for i in 0..20 {
            std::fs::write(root.join(format!("{sub}/f{i}.rs")), "pub struct S;").unwrap();
        }
    }
    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);
    let result = Symbols
        .call(json!({ "path": ".", "force_mode": "symbols" }), &ctx)
        .await
        .unwrap();

    // force_mode: "symbols" → no "mode" key, returns files array
    assert!(result["mode"].is_null(), "no mode field in symbols output");
    assert!(result["files"].is_array(), "files array present");
}

#[tokio::test]
async fn edit_code_replace_carries_callers_advice_under_a_real_language_server() {
    if !std::process::Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        eprintln!("Skipping: rust-analyzer not installed");
        return;
    }

    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = \"test-hint\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(
        dir.path().join("src/lib.rs"),
        "pub fn greet(name: &str) -> String {\n    format!(\"Hello, {}!\", name)\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/other.rs"),
        "pub fn call() -> String {\n    crate::greet(\"x\")\n}\n",
    )
    .unwrap();

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);

    // Retry loop: rust-analyzer needs time to index
    let mut outcome: Option<Value> = None;
    for attempt in 0..5 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(600 * attempt)).await;
        }
        let result = EditCode
            .call(
                json!({
                    "symbol": "greet",
                    "path": "src/lib.rs",
                    "action": "replace",
                    "body": "pub fn greet(name: &str, punct: &str) -> String {\n    format!(\"Hi, {}{}\", name, punct)\n}\n"
                }),
                &ctx,
            )
            .await;
        match result {
            Ok(v) => {
                outcome = Some(v);
                break;
            }
            Err(e) => {
                eprintln!("Attempt {}: {}", attempt + 1, e);
            }
        }
    }

    let result = match outcome {
        Some(v) => v,
        None => {
            eprintln!("Skipping: LSP did not respond in time");
            return;
        }
    };

    // The signature changed and `src/other.rs` calls `greet`: the callers text is the
    // verified `advice`, and the old unconditional `hint` is gone.
    assert!(result.get("hint").is_none(), "{result}");
    assert_eq!(result["advice"]["verified"], json!(true), "{result}");
    let hint = result["advice"]["text"]
        .as_str()
        .expect("replace result must contain 'advice.text'");
    assert!(
        hint.contains("references("),
        "hint should mention references: {hint}"
    );
    assert!(
        hint.contains("greet"),
        "hint should include symbol name: {hint}"
    );
    assert!(
        hint.contains("src/lib.rs"),
        "hint should include file path: {hint}"
    );
    assert!(
        hint.contains("src/other.rs"),
        "advice should name the calling file: {hint}"
    );
}

/// `do_insert`'s `full_path` is resolved via the unpinned `resolve_write_path`
/// (`src/fs/mod.rs`), which always joins `rel_path` onto the session-DEFAULT
/// project root — never `ctx.workspace_override`. Workspace A stands in for a
/// pinned worktree, workspace B for the session-default main repo; both hold
/// an IDENTICAL `src/lib.rs` so LSP symbol resolution succeeds no matter which
/// physical file the bug actually touches. A correctly pin-aware `edit_code`
/// must write the inserted marker into A and leave B untouched. Currently it
/// does the opposite — this test is expected to FAIL until the bug is fixed
/// (see docs/issues/archive/2026-07-09-edit-code-write-path-ignores-workspace-pin.md).
#[tokio::test]
async fn edit_code_insert_honors_workspace_override_pin() {
    if !std::process::Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        eprintln!("Skipping: rust-analyzer not installed");
        return;
    }

    let dir_a = tempdir().unwrap();
    let dir_b = tempdir().unwrap();
    for dir in [&dir_a, &dir_b] {
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"test-pin\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        std::fs::write(
            dir.path().join("src/lib.rs"),
            "pub fn greet(name: &str) -> String {\n    format!(\"Hello, {}!\", name)\n}\n",
        )
        .unwrap();
    }
    let root_a = std::fs::canonicalize(dir_a.path()).unwrap();

    // Default (unpinned) project is B ("main repo"); pin THIS request to A
    // ("worktree") — the exact shape of a subagent dispatch that passes
    // workspace=<worktree abs path> while the server's active project is
    // still the main repo.
    let agent = Agent::new(Some(dir_b.path().to_path_buf())).await.unwrap();
    let mut ctx = test_ctx_with_agent(agent);
    ctx.workspace_override = Some(root_a);

    let marker = "pub fn pinned_insert_marker() {}";
    let mut outcome: Option<Value> = None;
    for attempt in 0..5 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(600 * attempt)).await;
        }
        let result = EditCode
            .call(
                json!({
                    "symbol": "greet",
                    "path": "src/lib.rs",
                    "action": "insert",
                    "body": marker,
                    "position": "after",
                }),
                &ctx,
            )
            .await;
        match result {
            Ok(v) => {
                outcome = Some(v);
                break;
            }
            Err(e) => eprintln!("Attempt {}: {}", attempt + 1, e),
        }
    }
    if outcome.is_none() {
        eprintln!("Skipping: LSP did not respond in time");
        return;
    }

    let content_a = std::fs::read_to_string(dir_a.path().join("src/lib.rs")).unwrap();
    let content_b = std::fs::read_to_string(dir_b.path().join("src/lib.rs")).unwrap();

    assert!(
        content_a.contains(marker),
        "insert pinned to workspace A must land in A's file, not B's; \
         A content:\n{content_a}\n---\nB content:\n{content_b}"
    );
    assert!(
        !content_b.contains(marker),
        "insert pinned to workspace A must NOT modify the session-default \
         workspace B's file (main-repo mis-routing bug); B content:\n{content_b}"
    );
}

#[test]
fn collect_matching_skips_function_children_when_pushed() {
    // Regression: a function whose Variable children's name_path starts with
    // the function name (e.g. Python parameters) must not be returned as
    // separate hits. Even when the predicate matches both, the parent's body
    // already contains the children verbatim, so emitting them is duplication.
    use crate::symbol_model::SymbolKind;
    let symbols = vec![SymbolInfo {
        name: "complete_text".into(),
        name_path: "complete_text".into(),
        kind: SymbolKind::Function,
        file: PathBuf::from("gemini.py"),
        start_line: 130,
        end_line: 169,
        start_col: 0,
        children: vec![
            SymbolInfo {
                name: "prompt".into(),
                name_path: "complete_text/prompt".into(),
                kind: SymbolKind::Variable,
                file: PathBuf::from("gemini.py"),
                start_line: 131,
                end_line: 131,
                start_col: 4,
                children: vec![],
                range_start_line: None,
                detail: None,
            },
            SymbolInfo {
                name: "model".into(),
                name_path: "complete_text/model".into(),
                kind: SymbolKind::Variable,
                file: PathBuf::from("gemini.py"),
                start_line: 132,
                end_line: 132,
                start_col: 4,
                children: vec![],
                range_start_line: None,
                detail: None,
            },
        ],
        range_start_line: None,
        detail: None,
    }];

    // Use the legacy buggy-style predicate (matches name OR name_path) to prove
    // the suppression works regardless of predicate width.
    let mut out = vec![];
    collect_matching(
        &symbols,
        &substr_pred("complete_text"),
        true,
        None,
        0,
        true,
        &mut out,
        None,
    );
    assert_eq!(
        out.len(),
        1,
        "function parent should suppress its parameter children"
    );
    assert_eq!(out[0]["name"], "complete_text");
}

#[test]
fn collect_matching_keeps_class_method_descendants() {
    // Counterexample: Class/Struct/Module/Interface keep recursing — their
    // methods are independent navigation targets, not sub-locations.
    use crate::symbol_model::SymbolKind;
    let symbols = vec![SymbolInfo {
        name: "Foo".into(),
        name_path: "Foo".into(),
        kind: SymbolKind::Class,
        file: PathBuf::from("a.py"),
        start_line: 0,
        end_line: 20,
        start_col: 0,
        children: vec![SymbolInfo {
            name: "Foo_helper".into(),
            name_path: "Foo/Foo_helper".into(),
            kind: SymbolKind::Method,
            file: PathBuf::from("a.py"),
            start_line: 2,
            end_line: 5,
            start_col: 4,
            children: vec![],
            range_start_line: None,
            detail: None,
        }],
        range_start_line: None,
        detail: None,
    }];

    let mut out = vec![];
    collect_matching(
        &symbols,
        &substr_pred("foo"),
        true,
        None,
        0,
        true,
        &mut out,
        None,
    );
    assert_eq!(out.len(), 2, "class should not suppress method descendants");
}

#[test]
fn format_search_symbols_groups_by_file() {
    use crate::tools::symbol::display::format_search_symbols;
    let val = json!({
        "symbols": [
            { "kind": "Function", "file": "a.rs", "start_line": 1, "end_line": 5, "name": "foo", "symbol": "foo" },
            { "kind": "Function", "file": "a.rs", "start_line": 10, "end_line": 15, "name": "bar", "symbol": "bar" },
            { "kind": "Function", "file": "b.rs", "start_line": 3, "end_line": 7, "name": "baz", "symbol": "baz" },
        ],
        "total": 3,
    });
    let out = format_search_symbols(&val);
    assert!(out.starts_with("3 matches in 2 files\n"), "got:\n{out}");
    assert!(out.contains("a.rs (2)"));
    assert!(out.contains("b.rs (1)"));
    assert!(
        !out.contains("a.rs:1-5"),
        "row should not repeat file path: {out}"
    );
    assert!(out.contains("foo"));
    assert!(out.contains("bar"));
    assert!(out.contains("baz"));
}

/// The compact renderer must honour the relevance order `finalize_search_results`
/// establishes, not re-impose group size. This is the render path the exact-match
/// ranking did NOT reach until 2026-09-12: the array, the cap and the body budget
/// all respected it while the text an agent actually reads did not.
#[test]
fn an_exact_match_lifts_its_file_above_a_larger_substring_only_group() {
    use crate::tools::symbol::display::format_search_symbols;

    // `zzz.rs` holds the one exact hit and is rigged to lose on BOTH of
    // `group_by_file`'s keys — smallest group (1 vs 2) and last alphabetically. It
    // can therefore only lead if the renderer follows the input order. Weakening
    // either rigging (renaming it `aaa.rs`, or giving it a second symbol) makes this
    // test pass under the old ordering too, and it stops discriminating.
    let ranked = json!({
        "symbols": [
            { "kind": "Interface", "file": "zzz.rs", "start_line": 1, "end_line": 3,
              "name": "Tool", "symbol": "Tool" },
            { "kind": "Struct", "file": "aaa.rs", "start_line": 1, "end_line": 2,
              "name": "AlwaysTool", "symbol": "AlwaysTool" },
            { "kind": "Struct", "file": "aaa.rs", "start_line": 9, "end_line": 10,
              "name": "ToolBox", "symbol": "ToolBox" },
        ],
        "total": 3,
    });
    let out = format_search_symbols(&ranked);
    let zzz = out.find("zzz.rs").expect("zzz.rs must render");
    let aaa = out.find("aaa.rs").expect("aaa.rs must render");
    assert!(
        zzz < aaa,
        "the file holding the exact match must lead, even though its group is \
         smaller and its path sorts last; got:\n{out}"
    );

    // CONTROL, and the reason this test is not satisfied by "small groups first":
    // the same three symbols with the exact hit LAST must render aaa.rs first. A
    // renderer that always favoured the smaller group would fail here, and one that
    // ignored order entirely would pass both — only following the input passes both.
    let reversed = json!({
        "symbols": [
            { "kind": "Struct", "file": "aaa.rs", "start_line": 1, "end_line": 2,
              "name": "AlwaysTool", "symbol": "AlwaysTool" },
            { "kind": "Struct", "file": "aaa.rs", "start_line": 9, "end_line": 10,
              "name": "ToolBox", "symbol": "ToolBox" },
            { "kind": "Interface", "file": "zzz.rs", "start_line": 1, "end_line": 3,
              "name": "Tool", "symbol": "Tool" },
        ],
        "total": 3,
    });
    let out2 = format_search_symbols(&reversed);
    let zzz2 = out2.find("zzz.rs").expect("zzz.rs must render");
    let aaa2 = out2.find("aaa.rs").expect("aaa.rs must render");
    assert!(
        aaa2 < zzz2,
        "with the exact hit last, the renderer must follow that too — otherwise it \
         is favouring small groups rather than honouring relevance; got:\n{out2}"
    );
}

#[test]
fn format_search_symbols_single_file_no_global_header() {
    use crate::tools::symbol::display::format_search_symbols;
    let val = json!({
        "symbols": [
            { "kind": "Function", "file": "a.rs", "start_line": 1, "end_line": 5, "name": "foo", "symbol": "foo" },
        ],
        "total": 1,
    });
    let out = format_search_symbols(&val);
    assert!(
        !out.contains(" in 1 files"),
        "single-file output should omit global header: {out}"
    );
    assert!(out.starts_with("a.rs (1)\n"), "got:\n{out}");
}

/// The zero branch returns early, so a warning appended only after it would be
/// invisible in the one case it exists for: an agent deciding whether "0 matches"
/// means "absent" or "not searched". `references.rs` hit the same trap first
/// (BUG 2026-05-21) — a warning that renders only alongside results explains
/// nothing about the result that needed explaining.
/// Guards `docs/issues/archive/2026-07-18-symbols-overview-include-body-ignored-and-search-flake.md`.
#[test]
fn format_search_symbols_surfaces_completeness_warning_on_zero_matches() {
    use crate::tools::symbol::display::format_search_symbols;
    let val = json!({
        "symbols": [],
        "total": 0,
        "completeness_warning": "the walk under /repo accepted 0 source files, so both the LSP filter and the tree-sitter fallback had nothing to search"
    });
    let text = format_search_symbols(&val);
    assert!(text.contains('0'), "must still report the zero: {text}");
    assert!(
        text.contains("accepted 0 source files"),
        "the warning must render in the zero branch: {text}"
    );
}

/// Over-match guard for the test above: a trustworthy zero must stay bare. If the
/// renderer volunteered a warning whenever the count was zero, the warning would
/// carry no information and the previous test would pass for the wrong reason.
#[test]
fn format_search_symbols_leaves_a_trustworthy_zero_bare() {
    use crate::tools::symbol::display::format_search_symbols;
    let val = json!({ "symbols": [], "total": 0 });
    let text = format_search_symbols(&val);
    assert_eq!(text, "0 matches", "no warning key means no warning: {text}");
}

/// A partial walk can still return some matches, and those results are just as
/// suspect as a zero — the symbol you wanted may be in the part that was not read.
#[test]
fn format_search_symbols_surfaces_completeness_warning_alongside_results() {
    use crate::tools::symbol::display::format_search_symbols;
    let val = json!({
        "symbols": [
            { "kind": "Function", "file": "a.rs", "start_line": 1, "end_line": 5, "name": "foo", "symbol": "foo" }
        ],
        "total": 1,
        "completeness_warning": "the directory walk under /repo could not read 2 entries"
    });
    let text = format_search_symbols(&val);
    assert!(text.contains("foo"), "results must still render: {text}");
    assert!(
        text.contains("could not read 2 entries"),
        "the warning must render in the normal branch too: {text}"
    );
}

/// End-to-end through the real walk: a project with no source files must not
/// answer a search with a bare zero. Both search paths key off this one walk — LSP
/// hits are filtered through its accepted-files set and the tree-sitter fallback
/// re-walks the same root — so "0 accepted" means nothing could have matched,
/// whatever the symbol.
/// Guards `docs/issues/archive/2026-07-18-symbols-overview-include-body-ignored-and-search-flake.md`.
#[tokio::test]
async fn search_on_a_tree_with_no_source_files_says_so_instead_of_a_bare_zero() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // Deliberately no source file of any recognised language.
    std::fs::write(dir.path().join("README.txt"), "not source\n").unwrap();

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = Symbols
        .call(json!({ "name": "anything_at_all" }), &ctx)
        .await
        .unwrap();
    assert_eq!(result["total"].as_u64(), Some(0));
    let w = result["completeness_warning"]
        .as_str()
        .expect("a zero from an empty walk must carry a warning");
    assert!(w.contains("0 source files"), "got: {w}");
}

/// The over-match guard for the test above, also end-to-end: when the walk really
/// did read the tree and the symbol really is absent, the zero must stay bare.
/// Without this, the warning could be emitted on every zero and mean nothing.
#[tokio::test]
async fn search_on_a_populated_tree_returns_a_bare_zero_for_a_missing_symbol() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(dir.path().join("a.rs"), "pub fn findme() -> i32 { 1 }\n").unwrap();

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = Symbols
        .call(json!({ "name": "definitely_not_present_xyz" }), &ctx)
        .await
        .unwrap();
    assert_eq!(result["total"].as_u64(), Some(0));
    assert!(
        result.get("completeness_warning").is_none(),
        "a clean walk over a populated tree must leave the zero bare: {result}"
    );
    // Sanity: the same tree really is searchable, so the bare zero above is a
    // statement about the symbol and not about a broken fixture.
    let hit = Symbols
        .call(json!({ "name": "findme" }), &ctx)
        .await
        .unwrap();
    assert_eq!(hit["total"].as_u64(), Some(1), "fixture must be searchable");
}

pub(super) async fn path_scoped_ctx(
    dir: &std::path::Path,
    lsp: std::sync::Arc<dyn crate::lsp::ops::LspProvider>,
) -> ToolContext {
    ToolContext {
        agent: Agent::new(Some(dir.to_path_buf())).await.unwrap(),
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    }
}

/// Branch A (`path=` supplied) used to `continue` past a file whose LSP lookup
/// failed, so a server that never answered gave the same bare `0 matches` as a file
/// that really lacks the symbol, and there was no audit on this branch to say
/// otherwise. Measured six times in one run on 2026-09-24 against a 1–3 s old
/// rust-analyzer. Guards
/// `docs/issues/archive/2026-07-18-symbols-overview-include-body-ignored-and-search-flake.md`
/// (Bug B, the path-scoped branch its 08-07 fix never covered).
#[tokio::test]
async fn a_path_scoped_zero_names_the_files_the_language_server_did_not_answer_for() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    let file = std::fs::canonicalize(dir.path())
        .unwrap()
        .join("src")
        .join("lib.rs");
    // `alpha` IS in the file, so a zero can only mean the lookup failed — the
    // fixture's one load-bearing detail. Remove it and the test still passes while
    // no longer telling "no answer" apart from "no such symbol".
    std::fs::write(&file, "fn alpha() {}\n").unwrap();
    let lsp = MockLspProvider::with_client(
        MockLspClient::new().with_symbols_error(&file, "server answered documentSymbol with null"),
    );
    let ctx = path_scoped_ctx(dir.path(), lsp).await;

    let result = Symbols
        .call(json!({ "name": "alpha", "path": "src/lib.rs" }), &ctx)
        .await
        .unwrap();

    assert_eq!(result["total"].as_u64(), Some(0));
    let w = result["completeness_warning"]
        .as_str()
        .expect("a zero drawn from a file the server never answered for must say so");
    assert!(
        w.contains("lib.rs"),
        "must name the file that went unread: {w}"
    );
    assert!(
        w.contains("answered documentSymbol with null"),
        "must carry the server's reason, so the reader can tell a cold server from a wrong path: {w}"
    );
}

/// The over-match guard for the test above: a server that DID answer, with no
/// symbols, makes the zero a real statement about the file — it must stay bare.
#[tokio::test]
async fn a_path_scoped_zero_from_an_answering_server_stays_bare() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src").join("lib.rs"), "fn alpha() {}\n").unwrap();
    // Inert on purpose: no `with_symbols` for the file, so the mock answers
    // `Ok(vec![])` — an answer, and an empty one.
    let lsp = MockLspProvider::with_client(MockLspClient::new());
    let ctx = path_scoped_ctx(dir.path(), lsp).await;

    let result = Symbols
        .call(json!({ "name": "alpha", "path": "src/lib.rs" }), &ctx)
        .await
        .unwrap();

    assert_eq!(result["total"].as_u64(), Some(0));
    assert!(
        result.get("completeness_warning").is_none(),
        "an answered, empty lookup must leave the zero bare: {result}"
    );
}

/// The other half of branch A's unread list: the language server would not START,
/// so no file was asked at all. Same false-zero shape, a different arm of
/// `search_files_restricted`, which the mock provider (it always starts) cannot reach.
#[tokio::test]
async fn a_path_scoped_zero_names_a_file_whose_language_server_would_not_start() {
    struct NeverStarts;
    #[async_trait::async_trait]
    impl crate::lsp::ops::LspProvider for NeverStarts {
        async fn get_or_start(
            &self,
            _language: &str,
            _workspace_root: &std::path::Path,
            _mux_override: Option<bool>,
        ) -> anyhow::Result<std::sync::Arc<dyn crate::lsp::ops::LspClientOps>> {
            anyhow::bail!("rust-analyzer failed to start: spawn refused")
        }
        async fn notify_file_changed(&self, _path: &std::path::Path) {}
        async fn shutdown_all(&self) {}
    }

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src").join("lib.rs"), "fn alpha() {}\n").unwrap();
    let ctx = path_scoped_ctx(dir.path(), std::sync::Arc::new(NeverStarts)).await;

    let result = Symbols
        .call(json!({ "name": "alpha", "path": "src/lib.rs" }), &ctx)
        .await
        .unwrap();

    assert_eq!(result["total"].as_u64(), Some(0));
    let w = result["completeness_warning"]
        .as_str()
        .expect("a zero from a server that never started must say so");
    assert!(
        w.contains("lib.rs"),
        "must name the file that went unread: {w}"
    );
    assert!(
        w.contains("failed to start"),
        "must carry the start failure: {w}"
    );
}

/// A file-local symbol's `references` while the reference index warms: the server
/// answers `[]` — no locations at all, not even the declaration `includeDeclaration`
/// asks for. Measured 2026-09-24 against a cold rust-analyzer 1.97.1: `[]` at 0.02 s
/// and again at 1.16 s, correct (38 locations, declaration present) from 10.48 s.
/// The cross-file scan cannot fire here — every use is in the definition file — so
/// before the fix this was a bare `0`. Guards
/// `docs/issues/archive/2026-09-24-references-silent-false-zero-for-file-local-symbols-while-warming.md`.
#[tokio::test]
async fn references_warns_when_the_answer_omits_even_the_declaration() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};
    use crate::tools::symbol::references::References;

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    let file = std::fs::canonicalize(dir.path())
        .unwrap()
        .join("src")
        .join("lib.rs");
    // `helper` is used only in this file, and no other file exists: the one
    // load-bearing detail. A second file naming `helper` would let the pre-existing
    // cross-file scan warn, and the test would pass without the fix.
    std::fs::write(&file, "fn helper() {}\nfn main() { helper(); }\n").unwrap();
    let helper = SymbolInfo {
        name: "helper".to_string(),
        name_path: "helper".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 0,
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    // No `references_results` entry: the mock answers `[]`, as the cold server did.
    let lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&file, vec![helper]));
    let ctx = path_scoped_ctx(dir.path(), lsp).await;

    let result = References
        .call(json!({ "symbol": "helper", "path": "src/lib.rs" }), &ctx)
        .await
        .unwrap();

    assert_eq!(result["total"].as_u64(), Some(0));
    let w = result["completeness_warning"]
        .as_str()
        .expect("an answer missing even the declaration must not be a bare zero");
    assert!(
        w.contains("declaration"),
        "must say what is missing, so the reader sees the zero is impossible: {w}"
    );
}

/// The over-warning control for the test above: the server answers with just the
/// declaration — a real answer for an unused, file-local symbol. No warning.
#[tokio::test]
async fn references_on_an_unused_file_local_symbol_that_returns_its_declaration_stays_bare() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};
    use crate::tools::symbol::references::References;

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    let file = std::fs::canonicalize(dir.path())
        .unwrap()
        .join("src")
        .join("lib.rs");
    std::fs::write(&file, "fn helper() {}\n").unwrap();
    let helper = SymbolInfo {
        name: "helper".to_string(),
        name_path: "helper".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 0,
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let at = lsp_types::Range {
        start: lsp_types::Position {
            line: 0,
            character: 3,
        },
        end: lsp_types::Position {
            line: 0,
            character: 9,
        },
    };
    // `from_file_path`, never `format!("file://{}")`: on Windows that yields
    // `file://C:\…`, which `Uri` refuses, so the test panicked before reaching the code
    // under test (fed1c5731a623c30).
    let declaration = lsp_types::Location {
        uri: url::Url::from_file_path(&file)
            .unwrap()
            .as_str()
            .parse::<lsp_types::Uri>()
            .unwrap(),
        range: at,
    };
    let mock = MockLspClient::new().with_symbols(&file, vec![helper]);
    mock.references_results
        .lock()
        .unwrap()
        .insert(file.clone(), vec![declaration]);
    let ctx = path_scoped_ctx(dir.path(), MockLspProvider::with_client(mock)).await;

    let result = References
        .call(json!({ "symbol": "helper", "path": "src/lib.rs" }), &ctx)
        .await
        .unwrap();

    assert_eq!(
        result["total"].as_u64(),
        Some(1),
        "the declaration itself is the one location: {result}"
    );
    assert!(
        result.get("completeness_warning").is_none(),
        "a real answer for an unused symbol must stay unwarned: {result}"
    );
}

/// The declaration-only answer must reach the text-scan cross-check: when another file
/// names the symbol, "0 references outside the definition file" is suspicious and is
/// flagged. On Windows the declaration's path (from a URI, `C:\…`) was compared against
/// the canonical `\\?\C:\…` definition path, so it counted as an OUTSIDE reference and
/// the cross-check never ran (fed1c5731a623c30). Only the wine and windows-latest lanes
/// exercise that spelling; on Linux this pins the branch itself.
#[tokio::test]
async fn references_with_only_the_declaration_is_cross_checked_against_other_files() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};
    use crate::tools::symbol::references::References;

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    // Canonical, as `Agent::new` makes the root: on Windows this is the `\\?\` form
    // the fix exists for, so do not replace it with the raw tempdir path.
    let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
    let file = src.join("lib.rs");
    std::fs::write(&file, "fn helper() {}\n").unwrap();
    // The load-bearing second file: the text scan must find `helper` somewhere the
    // language server reported nothing. Without it the branch stays silent either way.
    std::fs::write(src.join("other.rs"), "fn caller() { helper(); }\n").unwrap();
    let helper = SymbolInfo {
        name: "helper".to_string(),
        name_path: "helper".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 0,
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let declaration = lsp_types::Location {
        uri: url::Url::from_file_path(&file)
            .unwrap()
            .as_str()
            .parse::<lsp_types::Uri>()
            .unwrap(),
        range: lsp_types::Range {
            start: lsp_types::Position {
                line: 0,
                character: 3,
            },
            end: lsp_types::Position {
                line: 0,
                character: 9,
            },
        },
    };
    let mock = MockLspClient::new().with_symbols(&file, vec![helper]);
    mock.references_results
        .lock()
        .unwrap()
        .insert(file.clone(), vec![declaration]);
    let ctx = path_scoped_ctx(dir.path(), MockLspProvider::with_client(mock)).await;

    let result = References
        .call(json!({ "symbol": "helper", "path": "src/lib.rs" }), &ctx)
        .await
        .unwrap();

    let warning = result["completeness_warning"].as_str().unwrap_or_default();
    assert!(
        warning.contains("outside the definition file") && warning.contains("src/other.rs"),
        "a declaration-only answer with `helper` in another file must be flagged: {result}"
    );
}

/// The other arm of C2's promise: the server STARTED, but `document_symbols` failed —
/// e.g. a `null` that outlasted the retry budget, which since `e26da0b2` is an error
/// rather than an empty list. The glob overview used `if let Ok`, so the file vanished
/// from `files` with no entry, no fallback and no mark.
#[tokio::test]
async fn glob_overview_keeps_a_file_whose_symbol_lookup_failed() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    let file = std::fs::canonicalize(dir.path())
        .unwrap()
        .join("src")
        .join("lib.rs");
    std::fs::write(&file, "fn alpha() {}\n").unwrap();
    let lsp = MockLspProvider::with_client(
        MockLspClient::new().with_symbols_error(&file, "server answered documentSymbol with null"),
    );
    let ctx = path_scoped_ctx(dir.path(), lsp).await;

    let result = Symbols
        .call(json!({ "path": "src/*.rs" }), &ctx)
        .await
        .expect("glob overview must succeed when one file's lookup fails");

    let files = result["files"].as_array().expect("files array");
    let entry = files
        .iter()
        .find(|f| f["file"].as_str() == Some("src/lib.rs"))
        .unwrap_or_else(|| panic!("a file whose lookup failed must stay visible: {result}"));
    assert_eq!(
        entry["lsp"].as_str(),
        Some("warming"),
        "the fallback must be marked: {entry}"
    );
    let names: Vec<&str> = entry["symbols"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();
    assert!(
        names.contains(&"alpha"),
        "tree-sitter must serve the symbols: {entry}"
    );
}

/// The single-file overview's version of the same failure. Before `e26da0b2` a
/// persistent `null` was `Ok([])`, which the BUG-054 mitigation below it turned into a
/// tree-sitter answer; after it, the `Err` reached `?` and the whole call failed. An
/// overview must degrade to tree-sitter, marked, not refuse.
#[tokio::test]
async fn single_file_overview_falls_back_to_tree_sitter_when_the_symbol_lookup_fails() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    let file = std::fs::canonicalize(dir.path())
        .unwrap()
        .join("src")
        .join("lib.rs");
    std::fs::write(&file, "fn alpha() {}\n").unwrap();
    let lsp = MockLspProvider::with_client(
        MockLspClient::new().with_symbols_error(&file, "server answered documentSymbol with null"),
    );
    let ctx = path_scoped_ctx(dir.path(), lsp).await;

    let result = Symbols
        .call(json!({ "path": "src/lib.rs" }), &ctx)
        .await
        .expect("a single-file overview must degrade to tree-sitter, not fail");

    assert_eq!(
        result["lsp"].as_str(),
        Some("warming"),
        "the fallback must be marked: {result}"
    );
    let names: Vec<&str> = result["symbols"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["name"].as_str())
        .collect();
    assert!(
        names.contains(&"alpha"),
        "tree-sitter must serve the symbols: {result}"
    );
}

/// The defect itself: `ignore::Walk` yields `Result<DirEntry, _>` and the previous
/// `.flatten()` discarded every `Err`, so a walk truncated by an unreadable
/// directory was indistinguishable from a complete one. An unreadable directory is
/// the reproducible stand-in for the transient this bug was observed under (a
/// parallel batch, recovering on a solo retry — fd exhaustion has the same shape).
#[cfg(unix)]
#[tokio::test]
async fn an_unreadable_directory_is_counted_rather_than_silently_dropped() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(dir.path().join("a.rs"), "pub fn findme() -> i32 { 1 }\n").unwrap();
    let locked = dir.path().join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("hidden.rs"), "pub fn buried() {}\n").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();

    // Root (and some exotic filesystems) ignore mode bits, so the precondition
    // cannot be established there and asserting would prove nothing.
    if std::fs::read_dir(&locked).is_ok() {
        let _ = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755));
        return;
    }

    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    let result = Symbols
        .call(json!({ "name": "definitely_not_present_xyz" }), &ctx)
        .await
        .unwrap();
    assert_eq!(result["total"].as_u64(), Some(0));
    let w = result["completeness_warning"]
        .as_str()
        .expect("a walk that could not read a directory must not report a bare zero");
    assert!(
        w.contains("could not read"),
        "must name the truncation rather than the root: {w}"
    );

    // A truncated walk must still search what it could reach — the error is
    // counted, not fatal.
    let hit = Symbols
        .call(json!({ "name": "findme" }), &ctx)
        .await
        .unwrap();
    assert_eq!(
        hit["total"].as_u64(),
        Some(1),
        "readable files must still be searched"
    );

    // Leave the fixture removable by the tempdir drop.
    let _ = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755));
}

// ── symbols single-match focus + search-mode include_docs ──────────────────

#[tokio::test]
async fn include_docs_attaches_docs_in_search_mode() {
    // Regression (docs/issues/2026-06-11-symbols-search-include-docs-and-focus):
    // include_docs was consumed only by the overview path; a search (name given)
    // silently dropped it. End-to-end proof through Symbols::call that the live
    // search path now attaches a per-symbol `docs` field.
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("lib.rs"),
        "/// Adds two numbers together.\nfn my_documented_add(a: i32, b: i32) -> i32 { a + b }\n",
    )
    .unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);
    let result = Symbols
        .call(
            json!({ "name": "my_documented_add", "path": "lib.rs", "include_docs": true }),
            &ctx,
        )
        .await
        .unwrap();
    let syms = result["symbols"].as_array().expect("symbols array");
    assert!(!syms.is_empty(), "expected a match for my_documented_add");
    let docs = syms[0]["docs"]
        .as_str()
        .expect("include_docs must attach a `docs` field in SEARCH mode (was ignored; only overview honored it)");
    assert!(docs.contains("Adds two numbers"), "got: {docs}");
}

#[test]
fn focus_single_symbol_inlines_large_leaf_body() {
    use super::symbols::focus_single_symbol;
    let dir = tempfile::TempDir::new().unwrap();
    // A function longer than the conservative 40-line auto-inline cap.
    let mut content = String::from("fn big() {\n");
    for i in 0..50 {
        content.push_str(&format!("    let _x{i} = {i};\n"));
    }
    content.push_str("}\n");
    let n_lines = content.lines().count() as u64;
    std::fs::write(dir.path().join("big.rs"), &content).unwrap();
    let mut matches = vec![json!({
        "name": "big", "symbol": "big", "kind": "Function",
        "file": "big.rs", "start_line": 1, "end_line": n_lines,
    })];
    focus_single_symbol(&mut matches, dir.path());
    let body = matches[0]["body"]
        .as_str()
        .expect("a single leaf match should inline its full body even past the 40-line cap");
    assert!(body.contains("let _x0"));
    assert!(matches[0].get("children").is_none());
}

#[test]
fn focus_single_symbol_shows_members_for_large_container() {
    use super::symbols::focus_single_symbol;
    let dir = tempfile::TempDir::new().unwrap();
    // A Kotlin object whose enclosing range exceeds the 80-line container cap.
    let mut content =
        String::from("object Big {\n    fun alpha() {}\n    fun beta() {}\n    fun gamma() {}\n");
    for i in 0..90 {
        content.push_str(&format!("    // pad {i}\n"));
    }
    content.push_str("}\n");
    let n_lines = content.lines().count() as u64;
    std::fs::write(dir.path().join("Big.kt"), &content).unwrap();
    let mut matches = vec![json!({
        "name": "Big", "symbol": "Big", "kind": "Object",
        "file": "Big.kt", "start_line": 1, "end_line": n_lines,
    })];
    focus_single_symbol(&mut matches, dir.path());
    assert!(
        matches[0].get("body").is_none(),
        "a large container should expose members, not dump its full body"
    );
    let children = matches[0]["children"]
        .as_array()
        .expect("large container should expose its direct members");
    let names: Vec<&str> = children.iter().filter_map(|c| c["name"].as_str()).collect();
    assert!(
        names.contains(&"alpha") && names.contains(&"beta") && names.contains(&"gamma"),
        "expected the object's methods as members, got: {names:?}"
    );
    assert!(matches[0]["members_hint"]
        .as_str()
        .unwrap_or("")
        .contains("members"));
}

#[test]
fn focus_single_symbol_completes_a_declaration_the_lsp_reported_as_one_line() {
    use super::symbols::focus_single_symbol;
    let dir = tempfile::TempDir::new().unwrap();
    // A WRAPPED signature: params and return type live below the name line.
    let content = "pub fn wrapped(\n    alpha: &str,\n    beta: usize,\n) -> Result<Vec<String>> {\n    Ok(vec![])\n}\n";
    std::fs::write(dir.path().join("wrapped.rs"), content).unwrap();
    // end_line == start_line is NOT an invented input: rust-analyzer's `workspace/symbol`
    // answers with a range covering the declaration's NAME line only, so every
    // symbols(name=…) match arrives this way. The old guard `if start == 0 || end < start`
    // let equality through, computed line_span = 1, classified the function as a leaf, and
    // sliced ONE line -- yielding `pub fn wrapped(`, arity 0, no return type, unmarked.
    // docs/issues/archive/2026-09-02-symbols-renders-a-wrapped-signature-truncated-at-the-paren.md
    let mut matches = vec![json!({
        "name": "wrapped", "symbol": "wrapped", "kind": "Function",
        "file": "wrapped.rs", "start_line": 1, "end_line": 1,
    })];
    focus_single_symbol(&mut matches, dir.path());

    let body = matches[0]["body"].as_str().unwrap_or("");
    // Assert on the PARTS THAT WERE MISSING, not on the part that was always present.
    // `contains("pub fn wrapped(")` passed against the broken code -- the truncated line
    // contains it -- so it is monotone under the very truncation this guards.
    assert!(
        body.contains("alpha: &str") && body.contains("beta: usize"),
        "the parameters must survive a declaration-name-only LSP range, got: {body:?}"
    );
    assert!(
        body.contains("-> Result<Vec<String>>"),
        "the return type must survive too, got: {body:?}"
    );
}

#[test]
fn focus_single_symbol_leaves_a_genuinely_one_line_function_alone() {
    use super::symbols::focus_single_symbol;
    let dir = tempfile::TempDir::new().unwrap();
    // THE DISCRIMINATING PAIR. The test above is satisfied by any fix that expands the
    // range; this one fails if a fix expands UNCONDITIONALLY. A real one-liner also
    // arrives with end_line == start_line, and its correct render is that same one line
    // -- so the two inputs are byte-identical in shape and only the file distinguishes
    // them. Without this, "always take the AST span" would look correct.
    let content = "pub fn tiny() -> u8 { 7 }\n\npub fn other() -> u8 { 9 }\n";
    std::fs::write(dir.path().join("tiny.rs"), content).unwrap();
    let mut matches = vec![json!({
        "name": "tiny", "symbol": "tiny", "kind": "Function",
        "file": "tiny.rs", "start_line": 1, "end_line": 1,
    })];
    focus_single_symbol(&mut matches, dir.path());

    let body = matches[0]["body"].as_str().unwrap_or("");
    assert!(
        body.contains("pub fn tiny() -> u8 { 7 }"),
        "the one-liner itself must still render, got: {body:?}"
    );
    assert!(
        !body.contains("other"),
        "expansion must not swallow the NEXT symbol, got: {body:?}"
    );
}

#[test]
fn attach_docstrings_attaches_symbol_doc() {
    use super::symbols::attach_docstrings;
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(
        dir.path().join("m.rs"),
        "/// Adds two numbers.\nfn add(a: i32, b: i32) -> i32 { a + b }\n",
    )
    .unwrap();
    // `add` is declared on line 2; its doc occupies line 1.
    let mut matches = vec![json!({
        "name": "add", "symbol": "add", "kind": "Function",
        "file": "m.rs", "start_line": 2, "end_line": 2,
    })];
    attach_docstrings(&mut matches, dir.path());
    let docs = matches[0]["docs"]
        .as_str()
        .expect("docs should be attached");
    assert!(docs.contains("Adds two numbers"), "got: {docs}");
}

#[test]
fn format_search_symbols_renders_docs_members_and_hint() {
    use crate::tools::symbol::display::format_search_symbols;
    let val = json!({
        "symbols": [{
            "name": "Big", "symbol": "Big", "kind": "Object",
            "file": "Big.kt", "start_line": 1, "end_line": 200,
            "docs": "A big thing.",
            "children": [
                {"name": "alpha", "symbol": "Big/alpha", "kind": "Method",
                 "start_line": 2, "end_line": 2, "signature": "fun alpha()"}
            ],
            "members_hint": "1 direct member (200-line object)."
        }],
        "total": 1
    });
    let text = format_search_symbols(&val);
    assert!(
        text.contains("// A big thing."),
        "docs should render as a comment line:\n{text}"
    );
    assert!(text.contains("Big/alpha"), "member should render:\n{text}");
    assert!(
        text.contains("fun alpha()"),
        "member signature should render:\n{text}"
    );
    assert!(
        text.contains("-> 1 direct member"),
        "members_hint should render:\n{text}"
    );
}

#[test]
fn attach_docs_from_array_sets_docs_recursively() {
    use super::list_overview::attach_docs_from_array;
    let mut symbols = vec![json!({
        "name": "Outer", "symbol": "Outer", "kind": "Class",
        "start_line": 1, "end_line": 20,
        "children": [
            {"name": "inner_method", "symbol": "Outer/inner_method", "kind": "Method",
             "start_line": 5, "end_line": 7}
        ]
    })];
    let docstrings = vec![
        json!({"symbol_name": "Outer", "content": "The outer class.", "start_line": 1, "end_line": 1}),
        json!({"symbol_name": "inner_method", "content": "An inner method.", "start_line": 4, "end_line": 4}),
    ];
    attach_docs_from_array(&mut symbols, &docstrings);
    assert_eq!(symbols[0]["docs"].as_str(), Some("The outer class."));
    assert_eq!(
        symbols[0]["children"][0]["docs"].as_str(),
        Some("An inner method."),
        "docs must attach to nested children too"
    );
}

#[test]
fn format_overview_symbols_renders_per_symbol_doc() {
    use crate::tools::symbol::display::format_overview_symbols;
    let val = json!({
        "file": "lib.rs",
        "symbols": [{
            "name": "documented_fn", "symbol": "documented_fn", "kind": "Function",
            "start_line": 2, "end_line": 4,
            "docs": "Does a thing.\nMore detail."
        }]
    });
    let text = format_overview_symbols(&val);
    assert!(
        text.contains("documented_fn"),
        "symbol should render:\n{text}"
    );
    assert!(
        text.contains("// Does a thing."),
        "first doc line should render inline:\n{text}"
    );
    // `include_docs=true` is promised in overview mode; the inline path has no buffer to read the
    // rest from, so the remaining lines follow under the row.
    assert!(
        text.contains("// More detail."),
        "the rest of the docstring must follow under the row:\n{text}"
    );
}
/// What a single-file overview row carries under `include_body` / `include_docs`, asserted on
/// synthetic rows whose text appears NOWHERE else, so no other part of the output can satisfy it.
#[test]
fn overview_rows_render_signature_docs_and_body_each_from_its_own_field() {
    use crate::tools::symbol::display::format_overview_symbols;
    let val = json!({
        "file": "lib.rs",
        "symbols": [{
            "name": "top", "symbol": "top", "kind": "Function",
            "start_line": 2, "end_line": 4,
            "signature": "SIG-OF-TOP(x: i32)",
            "docs": "Summary line.\n\nSECOND-DOC-LINE\nTHIRD-DOC-LINE",
            "body": "BODY-OF-TOP"
        }, {
            "name": "Holder", "symbol": "Holder", "kind": "Class",
            "start_line": 10, "end_line": 30,
            "body": "BODY-OF-HOLDER",
            "children": [{
                "name": "member", "symbol": "Holder/member", "kind": "Method",
                "start_line": 12, "end_line": 14,
                "signature": "SIG-OF-MEMBER()",
                "docs": "Member summary.\nMEMBER-SECOND-LINE",
                "body": "BODY-OF-MEMBER-ONLY"
            }]
        }]
    });
    let text = format_overview_symbols(&val);

    let row = |needle: &str| {
        text.lines()
            .find(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("no line with `{needle}` in:\n{text}"))
            .to_string()
    };
    // Signatures sit on their own row, top-level and member.
    assert!(row("L2-4").contains("SIG-OF-TOP(x: i32)"), "{text}");
    assert!(row("member ").contains("SIG-OF-MEMBER()"), "{text}");
    // The first doc line is the row's summary; the rest follow as comment lines, blanks skipped.
    assert!(row("L2-4").contains("// Summary line."), "{text}");
    assert!(text.contains("// SECOND-DOC-LINE"), "{text}");
    assert!(text.contains("// THIRD-DOC-LINE"), "{text}");
    assert!(text.contains("// MEMBER-SECOND-LINE"), "{text}");
    assert!(
        !text.contains("// \n"),
        "an empty doc line must not render:\n{text}"
    );
    // A body is printed under its row.
    assert!(text.contains("BODY-OF-TOP"), "{text}");
    assert!(text.contains("BODY-OF-HOLDER"), "{text}");
    // A container's own body already contains its members', so a member's is not repeated...
    assert!(
        !text.contains("BODY-OF-MEMBER-ONLY"),
        "a member body must not repeat under a container that shows its own:\n{text}"
    );
    // ...but when the container carries no body, the member's is shown.
    let mut no_container_body = val.clone();
    no_container_body["symbols"][1]
        .as_object_mut()
        .unwrap()
        .remove("body");
    let text = format_overview_symbols(&no_container_body);
    assert!(text.contains("BODY-OF-MEMBER-ONLY"), "{text}");
    assert!(!text.contains("BODY-OF-HOLDER"), "{text}");
}

// ---------- auto_inline_small_bodies ----------

fn fixture_with_class(dir: &std::path::Path, lines: usize) -> std::path::PathBuf {
    let path = dir.join("models.py");
    let mut body = String::from("# header line 1\n# header line 2\n");
    body.push_str("class DocumentChunk:\n");
    for i in 0..lines {
        body.push_str(&format!("    field_{i}: int = 0\n"));
    }
    std::fs::write(&path, body).unwrap();
    path
}

#[test]
fn auto_inline_attaches_body_when_one_small_match() {
    let dir = tempdir().unwrap();
    let _ = fixture_with_class(dir.path(), 8);
    let mut matches = vec![json!({
        "name": "DocumentChunk",
        "kind": "Class",
        "file": "models.py",
        "start_line": 3,
        "end_line": 11,
    })];
    super::symbols::auto_inline_small_bodies(&mut matches, dir.path());
    let body = matches[0]
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(
        body.contains("class DocumentChunk:"),
        "expected body to start at class declaration, got: {body:?}"
    );
    assert!(
        body.contains("field_0: int = 0"),
        "expected body to include first field, got: {body:?}"
    );
}

#[test]
fn auto_inline_skips_when_match_too_large() {
    let dir = tempdir().unwrap();
    let _ = fixture_with_class(dir.path(), 60);
    let mut matches = vec![json!({
        "name": "BigClass",
        "kind": "Class",
        "file": "models.py",
        "start_line": 3,
        "end_line": 63,
    })];
    super::symbols::auto_inline_small_bodies(&mut matches, dir.path());
    assert!(
        matches[0].get("body").is_none(),
        "61-line match exceeds AUTO_INLINE_MAX_LINES (40); body should not be attached"
    );
}

#[test]
fn auto_inline_skips_when_too_many_matches() {
    let dir = tempdir().unwrap();
    let _ = fixture_with_class(dir.path(), 4);
    // Three tiny matches — over the 2-match cap even though total LOC is fine.
    let mut matches = vec![
        json!({"name": "a", "file": "models.py", "start_line": 1, "end_line": 1}),
        json!({"name": "b", "file": "models.py", "start_line": 2, "end_line": 2}),
        json!({"name": "c", "file": "models.py", "start_line": 3, "end_line": 3}),
    ];
    super::symbols::auto_inline_small_bodies(&mut matches, dir.path());
    for m in &matches {
        assert!(
            m.get("body").is_none(),
            "3 matches exceeds AUTO_INLINE_MAX_MATCHES (2); no bodies should be attached"
        );
    }
}

#[test]
fn auto_inline_skips_library_matches() {
    let dir = tempdir().unwrap();
    let mut matches = vec![json!({
        "name": "Foo",
        "kind": "Class",
        "file": "lib:numpy/core.py",
        "start_line": 1,
        "end_line": 5,
    })];
    super::symbols::auto_inline_small_bodies(&mut matches, dir.path());
    assert!(
        matches[0].get("body").is_none(),
        "lib: prefix should be skipped (no library-root resolution here)"
    );
}

#[test]
fn auto_inline_preserves_existing_body() {
    let dir = tempdir().unwrap();
    let path = fixture_with_class(dir.path(), 4);
    let _ = path;
    let mut matches = vec![json!({
        "name": "DocumentChunk",
        "file": "models.py",
        "start_line": 3,
        "end_line": 7,
        "body": "ALREADY SET",
    })];
    super::symbols::auto_inline_small_bodies(&mut matches, dir.path());
    assert_eq!(matches[0]["body"], "ALREADY SET");
}

// ---------- symbols(include_docs) ----------
//
// Moved here 2026-09-01 when `src/tools/ast.rs` was deleted along with the unregistered
// `ListFunctions` / `ListDocs` tools. This test never exercised either of them — it covers
// `Symbols` with `include_docs`, which IS reachable — and it lived in that file only because
// the fixture helper did. Everything else in that module tested code no agent could reach.

/// A project containing exactly one file, for tests that need specific file content.
///
/// LOAD-BEARING: `[lsp.rust] mux = false` opts out of the mux so this needs no
/// `codescout-mux` binary on PATH. Drop it and the test fails in CI, not here.
async fn docs_project_ctx_with_file(
    filename: &str,
    content: &str,
) -> (tempfile::TempDir, ToolContext) {
    let dir = tempdir().unwrap();
    let codescout_dir = dir.path().join(".codescout");
    std::fs::create_dir_all(&codescout_dir).unwrap();
    std::fs::write(
        codescout_dir.join("project.toml"),
        "[project]\nname = \"test-project\"\n\n[lsp.rust]\nmux = false\n",
    )
    .unwrap();
    std::fs::write(dir.path().join(filename), content).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    (
        dir,
        ToolContext {
            agent,
            lsp: lsp(),
            output_buffer: buf(),
            progress: None,
            peer: None,
            section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
            workspace_override: None,
        },
    )
}

#[tokio::test]
async fn symbols_include_docs_returns_docstrings() {
    let content = r#"
/// A documented function.
fn documented() {}

fn undocumented() {}
"#;
    let (dir, ctx) = docs_project_ctx_with_file("test.rs", content).await;
    let tool = crate::tools::symbol::Symbols;
    let result = tool
        .call(json!({ "path": "test.rs", "include_docs": true }), &ctx)
        .await
        .unwrap();
    let docstrings = result["docstrings"]
        .as_array()
        .expect("docstrings field missing");
    assert!(!docstrings.is_empty(), "expected at least one docstring");
    assert!(
        docstrings.iter().any(|d| d["symbol_name"]
            .as_str()
            .unwrap_or("")
            .contains("documented")),
        "expected docstring for 'documented'"
    );
    drop(dir);
}

// ---- replace's rollback wording: which cause the message is entitled to assert ----
//
// `corruption_verdict` ranks the name-set checks above `syntax_regressed`, so a body that
// stops the file parsing (tree-sitter then loses every symbol after the break) arrives as
// `SiblingsDropped`, and the old wording blamed a stale LSP range for it. These pin what
// each message SAYS the cause is, and where its remedy sends the caller first. They do
// not pin sentences: every assertion is about which cause is named, in what order, and
// which telemetry family the text lands in.

fn dropped_names(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

#[test]
fn replace_names_the_body_first_when_an_unparseable_edit_also_lost_siblings() {
    let (msg, hint) = super::edit_code::replace_siblings_dropped_reason(
        "Foo/a",
        &dropped_names(&["Foo/b", "Foo/c"]),
        true,
    );
    assert!(
        !msg.contains("stale LSP range"),
        "the file stopped parsing, so 'stale LSP range' asserts a cause nothing shows: {msg}"
    );
    // The classifier keys on this substring; a rewording that drops it moves every one of
    // these failures out of the family that measures 'the edit broke the syntax'.
    assert_eq!(
        crate::usage::db::normalize_err_family("edit_code", &msg),
        Some("edit_would_break_syntax"),
        "must land in the syntax family, not replace_dropped_sibling: {msg}"
    );
    assert!(
        msg.contains("Foo/b") && msg.contains("Foo/c"),
        "the lost symbols are still named: {msg}"
    );
    // Two addressees: the body first, the range as the fallback. Naming only the body would
    // strand a caller whose body is sound and whose range really did overshoot.
    let body_at = msg
        .find("replacement body")
        .expect("names the replacement body");
    let range_at = msg
        .find("overshot")
        .expect("keeps the range as the fallback");
    assert!(body_at < range_at, "body must come before range: {msg}");
    // The remedy: check the body BEFORE refreshing anything.
    let hint_body = hint.find("replacement body").expect("hint names the body");
    let hint_refresh = hint.find("refresh").expect("hint keeps the refresh step");
    assert!(
        hint_body < hint_refresh,
        "hint sends the caller to the body first: {hint}"
    );
}

#[test]
fn replace_names_the_body_before_the_range_even_when_the_syntax_check_is_clean() {
    // Siblings gone with `syntax_regressed` false. The obvious reading is a genuine overshoot,
    // and this test used to assert exactly that: the old stale-range wording, unchanged. It was
    // wrong. Measured 2026-09-30, the flag is false for the double-indented Python body that
    // started this (tree-sitter-python does not flag a dedent to a level no enclosing block
    // has), so a clean check does not clear the body.
    let (msg, hint) = super::edit_code::replace_siblings_dropped_reason(
        "Foo/a",
        &dropped_names(&["Foo/b"]),
        false,
    );
    assert!(msg.contains("Foo/b"), "{msg}");
    // Telemetry continuity: this branch keeps the `dropped sibling` phrase, so it stays in
    // its own family and the syntax family stays specific to a parse that actually broke.
    assert_eq!(
        crate::usage::db::normalize_err_family("edit_code", &msg),
        Some("replace_dropped_sibling"),
        "{msg}"
    );
    // Two addressees again: the body first, the range as the fallback it always was.
    let body_at = msg
        .find("replacement body")
        .expect("names the replacement body");
    let range_at = msg
        .find("stale LSP range")
        .expect("keeps the range as the fallback");
    assert!(body_at < range_at, "body must come before range: {msg}");
    let hint_body = hint.find("replacement body").expect("hint names the body");
    let hint_refresh = hint.find("refresh").expect("hint keeps the refresh step");
    assert!(
        hint_body < hint_refresh,
        "hint sends the caller to the body first: {hint}"
    );
}

#[test]
fn replace_syntax_broken_names_the_body_before_the_range() {
    let (msg, hint) = super::edit_code::replace_syntax_broken_reason("Foo/a");
    assert_eq!(
        crate::usage::db::normalize_err_family("edit_code", &msg),
        Some("edit_would_break_syntax"),
        "{msg}"
    );
    // In `replace` the caller wrote the body, so it is the first suspect; the range is the
    // second. The old text asserted only the range.
    let body_at = msg
        .find("replacement body")
        .expect("names the replacement body");
    let range_at = msg
        .find("overshot")
        .expect("keeps the range as the fallback");
    assert!(body_at < range_at, "body must come before range: {msg}");
    let hint_body = hint.find("replacement body").expect("hint names the body");
    let hint_refresh = hint.find("refresh").expect("hint keeps the refresh step");
    assert!(
        hint_body < hint_refresh,
        "hint sends the caller to the body first: {hint}"
    );
}
#[test]
fn indent_unit_refusal_names_both_units_and_both_repairs() {
    use crate::util::text::{IndentUnit, UnitConflict};
    let (msg, hint) = super::edit_code::indent_unit_refusal(
        "replace",
        "Foo/b",
        &UnitConflict {
            body: IndentUnit::Tabs,
            file: IndentUnit::Spaces,
        },
        "the file mixes tabs and spaces",
    );
    // Both units, in the direction they apply: the BODY is tabs and the FILE is spaces. A
    // swapped pair would send the caller to re-indent in the unit they already used.
    assert!(msg.contains("indented with tabs"), "{msg}");
    assert!(msg.contains("indents with spaces"), "{msg}");
    assert!(msg.contains("replace('Foo/b')"), "names the call: {msg}");
    // The reason it did not convert: without it the caller cannot tell the file's mix from a
    // body it could not read.
    assert!(
        msg.contains("because the file mixes tabs and spaces"),
        "names why: {msg}"
    );
    // The remedy has two answers a caller can act on, and the second is a real parameter.
    assert!(
        hint.contains("file's own unit (spaces)"),
        "names the unit to use: {hint}"
    );
    assert!(hint.contains("reindent=false"), "names the escape: {hint}");

    let (msg, hint) = super::edit_code::indent_unit_refusal(
        "insert",
        "Foo",
        &UnitConflict {
            body: IndentUnit::Spaces,
            file: IndentUnit::Tabs,
        },
        "x",
    );
    assert!(msg.contains("indented with spaces"), "{msg}");
    assert!(msg.contains("indents with tabs"), "{msg}");
    assert!(hint.contains("file's own unit (tabs)"), "{hint}");
}

// ---- `reindent`: the caller's switch for "my indentation is final" ----
//
// `edit_code` re-bases a body onto the target symbol's column. That is right for the case it
// was built for (a method written at the left margin, meant to become a class member) and
// silently wrong for a body that mixes levels: a column-0 method plus a column-0 class, all
// shifted, nests the class inside the enclosing one. Nothing in the text says which the
// caller meant, so the caller gets a switch. `reindent=false` splices the body as written.
// docs/issues/archive/2026-09-28-edit-code-insert-rebases-a-mixed-level-body-silently-nesting-top-level-code.md
//
// Every case is an end-to-end call through a MOCK LSP, so none of them can skip the way the
// rust-analyzer-gated insert tests do when the server is slow: a skip reads as a pass.

/// A one-method `impl` with the method registered in a mock LSP. `a` starts on line 2 (0-based)
/// and ends on line 4; its name is at column 7, which is what position validation checks.
async fn reindent_fixture() -> (tempfile::TempDir, ToolContext, std::path::PathBuf) {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // Canonicalised root: the mock's `document_symbols` does an exact PathBuf lookup.
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let file = root.join("src").join("lib.rs");
    std::fs::write(
        &file,
        "struct Point { x: f64, y: f64 }\nimpl Point {\n    fn a(&self) -> f64 {\n        1.0\n    }\n}\n",
    )
    .unwrap();
    let method = SymbolInfo {
        name: "a".to_string(),
        name_path: "Point/a".to_string(),
        kind: SymbolKind::Method,
        file: file.clone(),
        start_line: 2,
        end_line: 4,
        start_col: 7,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&file, vec![method]));
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    (dir, ctx, file)
}

fn has_line(content: &str, exact: &str) -> bool {
    content.lines().any(|l| l == exact)
}

#[tokio::test]
async fn edit_code_insert_splices_the_body_as_written_when_reindent_is_false() {
    let (_dir, ctx, file) = reindent_fixture().await;
    EditCode
        .call(
            json!({
                "action": "insert", "symbol": "Point/a", "path": "src/lib.rs",
                "body": "fn helper() {}", "reindent": false,
            }),
            &ctx,
        )
        .await
        .expect("insert with reindent=false must succeed");
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        has_line(&content, "fn helper() {}"),
        "the body must land at the column the caller wrote (0), not the target's 4:\n{content}"
    );
    assert!(
        !has_line(&content, "    fn helper() {}"),
        "the body must not ALSO have been re-based:\n{content}"
    );
}
/// An insert after the LAST member of an `impl` must not leave a blank line before the closing
/// brace. The next line holds text (`}`), but it closes the container: it is not a following item,
/// so nothing separates it from the new code. rustfmt removes such a blank line.
#[tokio::test]
async fn edit_code_insert_after_the_last_member_leaves_no_blank_before_the_closer() {
    let (_dir, ctx, file) = reindent_fixture().await;
    EditCode
        .call(
            json!({
                "action": "insert", "symbol": "Point/a", "path": "src/lib.rs",
                "body": "fn helper() {}", "position": "after",
            }),
            &ctx,
        )
        .await
        .expect("insert after the last member must succeed");
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        content.ends_with("    fn helper() {}\n}\n"),
        "the new member must sit directly above the closing brace:\n{content}"
    );
}

/// An insert AFTER a member puts a blank line between that member and the new code, as it does
/// between the new code and a following item: the two items are siblings, not one block.
#[tokio::test]
async fn edit_code_insert_after_a_member_leaves_a_blank_line_before_the_new_code() {
    let (_dir, ctx, file) = reindent_fixture().await;
    EditCode
        .call(
            json!({
                "action": "insert", "symbol": "Point/a", "path": "src/lib.rs",
                "body": "fn helper() {}", "position": "after",
            }),
            &ctx,
        )
        .await
        .expect("insert after a member must succeed");
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        content.ends_with("    }\n\n    fn helper() {}\n}\n"),
        "a blank line must separate the member from the new code:\n{content}"
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn stock_observer_pins_actual_edit_code_write() {
    use crate::observations::server::{observe_call, LocalInvocationId, ObservationContext};
    use crate::observations::store::{enable, read_store, Limits};
    let (dir, ctx, file) = reindent_fixture().await;
    git2::Repository::init(dir.path()).unwrap();
    enable(dir.path()).unwrap();
    let meta =
        json!({"sessionId":"writer-root","threadId":"writer-child","callId":"edit_code-call"});
    let context = ObservationContext::from_meta(
        Some(dir.path().to_path_buf()),
        meta.as_object(),
        Some(&crate::tools::ClientIdentity {
            name: "codex-mcp-client".into(),
            version: Some("0.167.0".into()),
        }),
    );
    let arguments = json!({"action":"insert","symbol":"Point/a","path":"src/lib.rs","body":"fn helper() {}","reindent":false});
    observe_call(
        context,
        LocalInvocationId::new("real-tool-connection", 0),
        "edit_code",
        &arguments,
        async {
            EditCode
                .call_content(arguments.clone(), &ctx)
                .await
                .map(rmcp::model::CallToolResult::success)
                .map_err(|e| rmcp::ErrorData::internal_error(e.to_string(), None))
        },
    )
    .await
    .unwrap();
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .contains("fn helper() {}"));
    let read = read_store(dir.path(), Limits::default());
    assert!(read.diagnostics.is_empty(), "{:?}", read.diagnostics);
    let committed: Vec<_> = read
        .records
        .iter()
        .flat_map(|r| r.targets.iter().map(move |t| (r, t)))
        .filter(|(_, t)| t.phase == "committed")
        .collect();
    assert_eq!(committed.len(), 1);
    assert_eq!(
        committed[0].0.caller.principal.as_deref(),
        Some("codex:writer-root")
    );
    assert_eq!(
        committed[0].0.caller.thread_id.as_deref(),
        Some("writer-child")
    );
    assert_eq!(
        committed[0].1.path,
        file.canonicalize().unwrap().to_str().unwrap()
    );
    assert_eq!(
        committed[0].1.fingerprint.as_ref().unwrap(),
        &crate::observations::contract::bytes_fingerprint(std::fs::read(&file).unwrap().as_slice())
    );
}

#[tokio::test]
async fn edit_code_insert_rebases_by_default_so_the_switch_test_is_not_vacuous() {
    // The control for the test above: the SAME call without the switch. If this did not
    // move the body to column 4, the reindent=false test would pass with the switch removed.
    let (_dir, ctx, file) = reindent_fixture().await;
    EditCode
        .call(
            json!({
                "action": "insert", "symbol": "Point/a", "path": "src/lib.rs",
                "body": "fn helper() {}",
            }),
            &ctx,
        )
        .await
        .expect("insert must succeed");
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        has_line(&content, "    fn helper() {}"),
        "omitting `reindent` must keep the re-base:\n{content}"
    );
    assert!(!has_line(&content, "fn helper() {}"), "{content}");
}

#[tokio::test]
async fn edit_code_insert_keeps_the_callers_layout_through_the_escape_repair_too() {
    // `do_insert` has a SECOND re-base site: when the body arrives with literal `\n` sequences
    // it is decoded and re-assembled through a closure that re-bases again. A switch honoured
    // only on the main path would quietly re-base here. The `note` asserts the repair path was
    // actually taken, so this cannot pass by never reaching the closure.
    let body = "fn helper() {}\\nfn other() {}";
    let (_dir, ctx, file) = reindent_fixture().await;
    let kept = EditCode
        .call(
            json!({
                "action": "insert", "symbol": "Point/a", "path": "src/lib.rs",
                "body": body, "reindent": false,
            }),
            &ctx,
        )
        .await
        .expect("escaped body with reindent=false must be repaired and written");
    assert!(
        kept.get("note").is_some(),
        "the escape repair must have run, or this test says nothing about its closure: {kept}"
    );
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        has_line(&content, "fn helper() {}") && has_line(&content, "fn other() {}"),
        "both decoded lines must stay at column 0:\n{content}"
    );

    // The control: the same escaped body without the switch is re-based to column 4.
    let (_dir2, ctx2, file2) = reindent_fixture().await;
    let rebased = EditCode
        .call(
            json!({
                "action": "insert", "symbol": "Point/a", "path": "src/lib.rs",
                "body": body,
            }),
            &ctx2,
        )
        .await
        .expect("escaped body must be repaired and written");
    assert!(rebased.get("note").is_some(), "{rebased}");
    let content2 = std::fs::read_to_string(&file2).unwrap();
    assert!(
        has_line(&content2, "    fn helper() {}") && has_line(&content2, "    fn other() {}"),
        "without the switch the repaired body is re-based:\n{content2}"
    );
}

#[tokio::test]
async fn edit_code_replace_splices_the_body_as_written_when_reindent_is_false() {
    let body = "fn a(&self) -> f64 {\n    42.0\n}";
    let (_dir, ctx, file) = reindent_fixture().await;
    EditCode
        .call(
            json!({
                "action": "replace", "symbol": "Point/a", "path": "src/lib.rs",
                "body": body, "reindent": false,
            }),
            &ctx,
        )
        .await
        .expect("replace with reindent=false must succeed");
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(
        has_line(&content, "fn a(&self) -> f64 {") && has_line(&content, "    42.0"),
        "the body must keep the columns the caller wrote:\n{content}"
    );

    // The control: without the switch the same body is re-based onto the method's column.
    let (_dir2, ctx2, file2) = reindent_fixture().await;
    EditCode
        .call(
            json!({
                "action": "replace", "symbol": "Point/a", "path": "src/lib.rs", "body": body,
            }),
            &ctx2,
        )
        .await
        .expect("replace must succeed");
    let content2 = std::fs::read_to_string(&file2).unwrap();
    assert!(
        has_line(&content2, "    fn a(&self) -> f64 {") && has_line(&content2, "        42.0"),
        "omitting `reindent` must keep the re-base:\n{content2}"
    );
}

/// A leaf that is itself a symlink to a file OUTSIDE the project, as an `edit_code` target.
/// `docs/issues/archive/2026-10-17-write-allowlist-canonicalizes-only-the-parent-so-a-leaf-symlink-or-a-missing-subdir-escapes.md`
/// recorded that only `edit_file` had been run against one. The write goes through
/// `atomic_write`, whose rename replaces the link rather than writing through it: the victim
/// keeps its bytes and the in-project path becomes a regular file holding the edit.
#[cfg(unix)]
#[tokio::test]
async fn edit_code_replace_on_a_leaf_symlink_replaces_the_link_and_spares_the_victim() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let original =
        "struct Point { x: f64, y: f64 }\nimpl Point {\n    fn a(&self) -> f64 {\n        1.0\n    }\n}\n";
    let victim = outside.path().join("victim.rs");
    std::fs::write(&victim, original).unwrap();
    let leaf = root.join("src").join("leaf.rs");
    std::os::unix::fs::symlink(&victim, &leaf).unwrap();
    let method = SymbolInfo {
        name: "a".to_string(),
        name_path: "Point/a".to_string(),
        kind: SymbolKind::Method,
        file: leaf.clone(),
        start_line: 2,
        end_line: 4,
        start_col: 7,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&leaf, vec![method]));
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };

    EditCode
        .call(
            json!({
                "action": "replace", "symbol": "Point/a", "path": "src/leaf.rs",
                "body": "fn a(&self) -> f64 {\n    42.0\n}",
            }),
            &ctx,
        )
        .await
        .expect("an in-project leaf link is an allowed target");

    assert_eq!(
        std::fs::read_to_string(&victim).unwrap(),
        original,
        "edit_code wrote THROUGH the leaf symlink into a file outside the project"
    );
    assert!(
        std::fs::symlink_metadata(&leaf)
            .unwrap()
            .file_type()
            .is_file(),
        "the in-project path must now be a regular file, not the link"
    );
    assert!(std::fs::read_to_string(&leaf).unwrap().contains("42.0"));
}

/// A context whose language server knows `Point/a` in `leaf` and answers a `rename` with one edit
/// to `leaf` (`a` -> `b`), the path spelled as the tool passed it.
#[cfg(unix)]
async fn rename_over_leaf_ctx(dir: &tempfile::TempDir, leaf: &std::path::Path) -> ToolContext {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let method = SymbolInfo {
        name: "a".to_string(),
        name_path: "Point/a".to_string(),
        kind: SymbolKind::Method,
        file: leaf.to_path_buf(),
        start_line: 2,
        end_line: 4,
        start_col: 7,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let uri: lsp_types::Uri = url::Url::from_file_path(leaf)
        .unwrap()
        .as_str()
        .parse()
        .unwrap();
    let edit = lsp_types::WorkspaceEdit {
        changes: Some(std::collections::HashMap::from([(
            uri,
            vec![lsp_types::TextEdit {
                range: lsp_types::Range {
                    start: lsp_types::Position {
                        line: 2,
                        character: 7,
                    },
                    end: lsp_types::Position {
                        line: 2,
                        character: 8,
                    },
                },
                new_text: "b".to_string(),
            }],
        )])),
        ..Default::default()
    };
    let lsp = MockLspProvider::with_client(
        MockLspClient::new()
            .with_symbols(leaf, vec![method])
            .with_rename_edit(edit),
    );
    ToolContext {
        agent: Agent::new(Some(dir.path().to_path_buf())).await.unwrap(),
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    }
}

/// `edit_code` rename is the one writer that writes THROUGH a leaf link (`std::fs::write` over the
/// plan), so the classifier answering "allowed" for an in-root link is not enough for it: the
/// second look (`validate_leaf_link_target`, `Writable`) must refuse a link whose end is outside
/// every write root. The victim is `/dev/null`: it exists, is outside the roots and is not
/// deny-listed, and a write to it destroys nothing if this ever regresses.
#[cfg(unix)]
#[tokio::test]
async fn edit_code_rename_through_a_leaf_link_to_an_outside_file_is_refused_by_the_second_look() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let leaf = root.join("src").join("leaf.rs");
    std::os::unix::fs::symlink("/dev/null", &leaf).unwrap();
    let ctx = rename_over_leaf_ctx(&dir, &leaf).await;

    let err = EditCode
        .call(
            json!({
                "action": "rename", "symbol": "Point/a", "path": "src/leaf.rs", "new_name": "b",
            }),
            &ctx,
        )
        .await
        .expect_err("a rename that would write through a link to an outside file must be refused");
    let msg = format!("{err:#}");
    // The second look's own wording: the classifier never says "reached through".
    assert!(
        msg.contains("outside the project root")
            && msg.contains("reached through the symbolic link"),
        "got: {msg}"
    );
    assert!(!msg.contains("@ack_"), "rename mints no handle: {msg}");
}

/// The control: a link whose end is inside the root is a legal rename target, and the rename writes
/// through it (the link survives, its target changes).
#[cfg(unix)]
#[tokio::test]
async fn edit_code_rename_through_a_leaf_link_to_an_in_root_file_writes_the_target() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let real = root.join("src").join("real.rs");
    std::fs::write(
        &real,
        "struct Point { x: f64, y: f64 }\nimpl Point {\n    fn a(&self) -> f64 {\n        1.0\n    }\n}\n",
    )
    .unwrap();
    let leaf = root.join("src").join("leaf.rs");
    std::os::unix::fs::symlink("real.rs", &leaf).unwrap();
    let ctx = rename_over_leaf_ctx(&dir, &leaf).await;

    EditCode
        .call(
            json!({
                "action": "rename", "symbol": "Point/a", "path": "src/leaf.rs", "new_name": "b",
            }),
            &ctx,
        )
        .await
        .expect("a link to a file inside the root is a legal rename target");
    assert!(
        std::fs::read_to_string(&real).unwrap().contains("fn b("),
        "the rename must have rewritten the link's target"
    );
    assert!(
        std::fs::symlink_metadata(&leaf)
            .unwrap()
            .file_type()
            .is_symlink(),
        "a rename writes through the link, it does not replace it"
    );
}

#[tokio::test]
async fn edit_code_refuses_a_reindent_value_it_cannot_read_instead_of_ignoring_it() {
    // `optional_bool_param` reads an unreadable value as ABSENT. For a switch whose whole
    // purpose is "do not touch my layout", a typo silently meaning "do touch it" is the
    // accepted-parameter-silently-dropped failure, so an unreadable value is refused.
    let (_dir, ctx, file) = reindent_fixture().await;
    let before = std::fs::read_to_string(&file).unwrap();
    let err = EditCode
        .call(
            json!({
                "action": "insert", "symbol": "Point/a", "path": "src/lib.rs",
                "body": "fn helper() {}", "reindent": "no",
            }),
            &ctx,
        )
        .await
        .expect_err("an unreadable `reindent` must be refused");
    // The MESSAGE, not the displayed text: the display also carries the hint, which names the
    // parameter too, so asserting on the display passes with the message stripped. Measured
    // by mutation: that variant of this assertion survived.
    let recoverable = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("an unreadable value is a recoverable refusal, not a crash");
    assert!(
        recoverable.message.contains("reindent"),
        "the refusal's own message must name the parameter: {}",
        recoverable.message
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        before,
        "a refused call must not write"
    );
}

#[tokio::test]
async fn edit_code_reads_the_string_false_the_way_other_tools_do() {
    // Some clients send booleans as strings; `optional_bool_param` is the repo's convention
    // and accepts "true"/"false". "false" must switch the re-base off, not be refused.
    let (_dir, ctx, file) = reindent_fixture().await;
    EditCode
        .call(
            json!({
                "action": "insert", "symbol": "Point/a", "path": "src/lib.rs",
                "body": "fn helper() {}", "reindent": "false",
            }),
            &ctx,
        )
        .await
        .expect("reindent=\"false\" must be accepted");
    let content = std::fs::read_to_string(&file).unwrap();
    assert!(has_line(&content, "fn helper() {}"), "{content}");
}

// ── check_callers ────────────────────────────────────────────────────────────

/// A tempdir project holding `rel -> text` files, and a context rooted in it. The
/// root is canonical, so the returned `PathBuf` of the first file compares equal to
/// what `check_callers` canonicalises.
async fn callers_project(files: &[(&str, &str)]) -> (tempfile::TempDir, ToolContext, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }
    let edited = root.join(files[0].0);
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    (dir, test_ctx_with_agent(agent), edited)
}

const A_OLD: &str = "fn a() -> u8 { 1 }";
const A_NEW_SIGNATURE: &str = "fn a(x: u8) -> u8 { x }";

#[tokio::test]
async fn check_callers_finds_a_call_in_another_file() {
    use super::callers_check::{check_callers, CallersCheck};
    let (_dir, ctx, edited) = callers_project(&[
        ("src/lib.rs", "fn a(x: u8) -> u8 { x }\n"),
        ("src/other.rs", "fn b() -> u8 {\n    crate::a(1)\n}\n"),
    ])
    .await;
    let got = check_callers(&ctx, &edited, "rust", "a", A_OLD, A_NEW_SIGNATURE).await;
    assert_eq!(
        got,
        CallersCheck::OutsideCalls {
            file: "src/other.rs".to_string()
        }
    );
}

#[tokio::test]
async fn check_callers_ignores_a_mention_that_is_not_a_call() {
    use super::callers_check::{check_callers, CallersCheck};
    let (_dir, ctx, edited) = callers_project(&[
        ("src/lib.rs", "fn a(x: u8) -> u8 { x }\n"),
        (
            "src/other.rs",
            "fn b() {\n    let f = a;\n    let s = \"a(1)\";\n    // a(2)\n}\n",
        ),
    ])
    .await;
    let got = check_callers(&ctx, &edited, "rust", "a", A_OLD, A_NEW_SIGNATURE).await;
    assert_eq!(got, CallersCheck::NoOutsideCalls);
}

#[tokio::test]
async fn check_callers_ignores_a_call_in_the_edited_file() {
    use super::callers_check::{check_callers, CallersCheck};
    let (_dir, ctx, edited) = callers_project(&[(
        "src/lib.rs",
        "fn a(x: u8) -> u8 {\n    if x == 0 { 0 } else { a(x - 1) }\n}\n",
    )])
    .await;
    let got = check_callers(&ctx, &edited, "rust", "a", A_OLD, A_NEW_SIGNATURE).await;
    assert_eq!(got, CallersCheck::NoOutsideCalls);
}

#[tokio::test]
async fn check_callers_is_unchanged_for_a_body_only_edit() {
    use super::callers_check::{check_callers, CallersCheck};
    let (_dir, ctx, edited) = callers_project(&[
        ("src/lib.rs", "fn a() -> u8 {\n    2\n}\n"),
        ("src/other.rs", "fn b() -> u8 {\n    crate::a()\n}\n"),
    ])
    .await;
    let got = check_callers(
        &ctx,
        &edited,
        "rust",
        "a",
        "fn a() -> u8 {\n    1\n}",
        "fn a() -> u8 {\n    2\n}",
    )
    .await;
    assert_eq!(
        got,
        CallersCheck::Unchanged,
        "a call exists elsewhere, so only the header comparison can say Unchanged"
    );
}

#[tokio::test]
async fn check_callers_cannot_tell_for_go_because_the_reader_has_no_owner_kinds() {
    use super::callers_check::{check_callers, CallersCheck};
    let old = "func a() int { return 1 }";
    let new = "func a(x int) int { return x }";
    // The old text scanner read Go and answered `Some(true)`, so this verdict came from
    // the call scan. The tree-sitter reader has no owner kinds for Go: it cannot tell,
    // and the verdict comes from the header comparison, before any call scan.
    assert_eq!(
        crate::symbol::declaration::declaration_changed(old, new, "go"),
        None,
        "precondition: the reader cannot tell for Go"
    );
    let (_dir, ctx, edited) = callers_project(&[
        ("src/lib.go", "func a(x int) int { return x }\n"),
        ("src/other.go", "func b() int {\n\treturn a(1)\n}\n"),
    ])
    .await;
    let got = check_callers(&ctx, &edited, "go", "a", old, new).await;
    assert_eq!(got, CallersCheck::CannotTell);
}

// `declaration_changed` and `get_ts_language` lowercase the language id, `call_kinds_for`
// matches it exactly. A mixed-case id can therefore read `Some(true)` for the header and
// still have no call classification. This pins the VERDICT for that id, `CannotTell` even
// with an outside call: it never reaches `OutsideCalls`. (The `classifies_calls` guard in
// `check_callers` is an early exit: without it the scan finds no call kinds and also gives
// `CannotTell`, so this test cannot tell the guard from its absence.)
#[tokio::test]
async fn check_callers_cannot_tell_for_a_mixed_case_language_id() {
    use super::callers_check::{check_callers, CallersCheck};
    assert_eq!(
        crate::symbol::declaration::declaration_changed(A_OLD, A_NEW_SIGNATURE, "Rust"),
        Some(true),
        "precondition: the reader lowercases the id and reads the header change"
    );
    assert!(
        !crate::tools::symbol::call_edges::resolver::classifies_calls("Rust"),
        "precondition: the call classifier matches the id exactly"
    );
    let (_dir, ctx, edited) = callers_project(&[
        ("src/lib.rs", "fn a(x: u8) -> u8 { x }\n"),
        ("src/other.rs", "fn b() -> u8 {\n    crate::a(1)\n}\n"),
    ])
    .await;
    let got = check_callers(&ctx, &edited, "Rust", "a", A_OLD, A_NEW_SIGNATURE).await;
    assert_eq!(got, CallersCheck::CannotTell);
}

#[tokio::test]
async fn check_callers_cannot_tell_when_candidates_exceed_the_cap() {
    use super::callers_check::{check_callers, CallersCheck, MAX_CANDIDATE_FILES};
    // Each file mentions `a` without calling it. At the cap every candidate is
    // inspected, so the answer is definite; one more and the scan is cut short.
    for (n_files, want) in [
        (MAX_CANDIDATE_FILES, CallersCheck::NoOutsideCalls),
        (MAX_CANDIDATE_FILES + 1, CallersCheck::CannotTell),
    ] {
        let mut files = vec![(
            "src/lib.rs".to_string(),
            "fn a(x: u8) -> u8 { x }\n".to_string(),
        )];
        for i in 0..n_files {
            files.push((
                format!("src/m{i}.rs"),
                "fn z() { let f = a; }\n".to_string(),
            ));
        }
        let refs: Vec<(&str, &str)> = files
            .iter()
            .map(|(p, t)| (p.as_str(), t.as_str()))
            .collect();
        let (_dir, ctx, edited) = callers_project(&refs).await;
        let got = check_callers(&ctx, &edited, "rust", "a", A_OLD, A_NEW_SIGNATURE).await;
        assert_eq!(got, want, "{n_files} candidate files");
    }
}

#[tokio::test]
async fn check_callers_cannot_tell_when_no_header_can_be_read() {
    use super::callers_check::{check_callers, CallersCheck};
    let (_dir, ctx, edited) = callers_project(&[
        ("src/lib.rs", "fn a(x: u8) -> u8 { x }\n"),
        ("src/other.rs", "fn b() -> u8 {\n    crate::a(1)\n}\n"),
    ])
    .await;
    assert_eq!(
        crate::symbol::declaration::declaration_changed("", "", "rust"),
        None
    );
    let got = check_callers(&ctx, &edited, "rust", "a", "", "").await;
    assert_eq!(got, CallersCheck::CannotTell);
}

#[tokio::test]
async fn check_callers_cannot_tell_for_typescript_when_no_call_is_found() {
    use super::callers_check::{check_callers, CallersCheck};
    let old = "function a(): number { return 1 }";
    let new = "function a(x: number): number { return x }";
    assert_eq!(
        crate::symbol::declaration::declaration_changed(old, new, "typescript"),
        Some(true)
    );
    // `.tsx`/`.mts` callers are outside the `*.ts` glob, so "no call found" is not a
    // definite no for TypeScript.
    let (_dir, ctx, edited) = callers_project(&[
        ("src/a.ts", "function a(x: number): number { return x }\n"),
        ("src/b.ts", "function g(f: unknown) {}\ng(a);\n"),
    ])
    .await;
    let got = check_callers(&ctx, &edited, "typescript", "a", old, new).await;
    assert_eq!(got, CallersCheck::CannotTell);
}

#[tokio::test]
async fn check_callers_python_with_no_call_is_no_outside_calls() {
    use super::callers_check::{check_callers, CallersCheck};
    let old = "def a():\n    return 1";
    let new = "def a(x):\n    return x";
    assert_eq!(
        crate::symbol::declaration::declaration_changed(old, new, "python"),
        Some(true)
    );
    let (_dir, ctx, edited) = callers_project(&[
        ("src/a.py", "def a(x):\n    return x\n"),
        ("src/b.py", "from a import a\nf = a\n"),
    ])
    .await;
    let got = check_callers(&ctx, &edited, "python", "a", old, new).await;
    assert_eq!(got, CallersCheck::NoOutsideCalls);
}

/// A tempdir project holding `rel -> text` files and a mock language server that knows
/// one symbol, `a`, in the FIRST file: lines `0..=end_line`, name at `start_col`.
async fn replace_project(
    files: &[(&str, &str)],
    end_line: u32,
    start_col: u32,
) -> (tempfile::TempDir, ToolContext) {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    for (rel, text) in files {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }
    let file = root.join(files[0].0);
    let target = SymbolInfo {
        name: "a".to_string(),
        name_path: "a".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line,
        start_col,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&file, vec![target]));
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    (dir, ctx)
}

async fn replace_a(ctx: &ToolContext, path: &str, body: &str) -> Value {
    EditCode
        .call(
            json!({ "action": "replace", "symbol": "a", "path": path, "body": body }),
            ctx,
        )
        .await
        .expect("the edit itself is allowed")
}

#[tokio::test]
async fn edit_code_replace_with_a_changed_signature_and_an_outside_call_carries_verified_advice() {
    let (_dir, ctx) = replace_project(
        &[
            ("src/lib.rs", "fn a() -> u8 {\n    1\n}\n"),
            ("src/other.rs", "fn g() -> u8 {\n    a()\n}\n"),
        ],
        2,
        3,
    )
    .await;
    let out = replace_a(&ctx, "src/lib.rs", "fn a(x: u8) -> u8 {\n    x\n}").await;
    assert_eq!(out["advice"]["verified"], json!(true), "{out}");
    let text = out["advice"]["text"].as_str().expect("advice text");
    assert!(
        text.contains("verify callers: references(symbol=\"a\""),
        "{text}"
    );
    assert!(text.contains("src/other.rs"), "{text}");
    assert!(
        out.get("hint").is_none(),
        "the old unconditional hint is gone: {out}"
    );
}

#[tokio::test]
async fn edit_code_replace_of_a_python_signature_with_an_outside_call_carries_verified_advice() {
    // Pins that `do_replace` hands the check a language string it classifies ("python").
    let (_dir, ctx) = replace_project(
        &[
            ("src/lib.py", "def a():\n    return 1\n"),
            ("src/other.py", "from lib import a\nb = a(1)\n"),
        ],
        1,
        4,
    )
    .await;
    let out = replace_a(&ctx, "src/lib.py", "def a(x):\n    return x").await;
    assert_eq!(out["advice"]["verified"], json!(true), "{out}");
    assert!(
        out["advice"]["text"]
            .as_str()
            .is_some_and(|t| t.contains("src/other.py")),
        "{out}"
    );
}
#[tokio::test]
async fn edit_code_replace_of_a_typescript_signature_with_an_outside_call_carries_verified_advice()
{
    // TypeScript is the script family of the header reader; `callers_share_one_extension`
    // is false for it, so only a FOUND call can verify, and one is present.
    let (_dir, ctx) = replace_project(
        &[
            ("src/lib.ts", "function a(): number {\n  return 1;\n}\n"),
            (
                "src/other.ts",
                "import { a } from \"./lib\";\nexport function h(): number {\n  return a();\n}\n",
            ),
        ],
        2,
        9,
    )
    .await;
    let out = replace_a(
        &ctx,
        "src/lib.ts",
        "function a(x: number): number {\n  return x;\n}",
    )
    .await;
    assert_eq!(out["advice"]["verified"], json!(true), "{out}");
    assert!(
        out["advice"]["text"]
            .as_str()
            .is_some_and(|t| t.contains("src/other.ts")),
        "{out}"
    );
}

#[tokio::test]
async fn edit_code_replace_of_a_typescript_body_only_edit_carries_no_advice() {
    let (_dir, ctx) = replace_project(
        &[
            ("src/lib.ts", "function a(): number {\n  return 1;\n}\n"),
            (
                "src/other.ts",
                "import { a } from \"./lib\";\nexport function h(): number {\n  return a();\n}\n",
            ),
        ],
        2,
        9,
    )
    .await;
    let out = replace_a(&ctx, "src/lib.ts", "function a(): number {\n  return 2;\n}").await;
    assert!(out.get("advice").is_none(), "{out}");
    assert!(out.get("hint").is_none(), "{out}");
}

// The Kotlin pair runs through the same hermetic `edit_code replace` harness as the Rust,
// Python and TypeScript ones: the mock language server answers the symbol lookup, and the
// header reader and call scan are tree-sitter only, so no real Kotlin server is needed.
#[tokio::test]
async fn edit_code_replace_of_a_kotlin_signature_with_an_outside_call_carries_verified_advice() {
    let (_dir, ctx) = replace_project(
        &[
            ("src/lib.kt", "fun a(): Int {\n    return 1\n}\n"),
            ("src/other.kt", "fun g(): Int {\n    return a(1)\n}\n"),
        ],
        2,
        4,
    )
    .await;
    let out = replace_a(&ctx, "src/lib.kt", "fun a(x: Int): Int {\n    return x\n}").await;
    assert_eq!(out["advice"]["verified"], json!(true), "{out}");
    assert!(
        out["advice"]["text"]
            .as_str()
            .is_some_and(|t| t.contains("src/other.kt")),
        "{out}"
    );
}

#[tokio::test]
async fn edit_code_replace_of_a_kotlin_body_only_edit_carries_no_advice() {
    let (_dir, ctx) = replace_project(
        &[
            ("src/lib.kt", "fun a(): Int {\n    return 1\n}\n"),
            ("src/other.kt", "fun g(): Int {\n    return a()\n}\n"),
        ],
        2,
        4,
    )
    .await;
    let out = replace_a(&ctx, "src/lib.kt", "fun a(): Int {\n    return 2\n}").await;
    assert!(out.get("advice").is_none(), "{out}");
    assert!(out.get("hint").is_none(), "{out}");
}

#[tokio::test]
async fn edit_code_replace_of_a_body_only_edit_carries_no_advice_and_no_hint() {
    let (_dir, ctx) = replace_project(
        &[
            ("src/lib.rs", "fn a() -> u8 {\n    1\n}\n"),
            ("src/other.rs", "fn g() -> u8 {\n    a()\n}\n"),
        ],
        2,
        3,
    )
    .await;
    let out = replace_a(&ctx, "src/lib.rs", "fn a() -> u8 {\n    2\n}").await;
    assert!(out.get("advice").is_none(), "{out}");
    assert!(out.get("hint").is_none(), "{out}");
}

#[tokio::test]
async fn edit_code_replace_with_a_changed_signature_and_no_outside_call_carries_no_advice() {
    let (_dir, ctx) = replace_project(
        &[
            ("src/lib.rs", "fn a() -> u8 {\n    1\n}\n"),
            ("src/other.rs", "fn g() -> u8 {\n    7\n}\n"),
        ],
        2,
        3,
    )
    .await;
    let out = replace_a(&ctx, "src/lib.rs", "fn a(x: u8) -> u8 {\n    x\n}").await;
    assert!(out.get("advice").is_none(), "{out}");
    assert!(out.get("hint").is_none(), "{out}");
}

#[tokio::test]
async fn edit_code_replace_that_cannot_tell_carries_unverified_advice() {
    // 26 files mention `a` without calling it: past the candidate cap, "no call found"
    // is not an answer.
    let others: Vec<(String, String)> = (0..26)
        .map(|i| {
            (
                format!("src/m{i}.rs"),
                format!("fn f{i}() {{\n    let f = a;\n}}\n"),
            )
        })
        .collect();
    let mut files: Vec<(&str, &str)> = vec![("src/lib.rs", "fn a() -> u8 {\n    1\n}\n")];
    files.extend(others.iter().map(|(p, t)| (p.as_str(), t.as_str())));
    let (_dir, ctx) = replace_project(&files, 2, 3).await;
    let out = replace_a(&ctx, "src/lib.rs", "fn a(x: u8) -> u8 {\n    x\n}").await;
    assert_eq!(out["advice"]["verified"], json!(false), "{out}");
    assert_eq!(
        out["advice"]["text"],
        json!(super::edit_code::verify_callers_hint("a", "src/lib.rs")),
        "{out}"
    );
    assert!(out.get("hint").is_none(), "{out}");
}

#[tokio::test]
async fn edit_code_replace_of_a_brace_body_inside_call_arguments_is_never_verified() {
    // A call value is not a function, so the reader cannot tell: `declaration_changed` is
    // `None`. A body-only edit with an outside call by name must give `verified: false`,
    // never `true`.
    let old = "const a = debounce((x) => {\n  f();\n}, 100);\n";
    let new = "const a = debounce((x) => {\n  g();\n}, 100);";
    assert_eq!(
        crate::symbol::declaration::declaration_changed(old, new, "typescript"),
        None
    );
    let (_dir, ctx) = replace_project(
        &[
            ("src/lib.ts", old),
            (
                "src/other.ts",
                "import { a } from \"./lib\";\nexport function h() {\n  a(1);\n}\n",
            ),
        ],
        2,
        6,
    )
    .await;
    let out = replace_a(&ctx, "src/lib.ts", new).await;
    assert_eq!(out["advice"]["verified"], json!(false), "{out}");
    assert_eq!(
        out["advice"]["text"],
        json!(super::edit_code::verify_callers_hint("a", "src/lib.ts")),
        "{out}"
    );
}

#[tokio::test]
async fn edit_code_replace_of_a_python_one_liner_with_an_assignment_carries_no_advice() {
    // The old scanner could not find this header's end (`None`, so `verified: false`).
    // The reader parses one `def` with a body whose header is equal: `Some(false)`, so
    // there is no advice at all.
    let old = "def a(x): y = 1\n";
    let new = "def a(x): y = 2";
    assert_eq!(
        crate::symbol::declaration::declaration_changed(old, new, "python"),
        Some(false)
    );
    let (_dir, ctx) = replace_project(
        &[
            ("src/lib.py", old),
            ("src/other.py", "from lib import a\nb = a(1)\n"),
        ],
        0,
        4,
    )
    .await;
    let out = replace_a(&ctx, "src/lib.py", new).await;
    assert!(out.get("advice").is_none(), "{out}");
}

#[tokio::test]
async fn edit_code_replace_of_a_python_class_body_with_an_outside_call_is_never_verified() {
    // `class a:` is a readable header and only its body changed, so there is no advice;
    // either way `verified: true` would be a false claim for a body edit.
    let old = "class a:\n    def __init__(self):\n        self.cache = {}\n";
    let new = "class a:\n    def __init__(self):\n        self.items = {}";
    assert_eq!(
        crate::symbol::declaration::declaration_changed(old, new, "python"),
        Some(false)
    );
    let (_dir, ctx) = replace_project(
        &[
            ("src/lib.py", old),
            ("src/other.py", "from lib import a\nb = a()\n"),
        ],
        2,
        6,
    )
    .await;
    let out = replace_a(&ctx, "src/lib.py", new).await;
    assert_ne!(
        out.get("advice").and_then(|a| a.get("verified")),
        Some(&json!(true)),
        "{out}"
    );
    assert!(out.get("advice").is_none(), "{out}");
}

#[tokio::test]
async fn edit_code_replace_of_a_python_body_under_a_multi_line_decorator_is_never_verified() {
    // The decorator's continuation lines must not be read as the header: a body-only edit
    // has no advice, and `verified: true` would be a false claim for it.
    let old = "@d(\n    1,\n)\ndef a(self):\n    return {}\n";
    let new = "@d(\n    1,\n)\ndef a(self):\n    log()\n    return {}";
    assert_eq!(
        crate::symbol::declaration::declaration_changed(old, new, "python"),
        Some(false)
    );
    let (_dir, ctx) = replace_project(
        &[
            ("src/lib.py", old),
            ("src/other.py", "from lib import a\nb = a(1)\n"),
        ],
        4,
        4,
    )
    .await;
    let out = replace_a(&ctx, "src/lib.py", new).await;
    assert_ne!(
        out.get("advice").and_then(|a| a.get("verified")),
        Some(&json!(true)),
        "{out}"
    );
    assert!(out.get("advice").is_none(), "{out}");
}

#[test]
fn attach_advice_keeps_an_existing_safety_warning() {
    let warning = "The edit was written but NOT verified against dropped symbols. \
                   Re-read the file with symbols(path) to confirm it is intact.";
    let mut response = json!({ "status": "ok", "hint": warning });
    super::edit_code::attach_advice(
        &mut response,
        Some(json!({ "text": "verify callers: ...", "verified": false })),
    );
    assert_eq!(response["hint"], json!(warning));
    assert_eq!(response["advice"]["verified"], json!(false));

    let mut bare = json!({ "status": "ok" });
    super::edit_code::attach_advice(&mut bare, None);
    assert!(bare.get("advice").is_none() && bare.get("hint").is_none());
}
/// Bug `b2eaa51eba0cec2a`: the `Unverified` verdict cannot be forced through `replace` with
/// a real file (both extractions read the same path through the same parser, and the written
/// text is valid UTF-8), so the response assembly that once had two writers of `hint` is
/// pinned here, on exactly the function `do_replace` ends with.
#[test]
fn replace_response_keeps_the_unverified_warning_next_to_the_callers_advice() {
    use crate::symbol::edit::CorruptionVerdict;

    let mut response = json!({ "status": "ok", "replaced_lines": "1-3" });
    super::edit_code::finish_replace_response(
        &mut response,
        &CorruptionVerdict::Unverified,
        Some("tree-sitter parse failed".to_string()),
        Some(json!({ "text": "verify callers: ...", "verified": false })),
    );

    let hint = response["hint"].as_str().expect("hint must survive");
    assert!(
        hint.contains("NOT verified against dropped symbols"),
        "{response}"
    );
    assert_eq!(response["corruption_check"], json!("skipped"), "{response}");
    assert_eq!(
        response["corruption_check_error"],
        json!("tree-sitter parse failed"),
        "{response}"
    );
    assert_eq!(response["advice"]["verified"], json!(false), "{response}");
}

/// The other half of the contract: a verified edit gets no warning, and no advice means no
/// `advice` key. Without this the test above would also pass for a helper that always warns.
#[test]
fn replace_response_of_a_clean_verdict_carries_no_warning_and_no_advice() {
    use crate::symbol::edit::CorruptionVerdict;

    let mut response = json!({ "status": "ok", "replaced_lines": "1-3" });
    super::edit_code::finish_replace_response(&mut response, &CorruptionVerdict::Clean, None, None);
    assert!(response.get("hint").is_none(), "{response}");
    assert!(response.get("corruption_check").is_none(), "{response}");
    assert!(response.get("advice").is_none(), "{response}");
}

#[test]
fn renamed_name_path_replaces_the_last_segment() {
    use super::edit_code::renamed_name_path;
    assert_eq!(renamed_name_path("Agent/old", "new"), "Agent/new");
    assert_eq!(renamed_name_path("a/b/c", "d"), "a/b/d");
    assert_eq!(renamed_name_path("a", "b"), "b");
}

#[test]
fn rename_hint_reads_back_to_the_new_symbol_and_the_path() {
    use super::edit_code::{renamed_name_path, verify_callers_hint};
    use crate::util::text::json_string_after;
    let hint = verify_callers_hint(&renamed_name_path("Agent/old", "new"), "src/x.rs");
    let (symbol, rest) = json_string_after(&hint, "references(symbol=");
    assert_eq!(symbol, "Agent/new", "{hint}");
    let (path, rest) = json_string_after(rest, ", path=");
    assert_eq!(path, "src/x.rs", "{hint}");
    assert_eq!(rest, ")", "{hint}");
}

#[test]
fn format_compact_shows_the_advice_text_after_the_hint() {
    let out = json!({
        "status": "ok",
        "replaced_lines": "1-3",
        "hint": "HINT-LINE",
        "advice": { "text": "ADVICE-LINE", "verified": true },
    });
    let compact = EditCode.format_compact(&out).unwrap();
    let hint_at = compact.find("HINT-LINE").expect("hint rendered");
    let advice_at = compact.find("ADVICE-LINE").expect("advice rendered");
    assert!(hint_at < advice_at, "{compact}");
}

/// `symbols(name=..., path=<file that no longer exists>)` reached `documentSymbol` on a file that
/// was never there and answered `0 matches` with "the language server gave no symbols … Retry
/// shortly". 36 of the 96 warned zeros mined from `usage.db` (2026-11-07 to 2026-12-01) were this:
/// `src/agent.rs` and `src/tools/file_summary.rs` had become directory modules. The overview mode
/// (`symbols(path=...)`) already refuses a missing path and names what sits next to it; the
/// name-search mode must say the same instead of retrying advice that cannot work.
/// `docs/boxes/quality/frictions/2026-11-10-symbols-answers-0-matches-as-success-when-the-language.md`
#[tokio::test]
async fn a_name_search_on_a_path_that_does_not_exist_is_refused_and_names_the_neighbour() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // The file became a directory module: `src/agent.rs` is gone, `src/agent/` holds the symbol.
    std::fs::create_dir_all(dir.path().join("src").join("agent")).unwrap();
    std::fs::write(
        dir.path().join("src").join("agent").join("mod.rs"),
        "fn alpha() {}\n",
    )
    .unwrap();
    let lsp = MockLspProvider::with_client(MockLspClient::new());
    let ctx = path_scoped_ctx(dir.path(), lsp).await;

    let err = Symbols
        .call(json!({ "name": "alpha", "path": "src/agent.rs" }), &ctx)
        .await
        .expect_err("a path that does not exist must be refused, not answered as 0 matches");

    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("a missing path is an input error the caller can correct");
    assert!(
        rec.message.contains("path not found"),
        "must say the path is missing: {}",
        rec.message
    );
    let hint = rec.hint().unwrap_or("");
    assert!(
        hint.contains("agent/"),
        "must name the directory that holds what the missing file became: {hint}"
    );
}

/// A provider whose every language has no server configured, the state a markdown file is in: the
/// server never starts, and waiting does not change that.
struct NoServerConfiguredProvider;

#[async_trait::async_trait]
impl crate::lsp::ops::LspProvider for NoServerConfiguredProvider {
    async fn get_or_start(
        &self,
        language: &str,
        _workspace_root: &std::path::Path,
        _mux_override: Option<bool>,
    ) -> anyhow::Result<std::sync::Arc<dyn crate::lsp::ops::LspClientOps>> {
        Err(crate::lsp::manager::NoServerConfigured {
            language: language.to_string(),
        }
        .into())
    }
    async fn notify_file_changed(&self, _path: &std::path::Path) {}
    async fn shutdown_all(&self) {}
}

/// 25 of the 96 warned zeros mined from `usage.db` (20 of them in the week of 2026-11-30) were
/// `No LSP server configured for language: markdown`, and each ended "Retry shortly". No server
/// exists for the language, so the advice cannot work; the warning must send the reader to the
/// tools that do read the file.
/// `docs/boxes/quality/frictions/2026-11-10-symbols-answers-0-matches-as-success-when-the-language.md`
#[tokio::test]
async fn a_zero_for_a_language_with_no_server_does_not_advise_a_retry() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(dir.path().join("notes.md"), "# alpha\n").unwrap();
    let ctx = path_scoped_ctx(dir.path(), std::sync::Arc::new(NoServerConfiguredProvider)).await;

    let result = Symbols
        .call(json!({ "name": "alpha", "path": "notes.md" }), &ctx)
        .await
        .unwrap();

    assert_eq!(result["total"].as_u64(), Some(0));
    let w = result["completeness_warning"]
        .as_str()
        .expect("a zero from a file no server can read must say so");
    assert!(w.contains("notes.md"), "must name the file: {w}");
    assert!(
        !w.contains("Retry shortly"),
        "a language with no server does not become readable by waiting: {w}"
    );
    assert!(
        w.contains("grep"),
        "must name a tool that reads the file: {w}"
    );
}

/// The over-match guard for the test above: a server that failed to start MAY start next time, so
/// that zero keeps its retry advice.
#[tokio::test]
async fn a_zero_from_a_server_that_failed_to_start_keeps_the_retry_advice() {
    struct NeverStarts;
    #[async_trait::async_trait]
    impl crate::lsp::ops::LspProvider for NeverStarts {
        async fn get_or_start(
            &self,
            _language: &str,
            _workspace_root: &std::path::Path,
            _mux_override: Option<bool>,
        ) -> anyhow::Result<std::sync::Arc<dyn crate::lsp::ops::LspClientOps>> {
            anyhow::bail!("rust-analyzer failed to start: spawn refused")
        }
        async fn notify_file_changed(&self, _path: &std::path::Path) {}
        async fn shutdown_all(&self) {}
    }

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src").join("lib.rs"), "fn alpha() {}\n").unwrap();
    let ctx = path_scoped_ctx(dir.path(), std::sync::Arc::new(NeverStarts)).await;

    let result = Symbols
        .call(json!({ "name": "alpha", "path": "src/lib.rs" }), &ctx)
        .await
        .unwrap();

    let w = result["completeness_warning"].as_str().expect("warned");
    assert!(
        w.contains("Retry shortly"),
        "a start failure may clear: {w}"
    );
}

/// The single-file overview of a file whose language has no server and no grammar said "language
/// server for 'markdown' is still starting … Retry shortly — the server keeps warming". Nothing
/// is warming: `has_lsp_config("markdown")` is false.
#[tokio::test]
async fn an_overview_of_a_language_with_no_symbol_source_does_not_say_a_server_is_starting() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(dir.path().join("notes.md"), "# alpha\n").unwrap();
    let ctx = path_scoped_ctx(dir.path(), std::sync::Arc::new(NoServerConfiguredProvider)).await;

    let err = Symbols
        .call(json!({ "path": "notes.md" }), &ctx)
        .await
        .expect_err("a file with no symbol source cannot be listed");

    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("an input error the caller can act on");
    assert!(
        !rec.message.contains("still starting"),
        "no server exists, so none is starting: {}",
        rec.message
    );
    let hint = rec.hint().unwrap_or("");
    assert!(!hint.contains("Retry shortly"), "{hint}");
    assert!(
        hint.contains("read_file"),
        "must name a tool that works: {hint}"
    );
}

/// Run one `symbols` name search inside a cause-sink scope and return the cause it recorded.
async fn recorded_cause(
    ctx: &crate::tools::ToolContext,
    input: serde_json::Value,
) -> Option<crate::usage::completeness_cause::Cause> {
    use crate::usage::completeness_cause::CAUSE_SINK;
    CAUSE_SINK
        .scope(std::cell::RefCell::new(None), async {
            let _ = Symbols.call(input, ctx).await.unwrap();
            CAUSE_SINK.with(|s| *s.borrow())
        })
        .await
}

/// `usage.db` could not split warned zeros by cause because the warning lives in text that
/// `result_facts` cannot parse. A zero from a language with no server records `no_server`.
#[tokio::test]
async fn a_zero_for_a_language_with_no_server_records_the_no_server_cause() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::write(dir.path().join("notes.md"), "# alpha\n").unwrap();
    let ctx = path_scoped_ctx(dir.path(), std::sync::Arc::new(NoServerConfiguredProvider)).await;

    let cause = recorded_cause(&ctx, json!({ "name": "alpha", "path": "notes.md" })).await;

    assert_eq!(
        cause,
        Some(crate::usage::completeness_cause::Cause::NoServer)
    );
}

/// A server that failed to start records `server_failed`, not `no_server`: the two call for
/// different advice and different fixes.
#[tokio::test]
async fn a_zero_from_a_server_that_failed_to_start_records_the_server_failed_cause() {
    struct NeverStarts;
    #[async_trait::async_trait]
    impl crate::lsp::ops::LspProvider for NeverStarts {
        async fn get_or_start(
            &self,
            _language: &str,
            _workspace_root: &std::path::Path,
            _mux_override: Option<bool>,
        ) -> anyhow::Result<std::sync::Arc<dyn crate::lsp::ops::LspClientOps>> {
            anyhow::bail!("rust-analyzer failed to start: spawn refused")
        }
        async fn notify_file_changed(&self, _path: &std::path::Path) {}
        async fn shutdown_all(&self) {}
    }

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src").join("lib.rs"), "fn alpha() {}\n").unwrap();
    let ctx = path_scoped_ctx(dir.path(), std::sync::Arc::new(NeverStarts)).await;

    let cause = recorded_cause(&ctx, json!({ "name": "alpha", "path": "src/lib.rs" })).await;

    assert_eq!(
        cause,
        Some(crate::usage::completeness_cause::Cause::ServerFailed)
    );
}

/// A language server names a file by its URI, so on Windows without the `\\?\` of the canonical root.
/// Its match counts as one of the project, and one that the parser also finds is listed once.
// mutation: compare the server's path with the root as it comes. Red on Windows only: no other
// platform has the two spellings.
#[tokio::test]
async fn a_project_search_keeps_the_matches_a_server_names_by_uri() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(root.join("a.rs"), "fn alpha() {}\n").unwrap();
    let uri_spelled = crate::util::fs::strip_verbatim(&root).join("a.rs");
    // The parser finds `alpha`; only the server names `alpha_generated`.
    let symbols = ["alpha", "alpha_generated"].map(|name| {
        let mut sym = make_test_sym(name, None);
        sym.file = uri_spelled.clone();
        sym.end_line = 0;
        sym
    });
    let client = MockLspClient::new().with_workspace_symbols(symbols.to_vec());
    let ctx = path_scoped_ctx(&root, MockLspProvider::with_client(client)).await;

    let result = Symbols
        .call(json!({ "name": "alpha" }), &ctx)
        .await
        .unwrap();
    let mut names = names_in_order(&result);
    names.sort();
    assert_eq!(names, ["alpha", "alpha_generated"], "{result}");
    assert_eq!(result["files_count"], 1, "{result}");
}

/// A path-scoped name search whose files were all read and hold no match is a true zero for the
/// path, and still reads like "no such symbol": 75 of the 229 bare zeros mined from `usage.db` were
/// followed within 180 s by a call that found the same name in another file. The zero names where
/// the name lives, and says so in one line the caller can act on.
#[tokio::test]
async fn a_zero_under_a_path_names_the_file_where_the_symbol_lives() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let (a, b) = (src.join("a.rs"), src.join("b.rs"));
    std::fs::write(&a, "fn beta() {}\n").unwrap();
    std::fs::write(&b, "fn alpha() {}\n").unwrap();
    let alpha = crate::symbol_model::SymbolInfo {
        name: "alpha".to_string(),
        name_path: "alpha".to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: b.clone(),
        start_line: 0,
        end_line: 0,
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let client = MockLspClient::new()
        .with_symbols(&a, vec![])
        .with_symbols(&b, vec![alpha.clone()])
        .with_workspace_symbols(vec![alpha]);
    let ctx = path_scoped_ctx(dir.path(), MockLspProvider::with_client(client)).await;

    let result = Symbols
        .call(json!({ "name": "alpha", "path": "src/a.rs" }), &ctx)
        .await
        .unwrap();

    assert_eq!(result["total"].as_u64(), Some(0), "{result}");
    assert!(
        result.get("completeness_warning").is_none(),
        "the zero is true for the path: it is a pointer, not a completeness warning: {result}"
    );
    let files = result["found_elsewhere"]["files"].to_string();
    assert!(files.contains("src/b.rs"), "must name the file: {result}");
    let text = Symbols.format_compact(&result).unwrap();
    assert!(text.contains("src/b.rs"), "the text must carry it: {text}");
    assert!(
        text.contains("without `path`"),
        "and say what to do about it: {text}"
    );
}

/// Guards for the test above: the pointer appears only when the name exists elsewhere.
#[tokio::test]
async fn a_zero_under_a_path_points_nowhere_when_the_name_exists_nowhere() {
    use crate::lsp::mock::{MockLspClient, MockLspProvider};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let a = src.join("a.rs");
    std::fs::write(&a, "fn beta() {}\n").unwrap();
    let client = MockLspClient::new().with_symbols(&a, vec![]);
    let ctx = path_scoped_ctx(dir.path(), MockLspProvider::with_client(client)).await;

    let result = Symbols
        .call(json!({ "name": "alpha", "path": "src/a.rs" }), &ctx)
        .await
        .unwrap();

    assert_eq!(result["total"].as_u64(), Some(0), "{result}");
    assert!(result.get("found_elsewhere").is_none(), "{result}");
    assert_eq!(
        Symbols.format_compact(&result).unwrap(),
        "0 matches",
        "a trustworthy zero stays bare"
    );
}

/// A context over a project root whose language server knows `Point/a` in `file`, a file
/// OUTSIDE the project root.
#[cfg(unix)]
async fn outside_root_ctx(dir: &tempfile::TempDir, file: &std::path::Path) -> ToolContext {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let method = SymbolInfo {
        name: "a".to_string(),
        name_path: "Point/a".to_string(),
        kind: SymbolKind::Method,
        file: file.to_path_buf(),
        start_line: 2,
        end_line: 4,
        start_col: 7,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(file, vec![method]));
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    }
}

#[cfg(unix)]
#[tokio::test]
async fn edit_code_outside_the_root_returns_an_ack_handle_and_the_replay_writes() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // `/var/tmp` is outside the project root and outside the system temp dir the write
    // allowlist names, so it is "outside" in every environment.
    let outside = tempfile::tempdir_in("/var/tmp").unwrap();
    let original =
        "struct Point { x: f64, y: f64 }\nimpl Point {\n    fn a(&self) -> f64 {\n        1.0\n    }\n}\n";
    let file = std::fs::canonicalize(outside.path()).unwrap().join("p.rs");
    std::fs::write(&file, original).unwrap();
    let ctx = outside_root_ctx(&dir, &file).await;

    let first = EditCode
        .call(
            json!({
                "action": "replace", "symbol": "Point/a",
                "path": file.to_str().unwrap(),
                "body": "fn a(&self) -> f64 {\n    42.0\n}",
            }),
            &ctx,
        )
        .await
        .expect("an out-of-root write answers with a handle, not an error");
    let handle = first["pending_ack"].as_str().expect("pending_ack handle");
    assert!(handle.starts_with("@ack_"), "{first}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        original,
        "nothing is written before the replay"
    );

    EditCode
        .call(json!({ "path": handle }), &ctx)
        .await
        .expect("the replay performs the edit");
    assert!(std::fs::read_to_string(&file).unwrap().contains("42.0"));
}

#[cfg(unix)]
#[tokio::test]
async fn edit_code_rename_outside_the_root_refuses_without_naming_an_approval() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    // `/var/tmp` is outside the project root and outside the system temp dir the write
    // allowlist names, so it is "outside" in every environment.
    let outside = tempfile::tempdir_in("/var/tmp").unwrap();
    let file = std::fs::canonicalize(outside.path()).unwrap().join("p.rs");
    std::fs::write(
        &file,
        "struct Point;\nimpl Point {\n    fn a(&self) {}\n}\n",
    )
    .unwrap();
    let ctx = outside_root_ctx(&dir, &file).await;

    let err = EditCode
        .call(
            json!({
                "action": "rename", "symbol": "Point/a",
                "path": file.to_str().unwrap(), "new_name": "b",
            }),
            &ctx,
        )
        .await
        .expect_err("rename works inside the project root only");
    let text = format!("{err:#}");
    assert!(!text.contains("approve_"), "{text}");
    assert!(!text.contains("@ack_"), "rename mints no handle: {text}");
    assert!(text.contains("project root"), "{text}");
}

// --- CAP-18: write answers name the post-write lines and the checks that passed ---

/// `src/lib.rs` holds `a` (lines 1-3) and `b` (lines 4-6); the mock LSP knows both.
async fn lines_checked_fixture() -> (tempfile::TempDir, ToolContext, std::path::PathBuf) {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let file = root.join("src").join("lib.rs");
    std::fs::write(
        &file,
        "fn a() -> u8 {\n    1\n}\nfn b() -> u8 {\n    2\n}\n",
    )
    .unwrap();
    let sym = |name: &str, start: u32, end: u32| SymbolInfo {
        name: name.to_string(),
        name_path: name.to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: start,
        end_line: end,
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let lsp = MockLspProvider::with_client(
        MockLspClient::new().with_symbols(&file, vec![sym("a", 0, 2), sym("b", 3, 5)]),
    );
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: buf(),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    (dir, ctx, file)
}

#[tokio::test]
async fn edit_code_replace_answers_the_new_lines_and_keeps_the_old_range() {
    let (_dir, ctx, _file) = lines_checked_fixture().await;

    let out = EditCode
        .call(
            json!({
                "action": "replace", "symbol": "a", "path": "src/lib.rs",
                "body": "fn a() -> u8 {\n    let x = 1;\n    let y = x;\n    y\n}",
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(out["lines"], json!(["2-4"]), "{out}");
    assert_eq!(
        out["replaced_lines"], "1-3",
        "the OLD range keeps its meaning: {out}"
    );
    assert_eq!(out["checked"], json!(["syntax", "symbols"]), "{out}");
}

#[tokio::test]
async fn edit_code_remove_names_the_seam() {
    let (_dir, ctx, file) = lines_checked_fixture().await;

    let out = EditCode
        .call(
            json!({"action": "remove", "symbol": "a", "path": "src/lib.rs"}),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "fn b() -> u8 {\n    2\n}\n"
    );
    assert_eq!(out["lines"], json!(["1-1"]), "the seam at the top: {out}");
    assert_eq!(out["removed_lines"], "1-3", "{out}");
    assert_eq!(out["checked"], json!(["syntax", "symbols"]), "{out}");
}

#[tokio::test]
async fn edit_code_insert_names_the_inserted_lines() {
    let (_dir, ctx, file) = lines_checked_fixture().await;

    let out = EditCode
        .call(
            json!({
                "action": "insert", "symbol": "b", "path": "src/lib.rs",
                "body": "fn c() -> u8 {\n    3\n}", "position": "after",
            }),
            &ctx,
        )
        .await
        .unwrap();

    // The range must cover the inserted function, whatever separator line the insert adds.
    let written = std::fs::read_to_string(&file).unwrap();
    let lines = out["lines"].as_array().expect("lines is an array");
    assert_eq!(lines.len(), 1, "one inserted block: {out}");
    let (a, b) = lines[0].as_str().unwrap().split_once('-').unwrap();
    let (a, b): (usize, usize) = (a.parse().unwrap(), b.parse().unwrap());
    let named: Vec<&str> = written.lines().skip(a - 1).take(b - a + 1).collect();
    assert!(
        named.contains(&"fn c() -> u8 {") && named.contains(&"    3"),
        "the named lines must hold the inserted function: {named:?} of\n{written}"
    );
    assert_eq!(out["checked"], json!(["syntax"]), "{out}");
}

#[test]
fn edit_code_checked_lists_only_what_ran_and_passed() {
    use crate::symbol::edit::CorruptionVerdict::{Clean, Unverified};
    use crate::tools::write_report::Check::{Symbols, Syntax};
    let rs = std::path::Path::new("a.rs");
    let c = std::path::Path::new("a.c");
    let checked = super::edit_code::checked_for;
    assert_eq!(
        checked(&Clean, rs, "fn a() {}\n", true),
        vec![Syntax, Symbols]
    );
    // No AST on either side of the write: nothing compared the symbols.
    assert_eq!(checked(&Clean, rs, "fn a() {}\n", false), vec![Syntax]);
    // No grammar for C: nothing was parsed.
    assert!(checked(&Clean, c, "int f( {\n", false).is_empty());
    // The file does not parse after the write.
    assert_eq!(checked(&Clean, rs, "fn a( {\n", true), vec![Symbols]);
    // Symbol extraction failed: only `corruption_check: "skipped"` speaks.
    assert!(checked(&Unverified, rs, "fn a() {}\n", true).is_empty());
}

/// A path that is missing under the active root is the usual shape of "this file lives in another
/// checkout": an agent that works in a worktree passes `src/lib.rs` and the session is rooted
/// elsewhere. Every action must say the file is absent, name the root it searched and name the
/// `workspace=` pin, instead of letting the language-server layer fail with `Failed to read file
/// for didOpen` and no remedy.
#[tokio::test]
async fn edit_code_on_a_path_missing_under_the_root_says_file_not_found_and_names_workspace() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let ctx = test_ctx_with_agent(agent);

    for (action, extra) in [
        ("remove", json!({})),
        ("replace", json!({ "body": "fn f() {}" })),
        ("insert", json!({ "body": "fn g() {}" })),
        ("rename", json!({ "new_name": "g" })),
    ] {
        let mut input = json!({
            "action": action, "symbol": "f", "path": "src/only_in_another_checkout.rs",
        });
        for (k, v) in extra.as_object().unwrap() {
            input[k] = v.clone();
        }
        let err = EditCode
            .call(input, &ctx)
            .await
            .expect_err("the file is absent under this root");
        let recoverable = err
            .downcast_ref::<crate::error::RecoverableError>()
            .unwrap_or_else(|| panic!("{action}: a missing file is recoverable, got: {err:#}"));
        assert!(
            recoverable.message.starts_with("file not found:"),
            "{action}: usage classification keys on this prefix; got: {}",
            recoverable.message
        );
        assert!(
            recoverable.message.contains(&root.display().to_string()),
            "{action}: the error must name the root it searched; got: {}",
            recoverable.message
        );
        assert!(
            recoverable.hint().is_some_and(|h| h.contains("workspace=")),
            "{action}: the hint must name the `workspace=` pin; got: {:?}",
            recoverable.hint()
        );
    }
}

/// A symbol as `typescript-language-server` reports a function passed to a call: the range is
/// the function node alone. `start` and `end` are 0-indexed.
fn callback_symbol(name_path: &str, name: &str, start: u32, end: u32) -> SymbolInfo {
    SymbolInfo {
        name: name.to_string(),
        name_path: name_path.to_string(),
        kind: crate::symbol_model::SymbolKind::Function,
        file: PathBuf::from("a.test.ts"),
        start_line: start,
        end_line: end,
        start_col: 0,
        children: vec![],
        range_start_line: Some(start),
        detail: None,
    }
}

fn check_callback(source: &str, name_path: &str, start: u32, end: u32) -> anyhow::Result<()> {
    let name = name_path
        .rsplit_once(" callback/")
        .map_or(name_path, |(_, own)| own);
    let lines: Vec<&str> = source.lines().collect();
    validate_symbol_position(&callback_symbol(name_path, name, start, end), &lines)
}

/// The names and ranges below are what typescript-language-server answers for these sources.
#[test]
fn validate_symbol_position_callback_accepts_a_whole_call_statement() {
    let cases: &[(&str, &str, u32)] = &[
        (
            "test(\"adds two numbers\", () => {\n  const a = 1;\n});\n",
            "test(\"adds two numbers\") callback",
            2,
        ),
        (
            "test.only(\"only one\", () => {\n  const a = 1;\n});\n",
            "test.only(\"only one\") callback",
            2,
        ),
        (
            "test(\"with options\", { timeout: 1 }, () => {\n  const a = 1;\n});\n",
            "test(\"with options\") callback",
            2,
        ),
        (
            "test(\"timeout last\", async function () {\n  const a = 1;\n}, 5000); // slow\n",
            "test(\"timeout last\") callback",
            2,
        ),
        (
            "await t.test(`tmpl ${1 + 1}`, async (\n  t,\n) => {\n  const a = 1;\n});\n",
            "t.test(`tmpl ${1 + 1}`) callback",
            4,
        ),
        (
            "foo().bar(\"tail only\", () => {\n  const a = 1;\n});\n",
            "bar(\"tail only\") callback",
            2,
        ),
        ("beforeEach(function* () {});\n", "beforeEach() callback", 0),
    ];
    for (source, name, end) in cases {
        let got = check_callback(source, name, 0, *end);
        assert!(got.is_ok(), "{name}: {got:?}");
    }
}

/// The server cuts the arguments at 150 UTF-16 units, so the closing quote is gone.
#[test]
fn validate_symbol_position_callback_accepts_a_name_the_server_cut() {
    for letter in ["x", "ș"] {
        let source = format!("test(\"{}\", () => {{\n}});\n", letter.repeat(200));
        let name = format!("test(\"{}...) callback", letter.repeat(149));
        let got = check_callback(&source, &name, 0, 1);
        assert!(got.is_ok(), "{letter}: {got:?}");
    }
    let callee = "c".repeat(200);
    let source = format!("{callee}(\"x\", () => {{\n}});\n");
    let name = format!("{}... callback", "c".repeat(150));
    let got = check_callback(&source, &name, 0, 1);
    assert!(got.is_ok(), "long callee: {got:?}");
}

#[test]
fn validate_symbol_position_callback_refuses_a_stale_position() {
    let source = "test(\"other\", () => {\n  const a = 1;\n});\ntest(\"mine\", () => {\n});\n";
    // The old lines of `mine` now hold `other`; `mine` with an end that is not its own.
    for (start, end) in [(0, 2), (3, 3), (2, 4), (40, 41)] {
        let err = check_callback(source, "test(\"mine\") callback", start, end)
            .expect_err("stale position must be refused");
        let msg = err.to_string();
        assert!(
            msg.contains("stale") || msg.contains("beyond file end"),
            "({start}, {end}): {msg}"
        );
    }
    check_callback(source, "test(\"mine\") callback", 3, 4).expect("the current position");
}

/// The same test name under two `describe`s is two symbols; the name path tells them apart,
/// and a position that drifted onto the other one is refused.
#[test]
fn validate_symbol_position_callback_checks_the_enclosing_callbacks() {
    let source = "describe(\"a\", () => {\n  it(\"works\", () => {});\n});\n\
                  describe(\"b\", () => {\n  it(\"works\", () => {});\n});\n";
    let in_a = "describe(\"a\") callback/it(\"works\") callback";
    let in_b = "describe(\"b\") callback/it(\"works\") callback";
    check_callback(source, in_a, 1, 1).expect("it under a");
    check_callback(source, in_b, 4, 4).expect("it under b");
    check_callback(source, in_a, 4, 4).expect_err("a's path on b's lines");
    check_callback(source, "it(\"works\") callback", 4, 4).expect_err("a top-level path");

    // A class or a method in the name path is not a callback and does not have to be matched.
    let in_method = "class C {\n  m() {\n    this.on(\"e\", () => {\n    });\n  }\n}\n";
    let lines: Vec<&str> = in_method.lines().collect();
    let sym = callback_symbol("C/m/on(\"e\") callback", "on(\"e\") callback", 2, 3);
    validate_symbol_position(&sym, &lines).expect("callback in a method");
}

#[test]
fn validate_symbol_position_callback_refuses_names_it_cannot_tell_apart() {
    let source = "useEffect(() => {\n  a();\n}, []);\nuseEffect(() => {\n  b();\n}, []);\n";
    let err = check_callback(source, "useEffect() callback", 0, 2)
        .expect_err("two callbacks answer to this name");
    assert!(err.to_string().contains("2 callbacks"), "{err}");
}

/// A line edit replaces whole lines. Where the symbol's lines are not exactly one call
/// statement, it would cut the code around them, so the refusal says that and not "stale".
#[test]
fn validate_symbol_position_callback_refuses_lines_that_cut_a_statement() {
    let cases: &[(&str, &str, u32, u32)] = &[
        // The arrow starts below `test(`: the server's range begins at the arrow.
        (
            "test(\n  \"multi line call\",\n  async () => {\n    a();\n  },\n);\n",
            "test(\"multi line call\") callback",
            2,
            4,
        ),
        (
            "test(\"arrow below\",\n  () => {\n    a();\n  });\n",
            "test(\"arrow below\") callback",
            1,
            3,
        ),
        // Two statements on one line.
        (
            "test(\"a\", () => {}); test(\"b\", () => {\n});\n",
            "test(\"a\") callback",
            0,
            0,
        ),
        // The statement goes on after the callback's last line.
        (
            "useEffect(() => {\n  a();\n}, [\n  b,\n]);\n",
            "useEffect() callback",
            0,
            2,
        ),
        // Not a call statement: the enclosing `const` is the symbol to edit.
        (
            "const r = items.map((i) => {\n  return i;\n});\n",
            "items.map() callback",
            0,
            2,
        ),
        // Inside another function on the same lines.
        (
            "describe(\"x\", () => it(\"y\", () => {}));\n",
            "describe(\"x\") callback/it(\"y\") callback",
            0,
            0,
        ),
    ];
    for (source, name, start, end) in cases {
        let err = check_callback(source, name, *start, *end)
            .expect_err("lines that are not one statement");
        let msg = err.to_string();
        assert!(
            msg.contains("not one whole call statement"),
            "{name}: {msg}"
        );
    }
}

/// Kotlin's server drops the backticks of a test name, so a real name can end in `callback`.
#[test]
fn validate_symbol_position_callback_rule_is_for_javascript_and_typescript_only() {
    let mut sym = callback_symbol("runs the callback", "runs the callback", 0, 1);
    sym.file = PathBuf::from("ATest.kt");
    validate_symbol_position(&sym, &["fun `runs the callback`() {", "}"])
        .expect("a Kotlin name is read from the line");
}

const CALLBACK_FILE: &str = "describe(\"sum\", () => {\n  test(\"adds two numbers\", () => {\n    const sum = 1 + 1;\n  });\n});\n";

/// Run `edit_code` on the inner test of [`CALLBACK_FILE`], with the symbols the server gives
/// for it and `source` on disk.
async fn edit_callback(mut args: Value, source: &str) -> (anyhow::Result<Value>, String) {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let file = root.join("a.test.ts");
    std::fs::write(&file, source).unwrap();

    let outer = "describe(\"sum\") callback";
    let inner = "test(\"adds two numbers\") callback";
    let name_path = format!("{outer}/{inner}");
    let mut child = callback_symbol(&name_path, inner, 1, 3);
    child.file = file.clone();
    let mut parent = callback_symbol(outer, outer, 0, 4);
    parent.file = file.clone();
    parent.children = vec![child];
    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&file, vec![parent]));

    args["path"] = json!("a.test.ts");
    args["symbol"] = json!(name_path);
    let out = EditCode.call(args, &ctx).await;
    (out, std::fs::read_to_string(&file).unwrap())
}

#[tokio::test]
async fn edit_code_replaces_a_test_callback() {
    let body = "test(\"adds two numbers\", () => {\n  const sum = 2 + 2;\n});";
    let args = json!({"action": "replace", "body": body});
    let (out, after) = edit_callback(args, CALLBACK_FILE).await;
    out.expect("replace");
    assert_eq!(after, CALLBACK_FILE.replace("1 + 1", "2 + 2"));
}

#[tokio::test]
async fn edit_code_inserts_before_and_after_a_test_callback() {
    let at = |text: &str, needle: &str| text.find(needle).unwrap_or_else(|| panic!("{text}"));
    let added = "test(\"added\", () => {});";

    let args = json!({"action": "insert", "position": "before", "body": added});
    let (out, after) = edit_callback(args, CALLBACK_FILE).await;
    out.expect("insert before");
    assert!(at(&after, "\"added\"") > at(&after, "describe("), "{after}");
    assert!(
        at(&after, "\"added\"") < at(&after, "\"adds two numbers\""),
        "{after}"
    );

    let args = json!({"action": "insert", "position": "after", "body": added});
    let (out, after) = edit_callback(args, CALLBACK_FILE).await;
    out.expect("insert after");
    assert!(
        after.contains("    const sum = 1 + 1;\n  });\n"),
        "the test itself is untouched: {after}"
    );
    assert!(at(&after, "\"added\"") > at(&after, "const sum"), "{after}");
    assert!(after.ends_with(&format!("  {added}\n}});\n")), "{after}");
}

#[tokio::test]
async fn edit_code_removes_a_test_callback() {
    let (out, after) = edit_callback(json!({"action": "remove"}), CALLBACK_FILE).await;
    out.expect("remove");
    assert!(!after.contains("adds two numbers"), "{after}");
    assert!(!after.contains("const sum"), "{after}");
    assert!(after.starts_with("describe(\"sum\", () => {\n"), "{after}");
    assert!(after.ends_with("});\n"), "{after}");
}

#[tokio::test]
async fn edit_code_refuses_a_callback_whose_lines_hold_another_test() {
    let stale = CALLBACK_FILE.replace("adds two numbers", "other");
    for args in [
        json!({"action": "replace", "body": "test(\"adds two numbers\", () => {});"}),
        json!({"action": "insert", "position": "before", "body": "a();"}),
        json!({"action": "insert", "position": "after", "body": "a();"}),
        json!({"action": "remove"}),
    ] {
        let (out, after) = edit_callback(args.clone(), &stale).await;
        let err = out.expect_err("a different test sits on these lines");
        assert!(err.to_string().contains("stale"), "{args}: {err}");
        assert_eq!(after, stale, "{args}: the file must not change");
    }
}

/// The rows of (source, name path, first line, last line) that the position check judges
/// otherwise than `accept`. A refusal counts only when it is the "not one whole statement" one.
fn wrong_verdicts(accept: bool, rows: &[(&str, &str, u32, u32)]) -> Vec<String> {
    rows.iter()
        .filter(
            |(source, name, start, end)| match check_callback(source, name, *start, *end) {
                Ok(()) => !accept,
                Err(e) => accept || !e.to_string().contains("not one whole call statement"),
            },
        )
        .map(|(source, ..)| source.to_string())
        .collect()
}

/// A braceless body is a statement too, but its lines cannot be edited without the header:
/// removing them would give the header the next statement.
#[test]
fn validate_symbol_position_callback_refuses_a_braceless_body() {
    let name = "test(\"a\") callback";
    let rows = [
        (
            "for (const n of xs)\n  test(\"a\", () => {\n  });\n",
            name,
            1,
            2,
        ),
        ("for (;;)\n  test(\"a\", () => {\n  });\n", name, 1, 2),
        ("if (x)\n  test(\"a\", () => {\n  });\n", name, 1, 2),
        (
            "if (x) {\n} else\n  test(\"a\", () => {\n  });\n",
            name,
            2,
            3,
        ),
        ("while (x)\n  test(\"a\", () => {\n  });\n", name, 1, 2),
        ("do\n  test(\"a\", () => {\n  });\nwhile (x);\n", name, 1, 2),
        ("label:\n  test(\"a\", () => {\n  });\n", name, 1, 2),
    ];
    assert_eq!(wrong_verdicts(false, &rows), Vec::<String>::new());
}

#[test]
fn validate_symbol_position_callback_accepts_a_statement_of_a_block() {
    let name = "test(\"a\") callback";
    let rows = [
        (
            "for (const n of xs) {\n  test(\"a\", () => {\n  });\n}\n",
            name,
            1,
            2,
        ),
        (
            "switch (x) {\n  case 1:\n    test(\"a\", () => {\n    });\n}\n",
            name,
            2,
            3,
        ),
        (
            "switch (x) {\n  default:\n    test(\"a\", () => {\n    });\n}\n",
            name,
            2,
            3,
        ),
    ];
    assert_eq!(wrong_verdicts(true, &rows), Vec::<String>::new());
}

/// Each statement here sits where a statement may be edited, so only the text before it on its
/// first line refuses it. (The `if` row is also a braceless body.)
#[test]
fn validate_symbol_position_callback_refuses_code_before_the_statement() {
    let name = "test(\"a\") callback";
    let rows = [
        ("f(); test(\"a\", () => {\n});\n", name, 0, 1),
        ("{ test(\"a\", () => {\n});\n}\n", name, 0, 1),
        (
            "switch (x) {\n  case 1: test(\"a\", () => {\n  });\n}\n",
            name,
            1,
            2,
        ),
        ("if (x) test(\"a\", () => {\n});\n", name, 0, 1),
    ];
    assert_eq!(wrong_verdicts(false, &rows), Vec::<String>::new());
}

/// The call may sit in a method chain or inside another call, as long as the statement is
/// the callback's lines.
#[test]
fn validate_symbol_position_callback_accepts_a_chain_and_a_wrapping_call() {
    let rows = [
        (
            "test(\"a\", () => {\n}).timeout(5000);\n",
            "test(\"a\") callback",
            0,
            1,
        ),
        (
            "app.get(\"/x\", auth(async (req) => {\n}));\n",
            "auth() callback",
            0,
            1,
        ),
        (
            "await new Foo().run(\"a\", () => {\n}).then(done);\n",
            "run(\"a\") callback",
            0,
            1,
        ),
    ];
    assert_eq!(wrong_verdicts(true, &rows), Vec::<String>::new());
}

/// A test name may hold the text that separates the segments of a name path.
#[test]
fn validate_symbol_position_callback_reads_an_enclosing_name_that_holds_the_separator() {
    let rows = [(
        "describe(\"a callback/b\", () => {\n  it(\"x\", () => {});\n});\n",
        "describe(\"a callback/b\") callback/it(\"x\") callback",
        1,
        1,
    )];
    assert_eq!(wrong_verdicts(true, &rows), Vec::<String>::new());
}

/// The lines of a callback hold the whole call, so a body with no top-level call statement
/// would delete the call. A body that holds a call statement (even after comments, a helper
/// binding, or `await`) is an ordinary replace.
#[tokio::test]
async fn edit_code_refuses_a_callback_replaced_by_a_bare_function() {
    let block = "{\n  const sum = 2 + 2;\n}";
    let no_call = [
        format!("() => {block}"),
        format!("async () => {block};"),
        format!("(x) => {block}"),
        format!("(() => {block});"),
        format!("function () {block}"),
        format!("async function () {block}"),
        format!("function f() {block};"),
        format!("function* f() {block}"),
        format!("// why\n() => {block}"),
        // Bodies with no top-level call statement that slipped past `is_bare_function`:
        "const x = 1;".to_string(),
        "const x = foo();".to_string(),
        format!("() => {block},"),
        format!("() => {block} as any"),
        String::new(),
        "   \n  ".to_string(),
        "// just a comment".to_string(),
        "/* only a block comment */".to_string(),
        "export default () => {}".to_string(),
        "() => {\n  test(\"nested\", () => {});\n}".to_string(),
        // Inner test-body statements that happen to contain a call (including function-bearing calls):
        "const sum = 2 + 2;\nexpect(sum).toBe(4);".to_string(),
        "setup();".to_string(),
        "assert.equal(1 + 1, 2);".to_string(),
        "expect(() => parse(\"\")).toThrow();".to_string(),
        "arr.map(() => 1);".to_string(),
        "items.forEach((i) => check(i));".to_string(),
        "expect(fn(() => 1)).toBe(2);".to_string(),
        "expect(/ok/.test(out)).toBe(true);".to_string(),
        "assert(/ok/.test(out));".to_string(),
        "/ok/.test(out);".to_string(),
        "new RegExp(s).test(out);".to_string(),
        "expect(test(\"a\", () => {})).toBe(1);".to_string(),
        format!("beforeEach(() => {block});"),
    ];
    let mut wrong = Vec::new();
    for body in no_call {
        let args = json!({"action": "replace", "body": body});
        let (out, after) = edit_callback(args, CALLBACK_FILE).await;
        let refused = out.is_err_and(|e| e.to_string().contains("send `test(…, () => {…})`"));
        if !refused || after != CALLBACK_FILE {
            wrong.push(body);
        }
    }
    let valid_calls = [
        (
            format!("test.skip(\"adds two numbers\", () => {block});"),
            "  test.skip(",
        ),
        (
            "test.skip(\"adds two numbers\", fnRef);".to_string(),
            "  test.skip(\"adds two numbers\", fnRef);",
        ),
        (format!("it(\"renamed\", () => {block});"), "  it("),
        (
            format!("it.only(\"renamed\", () => {block});"),
            "  it.only(",
        ),
        (
            format!("specify(\"renamed\", () => {block});"),
            "  specify(",
        ),
        (
            "test.todo(\"adds two numbers\");".to_string(),
            "  test.todo(",
        ),
        (
            format!("test.each([1, 2])(\"n=%i\", (n) => {block});"),
            "  test.each([1, 2])(",
        ),
        (
            format!("test(\"adds two numbers\", () => {block}).timeout(5000);"),
            ").timeout(5000);",
        ),
        (
            format!("// keep\ntest(\"adds two numbers\", () => {block});"),
            "  // keep\n  test(",
        ),
        (
            format!("await test(\"adds two numbers\", async () => {block});"),
            "  await test(",
        ),
        (
            "const expected = 4;\ntest(\"adds two numbers\", () => {\n  const sum = expected;\n});"
                .to_string(),
            "  const expected = 4;\n  test(",
        ),
    ];
    for (body, needle) in valid_calls {
        let args = json!({"action": "replace", "body": body});
        let (out, after) = edit_callback(args, CALLBACK_FILE).await;
        if out.is_err() || !after.contains(needle) {
            wrong.push(body);
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// `symbols(name=...)` accepts callback names it printed itself without `exact=true`,
/// even when the test title contains regex metacharacters (`.*`, `|`, `[a-z]`, `(`, `)`),
/// while still refusing genuine regex patterns.
#[tokio::test]
async fn symbols_name_finds_js_ts_callback_without_exact_flag() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let file = root.join("a.test.ts");
    let source = "test(\"adds\", () => {\n  const x = 1;\n});\n\
                  describe(\"foo.*bar|baz [a-z]+?\", () => {\n  it(\"a (b)\", () => {});\n});\n";
    std::fs::write(&file, source).unwrap();

    let simple_name = "test(\"adds\") callback";
    let regexy_name = "describe(\"foo.*bar|baz [a-z]+?\") callback";
    let nested_name = "it(\"a (b)\") callback";
    let nested_path = format!("{regexy_name}/{nested_name}");

    let mut simple = callback_symbol(simple_name, simple_name, 0, 2);
    simple.file = file.clone();
    let mut nested = callback_symbol(&nested_path, nested_name, 4, 4);
    nested.file = file.clone();
    let mut regexy = callback_symbol(regexy_name, regexy_name, 3, 5);
    regexy.file = file.clone();
    regexy.children = vec![nested];

    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp = MockLspProvider::with_client(
        MockLspClient::new().with_symbols(&file, vec![simple, regexy]),
    );

    for target in [simple_name, regexy_name, nested_name] {
        let out = Symbols
            .call(json!({"name": target, "path": "a.test.ts"}), &ctx)
            .await
            .unwrap_or_else(|e| panic!("callback name `{target}` must not be refused: {e}"));
        let syms = out["symbols"].as_array().expect("symbols array");
        assert_eq!(syms.len(), 1, "expected 1 match for `{target}`, got {out}");
        assert_eq!(syms[0]["name"].as_str(), Some(target));
    }

    // Genuine regex patterns remain refused.
    for regex in ["foo.*bar", "(foo|bar)", "[a-z]foo"] {
        let err = Symbols
            .call(json!({"name": regex, "path": "a.test.ts"}), &ctx)
            .await
            .expect_err(&format!("regex `{regex}` must stay refused"));
        assert!(
            err.to_string().contains("pattern looks like a regex"),
            "{regex}: {err}"
        );
    }
}

/// `edit_code(insert, position="after")` (plus `before`, `replace`, `remove`) on declarations
/// nested inside JS/TS test callbacks: data `const`, multi-line arrow `const` (including with a
/// truncated LSP end line), `let`, `var`, `function`, and destructured `const`.
#[tokio::test]
async fn edit_code_inserts_after_js_ts_symbols_nested_in_a_test_callback() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::SymbolKind;

    // 1. Exact reproduction from the bug entry: `const sum = 1 + 1;` inside `test(...)`.
    let repro_src = "import { test } from \"node:test\";\n\n\
                     test(\"adds two numbers\", () => {\n  const sum = 1 + 1;\n});\n";
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let file = root.join("sum.test.ts");
    std::fs::write(&file, repro_src).unwrap();

    let cb_name = "test(\"adds two numbers\") callback";
    let sum_path = format!("{cb_name}/sum");
    let sum_sym = SymbolInfo {
        name: "sum".to_string(),
        name_path: sum_path.clone(),
        kind: SymbolKind::Constant,
        file: file.clone(),
        start_line: 3,
        end_line: 3,
        start_col: 8,
        children: vec![],
        range_start_line: Some(3),
        detail: None,
    };
    let mut cb = callback_symbol(cb_name, cb_name, 2, 4);
    cb.file = file.clone();
    cb.children = vec![sum_sym];

    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&file, vec![cb]));

    // insert after
    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "sum.test.ts",
                "symbol": sum_path,
                "body": "const doubled = sum * 2;",
            }),
            &ctx,
        )
        .await
        .expect("insert after nested const sum");
    let after = std::fs::read_to_string(&file).unwrap();
    assert!(
        after.contains("  const sum = 1 + 1;\n\n  const doubled = sum * 2;\n});\n"),
        "insert after must land inside the callback right after `sum`: {after}"
    );

    // Reset file and verify insert before, replace, remove on the nested `sum`.
    std::fs::write(&file, repro_src).unwrap();
    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "before",
                "path": "sum.test.ts",
                "symbol": sum_path,
                "body": "const base = 1;",
            }),
            &ctx,
        )
        .await
        .expect("insert before nested const sum");
    let before_out = std::fs::read_to_string(&file).unwrap();
    assert!(
        before_out.contains(
            "test(\"adds two numbers\", () => {\n  const base = 1;\n\n  const sum = 1 + 1;\n});\n"
        ),
        "insert before nested sum: {before_out}"
    );

    std::fs::write(&file, repro_src).unwrap();
    EditCode
        .call(
            json!({
                "action": "replace",
                "path": "sum.test.ts",
                "symbol": sum_path,
                "body": "const sum = 2 + 2;",
            }),
            &ctx,
        )
        .await
        .expect("replace nested const sum");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        repro_src.replace("1 + 1", "2 + 2")
    );

    std::fs::write(&file, repro_src).unwrap();
    EditCode
        .call(
            json!({
                "action": "remove",
                "path": "sum.test.ts",
                "symbol": sum_path,
            }),
            &ctx,
        )
        .await
        .expect("remove nested const sum");
    let removed = std::fs::read_to_string(&file).unwrap();
    assert!(!removed.contains("const sum"), "{removed}");
    assert!(
        removed.ends_with("test(\"adds two numbers\", () => {\n});\n"),
        "{removed}"
    );

    // 2. Multi-line arrow const (with truncated LSP end_line), let, var, function, destructuring.
    let multi_src = "test(\"nested kinds\", () => {\n\
                     \x20\x20const sum = (\n\
                     \x20\x20\x20\x20a: number,\n\
                     \x20\x20\x20\x20b: number,\n\
                     \x20\x20) => {\n\
                     \x20\x20\x20\x20return a + b;\n\
                     \x20\x20};\n\
                     \x20\x20let count = 0;\n\
                     \x20\x20var legacy = 1;\n\
                     \x20\x20function helper(x: number) {\n\
                     \x20\x20\x20\x20return x;\n\
                     \x20\x20}\n\
                     \x20\x20const { a, b } = { a: 1, b: 2 };\n\
                     });\n";
    let multi_file = root.join("multi.test.ts");
    std::fs::write(&multi_file, multi_src).unwrap();

    let cb2_name = "test(\"nested kinds\") callback";
    let mk = |name: &str, kind: SymbolKind, start: u32, end: u32| SymbolInfo {
        name: name.to_string(),
        name_path: format!("{cb2_name}/{name}"),
        kind,
        file: multi_file.clone(),
        start_line: start,
        end_line: end,
        start_col: 2,
        children: vec![],
        range_start_line: Some(start),
        detail: None,
    };
    let mut cb2 = callback_symbol(cb2_name, cb2_name, 0, 13);
    cb2.file = multi_file.clone();
    cb2.children = vec![
        // Intentionally truncated LSP end_line (1 instead of 6): AST must pin line 6.
        mk("sum", SymbolKind::Function, 1, 1),
        mk("count", SymbolKind::Variable, 7, 7),
        mk("legacy", SymbolKind::Variable, 8, 8),
        mk("helper", SymbolKind::Function, 9, 11),
        mk("a", SymbolKind::Constant, 12, 12),
    ];

    let mut ctx2 = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx2.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&multi_file, vec![cb2]));

    // Insert after multi-line arrow `sum` must land AFTER `  };` (line 6), before `let count = 0;`.
    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "multi.test.ts",
                "symbol": format!("{cb2_name}/sum"),
                "body": "const afterSum = sum(1, 2);",
            }),
            &ctx2,
        )
        .await
        .expect("insert after multi-line arrow const");
    let out = std::fs::read_to_string(&multi_file).unwrap();
    assert!(
        out.contains("  };\n\n  const afterSum = sum(1, 2);\n\n  let count = 0;"),
        "insert after multi-line arrow must land after `}};`: {out}"
    );

    // Check `let`, `var`, `function`, destructured `const` each resolve their exact end line.
    for (name, expected_after) in [
        (
            "count",
            "  let count = 0;\n\n  const marker = 1;\n\n  var legacy = 1;",
        ),
        (
            "legacy",
            "  var legacy = 1;\n\n  const marker = 1;\n\n  function helper",
        ),
        ("helper", "  }\n\n  const marker = 1;\n\n  const { a, b }"),
        (
            "a",
            "  const { a, b } = { a: 1, b: 2 };\n\n  const marker = 1;\n});\n",
        ),
    ] {
        std::fs::write(&multi_file, multi_src).unwrap();
        EditCode
            .call(
                json!({
                    "action": "insert",
                    "position": "after",
                    "path": "multi.test.ts",
                    "symbol": format!("{cb2_name}/{name}"),
                    "body": "const marker = 1;",
                }),
                &ctx2,
            )
            .await
            .unwrap_or_else(|e| panic!("insert after `{name}` failed: {e}"));
        let got = std::fs::read_to_string(&multi_file).unwrap();
        assert!(got.contains(expected_after), "`{name}`:\n{got}");
    }
}

/// A nested `const sum` inside a test callback must never collide with a top-level `function sum`
/// or with another test's `const sum` of the same name.
#[tokio::test]
async fn edit_code_insert_after_disambiguates_nested_callback_symbol_from_top_level_and_sibling() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::SymbolKind;

    let src = "export function sum(a: number, b: number) {\n\
               \x20\x20return a + b;\n\
               }\n\n\
               test(\"first\", () => {\n\
               \x20\x20const sum = 1 + 1;\n\
               });\n\
               test(\"second\", () => {\n\
               \x20\x20const sum = 2 + 2;\n\
               });\n";

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let file = root.join("disambig.test.ts");
    std::fs::write(&file, src).unwrap();

    let top_sum = SymbolInfo {
        name: "sum".to_string(),
        name_path: "sum".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 2,
        start_col: 16,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };
    let mut cb1 = callback_symbol("test(\"first\") callback", "test(\"first\") callback", 4, 6);
    cb1.file = file.clone();
    cb1.children = vec![SymbolInfo {
        name: "sum".to_string(),
        name_path: "test(\"first\") callback/sum".to_string(),
        kind: SymbolKind::Constant,
        file: file.clone(),
        start_line: 5,
        end_line: 5,
        start_col: 8,
        children: vec![],
        range_start_line: Some(5),
        detail: None,
    }];
    let mut cb2 = callback_symbol(
        "test(\"second\") callback",
        "test(\"second\") callback",
        7,
        9,
    );
    cb2.file = file.clone();
    cb2.children = vec![SymbolInfo {
        name: "sum".to_string(),
        name_path: "test(\"second\") callback/sum".to_string(),
        kind: SymbolKind::Constant,
        file: file.clone(),
        start_line: 8,
        end_line: 8,
        start_col: 8,
        children: vec![],
        range_start_line: Some(8),
        detail: None,
    }];

    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp = MockLspProvider::with_client(
        MockLspClient::new().with_symbols(&file, vec![top_sum, cb1, cb2]),
    );

    // Insert after test("first") callback/sum
    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "disambig.test.ts",
                "symbol": "test(\"first\") callback/sum",
                "body": "const afterFirst = sum;",
            }),
            &ctx,
        )
        .await
        .expect("insert after first callback sum");
    let got = std::fs::read_to_string(&file).unwrap();
    assert!(
        got.contains(
            "test(\"first\", () => {\n  const sum = 1 + 1;\n\n  const afterFirst = sum;\n});\n"
        ),
        "must land in first test, not top-level or second: {got}"
    );

    // Insert after test("second") callback/sum
    std::fs::write(&file, src).unwrap();
    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "disambig.test.ts",
                "symbol": "test(\"second\") callback/sum",
                "body": "const afterSecond = sum;",
            }),
            &ctx,
        )
        .await
        .expect("insert after second callback sum");
    let got = std::fs::read_to_string(&file).unwrap();
    assert!(
        got.contains(
            "test(\"second\", () => {\n  const sum = 2 + 2;\n\n  const afterSecond = sum;\n});\n"
        ),
        "must land in second test: {got}"
    );

    // Insert after top-level `sum`
    std::fs::write(&file, src).unwrap();
    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "disambig.test.ts",
                "symbol": "sum",
                "body": "export const ZERO = 0;",
            }),
            &ctx,
        )
        .await
        .expect("insert after top-level sum");
    let got = std::fs::read_to_string(&file).unwrap();
    assert!(
        got.contains("  return a + b;\n}\n\nexport const ZERO = 0;\n\ntest(\"first\""),
        "must land after top-level sum: {got}"
    );
}

/// When a nested JS/TS declaration itself has syntax errors, insert-after must still refuse
/// with `"cannot determine end"` and blame the syntax errors without modifying the file.
#[tokio::test]
async fn edit_code_insert_after_nested_js_ts_symbol_refuses_broken_syntax() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::SymbolKind;

    let broken = "test(\"broken\", () => {\n  const sum = 1 +\n});\n";
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let file = root.join("broken.test.ts");
    std::fs::write(&file, broken).unwrap();

    let cb_name = "test(\"broken\") callback";
    let mut cb = callback_symbol(cb_name, cb_name, 0, 2);
    cb.file = file.clone();
    cb.children = vec![SymbolInfo {
        name: "sum".to_string(),
        name_path: format!("{cb_name}/sum"),
        kind: SymbolKind::Constant,
        file: file.clone(),
        start_line: 1,
        end_line: 1,
        start_col: 8,
        children: vec![],
        range_start_line: Some(1),
        detail: None,
    }];

    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&file, vec![cb]));

    let err = EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "broken.test.ts",
                "symbol": format!("{cb_name}/sum"),
                "body": "const x = 1;",
            }),
            &ctx,
        )
        .await
        .expect_err("broken syntax must refuse insert-after");
    let msg = err.to_string();
    assert!(msg.contains("cannot determine end"), "{msg}");
    assert!(msg.contains("has syntax errors"), "{msg}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), broken);
}

/// `insert after` on JS/TS declarations must refuse whenever splicing at `end_line + 1` would
/// land in the wrong scope or cut trailing code on the same line: `for` headers, non-last
/// multi-declarator bindings, and single-line blocks. A trailing line comment stays allowed.
#[tokio::test]
async fn edit_code_insert_after_js_ts_refuses_unsafe_scope_or_trailing_code() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::SymbolKind;

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();

    // 1. `for (let i = 0; i < n; i++) {` -> insert after `i` would land inside loop body.
    let for_src =
        "test(\"loop\", () => {\n  for (let i = 0; i < 3; i++) {\n    work(i);\n  }\n});\n";
    let for_file = root.join("for.test.ts");
    std::fs::write(&for_file, for_src).unwrap();
    let mut cb = callback_symbol("test(\"loop\") callback", "test(\"loop\") callback", 0, 4);
    cb.file = for_file.clone();
    cb.children = vec![SymbolInfo {
        name: "i".to_string(),
        name_path: "test(\"loop\") callback/i".to_string(),
        kind: SymbolKind::Variable,
        file: for_file.clone(),
        start_line: 1,
        end_line: 1,
        start_col: 11,
        children: vec![],
        range_start_line: Some(1),
        detail: None,
    }];
    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&for_file, vec![cb]));
    let err = EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "for.test.ts",
                "symbol": "test(\"loop\") callback/i",
                "body": "const x = 1;",
            }),
            &ctx,
        )
        .await
        .expect_err("for-loop header binding must refuse insert-after");
    assert!(err.to_string().contains("cannot determine end"), "{err}");
    assert_eq!(std::fs::read_to_string(&for_file).unwrap(), for_src);

    // 2. `const a = 1, b = () => { ... };` -> insert after `a` refused; after `b` allowed.
    let multi_decl_src =
        "test(\"multi\", () => {\n  const a = 1, b = () => {\n    return 2;\n  };\n});\n";
    let multi_decl_file = root.join("multi_decl.test.ts");
    std::fs::write(&multi_decl_file, multi_decl_src).unwrap();
    let mut cb = callback_symbol("test(\"multi\") callback", "test(\"multi\") callback", 0, 4);
    cb.file = multi_decl_file.clone();
    cb.children = vec![
        SymbolInfo {
            name: "a".to_string(),
            name_path: "test(\"multi\") callback/a".to_string(),
            kind: SymbolKind::Constant,
            file: multi_decl_file.clone(),
            start_line: 1,
            end_line: 1,
            start_col: 8,
            children: vec![],
            range_start_line: Some(1),
            detail: None,
        },
        SymbolInfo {
            name: "b".to_string(),
            name_path: "test(\"multi\") callback/b".to_string(),
            kind: SymbolKind::Function,
            file: multi_decl_file.clone(),
            start_line: 1,
            end_line: 3,
            start_col: 15,
            children: vec![],
            range_start_line: Some(1),
            detail: None,
        },
    ];
    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&multi_decl_file, vec![cb]));
    let err = EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "multi_decl.test.ts",
                "symbol": "test(\"multi\") callback/a",
                "body": "const x = 1;",
            }),
            &ctx,
        )
        .await
        .expect_err("non-last declarator `a` must refuse insert-after");
    assert!(err.to_string().contains("cannot determine end"), "{err}");
    assert_eq!(
        std::fs::read_to_string(&multi_decl_file).unwrap(),
        multi_decl_src
    );
    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "multi_decl.test.ts",
                "symbol": "test(\"multi\") callback/b",
                "body": "const afterB = b();",
            }),
            &ctx,
        )
        .await
        .expect("last declarator `b` may insert-after cleanly");
    assert!(std::fs::read_to_string(&multi_decl_file)
        .unwrap()
        .contains("  };\n\n  const afterB = b();\n});\n"));

    // 3. One-line callback block `test("t", () => { const sum = 1; });` -> refused.
    let oneline_cb_src = "test(\"t\", () => { const sum = 1; });\n";
    let oneline_cb_file = root.join("oneline_cb.test.ts");
    std::fs::write(&oneline_cb_file, oneline_cb_src).unwrap();
    let mut cb = callback_symbol("test(\"t\") callback", "test(\"t\") callback", 0, 0);
    cb.file = oneline_cb_file.clone();
    cb.children = vec![SymbolInfo {
        name: "sum".to_string(),
        name_path: "test(\"t\") callback/sum".to_string(),
        kind: SymbolKind::Constant,
        file: oneline_cb_file.clone(),
        start_line: 0,
        end_line: 0,
        start_col: 24,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    }];
    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&oneline_cb_file, vec![cb]));
    let err = EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "oneline_cb.test.ts",
                "symbol": "test(\"t\") callback/sum",
                "body": "const x = 2;",
            }),
            &ctx,
        )
        .await
        .expect_err("one-line block must refuse insert-after");
    assert!(err.to_string().contains("cannot determine end"), "{err}");
    assert_eq!(
        std::fs::read_to_string(&oneline_cb_file).unwrap(),
        oneline_cb_src
    );

    // 4. One-line `if (x) { const y = 1; }` -> refused.
    let oneline_if_src = "test(\"cond\", () => {\n  if (x) { const y = 1; }\n});\n";
    let oneline_if_file = root.join("oneline_if.test.ts");
    std::fs::write(&oneline_if_file, oneline_if_src).unwrap();
    let mut cb = callback_symbol("test(\"cond\") callback", "test(\"cond\") callback", 0, 2);
    cb.file = oneline_if_file.clone();
    cb.children = vec![SymbolInfo {
        name: "y".to_string(),
        name_path: "test(\"cond\") callback/y".to_string(),
        kind: SymbolKind::Constant,
        file: oneline_if_file.clone(),
        start_line: 1,
        end_line: 1,
        start_col: 17,
        children: vec![],
        range_start_line: Some(1),
        detail: None,
    }];
    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&oneline_if_file, vec![cb]));
    let err = EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "oneline_if.test.ts",
                "symbol": "test(\"cond\") callback/y",
                "body": "const z = 2;",
            }),
            &ctx,
        )
        .await
        .expect_err("one-line if block must refuse insert-after");
    assert!(err.to_string().contains("cannot determine end"), "{err}");
    assert_eq!(
        std::fs::read_to_string(&oneline_if_file).unwrap(),
        oneline_if_src
    );

    // 5. Trailing line comment on the declaration's end line stays allowed.
    let comment_src = "test(\"note\", () => {\n  const sum = 1; // keep note\n});\n";
    let comment_file = root.join("comment.test.ts");
    std::fs::write(&comment_file, comment_src).unwrap();
    let mut cb = callback_symbol("test(\"note\") callback", "test(\"note\") callback", 0, 2);
    cb.file = comment_file.clone();
    cb.children = vec![SymbolInfo {
        name: "sum".to_string(),
        name_path: "test(\"note\") callback/sum".to_string(),
        kind: SymbolKind::Constant,
        file: comment_file.clone(),
        start_line: 1,
        end_line: 1,
        start_col: 8,
        children: vec![],
        range_start_line: Some(1),
        detail: None,
    }];
    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&comment_file, vec![cb]));
    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "comment.test.ts",
                "symbol": "test(\"note\") callback/sum",
                "body": "const next = sum + 1;",
            }),
            &ctx,
        )
        .await
        .expect("trailing // comment must remain allowed for insert-after");
    assert!(std::fs::read_to_string(&comment_file)
        .unwrap()
        .contains("  const sum = 1; // keep note\n\n  const next = sum + 1;\n});\n"));
}

/// Multi-line destructuring (`const {\n  a,\n  b,\n} = obj;`, aliases `{ b: c }`, defaults
/// `{ a = 1 }`): `repair_symbol_range` / `replace` / `remove` must keep each binding's own line
/// range rather than widening it to `} = obj;`, while `insert after` lands after `} = obj;`.
#[tokio::test]
async fn edit_code_multiline_destructuring_keeps_own_range_and_inserts_after_statement() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::SymbolKind;

    let src = "test(\"destructure\", () => {\n\
               \x20\x20const {\n\
               \x20\x20\x20\x20a,\n\
               \x20\x20\x20\x20b: c,\n\
               \x20\x20\x20\x20d = 1,\n\
               \x20\x20} = obj;\n\
               });\n";

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let file = root.join("destr.test.ts");
    std::fs::write(&file, src).unwrap();

    let cb_name = "test(\"destructure\") callback";
    let mk = |name: &str, line: u32| SymbolInfo {
        name: name.to_string(),
        name_path: format!("{cb_name}/{name}"),
        kind: SymbolKind::Constant,
        file: file.clone(),
        start_line: line,
        end_line: line,
        start_col: 4,
        children: vec![],
        range_start_line: Some(line),
        detail: None,
    };

    // `repair_symbol_range` must NOT widen any destructured binding (`a`, alias `c`, default `d`).
    for (name, line) in [("a", 2), ("c", 3), ("d", 4)] {
        let mut sym = mk(name, line);
        assert!(
            crate::symbol::query::repair_symbol_range(&mut sym).is_none(),
            "`{name}` must not be widened to `}} = obj;`"
        );
        assert_eq!(sym.end_line, line, "`{name}` end_line must stay {line}");
    }

    let mut cb = callback_symbol(cb_name, cb_name, 0, 6);
    cb.file = file.clone();
    cb.children = vec![mk("a", 2), mk("c", 3), mk("d", 4)];
    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&file, vec![cb]));

    // `replace` on `a` replaces only line 2, keeping `const {`, `b: c`, `d = 1`, and `} = obj;`.
    EditCode
        .call(
            json!({
                "action": "replace",
                "path": "destr.test.ts",
                "symbol": format!("{cb_name}/a"),
                "body": "a: aRenamed,",
            }),
            &ctx,
        )
        .await
        .expect("replace destructured binding `a`");
    let replaced = std::fs::read_to_string(&file).unwrap();
    assert_eq!(replaced, src.replace("    a,\n", "    a: aRenamed,\n"));

    // `remove` on `a` removes only line 2, keeping the rest of the destructuring intact.
    std::fs::write(&file, src).unwrap();
    EditCode
        .call(
            json!({
                "action": "remove",
                "path": "destr.test.ts",
                "symbol": format!("{cb_name}/a"),
            }),
            &ctx,
        )
        .await
        .expect("remove destructured binding `a`");
    let removed = std::fs::read_to_string(&file).unwrap();
    assert_eq!(removed, src.replace("    a,\n", ""));

    // `insert after` on `a`, alias `c`, and default `d` all land cleanly after `} = obj;`.
    for name in ["a", "c", "d"] {
        std::fs::write(&file, src).unwrap();
        EditCode
            .call(
                json!({
                    "action": "insert",
                    "position": "after",
                    "path": "destr.test.ts",
                    "symbol": format!("{cb_name}/{name}"),
                    "body": "const afterDestr = c + d;",
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("insert after `{name}` failed: {e}"));
        let got = std::fs::read_to_string(&file).unwrap();
        assert!(
            got.contains("  } = obj;\n\n    const afterDestr = c + d;\n});\n")
                || got.contains("  } = obj;\n\n  const afterDestr = c + d;\n});\n"),
            "`{name}` insert-after must land after `}} = obj;`: {got}"
        );
    }
}

/// Covers ±1-line start-line fallback, `.tsx` (with JSX inside a test callback), and `.js`
/// end-to-end callback + nested symbol operations.
#[tokio::test]
async fn edit_code_and_symbols_cover_tsx_js_and_plus_minus_one_line_fallback() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::SymbolKind;

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();

    // 1. ±1-line fallback: LSP reports a lead-in line 1 line above `const sum` (e.g. a comment).
    let near_src = "test(\"near\", () => {\n  // sum comment\n  const sum = 1 + 1;\n});\n";
    let near_file = root.join("near.test.ts");
    std::fs::write(&near_file, near_src).unwrap();
    let mut cb = callback_symbol("test(\"near\") callback", "test(\"near\") callback", 0, 3);
    cb.file = near_file.clone();
    cb.children = vec![SymbolInfo {
        name: "sum".to_string(),
        name_path: "test(\"near\") callback/sum".to_string(),
        kind: SymbolKind::Constant,
        file: near_file.clone(),
        start_line: 1, // 1 line above `const sum` (lead-in comment)
        end_line: 2,
        start_col: 2,
        children: vec![],
        range_start_line: Some(1),
        detail: None,
    }];
    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(&near_file, vec![cb]));
    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "near.test.ts",
                "symbol": "test(\"near\") callback/sum",
                "body": "const next = sum;",
            }),
            &ctx,
        )
        .await
        .expect("±1-line fallback must resolve `sum` on line 2");
    assert!(std::fs::read_to_string(&near_file)
        .unwrap()
        .contains("  const sum = 1 + 1;\n\n  const next = sum;\n});\n"));

    // 2. `.tsx` fixture with JSX `<App />` inside `test(...)`.
    let tsx_src = "test(\"renders <App />\", () => {\n  const el = <App />;\n});\n";
    let tsx_file = root.join("app.test.tsx");
    std::fs::write(&tsx_file, tsx_src).unwrap();
    let tsx_cb_name = "test(\"renders <App />\") callback";
    let mut tsx_cb = callback_symbol(tsx_cb_name, tsx_cb_name, 0, 2);
    tsx_cb.file = tsx_file.clone();
    tsx_cb.children = vec![SymbolInfo {
        name: "el".to_string(),
        name_path: format!("{tsx_cb_name}/el"),
        kind: SymbolKind::Constant,
        file: tsx_file.clone(),
        start_line: 1,
        end_line: 1,
        start_col: 8,
        children: vec![],
        range_start_line: Some(1),
        detail: None,
    }];
    let mut ctx_tsx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx_tsx.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&tsx_file, vec![tsx_cb]));

    let found = Symbols
        .call(
            json!({"name": tsx_cb_name, "path": "app.test.tsx"}),
            &ctx_tsx,
        )
        .await
        .expect("symbols(name) on .tsx callback");
    assert_eq!(found["symbols"].as_array().unwrap().len(), 1);

    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "app.test.tsx",
                "symbol": format!("{tsx_cb_name}/el"),
                "body": "render(el);",
            }),
            &ctx_tsx,
        )
        .await
        .expect("insert after JSX const in .tsx callback");
    assert!(std::fs::read_to_string(&tsx_file)
        .unwrap()
        .contains("  const el = <App />;\n\n  render(el);\n});\n"));

    // 3. `.js` fixture: callback replace + insert after nested const.
    let js_src = "test(\"adds\", () => {\n  const sum = 1 + 1;\n});\n";
    let js_file = root.join("sum.test.js");
    std::fs::write(&js_file, js_src).unwrap();
    let js_cb_name = "test(\"adds\") callback";
    let mut js_cb = callback_symbol(js_cb_name, js_cb_name, 0, 2);
    js_cb.file = js_file.clone();
    js_cb.children = vec![SymbolInfo {
        name: "sum".to_string(),
        name_path: format!("{js_cb_name}/sum"),
        kind: SymbolKind::Constant,
        file: js_file.clone(),
        start_line: 1,
        end_line: 1,
        start_col: 8,
        children: vec![],
        range_start_line: Some(1),
        detail: None,
    }];
    let mut ctx_js = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx_js.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&js_file, vec![js_cb]));

    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "sum.test.js",
                "symbol": format!("{js_cb_name}/sum"),
                "body": "const doubled = sum * 2;",
            }),
            &ctx_js,
        )
        .await
        .expect("insert after nested const in .js callback");
    assert!(std::fs::read_to_string(&js_file)
        .unwrap()
        .contains("  const sum = 1 + 1;\n\n  const doubled = sum * 2;\n});\n"));

    std::fs::write(&js_file, js_src).unwrap();
    let err = EditCode
        .call(
            json!({
                "action": "replace",
                "path": "sum.test.js",
                "symbol": js_cb_name,
                "body": "const sum = 2 + 2;\nexpect(sum).toBe(4);",
            }),
            &ctx_js,
        )
        .await
        .expect_err("replace .js callback with inner statements must refuse");
    assert!(
        err.to_string().contains("send `test(…, () => {…})`"),
        "{err}"
    );
    assert_eq!(std::fs::read_to_string(&js_file).unwrap(), js_src);
}

/// Member-callee callback replace (`t.test`, `app.get`, `beforeEach`): `t.equal(1, 1);` must be
/// refused on `t.test("a") callback` while `t.test.skip(...)`, `app.get("/x", auth(...))`, and
/// hook-family swaps (`beforeEach` → `afterEach`) are allowed.
#[tokio::test]
async fn edit_code_callback_replace_checks_full_callee_chain() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();

    // 1. `t.test("a") callback`: `t.equal(1, 1);` refused, `t.test.skip(...)` allowed.
    let tap_src = "await t.test(\"a\", async (t) => {\n  t.equal(1, 1);\n});\n";
    let tap_file = root.join("tap.test.ts");
    std::fs::write(&tap_file, tap_src).unwrap();
    let tap_name = "t.test(\"a\") callback";
    let mut tap_cb = callback_symbol(tap_name, tap_name, 0, 2);
    tap_cb.file = tap_file.clone();
    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&tap_file, vec![tap_cb]));

    let err = EditCode
        .call(
            json!({
                "action": "replace",
                "path": "tap.test.ts",
                "symbol": tap_name,
                "body": "t.equal(1, 1);",
            }),
            &ctx,
        )
        .await
        .expect_err("`t.equal(1, 1);` must be refused on `t.test(\"a\") callback`");
    assert!(err.to_string().contains("t.test"), "{err}");
    assert_eq!(std::fs::read_to_string(&tap_file).unwrap(), tap_src);

    EditCode
        .call(
            json!({
                "action": "replace",
                "path": "tap.test.ts",
                "symbol": tap_name,
                "body": "await t.test.skip(\"a\", async (t) => {\n  t.equal(2, 2);\n});",
            }),
            &ctx,
        )
        .await
        .expect("`t.test.skip(...)` must be allowed on `t.test(\"a\") callback`");
    assert!(std::fs::read_to_string(&tap_file)
        .unwrap()
        .contains("t.test.skip"));

    // 2. `app.get("/x") callback` and `auth() callback`: `app.get("/x", auth(() => {}));` allowed.
    let direct_app_src = "app.get(\"/x\", async (req) => {\n  return req;\n});\n";
    let direct_app_file = root.join("direct_app.ts");
    std::fs::write(&direct_app_file, direct_app_src).unwrap();
    let mut direct_app_cb =
        callback_symbol("app.get(\"/x\") callback", "app.get(\"/x\") callback", 0, 2);
    direct_app_cb.file = direct_app_file.clone();
    let mut ctx_direct = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx_direct.lsp = MockLspProvider::with_client(
        MockLspClient::new().with_symbols(&direct_app_file, vec![direct_app_cb]),
    );
    EditCode
        .call(
            json!({
                "action": "replace",
                "path": "direct_app.ts",
                "symbol": "app.get(\"/x\") callback",
                "body": "app.get(\"/x\", auth(async (req) => {\n  return ok(req);\n}));",
            }),
            &ctx_direct,
        )
        .await
        .expect("`app.get(\"/x\", auth(...))` must be allowed for `app.get(\"/x\") callback`");
    assert!(std::fs::read_to_string(&direct_app_file)
        .unwrap()
        .contains("auth(async"));

    let app_src = "app.get(\"/x\", auth(async (req) => {\n  return req;\n}));\n";
    let app_file = root.join("app.ts");
    std::fs::write(&app_file, app_src).unwrap();
    let mut auth_cb = callback_symbol("auth() callback", "auth() callback", 0, 2);
    auth_cb.file = app_file.clone();
    let mut ctx_app = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx_app.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&app_file, vec![auth_cb]));
    EditCode
        .call(
            json!({
                "action": "replace",
                "path": "app.ts",
                "symbol": "auth() callback",
                "body": "app.get(\"/x\", auth(async (req) => {\n  return ok(req);\n}));",
            }),
            &ctx_app,
        )
        .await
        .expect("wrapping call `app.get(\"/x\", auth(...))` must be allowed for `auth() callback`");
    assert!(std::fs::read_to_string(&app_file)
        .unwrap()
        .contains("ok(req)"));

    // 3. Lifecycle hook sibling swap: `beforeEach` → `afterEach` allowed.
    let hook_src = "beforeEach(() => {\n  reset();\n});\n";
    let hook_file = root.join("hook.test.ts");
    std::fs::write(&hook_file, hook_src).unwrap();
    let mut hook_cb = callback_symbol("beforeEach() callback", "beforeEach() callback", 0, 2);
    hook_cb.file = hook_file.clone();
    let mut ctx_hook = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx_hook.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&hook_file, vec![hook_cb]));
    EditCode
        .call(
            json!({
                "action": "replace",
                "path": "hook.test.ts",
                "symbol": "beforeEach() callback",
                "body": "afterEach(() => {\n  cleanup();\n});",
            }),
            &ctx_hook,
        )
        .await
        .expect("hook-family swap `beforeEach` -> `afterEach` must be allowed");
    assert!(std::fs::read_to_string(&hook_file)
        .unwrap()
        .contains("afterEach"));

    // 4. Unnamed receiver / argument descent requires an inline function argument:
    // `foo(1).bar("x", () => {})` is allowed for `bar("x") callback`, while `foo(bar())` is refused.
    let chain_src = "foo(1).bar(\"x\", () => {\n  return 1;\n});\n";
    let chain_file = root.join("chain.ts");
    std::fs::write(&chain_file, chain_src).unwrap();
    let chain_name = "bar(\"x\") callback";
    let mut chain_cb = callback_symbol(chain_name, chain_name, 0, 2);
    chain_cb.file = chain_file.clone();
    let mut ctx_chain = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx_chain.lsp = MockLspProvider::with_client(
        MockLspClient::new().with_symbols(&chain_file, vec![chain_cb]),
    );
    let err = EditCode
        .call(
            json!({
                "action": "replace",
                "path": "chain.ts",
                "symbol": chain_name,
                "body": "foo(bar());",
            }),
            &ctx_chain,
        )
        .await
        .expect_err(
            "`foo(bar());` without inline function must be refused on `bar(\"x\") callback`",
        );
    assert!(err.to_string().contains("bar"), "{err}");
    assert_eq!(std::fs::read_to_string(&chain_file).unwrap(), chain_src);

    EditCode
        .call(
            json!({
                "action": "replace",
                "path": "chain.ts",
                "symbol": chain_name,
                "body": "foo(2).bar(\"x\", () => {\n  return 2;\n});",
            }),
            &ctx_chain,
        )
        .await
        .expect("`foo(2).bar(\"x\", () => {})` with inline function must be allowed");
    assert!(std::fs::read_to_string(&chain_file)
        .unwrap()
        .contains("return 2;"));
}

/// TypeScript overload sets must stay one symbol: `insert after`, `repair_symbol_range`, and
/// `replace` starting on line 0 (`function foo(a: string): void;`) must resolve to the
/// implementation's end line rather than splitting between overload signatures.
#[tokio::test]
async fn edit_code_ts_overload_set_never_splits_signatures() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::SymbolKind;

    let src = "function foo(a: string): void;\n\
               function foo(a: number): void;\n\
               function foo(a: any) {\n\
               \x20\x20return a;\n\
               }\n";
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let file = root.join("overloads.ts");
    std::fs::write(&file, src).unwrap();

    // LSP reports `foo` starting on line 0 with truncated end line 0.
    let mut sym = SymbolInfo {
        name: "foo".to_string(),
        name_path: "foo".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 0,
        start_col: 9,
        children: vec![],
        range_start_line: Some(0),
        detail: None,
    };
    let repaired = crate::symbol::query::repair_symbol_range(&mut sym)
        .expect("overload signature on line 0 must repair to implementation end line 4");
    assert_eq!(repaired.ast_end_line, 4);
    assert_eq!(sym.end_line, 4);

    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(
        &file,
        vec![SymbolInfo {
            name: "foo".to_string(),
            name_path: "foo".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 0,
            end_line: 0,
            start_col: 9,
            children: vec![],
            range_start_line: Some(0),
            detail: None,
        }],
    ));

    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "overloads.ts",
                "symbol": "foo",
                "body": "export const AFTER = 1;",
            }),
            &ctx,
        )
        .await
        .expect("insert after overload set starting at line 0");
    let got = std::fs::read_to_string(&file).unwrap();
    assert_eq!(
        got,
        format!("{src}\nexport const AFTER = 1;\n"),
        "insert after must land after the implementation, never between signatures: {got}"
    );
}

/// Covers M1 (`for (const x of xs)` right below `const x = 1;` must not fall back ±1 line) and
/// M7 (one-line object literal `{ a: 1, b: 2 }`, trailing code after block comment
/// `const sum = 1; /* ok */ foo();`, nested destructuring `{ a: { b } }`, and `[x, ...rest]`).
#[tokio::test]
async fn edit_code_js_ts_adjacent_for_of_block_comment_object_and_nested_destructuring() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::SymbolKind;

    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();

    // 1. M1: `const x = 1;\nfor (const x of xs) {}` — insert after loop's `x` must refuse.
    let for_of_src =
        "test(\"for-of\", () => {\n  const x = 1;\n  for (const x of xs) {\n    work(x);\n  }\n});\n";
    let for_of_file = root.join("for_of.test.ts");
    std::fs::write(&for_of_file, for_of_src).unwrap();
    let mut cb = callback_symbol(
        "test(\"for-of\") callback",
        "test(\"for-of\") callback",
        0,
        5,
    );
    cb.file = for_of_file.clone();
    cb.children = vec![SymbolInfo {
        name: "x".to_string(),
        name_path: "test(\"for-of\") callback/x".to_string(),
        kind: SymbolKind::Constant,
        file: for_of_file.clone(),
        start_line: 2,
        end_line: 2,
        start_col: 13,
        children: vec![],
        range_start_line: Some(2),
        detail: None,
    }];
    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&for_of_file, vec![cb]));
    let err = EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "for_of.test.ts",
                "symbol": "test(\"for-of\") callback/x",
                "body": "const bad = 1;",
            }),
            &ctx,
        )
        .await
        .expect_err("for-of loop binding must refuse instead of falling back ±1 to `const x = 1;`");
    assert!(err.to_string().contains("cannot determine end"), "{err}");
    assert_eq!(std::fs::read_to_string(&for_of_file).unwrap(), for_of_src);

    // 2. M7: One-line object literal `{ a: 1, b: 2 }` and trailing code after `/* ok */`.
    let obj_src = "const cfg = { a: 1, b: 2 };\n";
    let obj_file = root.join("obj.ts");
    std::fs::write(&obj_file, obj_src).unwrap();
    let mut ctx_obj = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx_obj.lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(
        &obj_file,
        vec![SymbolInfo {
            name: "a".to_string(),
            name_path: "cfg/a".to_string(),
            kind: SymbolKind::Property,
            file: obj_file.clone(),
            start_line: 0,
            end_line: 0,
            start_col: 14,
            children: vec![],
            range_start_line: Some(0),
            detail: None,
        }],
    ));
    let err = EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "obj.ts",
                "symbol": "cfg/a",
                "body": "c: 3,",
            }),
            &ctx_obj,
        )
        .await
        .expect_err("one-line object literal property must refuse insert-after");
    assert!(err.to_string().contains("cannot determine end"), "{err}");
    assert_eq!(std::fs::read_to_string(&obj_file).unwrap(), obj_src);

    let blk_src = "test(\"blk\", () => {\n  const sum = 1; /* ok */ foo();\n});\n";
    let blk_file = root.join("blk.test.ts");
    std::fs::write(&blk_file, blk_src).unwrap();
    let mut blk_cb = callback_symbol("test(\"blk\") callback", "test(\"blk\") callback", 0, 2);
    blk_cb.file = blk_file.clone();
    blk_cb.children = vec![SymbolInfo {
        name: "sum".to_string(),
        name_path: "test(\"blk\") callback/sum".to_string(),
        kind: SymbolKind::Constant,
        file: blk_file.clone(),
        start_line: 1,
        end_line: 1,
        start_col: 8,
        children: vec![],
        range_start_line: Some(1),
        detail: None,
    }];
    let mut ctx_blk = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx_blk.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&blk_file, vec![blk_cb]));
    let err = EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "blk.test.ts",
                "symbol": "test(\"blk\") callback/sum",
                "body": "const next = 2;",
            }),
            &ctx_blk,
        )
        .await
        .expect_err("trailing code after /* ok */ must refuse insert-after");
    assert!(err.to_string().contains("cannot determine end"), "{err}");
    assert_eq!(std::fs::read_to_string(&blk_file).unwrap(), blk_src);

    // 3. M7: Nested destructuring `{ a: { b } } = obj` and array/rest `[x, ...rest] = arr`.
    let destr_src = "test(\"nested-destr\", () => {\n\
                     \x20\x20const {\n\
                     \x20\x20\x20\x20a: {\n\
                     \x20\x20\x20\x20\x20\x20b,\n\
                     \x20\x20\x20\x20},\n\
                     \x20\x20} = obj;\n\
                     \x20\x20const [\n\
                     \x20\x20\x20\x20x,\n\
                     \x20\x20\x20\x20...rest\n\
                     \x20\x20] = arr;\n\
                     });\n";
    let destr_file = root.join("nested_destr.test.ts");
    std::fs::write(&destr_file, destr_src).unwrap();
    let cb_name = "test(\"nested-destr\") callback";
    let mk = |name: &str, line: u32| SymbolInfo {
        name: name.to_string(),
        name_path: format!("{cb_name}/{name}"),
        kind: SymbolKind::Constant,
        file: destr_file.clone(),
        start_line: line,
        end_line: line,
        start_col: 4,
        children: vec![],
        range_start_line: Some(line),
        detail: None,
    };
    for (name, line) in [("b", 3), ("x", 7), ("rest", 8)] {
        let mut sym = mk(name, line);
        assert!(
            crate::symbol::query::repair_symbol_range(&mut sym).is_none(),
            "`{name}` must keep its own line {line}"
        );
    }
    let mut destr_cb = callback_symbol(cb_name, cb_name, 0, 10);
    destr_cb.file = destr_file.clone();
    destr_cb.children = vec![mk("b", 3), mk("x", 7), mk("rest", 8)];
    let mut ctx_d = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx_d.lsp = MockLspProvider::with_client(
        MockLspClient::new().with_symbols(&destr_file, vec![destr_cb]),
    );
    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "nested_destr.test.ts",
                "symbol": format!("{cb_name}/b"),
                "body": "const afterB = b;",
            }),
            &ctx_d,
        )
        .await
        .expect("insert after nested destructuring `b`");
    assert!(std::fs::read_to_string(&destr_file)
        .unwrap()
        .contains("  } = obj;\n\n      const afterB = b;\n\n  const ["));

    std::fs::write(&destr_file, destr_src).unwrap();
    EditCode
        .call(
            json!({
                "action": "insert",
                "position": "after",
                "path": "nested_destr.test.ts",
                "symbol": format!("{cb_name}/rest"),
                "body": "const afterRest = rest.length;",
            }),
            &ctx_d,
        )
        .await
        .expect("insert after array rest destructuring `rest`");
    assert!(std::fs::read_to_string(&destr_file)
        .unwrap()
        .contains("  ] = arr;\n\n    const afterRest = rest.length;\n});\n"));
}

#[tokio::test]
async fn edit_code_removes_and_replaces_sole_function_inside_js_iife() {
    use crate::lsp::{mock::MockLspClient, mock::MockLspProvider};
    use crate::symbol_model::{SymbolInfo, SymbolKind};

    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    let file = root.join("iife.js");
    let src = "(() => {\n    function helper() {\n        return 1;\n    }\n})();\n";
    std::fs::write(&file, src).unwrap();

    let helper_sym = SymbolInfo {
        name: "helper".to_string(),
        name_path: "<function>/helper".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 1,
        end_line: 3,
        start_col: 4,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let iife_sym = SymbolInfo {
        name: "<function>".to_string(),
        name_path: "<function>".to_string(),
        kind: SymbolKind::Function,
        file: file.clone(),
        start_line: 0,
        end_line: 4,
        start_col: 1,
        children: vec![helper_sym],
        range_start_line: None,
        detail: None,
    };

    let mut ctx = test_ctx_with_agent(Agent::new(Some(root.clone())).await.unwrap());
    ctx.lsp = MockLspProvider::with_client(
        MockLspClient::new().with_symbols(&file, vec![iife_sym.clone()]),
    );

    // Removing the sole declaration inside a file-level IIFE must not drop `<function>` and trigger
    // a false `SiblingsDropped` rollback.
    EditCode
        .call(
            json!({
                "action": "remove",
                "path": "iife.js",
                "symbol": "<function>/helper",
            }),
            &ctx,
        )
        .await
        .expect("removing sole function inside IIFE must succeed");
    let after_remove = std::fs::read_to_string(&file).unwrap();
    assert!(
        !after_remove.contains("function helper"),
        "helper must be removed:\n{after_remove}"
    );
    assert!(
        after_remove.contains("(() => {") && after_remove.contains("})();"),
        "IIFE wrapper must survive:\n{after_remove}"
    );

    // Replacing the sole declaration inside a file-level IIFE also succeeds cleanly.
    std::fs::write(&file, src).unwrap();
    ctx.lsp =
        MockLspProvider::with_client(MockLspClient::new().with_symbols(&file, vec![iife_sym]));
    EditCode
        .call(
            json!({
                "action": "replace",
                "path": "iife.js",
                "symbol": "<function>/helper",
                "body": "function helper() {\n    return 42;\n}",
            }),
            &ctx,
        )
        .await
        .expect("replacing sole function inside IIFE must succeed");
    let after_replace = std::fs::read_to_string(&file).unwrap();
    assert!(
        after_replace.contains("return 42;"),
        "helper body must be updated:\n{after_replace}"
    );
}
