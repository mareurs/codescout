//! Regression tests for LSP-backed symbol tools using a mock LSP client.
//!
//! These tests verify the "trust LSP" file-splice logic without requiring a live
//! language server. The mock returns pre-configured symbol positions that reproduce
//! LSP range quirks (over-extension, degenerate ranges, lead-in artifacts).

use codescout::agent::Agent;
use codescout::lsp::{MockLspClient, MockLspProvider};
use codescout::symbol_model::{SymbolInfo, SymbolKind};
use codescout::tools::symbol::{EditCode, SymbolAt, Symbols};
use codescout::tools::{Tool, ToolContext};
use serde_json::json;

// ── Test helpers ──────────────────────────────────────────────────────────────

/// Build a ToolContext with a mock LSP provider.
///
/// `files` are written relative to a fresh tempdir (which becomes the project root).
/// `build_mock` receives the absolute project root so it can pre-load symbols keyed
/// by their absolute paths (which is what the tool passes to `document_symbols`).
async fn ctx_with_mock(
    files: &[(&str, &str)],
    build_mock: impl FnOnce(&std::path::Path) -> MockLspClient,
) -> (tempfile::TempDir, ToolContext) {
    let dir = tempfile::tempdir().unwrap();
    // Canonicalize the project root so mock-keyed symbol paths match what
    // production code looks up after its own canonicalize() pass. On macOS
    // tempdir() returns `/var/folders/...` but Agent canonicalizes to
    // `/private/var/folders/...`; without this the mock lookup misses.
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    for (name, content) in files {
        let path = root.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, content).unwrap();
    }
    let mock = build_mock(&root);
    let agent = Agent::new(Some(root.clone())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: MockLspProvider::with_client(mock),
        output_buffer: std::sync::Arc::new(codescout::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            codescout::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    (dir, ctx)
}

/// Build a minimal SymbolInfo for use in mock fixtures (0-indexed lines).
fn sym(
    name: &str,
    start_line: u32,
    end_line: u32,
    path: impl Into<std::path::PathBuf>,
) -> SymbolInfo {
    SymbolInfo {
        name: name.to_string(),
        name_path: name.to_string(),
        kind: SymbolKind::Function,
        file: path.into(),
        start_line,
        end_line,
        start_col: 0,
        children: vec![],
        range_start_line: None,
        detail: None,
    }
}

/// Like `sym`, but with an explicit `range_start_line` (simulates documentSymbol
/// which provides both `selectionRange` and `range`).
fn sym_with_range(
    name: &str,
    start_line: u32,
    end_line: u32,
    range_start: u32,
    path: impl Into<std::path::PathBuf>,
) -> SymbolInfo {
    SymbolInfo {
        name: name.to_string(),
        name_path: name.to_string(),
        kind: SymbolKind::Function,
        file: path.into(),
        start_line,
        end_line,
        start_col: 0,
        children: vec![],
        range_start_line: Some(range_start),
        detail: None,
    }
}

// ── replace_symbol: trust LSP start_line ─────────────────────────────────────

/// With "trust LSP" design, when LSP says start_line=0 (the `}` of a preceding
/// method), we replace from line 0. The preceding `}` is replaced along with the
/// old body — there is no lead-in skipping.
#[tokio::test]
async fn replace_symbol_trusts_lsp_start_line() {
    // File layout (0-indexed):
    //  0: "    }"          ← closing brace of a preceding method (LSP start_line=0)
    //  1: ""               ← blank line
    //  2: "    fn target() {"
    //  3: "        old_body();"
    //  4: "    }"
    let src = "    }\n\n    fn target() {\n        old_body();\n    }\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new().with_symbols(
            file.clone(),
            // LSP reports start_line=0 (the `}` line) — trust LSP, replace from there
            vec![sym("target", 0, 4, file)],
        )
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                "body": "    fn target() {\n        new_body();\n    }"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    // With "trust LSP", the preceding `}` is within the LSP range and is replaced
    assert!(
        result.contains("new_body()"),
        "replacement body must be applied; got:\n{result}"
    );
    assert!(
        !result.contains("old_body()"),
        "old body must be gone; got:\n{result}"
    );
}

/// With "trust LSP" design, when LSP says start_line=0 (the `})` of a preceding
/// method), we replace from line 0. The `})` and `}` lines are gone — no lead-in
/// skipping.
#[tokio::test]
async fn replace_symbol_trusts_lsp_start_with_paren_close() {
    // File layout (0-indexed):
    //  0: "        })"     ← closing `)` of json! macro in the preceding method
    //  1: "    }"          ← closing brace of the preceding method
    //  2: ""               ← blank line
    //  3: "    fn target() {"
    //  4: "        old_body();"
    //  5: "    }"
    let src = "        })\n    }\n\n    fn target() {\n        old_body();\n    }\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new().with_symbols(
            file.clone(),
            // LSP reports start_line=0 (the `})` line) — trust LSP, replace from there
            vec![sym("target", 0, 5, file)],
        )
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                "body": "    fn target() {\n        new_body();\n    }"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    // With "trust LSP", lines 0-5 are replaced — `})` and `}` are gone
    assert!(
        result.contains("new_body()"),
        "replacement body must be applied; got:\n{result}"
    );
    assert!(
        !result.contains("old_body()"),
        "old body must be gone; got:\n{result}"
    );
}

/// Normal case: LSP start_line points directly at `fn` — no lead-in to skip.
#[tokio::test]
async fn replace_symbol_clean_start_line() {
    // File layout (0-indexed):
    //  0: "fn foo() {"
    //  1: "    old();"
    //  2: "}"
    let src = "fn foo() {\n    old();\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("foo", 0, 2, file)])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "foo",
                "action": "replace",
                "body": "fn foo() {\n    new();\n}"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        result.contains("new()"),
        "replacement must apply; got:\n{result}"
    );
    assert!(
        !result.contains("old()"),
        "old body must be gone; got:\n{result}"
    );
}
// ── BUG-018: replace_symbol truncated end_line (inside body, misses closing `}`) ──

/// When LSP reports an end_line that lands inside the function body instead of
/// at the closing `}`, trusting that range would splice only the first N lines
/// and leave the tail of the old body in the file — stray tokens, compilation
/// failure, silent corruption.
///
/// Since fb330855 the EDIT path repairs the truncated end from the tree-sitter
/// AST (position is validated first, so the AST end belongs to the same symbol)
/// and reports the repair, rather than refusing. Refusing left edit_code unusable
/// for the symbol and steered callers to `edit_file` on a definition body — a
/// strictly worse corruption risk (BUG-027).
///
/// BUG-018's property still holds and is what this asserts: the splice consumes
/// the WHOLE symbol, leaving no stray closer.
#[tokio::test]
async fn replace_symbol_repairs_truncated_end_line() {
    // File layout (0-indexed):
    //  0: "fn target() {"       ← LSP start=0 (correct)
    //  1: "    old_body();"     ← LSP end=1   (WRONG — truncated, misses `}`)
    //  2: "}"                   ← actual end=2, resolved from the AST
    let src = "fn target() {\n    old_body();\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new().with_symbols(
            file.clone(),
            // end_line=1 is inside the body — truncated off-by-one (BUG-018 pattern)
            vec![sym("target", 0, 1, file)],
        )
    })
    .await;

    let result = EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                "body": "fn target() {\n    new_body();\n}"
            }),
            &ctx,
        )
        .await
        .expect("truncated range must be repaired from the AST, not refused");

    // The repair must be REPORTED, never applied silently.
    let warning = result["warning"].as_str().unwrap_or_default();
    assert!(
        warning.contains("truncated") && warning.contains("AST"),
        "repair must be reported in the response; got: {warning:?}"
    );

    // BUG-018's core property, preserved: the splice consumed the WHOLE symbol.
    let content = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        !content.contains("old_body()"),
        "old body must be fully replaced; got:\n{content}"
    );
    assert!(
        content.contains("new_body()"),
        "new body missing; got:\n{content}"
    );
    assert_eq!(
        content.matches('{').count(),
        content.matches('}').count(),
        "braces must balance — a truncated splice would leave a stray closer; got:\n{content}"
    );
    assert_eq!(
        content.matches('}').count(),
        1,
        "exactly one closing brace expected; got:\n{content}"
    );
}

// ── Read/write symmetry: symbols body → replace_symbol round-trip ────────

/// Round-trip: symbols(include_body) → modify → replace_symbol preserves attributes.
/// This is the bug that motivated the full-range body change: symbols returned
/// body from start_line (no attributes), but replace_symbol replaced from
/// editing_start_line (with attributes), consuming #[test] etc.
#[tokio::test]
async fn replace_symbol_round_trip_preserves_attributes() {
    // File layout (0-indexed):
    //  0: "#[test]"                     <- range_start = 0
    //  1: "/// A test function"
    //  2: "fn target() {"               <- selectionRange.start = 2
    //  3: "    old_body();"
    //  4: "}"                           <- end = 4
    let src = "#[test]\n/// A test function\nfn target() {\n    old_body();\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new()
            .with_symbols(file.clone(), vec![sym_with_range("target", 2, 4, 0, file)])
    })
    .await;

    // Step 1: Read the symbol body (simulates what the agent does)
    let find_result = Symbols
        .call(
            json!({
                "name": "target",
                "exact": true,
                "path": "src/lib.rs",
                "include_body": true
            }),
            &ctx,
        )
        .await
        .unwrap();

    // The body should include #[test] and /// doc
    let body = find_result["symbols"][0]["body"].as_str().unwrap();
    assert!(
        body.contains("#[test]"),
        "symbols body should include attribute; got:\n{body}"
    );

    // Step 2: Agent modifies the body (changes old_body to new_body, keeps attrs)
    let new_body = body.replace("old_body()", "new_body()");

    // Step 3: Replace with the modified body
    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                "body": new_body
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        result.contains("#[test]"),
        "attribute must be preserved after round-trip; got:\n{result}"
    );
    assert!(
        result.contains("/// A test function"),
        "doc comment must be preserved after round-trip; got:\n{result}"
    );
    assert!(
        result.contains("new_body()"),
        "new body must be applied; got:\n{result}"
    );
    assert!(
        !result.contains("old_body()"),
        "old body must be gone; got:\n{result}"
    );
}

/// Python: decorators above def are in range_start, docstrings are inside the body.
#[tokio::test]
async fn replace_symbol_round_trip_preserves_python_decorator() {
    // File layout (0-indexed):
    //  0: "@staticmethod"               <- range_start = 0
    //  1: "def target():"               <- selectionRange.start = 1
    //  2: "    old_body()"              <- end = 2
    let src = "@staticmethod\ndef target():\n    old_body()\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.py", src)], |root| {
        let file = root.join("src/lib.py");
        MockLspClient::new()
            .with_symbols(file.clone(), vec![sym_with_range("target", 1, 2, 0, file)])
    })
    .await;

    let find_result = Symbols
        .call(
            json!({
                "name": "target",
                "exact": true,
                "path": "src/lib.py",
                "include_body": true
            }),
            &ctx,
        )
        .await
        .unwrap();

    let body = find_result["symbols"][0]["body"].as_str().unwrap();
    assert!(
        body.contains("@staticmethod"),
        "body should include decorator; got:\n{body}"
    );

    let new_body = body.replace("old_body()", "new_body()");

    EditCode
        .call(
            json!({
                "path": "src/lib.py",
                "symbol": "target",
                "action": "replace",
                "body": new_body
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.py")).unwrap();
    assert!(
        result.contains("@staticmethod"),
        "decorator must survive round-trip; got:\n{result}"
    );
    assert!(
        result.contains("new_body()"),
        "new body must be applied; got:\n{result}"
    );
}

/// Java: @Override annotation + Javadoc above method.
#[tokio::test]
async fn replace_symbol_round_trip_preserves_java_annotation() {
    // File layout (0-indexed):
    //  0: "/** Javadoc comment */"       <- range_start = 0
    //  1: "@Override"
    //  2: "public void target() {"       <- selectionRange.start = 2
    //  3: "    oldBody();"
    //  4: "}"                            <- end = 4
    let src = "/** Javadoc comment */\n@Override\npublic void target() {\n    oldBody();\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/Main.java", src)], |root| {
        let file = root.join("src/Main.java");
        MockLspClient::new()
            .with_symbols(file.clone(), vec![sym_with_range("target", 2, 4, 0, file)])
    })
    .await;

    let find_result = Symbols
        .call(
            json!({
                "name": "target",
                "exact": true,
                "path": "src/Main.java",
                "include_body": true
            }),
            &ctx,
        )
        .await
        .unwrap();

    let body = find_result["symbols"][0]["body"].as_str().unwrap();
    assert!(
        body.contains("@Override"),
        "body should include annotation; got:\n{body}"
    );
    assert!(
        body.contains("/** Javadoc"),
        "body should include Javadoc; got:\n{body}"
    );

    let new_body = body.replace("oldBody()", "newBody()");

    EditCode
        .call(
            json!({
                "path": "src/Main.java",
                "symbol": "target",
                "action": "replace",
                "body": new_body
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/Main.java")).unwrap();
    assert!(
        result.contains("@Override"),
        "annotation must survive; got:\n{result}"
    );
    assert!(
        result.contains("/** Javadoc"),
        "Javadoc must survive; got:\n{result}"
    );
    assert!(
        result.contains("newBody()"),
        "new body applied; got:\n{result}"
    );
}

/// Clean round-trip with no attributes — no regression from the full-range change.
#[tokio::test]
async fn replace_symbol_round_trip_no_attributes() {
    let src = "fn target() {\n    old_body();\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new().with_symbols(
            file.clone(),
            // range_start == start — no attributes
            vec![sym_with_range("target", 0, 2, 0, file)],
        )
    })
    .await;

    let find_result = Symbols
        .call(
            json!({
                "name": "target",
                "exact": true,
                "path": "src/lib.rs",
                "include_body": true
            }),
            &ctx,
        )
        .await
        .unwrap();

    let body = find_result["symbols"][0]["body"].as_str().unwrap();
    let new_body = body.replace("old_body()", "new_body()");

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                "body": new_body
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        result.contains("new_body()"),
        "new body must be applied; got:\n{result}"
    );
    assert!(
        !result.contains("old_body()"),
        "old body must be gone; got:\n{result}"
    );
    // File should have exactly the same number of lines
    assert_eq!(result.lines().count(), src.lines().count());
}

/// Guard: replace_symbol with body-only code (missing signature) is detected,
/// rejected, and the file is restored automatically.
#[tokio::test]
async fn replace_symbol_rejects_body_only_new_body_and_restores_file() {
    let src = "fn target() {\n    original_body();\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new()
            .with_symbols(file.clone(), vec![sym_with_range("target", 0, 2, 0, file)])
    })
    .await;

    // Pass body-only code — no `fn target()` signature.
    let body_only = "    new_body();\n";
    let err = EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                "body": body_only
            }),
            &ctx,
        )
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("dropped the symbol definition"),
        "error must mention dropped symbol; got: {msg}"
    );

    // File must be restored to original content.
    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert_eq!(
        result, src,
        "file must be restored to original after rollback"
    );
}

/// BUG-042 extension: body-only rejection must work for NESTED symbols too.
/// The original fix (2026-04-16) counted pre/post symbols at the flat top
/// level of the AST tree. That caught top-level Rust fns — and Rust `impl`
/// methods because `extract_rust_symbols` flattens them to top level — but
/// MISSED languages where class members stay in the `children` array:
/// Java, Kotlin, Python, TypeScript. This test uses Java, whose parser keeps
/// methods nested under the class.
#[tokio::test]
async fn replace_symbol_rejects_body_only_for_nested_method() {
    let src = "\
class Foo {
    void target() {
        originalBody();
    }
}
";

    let (dir, ctx) = ctx_with_mock(&[("src/Foo.java", src)], |root| {
        let file = root.join("src/Foo.java");
        // LSP reports the method as Foo/target (nested under the class).
        let mut sym = sym_with_range("target", 1, 3, 1, file.clone());
        sym.name_path = "Foo/target".to_string();
        MockLspClient::new().with_symbols(file, vec![sym])
    })
    .await;

    // Pass body-only code — no `void target()` signature.
    let body_only = "        newBody();\n";
    let err = EditCode
        .call(
            json!({
                "path": "src/Foo.java",
                "symbol": "Foo/target",
                "action": "replace",
                "body": body_only
            }),
            &ctx,
        )
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("dropped the symbol definition"),
        "nested method body-only must be caught; got: {msg}"
    );

    // File must be restored.
    let result = std::fs::read_to_string(dir.path().join("src/Foo.java")).unwrap();
    assert_eq!(
        result, src,
        "file must be restored to original after rollback"
    );
}

/// BUG-044 regression: if the LSP reports a child method's `range.end` as
/// overshooting into a sibling method inside the same `impl` block, the
/// symmetric parent clamp alone does not save us — the overshoot stops at the
/// parent's closer but still eats the sibling. The sibling-drop post-write
/// guard compares AST `name_path` sets pre/post-write and rolls back when a
/// sibling vanishes.
///
/// To keep the test deterministic we use a scenario in which `editing_end_line`
/// cannot correct the overshoot via AST: the LSP reports method names that do
/// not appear in the actual source (e.g. post-rename stale data). This leaves
/// the overshooting LSP `range.end` intact and exercises the sibling-drop
/// rollback path directly.
#[tokio::test]
async fn replace_symbol_rolls_back_when_sibling_method_would_be_dropped() {
    let src = "\
struct Foo;

impl Foo {
    fn alpha(&self) -> i32 {
        1
    }

    fn beta(&self) -> i32 {
        2
    }
}
";
    // Line indices (0-based):
    //   0 struct Foo;
    //   1
    //   2 impl Foo {
    //   3     fn alpha(&self) -> i32 {
    //   4         1
    //   5     }
    //   6
    //   7     fn beta(&self) -> i32 {
    //   8         2
    //   9     }
    //  10 }

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // Stale LSP: reports old names (`a`/`b`) that don't match the real source
        // (`alpha`/`beta`). This defeats AST end-line correction, leaving the
        // LSP-reported `range.end` of 9 (overshoot into beta) in place.
        let a = SymbolInfo {
            name: "a".to_string(),
            name_path: "impl Foo/a".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 3,
            end_line: 9, // overshoot — truthful end is 5
            start_col: 4,
            children: vec![],
            range_start_line: Some(3),
            detail: None,
        };
        let b = SymbolInfo {
            name: "b".to_string(),
            name_path: "impl Foo/b".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 7,
            end_line: 9,
            start_col: 4,
            children: vec![],
            range_start_line: Some(7),
            detail: None,
        };
        let impl_block = SymbolInfo {
            name: "impl Foo".to_string(),
            name_path: "impl Foo".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 2,
            end_line: 10,
            start_col: 0,
            children: vec![a, b],
            range_start_line: Some(2),
            detail: None,
        };
        MockLspClient::new().with_symbols(file, vec![impl_block])
    })
    .await;

    let new_body = "    fn a(&self) -> i32 {\n        99\n    }";
    for force in [false, true] {
        let err = EditCode
            .call(
                json!({
                    "path": "src/lib.rs",
                    "symbol": "impl Foo/a",
                    "action": "replace",
                    "body": new_body,
                    "force": force
                }),
                &ctx,
            )
            .await
            .unwrap_err();

        let msg = err.to_string();
        assert!(
            msg.contains("dropped sibling symbols") || msg.contains("overshot"),
            "sibling-drop error expected; got: {msg}"
        );
        assert!(
            msg.contains("Foo/beta") || msg.contains("Foo/alpha"),
            "error must name the dropped sibling(s); got: {msg}"
        );

        // File must be untouched.
        let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
        assert_eq!(
            result, src,
            "file must be restored after sibling-drop rollback"
        );
    }
}
/// A three-method Python class with TRUTHFUL ranges, so neither the sibling-drop check nor
/// a stale-range repair can be what refuses an edit made through it. Whatever refuses a
/// mis-indented body here is the syntax check alone.
async fn python_class_with_three_methods() -> (tempfile::TempDir, ToolContext, &'static str) {
    // 0-indexed lines: 0 class, 1-2 a, 4-5 b, 7-8 c.
    let src = "class Foo:\n    def a(self):\n        return 1\n\n    def b(self):\n        return 2\n\n    def c(self):\n        return 3\n";
    let (dir, ctx) = ctx_with_mock(&[("src/lib.py", src)], |root| {
        let file = root.join("src/lib.py");
        let method = |name: &str, start: u32, end: u32| SymbolInfo {
            name: name.to_string(),
            name_path: format!("Foo/{name}"),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: start,
            end_line: end,
            start_col: 4,
            children: vec![],
            range_start_line: Some(start),
            detail: None,
        };
        let class = SymbolInfo {
            name: "Foo".to_string(),
            name_path: "Foo".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 0,
            end_line: 8,
            start_col: 0,
            children: vec![method("a", 1, 2), method("b", 4, 5), method("c", 7, 8)],
            range_start_line: Some(0),
            detail: None,
        };
        MockLspClient::new().with_symbols(file.clone(), vec![class])
    })
    .await;
    (dir, ctx, src)
}

/// tree-sitter-python does not mark a dedent to a column no enclosing block has as an
/// error, so `syntax_regressed` answered "still parses" and this edit was written under
/// `status: ok` — a file CPython refuses at import with `IndentationError: unindent does not
/// match any outer indentation level`. Measured on the live tool 2026-09-30.
/// docs/issues/archive/2026-09-30-edit-code-syntax-guard-accepts-python-indentation-errors-tree-sitter-does-not-flag.md
#[tokio::test]
async fn replace_symbol_refuses_a_python_body_that_dedents_to_no_enclosing_level() {
    let (dir, ctx, src) = python_class_with_three_methods().await;

    // `def` at 4, body at 12, then a line at 8: no enclosing block sits at column 8.
    let err = EditCode
        .call(
            json!({
                "path": "src/lib.py",
                "symbol": "Foo/b",
                "action": "replace",
                "body": "    def b(self):\n            return 2\n        x = 1"
            }),
            &ctx,
        )
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("left the file syntactically invalid"),
        "the syntax guard must be what refuses this; got: {msg}"
    );
    assert!(
        msg.contains("indentation"),
        "the refusal must name indentation, not a stale range; got: {msg}"
    );
    let result = std::fs::read_to_string(dir.path().join("src/lib.py")).unwrap();
    assert_eq!(result, src, "file must be restored after the rollback");
}

/// The control for the test above: a Python body that nests DEEPER, consistently, is valid
/// and must still be written. Without it, a guard that refused every Python edit would pass
/// the refusal test.
#[tokio::test]
async fn replace_symbol_accepts_a_python_body_with_consistent_nesting() {
    let (dir, ctx, _src) = python_class_with_three_methods().await;

    EditCode
        .call(
            json!({
                "path": "src/lib.py",
                "symbol": "Foo/b",
                "action": "replace",
                "body": "    def b(self):\n        if True:\n            return 2\n        return 3"
            }),
            &ctx,
        )
        .await
        .expect("a consistently indented body is valid Python and must be written");

    let result = std::fs::read_to_string(dir.path().join("src/lib.py")).unwrap();
    assert!(
        result.contains("        if True:\n            return 2\n        return 3\n"),
        "the new body must be applied verbatim; got:\n{result}"
    );
}

/// `insert` reaches the same blindness through `finalize_edit_content`, which asks
/// tree-sitter only. Same construct as the replace test: `def` at 4, body at 12, then a
/// line at 8 that no enclosing block sits at.
#[tokio::test]
async fn insert_code_refuses_a_python_body_that_dedents_to_no_enclosing_level() {
    let (dir, ctx, src) = python_class_with_three_methods().await;

    let err = EditCode
        .call(
            json!({
                "path": "src/lib.py",
                "symbol": "Foo/b",
                "action": "insert",
                "position": "after",
                "body": "    def d(self):\n            return 4\n        x = 1"
            }),
            &ctx,
        )
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("would introduce syntax errors"),
        "the insert guard must be what refuses this; got: {msg}"
    );
    let result = std::fs::read_to_string(dir.path().join("src/lib.py")).unwrap();
    assert_eq!(result, src, "nothing may be written for a refused insert");
}

/// Control for the insert refusal: a consistently indented sibling method is written.
#[tokio::test]
async fn insert_code_accepts_a_consistently_indented_python_method() {
    let (dir, ctx, _src) = python_class_with_three_methods().await;

    EditCode
        .call(
            json!({
                "path": "src/lib.py",
                "symbol": "Foo/b",
                "action": "insert",
                "position": "after",
                "body": "    def d(self):\n        if True:\n            return 4\n        return 5"
            }),
            &ctx,
        )
        .await
        .expect("a consistently indented method is valid Python and must be written");

    let result = std::fs::read_to_string(dir.path().join("src/lib.py")).unwrap();
    assert!(
        result.contains(
            "    def d(self):\n        if True:\n            return 4\n        return 5\n"
        ),
        "the new method must be written verbatim; got:\n{result}"
    );
}
/// The mirror of `python_class_with_three_methods`: the same class indented with TABS, so the
/// file's unit is the one a space-indented body disagrees with.
async fn tab_indented_python_class() -> (tempfile::TempDir, ToolContext, &'static str) {
    // 0-indexed lines: 0 class, 1-2 a, 4-5 b.
    let src = "class Foo:\n\tdef a(self):\n\t\treturn 1\n\n\tdef b(self):\n\t\treturn 2\n";
    let (dir, ctx) = ctx_with_mock(&[("src/lib.py", src)], |root| {
        let file = root.join("src/lib.py");
        let method = |name: &str, start: u32, end: u32| SymbolInfo {
            name: name.to_string(),
            name_path: format!("Foo/{name}"),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: start,
            end_line: end,
            start_col: 1,
            children: vec![],
            range_start_line: Some(start),
            detail: None,
        };
        let class = SymbolInfo {
            name: "Foo".to_string(),
            name_path: "Foo".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 0,
            end_line: 5,
            start_col: 0,
            children: vec![method("a", 1, 2), method("b", 4, 5)],
            range_start_line: Some(0),
            detail: None,
        };
        MockLspClient::new().with_symbols(file.clone(), vec![class])
    })
    .await;
    (dir, ctx, src)
}

/// `reindent_block` swaps the shared base and keeps each line's remaining indentation in the
/// body's own unit, so a tab-indented body replacing a method in a four-space file came out as
/// four spaces followed by a tab. CPython accepts that (col 8, alt col 5 against a level at
/// 4/4), so nothing refused it and the block carried both units, its depth depending on the
/// reader's tab width. Observed on the live tool 2026-09-30. The operator's ruling is to CONVERT
/// the body to the file's unit, reading the width from the file, and to say that it did.
/// docs/issues/archive/2026-09-30-edit-code-rebasing-a-tab-indented-body-onto-a-space-file-mixes-indent-units.md
#[tokio::test]
async fn replace_symbol_converts_a_tab_body_for_a_space_indented_file() {
    let (dir, ctx, _src) = python_class_with_three_methods().await;

    let result = EditCode
        .call(
            json!({
                "path": "src/lib.py",
                "symbol": "Foo/b",
                "action": "replace",
                "body": "\tdef b(self):\n\t\treturn 40"
            }),
            &ctx,
        )
        .await
        .expect("a tab body for a file with a readable space width is converted, not refused");

    let written = std::fs::read_to_string(dir.path().join("src/lib.py")).unwrap();
    assert!(
        written.contains("\n    def b(self):\n        return 40\n"),
        "the block must be one unit, the file's four spaces; got:\n{written:?}"
    );
    assert!(
        !written.contains('\t'),
        "no tab may survive in a space file; got:\n{written:?}"
    );
    let note = result["indent_converted"].as_str().unwrap_or_default();
    assert!(
        note.contains("tabs") && note.contains("4 spaces"),
        "the conversion must be reported, naming both units; got: {result}"
    );
}

/// The direction the bug file marked "not run": a space-indented body into a tab-indented file.
/// Converting into tabs needs no width from the file; the body's own step says how many spaces
/// one level is.
#[tokio::test]
async fn replace_symbol_converts_a_space_body_for_a_tab_indented_file() {
    let (dir, ctx, _src) = tab_indented_python_class().await;

    let result = EditCode
        .call(
            json!({
                "path": "src/lib.py",
                "symbol": "Foo/b",
                "action": "replace",
                "body": "    def b(self):\n        return 9"
            }),
            &ctx,
        )
        .await
        .expect("a space body for a tab-indented file is converted, not refused");

    let written = std::fs::read_to_string(dir.path().join("src/lib.py")).unwrap();
    assert!(
        written.contains("\n\tdef b(self):\n\t\treturn 9\n"),
        "the block must be one unit, the file's tabs; got:\n{written:?}"
    );
    assert!(
        !written.contains("    "),
        "no run of spaces may survive in a tab file; got:\n{written:?}"
    );
    let note = result["indent_converted"].as_str().unwrap_or_default();
    assert!(
        note.contains("spaces") && note.contains("tabs"),
        "the conversion must be reported, naming both units; got: {result}"
    );
}

/// `insert` re-bases through the same seam and had the same defect.
#[tokio::test]
async fn insert_code_converts_a_tab_body_for_a_space_indented_file() {
    let (dir, ctx, _src) = python_class_with_three_methods().await;

    let result = EditCode
        .call(
            json!({
                "path": "src/lib.py",
                "symbol": "Foo/b",
                "action": "insert",
                "position": "after",
                "body": "\tdef d(self):\n\t\treturn 4"
            }),
            &ctx,
        )
        .await
        .expect("a tab body for a file with a readable space width is converted, not refused");

    let written = std::fs::read_to_string(dir.path().join("src/lib.py")).unwrap();
    assert!(
        written.contains("\n    def d(self):\n        return 4\n"),
        "the inserted block must be one unit, the file's four spaces; got:\n{written:?}"
    );
    assert!(
        !written.contains('\t'),
        "no tab may survive in a space file; got:\n{written:?}"
    );
    let note = result["indent_converted"].as_str().unwrap_or_default();
    assert!(
        note.contains("tabs") && note.contains("4 spaces"),
        "the conversion must be reported; got: {result}"
    );
}

/// The control for the three refusals: a body in the FILE's own unit is written, in both
/// unit directions. Without it a guard that refused every tab-or-space body would pass.
#[tokio::test]
async fn replace_symbol_accepts_a_body_in_the_files_own_indent_unit() {
    let (dir, ctx, _src) = tab_indented_python_class().await;

    EditCode
        .call(
            json!({
                "path": "src/lib.py",
                "symbol": "Foo/b",
                "action": "replace",
                "body": "\tdef b(self):\n\t\treturn 9"
            }),
            &ctx,
        )
        .await
        .expect("a tab body in a tab-indented file is one unit and must be written");

    let result = std::fs::read_to_string(dir.path().join("src/lib.py")).unwrap();
    assert!(
        result.contains("\tdef b(self):\n\t\treturn 9\n"),
        "the new body must be written verbatim; got:\n{result:?}"
    );
}
/// A two-method JavaScript class with truthful ranges. The caller supplies the source so the same
/// mock serves a four-space file and a file that mixes both units. 0-indexed lines: 0 class,
/// 1-3 foo, 5-7 bar, 8 close.
async fn js_class_with_two_methods(src: &str) -> (tempfile::TempDir, ToolContext) {
    ctx_with_mock(&[("src/lib.js", src)], |root| {
        let file = root.join("src/lib.js");
        let method = |name: &str, start: u32, end: u32| SymbolInfo {
            name: name.to_string(),
            name_path: format!("A/{name}"),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: start,
            end_line: end,
            start_col: 4,
            children: vec![],
            range_start_line: Some(start),
            detail: None,
        };
        let class = SymbolInfo {
            name: "A".to_string(),
            name_path: "A".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 0,
            end_line: 8,
            start_col: 0,
            children: vec![method("foo", 1, 3), method("bar", 5, 7)],
            range_start_line: Some(0),
            detail: None,
        };
        MockLspClient::new().with_symbols(file.clone(), vec![class])
    })
    .await
}

const JS_SPACES: &str =
    "class A {\n    foo() {\n        old();\n    }\n\n    bar() {\n        keep();\n    }\n}\n";

/// The same class with `bar` indented by tabs: a file that mixes both units, so there is no single
/// width to convert a body to.
const JS_MIXED: &str =
    "class A {\n    foo() {\n        old();\n    }\n\n\tbar() {\n\t\tkeep();\n\t}\n}\n";

/// `reindent=false` is the caller saying their layout is final: the body is spliced exactly as
/// written and no unit conversion applies. A brace language is used because it is one where the
/// spliced result is valid — Python's own guards refuse most of the layouts that would exercise
/// this — and the class is four-space indented while the body is tab-indented, which is
/// precisely the pair the default converts.
#[tokio::test]
async fn replace_symbol_reindent_false_splices_a_unit_mixing_body_as_written() {
    let (dir, ctx) = js_class_with_two_methods(JS_SPACES).await;

    EditCode
        .call(
            json!({
                "path": "src/lib.js",
                "symbol": "A/foo",
                "action": "replace",
                "body": "\tfoo() {\n\t\tfresh();\n\t}",
                "reindent": false
            }),
            &ctx,
        )
        .await
        .expect("reindent=false must splice the body as written");
    let result = std::fs::read_to_string(dir.path().join("src/lib.js")).unwrap();
    assert!(
        result.contains("class A {\n\tfoo() {\n\t\tfresh();\n\t}\n"),
        "the body must be spliced exactly as written, tabs and all; got:\n{result:?}"
    );
}
/// Conversion is not specific to Python: the same tab body into the same four-space class is
/// converted in a brace language, and reported.
#[tokio::test]
async fn replace_symbol_converts_a_tab_body_in_a_brace_language() {
    let (dir, ctx) = js_class_with_two_methods(JS_SPACES).await;

    let result = EditCode
        .call(
            json!({
                "path": "src/lib.js",
                "symbol": "A/foo",
                "action": "replace",
                "body": "\tfoo() {\n\t\tfresh();\n\t}"
            }),
            &ctx,
        )
        .await
        .expect("a tab body for a four-space class is converted");
    let written = std::fs::read_to_string(dir.path().join("src/lib.js")).unwrap();
    assert!(
        written.contains("class A {\n    foo() {\n        fresh();\n    }\n"),
        "the body must land in the file's four spaces; got:\n{written:?}"
    );
    assert!(
        result["indent_converted"].as_str().is_some(),
        "the conversion must be reported; got: {result}"
    );
}

/// Where the file itself does not settle a unit, there is nothing safe to convert to. A class whose
/// methods are indented both ways has no single width, so the tool refuses, names both units and
/// says why, and writes nothing. This is the half of the ruling the operator left open.
#[tokio::test]
async fn replace_symbol_refuses_to_convert_into_a_file_that_mixes_both_units() {
    let (dir, ctx) = js_class_with_two_methods(JS_MIXED).await;

    let err = EditCode
        .call(
            json!({
                "path": "src/lib.js",
                "symbol": "A/foo",
                "action": "replace",
                "body": "\tfoo() {\n\t\tfresh();\n\t}"
            }),
            &ctx,
        )
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("indented with tabs") && msg.contains("indents with spaces"),
        "the refusal must name both units; got: {msg}"
    );
    assert!(
        msg.contains("mixes"),
        "the refusal must say why it did not convert; got: {msg}"
    );
    let written = std::fs::read_to_string(dir.path().join("src/lib.js")).unwrap();
    assert_eq!(
        written, JS_MIXED,
        "nothing may be written for a refused edit"
    );
}
/// The other half of the ruling left open: a body whose own step cannot be read is refused, with
/// the reason, rather than converted by guess. Here the body's lines sit at 4 and 7 spaces, a
/// common divisor of one, headed for a tab-indented file where a step is what the conversion
/// needs.
#[tokio::test]
async fn replace_symbol_refuses_a_body_whose_indent_step_it_cannot_read() {
    let (dir, ctx, src) = tab_indented_python_class().await;

    let err = EditCode
        .call(
            json!({
                "path": "src/lib.py",
                "symbol": "Foo/b",
                "action": "replace",
                "body": "    def b(self):\n       return 9"
            }),
            &ctx,
        )
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("cannot be converted without guessing"),
        "the refusal must say the body, not the file, is the problem; got: {msg}"
    );
    let written = std::fs::read_to_string(dir.path().join("src/lib.py")).unwrap();
    assert_eq!(written, src, "nothing may be written for a refused edit");
}

/// BUG-041: `textDocument/didChange` is a fire-and-forget notification, so the
/// LSP may still be reindexing when the next `documentSymbol` query arrives.
/// That query returns stale positions and any write based on them corrupts
/// the file. replace_symbol must detect staleness (name not found in the
/// reported range), fire a fresh `did_change`, and retry — the second fetch
/// sees the fresh positions and the write succeeds.
#[tokio::test]
async fn replace_symbol_retries_on_stale_lsp_positions_until_fresh() {
    let src = "\
fn filler1() { one(); }
fn filler2() { two(); }
fn target() {
    original();
}
";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // Stale: LSP reports target at line 0 (filler1's spot). `target` is
        // not in that range, so validate_symbol_position rejects it as stale.
        let stale = vec![sym_with_range("target", 0, 0, 0, file.clone())];
        // Fresh: LSP caught up; target is on line 2.
        let fresh = vec![sym_with_range("target", 2, 4, 2, file.clone())];
        MockLspClient::new().with_symbols_sequence(file, vec![stale, fresh])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                "body": "fn target() {\n    new_body();\n}"
            }),
            &ctx,
        )
        .await
        .expect("retry must recover from a single stale LSP response");

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        result.contains("new_body()"),
        "edit must apply; got:\n{result}"
    );
    assert!(
        !result.contains("original()"),
        "old body must be gone; got:\n{result}"
    );
}

/// If the LSP keeps returning stale positions across every retry, the tool
/// must surface a RecoverableError — don't silently fall through to a write
/// using stale offsets (which BUG-041 originally did).
#[tokio::test]
async fn replace_symbol_surfaces_stale_error_after_max_retries() {
    let src = "\
fn filler1() { one(); }
fn filler2() { two(); }
fn target() {
    original();
}
";

    let (_dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // Every call returns stale. did_change pops the queue but once a single
        // entry remains it sticks — so retries never see fresh data.
        let stale = vec![sym_with_range("target", 0, 0, 0, file.clone())];
        MockLspClient::new().with_symbols_sequence(file, vec![stale])
    })
    .await;

    let err = EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                "body": "fn target() {\n    new_body();\n}"
            }),
            &ctx,
        )
        .await
        .unwrap_err();

    let msg = err.to_string();
    assert!(
        msg.contains("stale"),
        "error must still mention staleness when retries are exhausted; got: {msg}"
    );
}

/// Agent changes the attribute: #[test] → #[tokio::test]
#[tokio::test]
async fn replace_symbol_round_trip_agent_changes_attribute() {
    let src = "#[test]\nfn target() {\n    old_body();\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new()
            .with_symbols(file.clone(), vec![sym_with_range("target", 1, 3, 0, file)])
    })
    .await;

    let find_result = Symbols
        .call(
            json!({
                "name": "target",
                "exact": true,
                "path": "src/lib.rs",
                "include_body": true
            }),
            &ctx,
        )
        .await
        .unwrap();

    let body = find_result["symbols"][0]["body"].as_str().unwrap();
    assert!(body.contains("#[test]"), "body should include attribute");

    // Agent changes the attribute AND the body
    let new_body = body
        .replace("#[test]", "#[tokio::test]")
        .replace("old_body()", "new_body()");

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                "body": new_body
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        result.contains("#[tokio::test]"),
        "new attribute must be present; got:\n{result}"
    );
    assert!(
        !result.contains("\n#[test]\n"),
        "old attribute must be gone; got:\n{result}"
    );
    assert!(
        result.contains("new_body()"),
        "new body must be applied; got:\n{result}"
    );
}

/// Agent modifies the doc comment during a refactor.
#[tokio::test]
async fn replace_symbol_round_trip_agent_changes_doc_comment() {
    let src = "/// Old documentation\nfn target() {\n    old_body();\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new()
            .with_symbols(file.clone(), vec![sym_with_range("target", 1, 3, 0, file)])
    })
    .await;

    let find_result = Symbols
        .call(
            json!({
                "name": "target",
                "exact": true,
                "path": "src/lib.rs",
                "include_body": true
            }),
            &ctx,
        )
        .await
        .unwrap();

    let body = find_result["symbols"][0]["body"].as_str().unwrap();
    let new_body = body
        .replace(
            "/// Old documentation",
            "/// Updated documentation\n/// With extra detail",
        )
        .replace("old_body()", "new_body()");

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                "body": new_body
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        result.contains("/// Updated documentation"),
        "new doc must be present; got:\n{result}"
    );
    assert!(
        result.contains("/// With extra detail"),
        "extra doc line must be present; got:\n{result}"
    );
    assert!(
        !result.contains("/// Old documentation"),
        "old doc must be gone; got:\n{result}"
    );
    assert!(
        result.contains("new_body()"),
        "new body must be applied; got:\n{result}"
    );
}

/// R-08 regression: When new_body does NOT contain the doc comment but the
/// symbol has one immediately above, `edit_code(replace)` must preserve the
/// existing doc comment rather than dropping it via the BUG-031 walk-back.
///
/// Surfaced by the edit_code eval (R-08, `replace_doc_adj.rs`). BUG-031's
/// walk-back exists to prevent doc-comment DUPLICATION when the LLM passes
/// a new_body that already contains the doc comment. But when the LLM passes
/// a new_body that intentionally omits the doc comment (e.g. only changing the
/// body), the walk-back dropped the original doc. Fix: detect whether new_body
/// leads with decorators; if not, anchor the replace at the keyword line.
#[tokio::test]
async fn replace_symbol_preserves_doc_when_new_body_has_no_doc_comment() {
    let src = "/// Doc that lives immediately above the target with no blank line.\npub fn documented() -> &'static str {\n    \"before\"\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // range_start_line=1 — rust-analyzer points at the `pub fn` line, skipping the doc.
        MockLspClient::new().with_symbols(
            file.clone(),
            vec![sym_with_range("documented", 1, 3, 1, file)],
        )
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "documented",
                "action": "replace",
                "body": "pub fn documented() -> &'static str {\n    \"after\"\n}",
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        result.contains("/// Doc that lives immediately above"),
        "doc comment must survive replace when new_body omits it; got:\n{result}"
    );
    assert!(
        result.contains("\"after\""),
        "new body must be applied; got:\n{result}"
    );
    assert!(
        !result.contains("\"before\""),
        "old body must be gone; got:\n{result}"
    );
}

#[tokio::test]
async fn insert_code_before_with_range_start_line_inserts_above_attribute() {
    // File layout (0-indexed):
    //  0: "#[test]"                     <- range_start = 0
    //  1: "fn target() {}"              <- selectionRange.start = 1
    let src = "#[test]\nfn target() {}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new()
            .with_symbols(file.clone(), vec![sym_with_range("target", 1, 1, 0, file)])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "position": "before",
                "action": "insert",
                "body": "// inserted above"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    let lines: Vec<&str> = result.lines().collect();
    assert_eq!(
        lines[0], "// inserted above",
        "inserted code must be above #[test]; got:\n{result}"
    );
    // insert_code(before) adds a blank separator line after the inserted code
    assert_eq!(
        lines[1], "",
        "blank separator line after inserted code; got:\n{result}"
    );
    assert_eq!(
        lines[2], "#[test]",
        "#[test] must follow separator; got:\n{result}"
    );
    assert!(
        lines[3].contains("fn target()"),
        "fn must follow #[test]; got:\n{result}"
    );
}

/// symbols body_start_line field present and correct in integration context.
#[tokio::test]
async fn symbols_body_start_line_field_with_attributes() {
    let src = "#[test]\n/// doc\nfn target() {\n    body();\n}\n";

    let (_dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new()
            .with_symbols(file.clone(), vec![sym_with_range("target", 2, 4, 0, file)])
    })
    .await;

    let result = Symbols
        .call(
            json!({
                "name": "target",
                "exact": true,
                "path": "src/lib.rs",
                "include_body": true
            }),
            &ctx,
        )
        .await
        .unwrap();

    let sym = &result["symbols"][0];
    // body_start_line = 1 (1-indexed, the #[test] line)
    assert_eq!(
        sym["body_start_line"].as_u64(),
        Some(1),
        "body_start_line should point to attribute line"
    );
    // start_line = 3 (1-indexed, the fn keyword line)
    assert_eq!(
        sym["start_line"].as_u64(),
        Some(3),
        "start_line should point to fn keyword"
    );
    // body should contain both attribute and fn
    let body = sym["body"].as_str().unwrap();
    assert!(
        body.starts_with("#[test]"),
        "body should start with attribute"
    );
}

#[tokio::test]
async fn symbols_no_body_start_line_without_include_body() {
    // Auto-inline (src/tools/symbol/symbols.rs:560) attaches `body` for small results
    // when `include_body` is not passed. Explicit `include_body=false` opts out of
    // auto-inline via the `include_body_explicit.is_some()` branch — that's the
    // contract this test now pins.
    let src = "#[test]\nfn target() {}\n";

    let (_dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new()
            .with_symbols(file.clone(), vec![sym_with_range("target", 1, 1, 0, file)])
    })
    .await;

    let result = Symbols
        .call(
            json!({
                "name": "target",
                "exact": true,
                "path": "src/lib.rs",
                "include_body": false
            }),
            &ctx,
        )
        .await
        .unwrap();

    let sym = &result["symbols"][0];
    assert!(
        sym.get("body").is_none(),
        "body should not be present with explicit include_body=false"
    );
    assert!(
        sym.get("body_start_line").is_none(),
        "body_start_line should not be present with explicit include_body=false"
    );
}

// ── BUG-010: insert_code "before" must walk past #[attr] and /// doc lines ────

/// `insert_code(position="before")` targeting a struct with a leading doc comment
/// and `#[derive]` attribute must insert the code BEFORE the `///` comment, not
/// between the attribute and the struct declaration.
#[tokio::test]
async fn insert_code_before_walks_past_attributes_and_doc_comments() {
    // File layout (0-indexed):
    //  0: "/// A useful struct."  <- doc comment
    //  1: "#[derive(Clone)]"      <- attribute
    //  2: "pub struct Foo {"      <- LSP start_line points here
    //  3: "    x: u32,"
    //  4: "}"
    //  5: ""
    //  6: "const SENTINEL: &str = \"survives\";"
    let src = "/// A useful struct.\n#[derive(Clone)]\npub struct Foo {\n    x: u32,\n}\n\nconst SENTINEL: &str = \"survives\";\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // LSP reports start_line=2 (struct declaration), not 0 (doc comment) — BUG-010
        MockLspClient::new().with_symbols(file.clone(), vec![sym("Foo", 2, 4, file)])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "Foo",
                "position": "before",
                "action": "insert",
                "body": "const BEFORE: u32 = 1;\n"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    let before_pos = result.find("BEFORE").unwrap();
    let doc_pos = result.find("/// A useful").unwrap();
    let derive_pos = result.find("#[derive").unwrap();
    assert!(
        before_pos < doc_pos,
        "const must be inserted before the doc comment, got:\n{result}"
    );
    assert!(
        before_pos < derive_pos,
        "const must be inserted before #[derive], got:\n{result}"
    );
    assert!(
        result.contains("const SENTINEL"),
        "sentinel must survive; got:\n{result}"
    );
}

// ── insert_code: trust LSP start/end ─────────────────────────────────────────

/// With "trust LSP", start_line=0 means insert_code(before) inserts at line 0.
/// No lead-in skipping — find_insert_before_line starts from sym.start_line directly.
/// The `}` at line 0 is NOT skipped; insertion lands before everything.
#[tokio::test]
async fn insert_code_before_trusts_lsp_start() {
    // File layout (0-indexed):
    //  0: "    }"          ← LSP says start_line=0 — trust it, insert before line 0
    //  1: ""               ← blank line
    //  2: "    fn target() {"
    //  3: "    }"
    let src = "    }\n\n    fn target() {\n    }\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("target", 0, 3, file)])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "position": "before",
                "action": "insert",
                "body": "    // inserted\n"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        result.contains("// inserted"),
        "insertion must be present; got:\n{result}"
    );
    // With "trust LSP", insertion at sym.start_line=0 lands before the `}`
    let insert_pos = result.find("// inserted").unwrap();
    let brace_pos = result.find("    }").unwrap();
    assert!(
        insert_pos < brace_pos,
        "with trust LSP, insertion at sym.start_line=0 lands before `}}`; got:\n{result}"
    );
}

/// Normal "after" case: symbol at [0,1], insertion goes after line 1.
#[tokio::test]
async fn insert_code_after_lands_past_symbol() {
    let src = "fn foo() {\n}\n\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("foo", 0, 1, file)])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "foo",
                "position": "after",
                "action": "insert",
                "body": "fn bar() {}\n"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        result.contains("fn foo()"),
        "original must be present; got:\n{result}"
    );
    assert!(
        result.contains("fn bar()"),
        "insertion must be present; got:\n{result}"
    );
    let foo_pos = result.find("fn foo()").unwrap();
    let bar_pos = result.find("fn bar()").unwrap();
    assert!(
        bar_pos > foo_pos,
        "bar must be inserted after foo; got:\n{result}"
    );
}
/// A top-level anchor gets no parent clamp, so a new module lands at file scope.
///
/// This pins the route that the "insert cannot escape the enclosing scope" report
/// treated as missing. The clamp in `do_insert` only exists when
/// `find_parent_symbol` returns `Some`, and that function returns `None` for any
/// `name_path` without a `/` — so anchoring on a file-scope sibling is already the
/// way to place a file-scope item. The capability was real but unasserted, which is
/// one refactor away from not being real.
#[tokio::test]
async fn insert_after_top_level_symbol_lands_at_file_scope() {
    let src = "fn foo() {\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("foo", 0, 1, file)])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "foo",
                "position": "after",
                "action": "insert",
                "body": "mod fresh {\n    pub fn a() {}\n}\n"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    let mod_line = result
        .lines()
        .find(|l| l.contains("mod fresh"))
        .unwrap_or_else(|| panic!("module must be present; got:\n{result}"));
    // Column 0, not re-based into anything: asserting the exact line rather than
    // `contains` is what makes this a scope test instead of a presence test.
    assert_eq!(
        mod_line, "mod fresh {",
        "module must land unindented at file scope; got:\n{result}"
    );
    let foo_pos = result.find("fn foo()").unwrap();
    let mod_pos = result.find("mod fresh").unwrap();
    assert!(
        mod_pos > foo_pos,
        "module must follow the anchor; got:\n{result}"
    );
}
/// `attributes` replaces the whole list, so the response must say what it deleted.
///
/// The semantics are correct and documented, but a destructive write that GROWS the
/// file passes every size guard by construction — so naming the casualties is the
/// only defence. It cost two silent losses in one session before this existed.
/// Same shape as the librarian's `replaced_subsections` and `remove`'s
/// `removed_descendants`.
#[tokio::test]
async fn replace_with_attributes_names_the_attributes_it_dropped() {
    let src = "#[allow(dead_code)]\n#[deprecated]\npub fn target() -> i32 {\n    1\n}\n";

    let (_dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // Declaration on line 2 (0-based); the two attributes sit above it.
        MockLspClient::new().with_symbols(file.clone(), vec![sym("target", 2, 4, file)])
    })
    .await;

    let result = EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                "body": "pub fn target() -> i32 {\n    99\n}",
                // Deliberately RE-STATES #[deprecated] and adds #[inline]. Only
                // #[allow(dead_code)] is actually lost, so a list of "every attribute
                // in the lead region" would be wrong here — this is what separates
                // reporting the casualties from reporting the region.
                "attributes": ["#[deprecated]", "#[inline]"],
            }),
            &ctx,
        )
        .await
        .unwrap();

    let dropped = result["removed_attributes"]
        .as_array()
        .unwrap_or_else(|| panic!("removed_attributes must be reported; got: {result}"));
    let dropped: Vec<&str> = dropped.iter().filter_map(|v| v.as_str()).collect();
    assert_eq!(
        dropped,
        vec!["#[allow(dead_code)]"],
        "only the attribute actually lost may be named — a re-stated one survives \
         and a supplied one was never there; got: {dropped:?}"
    );
}

/// The field must stay absent when nothing was lost.
///
/// A `removed_attributes: []` on every replace is noise, and noise is how a
/// warning field stops being read. Two arms: no `attributes` param at all, and a
/// list that re-states exactly what was already there.
#[tokio::test]
async fn replace_reports_no_removed_attributes_when_nothing_was_lost() {
    let src = "#[allow(dead_code)]\npub fn target() -> i32 {\n    1\n}\n";

    for attrs in [None, Some(vec!["#[allow(dead_code)]"])] {
        let (_dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
            let file = root.join("src/lib.rs");
            MockLspClient::new().with_symbols(file.clone(), vec![sym("target", 1, 3, file)])
        })
        .await;

        let mut input = json!({
            "path": "src/lib.rs",
            "symbol": "target",
            "action": "replace",
            "body": "pub fn target() -> i32 {\n    99\n}",
        });
        if let Some(a) = &attrs {
            input["attributes"] = json!(a);
        }

        let result = EditCode.call(input, &ctx).await.unwrap();
        assert!(
            result.get("removed_attributes").is_none(),
            "nothing was lost, so the field must be absent (attrs={attrs:?}); got: {result}"
        );
    }
}

/// BUG-023 regression: when LSP over-extends end_line to the next function's opening
/// line, editing_end_line() caps it to the AST-reported end, so insertion lands
/// between the closing `}` and the next function — NOT inside the next function body.
#[tokio::test]
async fn insert_code_after_caps_overextended_lsp_end() {
    // File layout (0-indexed):
    //  0: "fn target() {"
    //  1: "    body();"
    //  2: "}"
    //  3: "fn following() {"   ← LSP over-extends target's end_line to here
    //  4: "    inside();"
    //  5: "}"
    let src = "fn target() {\n    body();\n}\nfn following() {\n    inside();\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // LSP reports end_line=3 (over-extended into fn following() { line)
        MockLspClient::new().with_symbols(file.clone(), vec![sym("target", 0, 3, file)])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "position": "after",
                "action": "insert",
                "body": "// inserted\n"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        result.contains("// inserted"),
        "insertion must be present; got:\n{result}"
    );
    // editing_end_line caps to AST end (line 2 = closing `}`),
    // so insertion goes after line 2 — between `}` and `fn following()`.
    let insert_pos = result.find("// inserted").unwrap();
    let following_fn = result.find("fn following()").unwrap();
    assert!(
        insert_pos < following_fn,
        "insertion should land before fn following(), not inside it; got:\n{result}"
    );
}

/// Regression for docs/issues/archive/2026-06-05-edit-code-insert-after-last-python-method.md:
/// inserting after the LAST child of a dedent-delimited (Python) class spliced the
/// new sibling *before* the method's trailing statement, orphaning it.
///
/// Root cause: Python classes have no closer line, so the parent's `end_line` equals
/// the last child's `end_line`. `do_insert` used `parent.end_line` as an *exclusive*
/// upper bound, which is off by one for inclusive node ends — it clamped
/// `insert_at0` (strict-AST child_end + 1) back to the child's last line. The fix
/// uses `parent.end_line + 1`. Brace languages are unaffected because a child's
/// strict-AST end is always strictly below the parent closer.
#[tokio::test]
async fn insert_code_after_last_python_method_keeps_trailing_stmt() {
    // File layout (0-indexed):
    //  0: "class C:"
    //  1: "    def m(self):"
    //  2: "        x = compute("
    //  3: "            a=1,"
    //  4: "        )"
    //  5: ""                       <- blank line before the trailing statement
    //  6: "        assert x"        <- last stmt of m AND last line of class C
    let src = "class C:\n    def m(self):\n        x = compute(\n            a=1,\n        )\n\n        assert x\n";

    let (dir, ctx) = ctx_with_mock(&[("mod.py", src)], |root| {
        let file = root.join("mod.py");
        // Parent class and its single method share end_line=6 (no closer line).
        let method = SymbolInfo {
            name: "m".to_string(),
            name_path: "C/m".to_string(),
            kind: SymbolKind::Method,
            file: file.clone(),
            start_line: 1,
            end_line: 6,
            start_col: 4,
            children: vec![],
            range_start_line: None,
            detail: None,
        };
        let class = SymbolInfo {
            name: "C".to_string(),
            name_path: "C".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 0,
            end_line: 6,
            start_col: 0,
            children: vec![method],
            range_start_line: None,
            detail: None,
        };
        MockLspClient::new().with_symbols(file, vec![class])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "mod.py",
                "symbol": "C/m",
                "position": "after",
                "action": "insert",
                "body": "\n    def added(self):\n        assert added_marker\n"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("mod.py")).unwrap();
    let assert_pos = result
        .find("assert x")
        .unwrap_or_else(|| panic!("trailing `assert x` vanished; got:\n{result}"));
    let added_pos = result
        .find("def added")
        .unwrap_or_else(|| panic!("inserted method missing; got:\n{result}"));
    // The trailing statement must stay INSIDE m — i.e. before the new sibling.
    assert!(
        assert_pos < added_pos,
        "trailing `assert x` must remain in method `m`, not leak past the inserted \
         method; got:\n{result}"
    );
}

/// Companion to insert: `replace` of the LAST child of a Python class must replace the
/// WHOLE method, including its trailing statement. The same `parent.end_line` off-by-one
/// in `do_replace`'s `clamp_range_to_parent` call dropped the last line from the replaced
/// range, leaving the old trailing statement orphaned after the new body.
/// docs/issues/archive/2026-06-05-edit-code-insert-after-last-python-method.md
#[tokio::test]
async fn replace_last_python_method_replaces_trailing_stmt() {
    // 0: "class C:"
    // 1: "    def m(self):"
    // 2: "        x = compute("
    // 3: "            a=1,"
    // 4: "        )"
    // 5: ""
    // 6: "        assert x"   <- last stmt of m AND last line of class C
    let src = "class C:\n    def m(self):\n        x = compute(\n            a=1,\n        )\n\n        assert x\n";

    let (dir, ctx) = ctx_with_mock(&[("mod.py", src)], |root| {
        let file = root.join("mod.py");
        let method = SymbolInfo {
            name: "m".to_string(),
            name_path: "C/m".to_string(),
            kind: SymbolKind::Method,
            file: file.clone(),
            start_line: 1,
            end_line: 6,
            start_col: 4,
            children: vec![],
            range_start_line: None,
            detail: None,
        };
        let class = SymbolInfo {
            name: "C".to_string(),
            name_path: "C".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 0,
            end_line: 6,
            start_col: 0,
            children: vec![method],
            range_start_line: None,
            detail: None,
        };
        MockLspClient::new().with_symbols(file, vec![class])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "mod.py",
                "symbol": "C/m",
                "action": "replace",
                "body": "    def m(self):\n        return 42"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("mod.py")).unwrap();
    assert!(
        result.contains("return 42"),
        "new body must be present; got:\n{result}"
    );
    // The old trailing statement was part of `m` and must be replaced, not orphaned.
    assert!(
        !result.contains("assert x"),
        "old trailing `assert x` must be replaced with the rest of m, not left behind; got:\n{result}"
    );
}

/// Companion to insert: `remove` of the LAST child of a Python class must remove the
/// WHOLE method, including its trailing statement. Same off-by-one in `do_remove`.
/// docs/issues/archive/2026-06-05-edit-code-insert-after-last-python-method.md
#[tokio::test]
async fn remove_last_python_method_removes_trailing_stmt() {
    let src = "class C:\n    def m(self):\n        x = compute(\n            a=1,\n        )\n\n        assert x\n";

    let (dir, ctx) = ctx_with_mock(&[("mod.py", src)], |root| {
        let file = root.join("mod.py");
        let method = SymbolInfo {
            name: "m".to_string(),
            name_path: "C/m".to_string(),
            kind: SymbolKind::Method,
            file: file.clone(),
            start_line: 1,
            end_line: 6,
            start_col: 4,
            children: vec![],
            range_start_line: None,
            detail: None,
        };
        let class = SymbolInfo {
            name: "C".to_string(),
            name_path: "C".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 0,
            end_line: 6,
            start_col: 0,
            children: vec![method],
            range_start_line: None,
            detail: None,
        };
        MockLspClient::new().with_symbols(file, vec![class])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "mod.py",
                "symbol": "C/m",
                "action": "remove"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("mod.py")).unwrap();
    assert!(
        !result.contains("def m"),
        "method `m` must be fully removed; got:\n{result}"
    );
    // The trailing statement belonged to m and must go with it.
    assert!(
        !result.contains("assert x"),
        "trailing `assert x` must be removed with its method, not orphaned; got:\n{result}"
    );
}

/// BUG-016 regression: insert_code(after) on a nested `mod tests` function
/// where LSP reports end_line as a line *inside* the body (truncated range).
///
/// Since fb330855 the edit path repairs the end from the AST and reports it
/// instead of refusing. The no-corruption property is unchanged and is what this
/// asserts: the insert lands after the WHOLE body, never mid-body.
#[tokio::test]
async fn insert_code_after_repairs_truncated_end_in_nested_fn() {
    // File layout (0-indexed):
    //  3: "    fn target_test() {"      ← LSP start=3 (correct)
    //  4: "        let x = 1;"          ← LSP end=4   (WRONG — truncated)
    //  5: "        assert_eq!(x, 1);"
    //  6: "    }"                       ← actual end=6, resolved from the AST
    //  7: "}"                           ← module closer
    let src = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn target_test() {\n        let x = 1;\n        assert_eq!(x, 1);\n    }\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // LSP reports end_line=4 (inside the body), not 6 (closing `}`)
        let inner = SymbolInfo {
            name: "target_test".to_string(),
            name_path: "tests/target_test".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 3,
            end_line: 4, // truncated — true end is line 6
            start_col: 4,
            children: vec![],
            range_start_line: None,
            detail: None,
        };
        let module = SymbolInfo {
            name: "tests".to_string(),
            name_path: "tests".to_string(),
            kind: SymbolKind::Module,
            file: file.clone(),
            start_line: 1,
            end_line: 7,
            start_col: 0,
            children: vec![inner],
            range_start_line: None,
            detail: None,
        };
        MockLspClient::new().with_symbols(file, vec![module])
    })
    .await;

    let result = EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "tests/target_test",
                "position": "after",
                "action": "insert",
                "body": "    #[test]\n    fn new_test() {}\n"
            }),
            &ctx,
        )
        .await
        .expect("truncated range must be repaired from the AST, not refused");

    // The repair must be REPORTED, never applied silently.
    let warning = result["warning"].as_str().unwrap_or_default();
    assert!(
        warning.contains("truncated") && warning.contains("AST"),
        "repair must be reported in the response; got: {warning:?}"
    );

    // Core property preserved: the insert lands AFTER the whole target_test body.
    // Trusting the truncated end (line 4) would have spliced `new_test` between
    // `let x = 1;` and `assert_eq!(...)`, orphaning the assertion mid-body.
    let content = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    let assert_pos = content
        .find("assert_eq!(x, 1)")
        .expect("the original assertion must survive inside target_test");
    let new_fn_pos = content
        .find("fn new_test")
        .expect("new_test must have been inserted");
    assert!(
        assert_pos < new_fn_pos,
        "new_test must be inserted AFTER the whole target_test body, not mid-body; got:\n{content}"
    );
    assert_eq!(
        content.matches('{').count(),
        content.matches('}').count(),
        "braces must balance; got:\n{content}"
    );
}

/// Regression (2026-07-19-edit-code-insert-after-lands-mid-statement): the
/// AST-repair clamp only fixes the CHILD symbol's end line. The enclosing
/// parent's `end_line` used by the `find_parent_symbol` clamp comes straight
/// from the raw (un-repaired) LSP `symbols` list — if the LSP under-reports
/// the parent's own end (plausible whenever its last child's own multi-line
/// tail confuses the same LSP boundary logic), the correctly-repaired child
/// insert position gets silently clamped BACKWARD into the child's own body.
#[tokio::test]
async fn insert_code_after_stale_parent_lsp_end_clamps_into_multiline_macro_body() {
    // File layout (0-indexed):
    //  0: "#[cfg(test)]"
    //  1: "mod tests {"            ← parent; LSP under-reports its end at line 6
    //  2: "    #[test]"
    //  3: "    fn target_test() {" ← child start (correct)
    //  4: "        let now = 1i64;"
    //  5: "        assert_eq!("
    //  6: "            now,"       ← LSP claims the PARENT mod already ends here
    //  7: "            1i64"
    //  8: "        );"
    //  9: "    }"                 ← child's real end (AST-repaired end resolves here)
    // 10: "}"                     ← parent's real end
    let src = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn target_test() {\n        let now = 1i64;\n        assert_eq!(\n            now,\n            1i64\n        );\n    }\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // Child's own end_line is ALSO truncated (line 8, the `);` line, not the
        // real closing `}` at line 9) — same LSP truncation pattern as the sibling
        // regression test above. `editing_end_line_strict` repairs this correctly
        // from the AST regardless of what's mocked here.
        let inner = SymbolInfo {
            name: "target_test".to_string(),
            name_path: "tests/target_test".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 3,
            end_line: 8,
            start_col: 4,
            children: vec![],
            range_start_line: Some(3),
            detail: None,
        };
        // Parent's end_line is truncated to line 6 — INSIDE the child's own
        // assert_eq! argument list. This is the field the insert-after parent
        // clamp trusts unrepaired.
        let module = SymbolInfo {
            name: "tests".to_string(),
            name_path: "tests".to_string(),
            kind: SymbolKind::Module,
            file: file.clone(),
            start_line: 1,
            end_line: 6,
            start_col: 0,
            children: vec![inner],
            range_start_line: None,
            detail: None,
        };
        MockLspClient::new().with_symbols(file, vec![module])
    })
    .await;

    let result = EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "tests/target_test",
                "position": "after",
                "action": "insert",
                "body": "    #[test]\n    fn new_test() {}\n"
            }),
            &ctx,
        )
        .await
        .expect("insert must succeed (child end IS AST-resolvable)");
    let _ = result;

    let content = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    // The correctly-repaired child end (line 9) must win over the stale parent
    // clamp (line 6) — the assert_eq! call must survive intact, and the new
    // test must land after target_test's real closing brace, not inside it.
    assert!(
        content.contains("assert_eq!(\n            now,\n            1i64\n        );"),
        "assert_eq! call must survive intact, not be split by the insert; got:\n{content}"
    );
}

/// Regression for the strict-refuse path on `insert_code(position="after")`.
///
/// Scenario: LSP reports a stale name (`a` instead of the AST's `alpha`) so
/// `editing_end_line_strict` returns None. Before fix `201dcb5b`, a parented
/// symbol would silently fall back to LSP's overshoot and then rely on the
/// parent clamp — but the clamp only catches *over*-extension, not
/// *under*-extension into the same body. The fix removes that fallback;
/// insert-after now refuses with a RecoverableError naming the workarounds.
///
/// The refusal is right; its *diagnosis* used to be wrong. This fixture is
/// syntactically perfect — the AST simply holds `alpha` where the LSP said `a` —
/// yet the error claimed "AST parse failed" and the hint told the reader to fix
/// syntax errors that do not exist. So this test was corroborating a false
/// explanation of its own scenario. It now asserts the diagnosis actually
/// distinguishes a broken parse from a symbol the AST cannot pinpoint.
#[tokio::test]
async fn insert_code_after_refuses_when_ast_cannot_pin_symbol_end() {
    let src = "\
struct Foo;

impl Foo {
    fn alpha(&self) {}
}
";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        let alpha = SymbolInfo {
            name: "a".to_string(),
            name_path: "impl Foo/a".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 3,
            end_line: 10,
            start_col: 4,
            children: vec![],
            range_start_line: Some(3),
            detail: None,
        };
        let impl_block = SymbolInfo {
            name: "impl Foo".to_string(),
            name_path: "impl Foo".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 2,
            end_line: 4,
            start_col: 0,
            children: vec![alpha],
            range_start_line: Some(2),
            detail: None,
        };
        MockLspClient::new().with_symbols(file, vec![impl_block])
    })
    .await;

    let err = EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "impl Foo/a",
                "position": "after",
                "action": "insert",
                "body": "    fn beta(&self) {}\n"
            }),
            &ctx,
        )
        .await
        .expect_err("insert-after must refuse when AST cannot pin the symbol's end");

    let msg = err.to_string();
    assert!(
        msg.contains("cannot determine end"),
        "error must name the operation it refused; got: {msg}"
    );
    assert!(
        msg.contains("parses cleanly"),
        "this fixture is syntactically valid — the diagnosis must say so; got: {msg}"
    );
    assert!(
        !msg.contains("has syntax errors"),
        "must not blame syntax errors on a file that has none; got: {msg}"
    );
    assert!(
        msg.contains("ENCLOSING symbol"),
        "the hint must name a workaround that actually works; got: {msg}"
    );

    let unchanged = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert_eq!(
        unchanged, src,
        "refused insert-after must leave the file unchanged"
    );
}

/// Counterweight to the test above: when the file really IS broken, the refusal
/// must still say so. Without this, the diagnosis could collapse to always
/// reporting "parses cleanly" and the sibling test would stay green while the
/// message became wrong in the other direction.
#[tokio::test]
async fn insert_code_after_blames_syntax_errors_only_when_there_are_some() {
    // Unclosed brace: the enclosing block is never terminated, so tree-sitter's
    // parse carries an error node.
    let src = "\
struct Foo;

impl Foo {
    fn alpha(&self) {
}
";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        let alpha = SymbolInfo {
            name: "a".to_string(),
            name_path: "impl Foo/a".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 3,
            end_line: 10,
            start_col: 4,
            children: vec![],
            range_start_line: Some(3),
            detail: None,
        };
        let impl_block = SymbolInfo {
            name: "impl Foo".to_string(),
            name_path: "impl Foo".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 2,
            end_line: 4,
            start_col: 0,
            children: vec![alpha],
            range_start_line: Some(2),
            detail: None,
        };
        MockLspClient::new().with_symbols(file, vec![impl_block])
    })
    .await;

    let err = EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "impl Foo/a",
                "position": "after",
                "action": "insert",
                "body": "    fn beta(&self) {}\n"
            }),
            &ctx,
        )
        .await
        .expect_err("insert-after must still refuse on a broken file");

    let msg = err.to_string();
    assert!(
        msg.contains("has syntax errors"),
        "a file with a genuine parse error must be diagnosed as such; got: {msg}"
    );
    assert!(
        !msg.contains("parses cleanly"),
        "must not claim a broken file parses; got: {msg}"
    );

    let unchanged = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert_eq!(
        unchanged, src,
        "refused insert-after must leave the file unchanged"
    );
}

/// BUG-051 residual: a top-level symbol with no parent has no clamp safety net,
/// so when AST cannot pinpoint its end (broken parse, ambiguous match, etc.)
/// `do_insert` "after" must refuse rather than fall back to LSP's
/// possibly-corrupted `end_line` and risk splicing new code mid-function.
#[tokio::test]
async fn insert_code_after_refuses_when_ast_fails_and_no_parent_clamp() {
    let src = "\
fn alpha() {
    println!(\"hello\");
}
";

    let (_dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // Top-level fn with a name AST can't match. No parent in the symbol
        // tree, so the parent clamp cannot recover.
        let alpha = SymbolInfo {
            name: "a".to_string(),
            name_path: "a".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 0,
            end_line: 1, // suspiciously short — under-extension scenario
            start_col: 0,
            children: vec![],
            range_start_line: Some(0),
            detail: None,
        };
        MockLspClient::new().with_symbols(file, vec![alpha])
    })
    .await;

    let result = EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "a",
                "position": "after",
                "action": "insert",
                "body": "fn beta() {}\n"
            }),
            &ctx,
        )
        .await;

    let err = result.expect_err("must refuse when AST fails and no parent clamp is available");
    let msg = format!("{err:#}");
    assert!(
        msg.contains("AST parse failed") || msg.contains("cannot determine end"),
        "error should explain AST failure; got: {msg}"
    );
}

// ── remove_symbol: trust LSP ranges ──────────────────────────────────────────

/// BUG-024 regression (remove_symbol): when LSP over-extends `end_line` to include a
/// sibling `const`, editing_end_line() caps to the AST-reported end so the const survives.
#[tokio::test]
async fn remove_symbol_caps_overextended_lsp_end() {
    // File layout (0-indexed):
    //  0: "fn target() {"
    //  1: "    // body"
    //  2: "}"
    //  3: "const SENTINEL: &str = \"survives\";"  <- LSP over-extends end_line here
    let src = "fn target() {\n    // body\n}\nconst SENTINEL: &str = \"survives\";\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // LSP reports end_line=3 (over-extended to const line — true end is line 2)
        MockLspClient::new().with_symbols(file.clone(), vec![sym("target", 0, 3, file)])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "remove"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        !result.contains("fn target"),
        "function must be removed; got:\n{result}"
    );
    // editing_end_line caps to AST end (line 2) — SENTINEL is outside the range and survives
    assert!(
        result.contains("SENTINEL"),
        "SENTINEL must survive — it is outside the true symbol range; got:\n{result}"
    );
}

/// When `range_start_line` is set (documentSymbol path), remove_symbol uses it
/// to include attributes and doc comments in the removal range.
#[tokio::test]
async fn remove_symbol_uses_range_start_line_to_include_doc_comment() {
    // File layout (0-indexed):
    //  0: "fn preceding() {"
    //  1: "    // body"
    //  2: "}"
    //  3: "use std::fmt;"
    //  4: ""                                   <- blank line
    //  5: "/// A constant."                    <- range.start = 5
    //  6: "const TARGET: bool = false;"        <- selectionRange.start = 6, end = 6
    //  7: "fn following() {}"
    let src = "fn preceding() {\n    // body\n}\nuse std::fmt;\n\n/// A constant.\nconst TARGET: bool = false;\nfn following() {}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // range_start=5 includes the doc comment
        MockLspClient::new()
            .with_symbols(file.clone(), vec![sym_with_range("TARGET", 6, 6, 5, file)])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "TARGET",
                "action": "remove"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        !result.contains("TARGET"),
        "const must be removed; got:\n{result}"
    );
    assert!(
        !result.contains("A constant"),
        "doc comment included in range_start_line — must also be removed; got:\n{result}"
    );
    assert!(
        result.contains("fn preceding()"),
        "preceding function must survive; got:\n{result}"
    );
    assert!(
        result.contains("fn following()"),
        "following function must survive; got:\n{result}"
    );
    let use_count = result.matches("use std::fmt;").count();
    assert_eq!(
        use_count, 1,
        "use import must not be duplicated; found {use_count} occurrences in:\n{result}"
    );
}

/// When `range_start_line` is `None` (workspace/symbol or tree-sitter), the
/// heuristic fallback walks backwards past doc comments and attributes.
#[tokio::test]
async fn remove_symbol_heuristic_fallback_includes_doc_comment() {
    let src = "fn preceding() {\n    // body\n}\nuse std::fmt;\n\n/// A constant.\nconst TARGET: bool = false;\nfn following() {}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // No range_start_line — triggers heuristic fallback
        MockLspClient::new().with_symbols(file.clone(), vec![sym("TARGET", 6, 6, file)])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "TARGET",
                "action": "remove"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        !result.contains("TARGET"),
        "const must be removed; got:\n{result}"
    );
    assert!(
        !result.contains("A constant"),
        "heuristic should walk back past doc comment; got:\n{result}"
    );
    assert!(
        result.contains("fn preceding()"),
        "preceding function must survive; got:\n{result}"
    );
    assert!(
        result.contains("fn following()"),
        "following function must survive; got:\n{result}"
    );
}

/// When `range_start_line` explicitly excludes the doc comment, but doc comments
/// exist directly above, editing_start_line walks back to include them (BUG-031 fix).
/// Orphaned doc comments after symbol removal are worse than removing them.
#[tokio::test]
async fn remove_symbol_range_start_line_excludes_doc_comment() {
    let src = "fn preceding() {\n    // body\n}\nuse std::fmt;\n\n/// A constant.\nconst TARGET: bool = false;\nfn following() {}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // range_start=6 (same as selectionRange) — LSP explicitly says no doc comment
        MockLspClient::new()
            .with_symbols(file.clone(), vec![sym_with_range("TARGET", 6, 6, 6, file)])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "TARGET",
                "action": "remove"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        !result.contains("TARGET"),
        "const must be removed; got:\n{result}"
    );
    // BUG-031 fix: editing_start_line now walks back past `///` doc comments
    // even when range_start_line points to the keyword line. This prevents
    // orphaned doc comments and fixes replace_symbol duplication.
    assert!(
        !result.contains("A constant"),
        "doc comment should also be removed (BUG-031 fix); got:\n{result}"
    );
}

// ── symbols: name_path exact match (BUG-011) ──────────────────────────────

/// Searching by name_path must return only the exact symbol, not child symbols
/// whose name_path happens to contain the query as a substring.
///
/// Regression for BUG-011: `collect_matching` used `contains()`, so a Variable
/// child with name_path "my_fn/local_var" matched a query for "my_fn".
#[tokio::test]
async fn symbols_name_path_does_not_return_local_variable_children() {
    use codescout::symbol_model::SymbolKind;

    let src = "fn my_fn() {\n    let local_var = 1;\n}\n";

    let (_dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        let child = SymbolInfo {
            name: "local_var".to_string(),
            name_path: "my_fn/local_var".to_string(),
            kind: SymbolKind::Variable,
            file: file.clone(),
            start_line: 1,
            end_line: 1,
            start_col: 4,
            children: vec![],
            range_start_line: None,
            detail: None,
        };
        let parent = SymbolInfo {
            name: "my_fn".to_string(),
            name_path: "my_fn".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 0,
            end_line: 2,
            start_col: 0,
            children: vec![child],
            range_start_line: None,
            detail: None,
        };
        MockLspClient::new().with_symbols(file, vec![parent])
    })
    .await;

    let result = Symbols
        .call(
            json!({
                "name": "my_fn",
                "exact": true,
                "path": "src/lib.rs"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let symbols = result["symbols"].as_array().unwrap();
    assert_eq!(
        symbols.len(),
        1,
        "name_path lookup must return exactly the matching symbol, not its Variable children; got: {symbols:?}"
    );
    assert_eq!(symbols[0]["name"], "my_fn");
}

// ── symbol_at def: no-identifier fallback (BUG-012) ───────────────────────────

/// When `identifier` is omitted, `symbol_at` (def) must use the first
/// non-whitespace column of the line, not error with "identifier not found".
///
/// Regression for BUG-012: the old code called `str::find(ident)` which returned
/// `None` for nearly every call, causing a 100% error rate.
#[tokio::test]
async fn symbol_at_def_unknown_identifier_falls_back_to_first_nonwhitespace() {
    // Line 0 (1-indexed: line 1) has 4 spaces of indent before "let".
    // First non-whitespace column = 4.
    let src = "    let foo = 1;\n";

    let (_dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let def_path = root.join("src/lib.rs");
        // Configure a definition at exactly (line=0, col=4) — the expected column.
        // If the tool uses any other column (e.g. 0), the mock returns [] and
        // the tool fails with "no definition found" instead of the expected result.
        MockLspClient::new().with_definitions(
            0,
            4,
            vec![lsp_types::Location {
                uri: url::Url::from_file_path(&def_path)
                    .unwrap()
                    .as_str()
                    .parse()
                    .unwrap(),
                range: lsp_types::Range {
                    start: lsp_types::Position {
                        line: 0,
                        character: 4,
                    },
                    end: lsp_types::Position {
                        line: 0,
                        character: 7,
                    },
                },
            }],
        )
    })
    .await;

    let result = SymbolAt
        .call(
            json!({
                "path": "src/lib.rs",
                "line": 1,
                "fields": ["def"]
                // no "identifier" — must fall back to first-nonwhitespace column
            }),
            &ctx,
        )
        .await
        .expect("should succeed: omitting identifier must not cause 'identifier not found'");

    let defs = result["def"]["definitions"].as_array().unwrap();
    assert_eq!(
        defs.len(),
        1,
        "mock should return the pre-configured definition at col=4; \
         if col is wrong the mock returns [] and the tool errors instead"
    );
}

// ── replace_symbol: language-agnostic (BUG-019 regression) ───────────────────
//
// The old `is_valid_symbol_start_line` guard had a Rust-only keyword allowlist
// (`fn `, `pub `, `struct `, `impl `, …). Any LSP start_line whose content did not
// match was rejected as "symbol location appears stale", breaking replace_symbol
// for every non-Rust language.
//
// Fix: the guard was removed. `validate_symbol_range` (AST cross-check) is the
// canonical staleness defense and is language-agnostic.
//
// Each test below is a sandwich regression:
//   Baseline  — Rust `fn` continues to work (covered by replace_symbol_clean_start_line).
//   Stale     — the language's function keyword was NOT in the old Rust allowlist, so
//               is_valid_symbol_start_line would have returned false and EditCode
//               would have returned Err("symbol location appears stale").
//   Fixed     — ReplaceSymbol now succeeds and the new body appears in the file.

/// Python: `def` was not in the Rust keyword allowlist → old code rejected it.
#[tokio::test]
async fn replace_symbol_works_for_python() {
    // 0: "def greet():"
    // 1: "    return 'old'"
    let src = "def greet():\n    return 'old'\n";
    let (dir, ctx) = ctx_with_mock(&[("greet.py", src)], |root| {
        let file = root.join("greet.py");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("greet", 0, 1, file)])
    })
    .await;

    EditCode
        .call(
            json!({ "path": "greet.py", "symbol": "greet",
                    "action": "replace",
                "body": "def greet():\n    return 'new'" }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("greet.py")).unwrap();
    assert!(
        result.contains("'new'"),
        "new body must be present; got:\n{result}"
    );
    assert!(
        !result.contains("'old'"),
        "old body must be gone; got:\n{result}"
    );
}

/// TypeScript: `function` was not in the Rust keyword allowlist → old code rejected it.
#[tokio::test]
async fn replace_symbol_works_for_typescript() {
    // 0: "function greet(): string {"
    // 1: "    return 'old';"
    // 2: "}"
    let src = "function greet(): string {\n    return 'old';\n}\n";
    let (dir, ctx) = ctx_with_mock(&[("greet.ts", src)], |root| {
        let file = root.join("greet.ts");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("greet", 0, 2, file)])
    })
    .await;

    EditCode
        .call(
            json!({ "path": "greet.ts", "symbol": "greet",
                    "action": "replace",
                "body": "function greet(): string {\n    return 'new';\n}" }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("greet.ts")).unwrap();
    assert!(
        result.contains("'new'"),
        "new body must be present; got:\n{result}"
    );
    assert!(
        !result.contains("'old'"),
        "old body must be gone; got:\n{result}"
    );
}

/// JavaScript: `function` keyword → same Rust-allowlist rejection as TypeScript.
#[tokio::test]
async fn replace_symbol_works_for_javascript() {
    let src = "function greet() {\n    return 'old';\n}\n";
    let (dir, ctx) = ctx_with_mock(&[("greet.js", src)], |root| {
        let file = root.join("greet.js");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("greet", 0, 2, file)])
    })
    .await;

    EditCode
        .call(
            json!({ "path": "greet.js", "symbol": "greet",
                    "action": "replace",
                "body": "function greet() {\n    return 'new';\n}" }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("greet.js")).unwrap();
    assert!(
        result.contains("'new'"),
        "new body must be present; got:\n{result}"
    );
    assert!(
        !result.contains("'old'"),
        "old body must be gone; got:\n{result}"
    );
}

/// Go: `func` was not in the Rust keyword allowlist → old code rejected it.
#[tokio::test]
async fn replace_symbol_works_for_go() {
    let src = "func Greet() string {\n\treturn \"old\"\n}\n";
    let (dir, ctx) = ctx_with_mock(&[("greet.go", src)], |root| {
        let file = root.join("greet.go");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("Greet", 0, 2, file)])
    })
    .await;

    EditCode
        .call(
            json!({ "path": "greet.go", "symbol": "Greet",
                    "action": "replace",
                "body": "func Greet() string {\n\treturn \"new\"\n}" }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("greet.go")).unwrap();
    assert!(
        result.contains("\"new\""),
        "new body must be present; got:\n{result}"
    );
    assert!(
        !result.contains("\"old\""),
        "old body must be gone; got:\n{result}"
    );
}

/// Java: `public` at the start of a method was not in the allowlist → rejected.
/// (Note: `pub ` and `pub(` were in the allowlist but not `public `.)
#[tokio::test]
async fn replace_symbol_works_for_java() {
    let src = "public String greet() {\n    return \"old\";\n}\n";
    let (dir, ctx) = ctx_with_mock(&[("Greet.java", src)], |root| {
        let file = root.join("Greet.java");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("greet", 0, 2, file)])
    })
    .await;

    EditCode
        .call(
            json!({ "path": "Greet.java", "symbol": "greet",
                    "action": "replace",
                "body": "public String greet() {\n    return \"new\";\n}" }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("Greet.java")).unwrap();
    assert!(
        result.contains("\"new\""),
        "new body must be present; got:\n{result}"
    );
    assert!(
        !result.contains("\"old\""),
        "old body must be gone; got:\n{result}"
    );
}

/// Kotlin: `fun` was not in the Rust keyword allowlist → old code rejected it.
#[tokio::test]
async fn replace_symbol_works_for_kotlin() {
    let src = "fun greet(): String {\n    return \"old\"\n}\n";
    let (dir, ctx) = ctx_with_mock(&[("Greet.kt", src)], |root| {
        let file = root.join("Greet.kt");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("greet", 0, 2, file)])
    })
    .await;

    EditCode
        .call(
            json!({ "path": "Greet.kt", "symbol": "greet",
                    "action": "replace",
                "body": "fun greet(): String {\n    return \"new\"\n}" }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("Greet.kt")).unwrap();
    assert!(
        result.contains("\"new\""),
        "new body must be present; got:\n{result}"
    );
    assert!(
        !result.contains("\"old\""),
        "old body must be gone; got:\n{result}"
    );
}

/// C: return-type-first signatures were not in the Rust keyword allowlist → rejected.
#[tokio::test]
async fn replace_symbol_works_for_c() {
    let src = "int greet() {\n    return 0;\n}\n";
    let (dir, ctx) = ctx_with_mock(&[("greet.c", src)], |root| {
        let file = root.join("greet.c");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("greet", 0, 2, file)])
    })
    .await;

    EditCode
        .call(
            json!({ "path": "greet.c", "symbol": "greet",
                    "action": "replace",
                "body": "int greet() {\n    return 1;\n}" }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("greet.c")).unwrap();
    assert!(
        result.contains("return 1"),
        "new body must be present; got:\n{result}"
    );
    assert!(
        !result.contains("return 0"),
        "old body must be gone; got:\n{result}"
    );
}

/// C++: same as C — return-type-first → rejected by old allowlist.
#[tokio::test]
async fn replace_symbol_works_for_cpp() {
    let src = "std::string greet() {\n    return \"old\";\n}\n";
    let (dir, ctx) = ctx_with_mock(&[("greet.cpp", src)], |root| {
        let file = root.join("greet.cpp");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("greet", 0, 2, file)])
    })
    .await;

    EditCode
        .call(
            json!({ "path": "greet.cpp", "symbol": "greet",
                    "action": "replace",
                "body": "std::string greet() {\n    return \"new\";\n}" }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("greet.cpp")).unwrap();
    assert!(
        result.contains("\"new\""),
        "new body must be present; got:\n{result}"
    );
    assert!(
        !result.contains("\"old\""),
        "old body must be gone; got:\n{result}"
    );
}

/// Ruby: `def` (without parens) was not in the Rust keyword allowlist → rejected.
#[tokio::test]
async fn replace_symbol_works_for_ruby() {
    // Ruby methods end with `end`, not `}`
    // 0: "def greet"
    // 1: "  'old'"
    // 2: "end"
    let src = "def greet\n  'old'\nend\n";
    let (dir, ctx) = ctx_with_mock(&[("greet.rb", src)], |root| {
        let file = root.join("greet.rb");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("greet", 0, 2, file)])
    })
    .await;

    EditCode
        .call(
            json!({ "path": "greet.rb", "symbol": "greet",
                    "action": "replace",
                "body": "def greet\n  'new'\nend" }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("greet.rb")).unwrap();
    assert!(
        result.contains("'new'"),
        "new body must be present; got:\n{result}"
    );
    assert!(
        !result.contains("'old'"),
        "old body must be gone; got:\n{result}"
    );
}

/// BUG-024 regression: replace_symbol with over-extended LSP end range must not
/// consume the next function's opening line.
#[tokio::test]
async fn replace_symbol_caps_overextended_lsp_end() {
    // File layout (0-indexed):
    //  0: "fn target() {"
    //  1: "    old_body();"
    //  2: "}"
    //  3: "fn following() {"   <- LSP over-extends target's end_line to here
    //  4: "    inside();"
    //  5: "}"
    let src = "fn target() {\n    old_body();\n}\nfn following() {\n    inside();\n}\n";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // LSP reports end_line=3 (over-extended — true end is line 2)
        MockLspClient::new().with_symbols(file.clone(), vec![sym("target", 0, 3, file)])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                "body": "fn target() {\n    new_body();\n}"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        result.contains("fn following()"),
        "fn following() must still be present; got:\n{result}"
    );
    assert!(
        result.contains("new_body()"),
        "replacement body must be present; got:\n{result}"
    );
    assert!(
        !result.contains("old_body()"),
        "old body must be gone; got:\n{result}"
    );
    // fn following() must appear after the replacement, not be eaten by it
    let replaced_pos = result.find("new_body()").unwrap();
    let following_pos = result.find("fn following()").unwrap();
    assert!(
        following_pos > replaced_pos,
        "fn following() must come after replacement; got:\n{result}"
    );
}

/// BUG-034 reproduction: replace_symbol on the first child inside `mod tests`
/// must NOT eat the parent's `#[cfg(test)]\nmod tests {` header, even when the
/// LSP reports a stale `range_start_line` that points to the parent's attribute.
#[tokio::test]
async fn replace_symbol_child_in_mod_tests_preserves_module_header() {
    // File layout (0-indexed):
    //  0: "#[cfg(test)]"               <- parent range_start = 0
    //  1: "mod tests {"                <- parent start_line = 1
    //  2: "    #[test]"                <- child range_start SHOULD be 2, but stale LSP says 0
    //  3: "    fn first_test() {"      <- child start_line = 3
    //  4: "        assert!(true);"
    //  5: "    }"                      <- child end = 5
    //  6: ""
    //  7: "    #[test]"
    //  8: "    fn second_test() {"
    //  9: "        assert!(false);"
    // 10: "    }"
    // 11: "}"
    let src = "\
#[cfg(test)]
mod tests {
    #[test]
    fn first_test() {
        assert!(true);
    }

    #[test]
    fn second_test() {
        assert!(false);
    }
}
";

    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        // Parent: mod tests — range starts at #[cfg(test)] (line 0), keyword at line 1
        let mut parent = SymbolInfo {
            name: "tests".to_string(),
            name_path: "tests".to_string(),
            kind: SymbolKind::Module,
            file: file.clone(),
            start_line: 1,
            end_line: 11,
            start_col: 0,
            children: vec![],
            range_start_line: Some(0),
            detail: None,
        };
        // Child: first_test — stale LSP reports range_start_line = 0 (#[cfg(test)])
        // instead of the correct 2 (#[test])
        let child1 = SymbolInfo {
            name: "first_test".to_string(),
            name_path: "tests/first_test".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 3,
            end_line: 5,
            start_col: 4,
            children: vec![],
            range_start_line: Some(0), // BUG: stale, points to parent's #[cfg(test)]
            detail: None,
        };
        let child2 = SymbolInfo {
            name: "second_test".to_string(),
            name_path: "tests/second_test".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 8,
            end_line: 10,
            start_col: 4,
            children: vec![],
            range_start_line: Some(7),
            detail: None,
        };
        parent.children = vec![child1, child2];
        MockLspClient::new().with_symbols(file, vec![parent])
    })
    .await;

    // Replace first_test with a new body
    let new_body = "    #[test]\n    fn first_test() {\n        assert_eq!(1, 1);\n    }";
    let result = EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "tests/first_test",
                "action": "replace",
                "body": new_body,
            }),
            &ctx,
        )
        .await
        .unwrap();

    // Verify the module header is preserved
    let content = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        content.contains("#[cfg(test)]"),
        "BUG-034: #[cfg(test)] must be preserved; got:\n{content}"
    );
    assert!(
        content.contains("mod tests {"),
        "BUG-034: mod tests {{ must be preserved; got:\n{content}"
    );
    assert!(
        content.contains("assert_eq!(1, 1)"),
        "new body must be applied; got:\n{content}"
    );
    assert!(
        content.contains("second_test"),
        "second_test must be preserved; got:\n{content}"
    );

    // Verify replaced_lines doesn't extend into module header
    let replaced = result["replaced_lines"].as_str().unwrap();
    let start_line: usize = replaced.split('-').next().unwrap().parse().unwrap();
    assert!(
        start_line >= 3, // 1-indexed: line 3 = #[test] for first_test
        "BUG-034: replaced_lines should start at or after #[test] (line 3), got: {replaced}"
    );
}

// ── BUG-034 guard: cross-language integration tests ──────────────────────────

/// BUG-034 guard: Rust child in `impl` block with stale range_start_line.
/// The guard must prevent eating `impl Foo {` when the child's range is stale.
#[tokio::test]
async fn bug034_guard_rust_child_in_impl_block_stale_range() {
    let src = "\
impl Foo {
    /// Does something.
    fn method(&self) {
        old_body();
    }

    fn other(&self) {}
}
";
    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        let mut parent = SymbolInfo {
            name: "Foo".to_string(),
            name_path: "Foo".to_string(),
            kind: SymbolKind::Object,
            file: file.clone(),
            start_line: 0,
            end_line: 7,
            start_col: 0,
            children: vec![],
            range_start_line: Some(0),
            detail: None,
        };
        // Stale: range_start_line=0 (impl Foo line) instead of correct 1 (/// doc)
        let child1 = SymbolInfo {
            name: "method".to_string(),
            name_path: "Foo/method".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 2,
            end_line: 4,
            start_col: 4,
            children: vec![],
            range_start_line: Some(0), // stale — points to parent's impl line
            detail: None,
        };
        let child2 = SymbolInfo {
            name: "other".to_string(),
            name_path: "Foo/other".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 6,
            end_line: 6,
            start_col: 4,
            children: vec![],
            range_start_line: Some(6),
            detail: None,
        };
        parent.children = vec![child1, child2];
        MockLspClient::new().with_symbols(file, vec![parent])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "Foo/method",
                "action": "replace",
                "body": "    /// Does something.\n    fn method(&self) {\n        new_body();\n    }",
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        content.contains("impl Foo {"),
        "impl Foo {{ must be preserved; got:\n{content}"
    );
    assert!(
        content.contains("new_body()"),
        "new body must be applied; got:\n{content}"
    );
    assert!(
        content.contains("fn other"),
        "sibling must be preserved; got:\n{content}"
    );
}

/// BUG-034 guard: Rust child in `impl` with CORRECT range — verify no over-clamping.
#[tokio::test]
async fn bug034_guard_rust_impl_correct_range_no_overclamping() {
    let src = "\
impl Foo {
    /// A doc comment.
    #[inline]
    fn method(&self) {
        old_body();
    }
}
";
    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        let mut parent = SymbolInfo {
            name: "Foo".to_string(),
            name_path: "Foo".to_string(),
            kind: SymbolKind::Object,
            file: file.clone(),
            start_line: 0,
            end_line: 6,
            start_col: 0,
            children: vec![],
            range_start_line: Some(0),
            detail: None,
        };
        // Correct range: points to doc comment
        let child = SymbolInfo {
            name: "method".to_string(),
            name_path: "Foo/method".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 3,
            end_line: 5,
            start_col: 4,
            children: vec![],
            range_start_line: Some(1), // correct — points to `/// A doc comment.`
            detail: None,
        };
        parent.children = vec![child];
        MockLspClient::new().with_symbols(file, vec![parent])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "Foo/method",
                "action": "replace",
                "body": "    /// Updated doc.\n    #[inline]\n    fn method(&self) {\n        new_body();\n    }",
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        content.contains("impl Foo {"),
        "impl header must be preserved; got:\n{content}"
    );
    assert!(
        content.contains("Updated doc"),
        "new doc comment must be present; got:\n{content}"
    );
    assert!(
        !content.contains("A doc comment"),
        "old doc comment must be replaced; got:\n{content}"
    );
}

/// BUG-034 guard: Python decorated method in class with stale range.
#[tokio::test]
async fn bug034_guard_python_decorated_method_stale_range() {
    let src = "\
class MyService:
    @staticmethod
    def handle(request):
        return old_response()

    def other(self):
        pass
";
    let (dir, ctx) = ctx_with_mock(&[("service.py", src)], |root| {
        let file = root.join("service.py");
        let mut parent = SymbolInfo {
            name: "MyService".to_string(),
            name_path: "MyService".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 0,
            end_line: 6,
            start_col: 0,
            children: vec![],
            range_start_line: Some(0),
            detail: None,
        };
        // Stale: range_start_line=0 (class line) instead of correct 1 (@staticmethod)
        let child1 = SymbolInfo {
            name: "handle".to_string(),
            name_path: "MyService/handle".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 2,
            end_line: 3,
            start_col: 4,
            children: vec![],
            range_start_line: Some(0), // stale
            detail: None,
        };
        let child2 = SymbolInfo {
            name: "other".to_string(),
            name_path: "MyService/other".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 5,
            end_line: 6,
            start_col: 4,
            children: vec![],
            range_start_line: Some(5),
            detail: None,
        };
        parent.children = vec![child1, child2];
        MockLspClient::new().with_symbols(file, vec![parent])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "service.py",
                "symbol": "MyService/handle",
                "action": "replace",
                "body": "    @staticmethod\n    def handle(request):\n        return new_response()",
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(dir.path().join("service.py")).unwrap();
    assert!(
        content.contains("class MyService:"),
        "class header must be preserved; got:\n{content}"
    );
    assert!(
        content.contains("new_response()"),
        "new body must be applied; got:\n{content}"
    );
    assert!(
        content.contains("def other"),
        "sibling must be preserved; got:\n{content}"
    );
}

/// BUG-034 guard: TypeScript method in class with stale range.
#[tokio::test]
async fn bug034_guard_typescript_method_stale_range() {
    let src = "\
export class UserService {
    private validate(input: string): boolean {
        return false;
    }

    public greet(): string {
        return 'hello';
    }
}
";
    let (dir, ctx) = ctx_with_mock(&[("service.ts", src)], |root| {
        let file = root.join("service.ts");
        let mut parent = SymbolInfo {
            name: "UserService".to_string(),
            name_path: "UserService".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 0,
            end_line: 8,
            start_col: 0,
            children: vec![],
            range_start_line: Some(0),
            detail: None,
        };
        let child1 = SymbolInfo {
            name: "validate".to_string(),
            name_path: "UserService/validate".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 1,
            end_line: 3,
            start_col: 4,
            children: vec![],
            range_start_line: Some(0), // stale — points to class declaration
            detail: None,
        };
        let child2 = SymbolInfo {
            name: "greet".to_string(),
            name_path: "UserService/greet".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 5,
            end_line: 7,
            start_col: 4,
            children: vec![],
            range_start_line: Some(5),
            detail: None,
        };
        parent.children = vec![child1, child2];
        MockLspClient::new().with_symbols(file, vec![parent])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "service.ts",
                "symbol": "UserService/validate",
                "action": "replace",
                "body": "    private validate(input: string): boolean {\n        return true;\n    }",
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(dir.path().join("service.ts")).unwrap();
    assert!(
        content.contains("export class UserService {"),
        "class header must be preserved; got:\n{content}"
    );
    assert!(
        content.contains("return true"),
        "new body must be applied; got:\n{content}"
    );
    assert!(
        content.contains("public greet"),
        "sibling must be preserved; got:\n{content}"
    );
}

/// BUG-034 guard: Java annotated method in class with stale range.
#[tokio::test]
async fn bug034_guard_java_annotated_method_stale_range() {
    let src = "\
public class Handler {
    @Override
    public void process(Request req) {
        oldLogic();
    }

    public void other() {}
}
";
    let (dir, ctx) = ctx_with_mock(&[("Handler.java", src)], |root| {
        let file = root.join("Handler.java");
        let mut parent = SymbolInfo {
            name: "Handler".to_string(),
            name_path: "Handler".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 0,
            end_line: 7,
            start_col: 0,
            children: vec![],
            range_start_line: Some(0),
            detail: None,
        };
        let child1 = SymbolInfo {
            name: "process".to_string(),
            name_path: "Handler/process".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 2,
            end_line: 4,
            start_col: 4,
            children: vec![],
            range_start_line: Some(0), // stale — points to class declaration
            detail: None,
        };
        let child2 = SymbolInfo {
            name: "other".to_string(),
            name_path: "Handler/other".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 6,
            end_line: 6,
            start_col: 4,
            children: vec![],
            range_start_line: Some(6),
            detail: None,
        };
        parent.children = vec![child1, child2];
        MockLspClient::new().with_symbols(file, vec![parent])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "Handler.java",
                "symbol": "Handler/process",
                "action": "replace",
                "body": "    @Override\n    public void process(Request req) {\n        newLogic();\n    }",
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(dir.path().join("Handler.java")).unwrap();
    assert!(
        content.contains("public class Handler {"),
        "class header must be preserved; got:\n{content}"
    );
    assert!(
        content.contains("newLogic()"),
        "new body must be applied; got:\n{content}"
    );
    assert!(
        content.contains("public void other"),
        "sibling must be preserved; got:\n{content}"
    );
}

/// BUG-034 guard: Kotlin annotated method in class with stale range.
#[tokio::test]
async fn bug034_guard_kotlin_annotated_method_stale_range() {
    let src = "\
class Repository {
    @Throws(IOException::class)
    fun load(id: String): Data {
        return oldLoad(id)
    }

    fun save(data: Data) {}
}
";
    let (dir, ctx) = ctx_with_mock(&[("Repository.kt", src)], |root| {
        let file = root.join("Repository.kt");
        let mut parent = SymbolInfo {
            name: "Repository".to_string(),
            name_path: "Repository".to_string(),
            kind: SymbolKind::Class,
            file: file.clone(),
            start_line: 0,
            end_line: 7,
            start_col: 0,
            children: vec![],
            range_start_line: Some(0),
            detail: None,
        };
        let child1 = SymbolInfo {
            name: "load".to_string(),
            name_path: "Repository/load".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 2,
            end_line: 4,
            start_col: 4,
            children: vec![],
            range_start_line: Some(0), // stale
            detail: None,
        };
        let child2 = SymbolInfo {
            name: "save".to_string(),
            name_path: "Repository/save".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 6,
            end_line: 6,
            start_col: 4,
            children: vec![],
            range_start_line: Some(6),
            detail: None,
        };
        parent.children = vec![child1, child2];
        MockLspClient::new().with_symbols(file, vec![parent])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "Repository.kt",
                "symbol": "Repository/load",
                "action": "replace",
                "body": "    @Throws(IOException::class)\n    fun load(id: String): Data {\n        return newLoad(id)\n    }",
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(dir.path().join("Repository.kt")).unwrap();
    assert!(
        content.contains("class Repository {"),
        "class header must be preserved; got:\n{content}"
    );
    assert!(
        content.contains("newLoad(id)"),
        "new body must be applied; got:\n{content}"
    );
    assert!(
        content.contains("fun save"),
        "sibling must be preserved; got:\n{content}"
    );
}

/// BUG-034 guard: deeply nested Rust — fn inside impl inside mod.
/// The guard should find the IMMEDIATE parent (impl), not the grandparent (mod).
#[tokio::test]
async fn bug034_guard_rust_deeply_nested_fn_in_impl_in_mod() {
    let src = "\
mod inner {
    pub struct Bar;

    impl Bar {
        pub fn do_thing(&self) {
            old();
        }
    }
}
";
    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        let method = SymbolInfo {
            name: "do_thing".to_string(),
            name_path: "inner/Bar/do_thing".to_string(),
            kind: SymbolKind::Function,
            file: file.clone(),
            start_line: 4,
            end_line: 6,
            start_col: 8,
            children: vec![],
            range_start_line: Some(0), // extremely stale — points to `mod inner`
            detail: None,
        };
        let impl_block = SymbolInfo {
            name: "Bar".to_string(),
            name_path: "inner/Bar".to_string(),
            kind: SymbolKind::Object,
            file: file.clone(),
            start_line: 3,
            end_line: 7,
            start_col: 4,
            children: vec![method],
            range_start_line: Some(3),
            detail: None,
        };
        let struct_sym = SymbolInfo {
            name: "Bar".to_string(),
            name_path: "inner/Bar".to_string(),
            kind: SymbolKind::Struct,
            file: file.clone(),
            start_line: 1,
            end_line: 1,
            start_col: 4,
            children: vec![],
            range_start_line: Some(1),
            detail: None,
        };
        let module = SymbolInfo {
            name: "inner".to_string(),
            name_path: "inner".to_string(),
            kind: SymbolKind::Module,
            file: file.clone(),
            start_line: 0,
            end_line: 8,
            start_col: 0,
            children: vec![struct_sym, impl_block],
            range_start_line: Some(0),
            detail: None,
        };
        MockLspClient::new().with_symbols(file, vec![module])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "inner/Bar/do_thing",
                "action": "replace",
                "body": "        pub fn do_thing(&self) {\n            new();\n        }",
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        content.contains("mod inner {"),
        "module header must be preserved; got:\n{content}"
    );
    assert!(
        content.contains("impl Bar {"),
        "impl header must be preserved; got:\n{content}"
    );
    assert!(
        content.contains("new()"),
        "new body must be applied; got:\n{content}"
    );
}

/// BUG-034 guard: top-level Rust function (no parent) — verify no regression.
/// find_parent_symbol returns None, guard doesn't fire.
#[tokio::test]
async fn bug034_guard_top_level_function_no_parent_no_regression() {
    let src = "\
/// Top-level function.
pub fn standalone() {
    old_impl();
}

pub fn other() {}
";
    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", src)], |root| {
        let file = root.join("src/lib.rs");
        let sym1 = sym_with_range("standalone", 1, 3, 0, file.clone());
        let sym2 = sym_with_range("other", 5, 5, 5, file.clone());
        MockLspClient::new().with_symbols(file, vec![sym1, sym2])
    })
    .await;

    EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "standalone",
                "action": "replace",
                "body": "/// Top-level function.\npub fn standalone() {\n    new_impl();\n}",
            }),
            &ctx,
        )
        .await
        .unwrap();

    let content = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        content.contains("new_impl()"),
        "new body must be applied; got:\n{content}"
    );
    assert!(
        !content.contains("old_impl()"),
        "old body must be gone; got:\n{content}"
    );
    assert!(
        content.contains("pub fn other"),
        "sibling must be preserved; got:\n{content}"
    );
}

// ── Shrink advisory on `replace` (bug 7dc6ea026d9881e6) ──────────────────────
//
// `replace` overwrites the symbol's whole range, so a caller who supplied a
// partial body deletes the remainder and gets `status: "ok"`. These two tests
// are a PAIR and neither is worth much alone: the first is monotone under
// "always warn", the second under "never warn". Mutate the production call in
// `do_replace` in either direction and exactly one of them must red.

/// Fixture for both shrink tests.
///
/// THREE properties here are load-bearing:
///
/// 1. `target` spans 10 lines and ~300 bytes. `SHRINK_GUARD_MIN_BYTES` is 200,
///    so trimming this below 200 bytes makes `check` return `None` for a reason
///    that has nothing to do with the ratio — and `shrink_warns` then passes
///    while asserting nothing.
/// 2. The file carries five lines BEFORE and five AFTER the symbol. That is what
///    makes a range-scoped check distinguishable from a whole-file one: the
///    assertion below pins `10 → 3 lines`, which a whole-file implementation
///    would render as `20 → 3`. Delete the padding and the test still passes
///    while no longer discriminating between the two.
/// 3. The padding is real code, not `//` comments. `editing_start_line` walks
///    back over a lead region of doc comments and attributes, which would pull
///    comment padding into the replaced range and move the numbers.
const SHRINK_FIXTURE: &str = "fn preamble_one() {}
fn preamble_two() {}
fn preamble_three() {}
fn preamble_four() {}
fn preamble_five() {}
fn target() {
    let first = compute_the_first_intermediate_value();
    let second = compute_the_second_intermediate_value();
    let third = combine_both_intermediates(first, second);
    let fourth = refine_the_combined_value(third);
    let fifth = validate_the_refined_value(fourth);
    let sixth = normalise_the_validated_value(fifth);
    let seventh = persist_the_normalised_value(sixth);
    seventh
}
fn trailing_one() {}
fn trailing_two() {}
fn trailing_three() {}
fn trailing_four() {}
fn trailing_five() {}
";

#[tokio::test]
async fn replace_refuses_shrink_before_writing_and_reports_the_symbol_range() {
    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", SHRINK_FIXTURE)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("target", 5, 14, file)])
    })
    .await;
    let before = std::fs::read(dir.path().join("src/lib.rs")).unwrap();
    for force in [None, Some(false)] {
        let mut input = json!({
            "path": "src/lib.rs", "symbol": "target", "action": "replace",
            "body": "fn target() {\n    let first = compute_the_first_intermediate_value();\n}"
        });
        if let Some(force) = force {
            input["force"] = json!(force);
        }
        let err = EditCode
            .call(input, &ctx)
            .await
            .expect_err("a partial symbol body must be refused before writing")
            .to_string();
        assert!(
            err.contains("shrink guard") && err.contains("target"),
            "{err}"
        );
        assert!(
            err.contains("10 → 3 lines"),
            "must measure the symbol, not its file: {err}"
        );
        assert!(
            err.contains("would reduce") && err.contains("force=true"),
            "{err}"
        );
        assert_eq!(
            std::fs::read(dir.path().join("src/lib.rs")).unwrap(),
            before
        );
    }
}

#[tokio::test]
async fn replace_force_allows_an_intentional_shrink_and_preserves_siblings() {
    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", SHRINK_FIXTURE)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("target", 5, 14, file)])
    })
    .await;
    let body = "fn target() {\n    42\n}";
    let result = EditCode
        .call(
            json!({
                "path": "src/lib.rs", "symbol": "target", "action": "replace",
                "body": body, "force": true
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(result["status"], "ok");
    let lines: Vec<_> = SHRINK_FIXTURE.lines().collect();
    let expected = format!(
        "{}\n{}\n{}\n",
        lines[..5].join("\n"),
        body,
        lines[15..].join("\n")
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap(),
        expected
    );
}

#[tokio::test]
async fn replace_force_never_bypasses_name_or_syntax_checks() {
    for (body, expected) in [
        (
            "fn target() {\n    let broken = ;\n    42\n}",
            "syntactically invalid",
        ),
        ("fn renamed() {\n    42\n}", "cannot rename"),
        (
            "    let result = 42;\n    result",
            "dropped the symbol definition",
        ),
    ] {
        let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", SHRINK_FIXTURE)], |root| {
            let file = root.join("src/lib.rs");
            MockLspClient::new().with_symbols(file.clone(), vec![sym("target", 5, 14, file)])
        })
        .await;
        let err = EditCode.call(json!({
            "path":"src/lib.rs","symbol":"target","action":"replace","body":body,"force":true
        }), &ctx).await.expect_err("force only bypasses the size guard").to_string();
        assert!(err.contains(expected), "wrong corruption refusal: {err}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap(),
            SHRINK_FIXTURE,
            "a forced corrupting replacement must restore the original bytes"
        );
    }
}
// ── replace: the target-gone guards on a method inside a Rust impl block ─────

/// A Rust `impl` block as rust-analyzer reports it: an `impl Agent` container with the method
/// as its child, named `impl Agent/old`. The tree-sitter AST that `do_replace` re-reads to
/// verify the edit names the same method `Agent/old` and emits no impl symbol, so the two
/// dialects of one method differ. Bug 6c65843c8018bffa.
const IMPL_METHOD_FIXTURE: &str =
    "struct Agent;\n\nimpl Agent {\n    fn old(&self) -> u32 {\n        1\n    }\n}\n\nfn keeper() {}\n";

fn impl_method_symbols(file: &std::path::Path) -> Vec<SymbolInfo> {
    let method = SymbolInfo {
        name: "old".to_string(),
        name_path: "impl Agent/old".to_string(),
        kind: SymbolKind::Method,
        file: file.to_path_buf(),
        start_line: 3,
        end_line: 5,
        start_col: 4,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let block = SymbolInfo {
        name: "impl Agent".to_string(),
        name_path: "impl Agent".to_string(),
        kind: SymbolKind::Object,
        file: file.to_path_buf(),
        start_line: 2,
        end_line: 6,
        start_col: 0,
        children: vec![method],
        range_start_line: None,
        detail: None,
    };
    vec![sym("Agent", 0, 0, file), block, sym("keeper", 8, 8, file)]
}

/// `replace` on `impl Agent/old` with `body`. Returns the project dir (so the caller can read
/// the file back) and the call's result.
async fn replace_impl_method(body: &str) -> (tempfile::TempDir, anyhow::Result<serde_json::Value>) {
    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", IMPL_METHOD_FIXTURE)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new().with_symbols(file.clone(), impl_method_symbols(&file))
    })
    .await;
    let result = EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "impl Agent/old",
                "action": "replace",
                "body": body,
            }),
            &ctx,
        )
        .await;
    (dir, result)
}

/// The rename refusal must fire for a method inside an impl block as it does for a free
/// function. Before the fix `do_replace` counted the target in the AST under the LSP's name
/// (`impl Agent/old`), found 0, and `corruption_verdict`'s `pre_count > 0` gate switched every
/// target-gone verdict off: the file was rewritten and the call answered `ok`.
///
/// Asserts the hint's second call too, because that call must address the renamed method in the
/// caller's own form (`impl Agent/fresh`), not in the AST's (`Agent/fresh`).
#[tokio::test]
async fn replace_of_an_impl_method_by_a_differently_named_declaration_is_refused() {
    let (dir, result) = replace_impl_method("fn fresh(&self) -> u32 {\n    5\n}").await;
    let err = result
        .expect_err("replace must refuse to rename a method inside an impl block")
        .to_string();
    assert!(err.contains("cannot rename"), "wrong refusal: {err}");
    assert!(
        err.contains(
            r#"edit_code(action="rename", symbol="impl Agent/old", path="src/lib.rs", new_name="fresh")"#
        ),
        "the hint's first call must be sendable as it stands; got: {err}"
    );
    assert!(
        err.contains(r#"symbol="impl Agent/fresh""#),
        "the hint's second call keeps the caller's name-path form; got: {err}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap(),
        IMPL_METHOD_FIXTURE,
        "a refused replace must restore the original bytes"
    );
}

/// The sibling verdict, same cause: a body of several declarations and none under the target's
/// name.
#[tokio::test]
async fn replace_of_an_impl_method_by_several_declarations_is_refused() {
    let (dir, result) =
        replace_impl_method("fn a(&self) -> u32 {\n    1\n}\n\nfn b(&self) -> u32 {\n    2\n}")
            .await;
    let err = result
        .expect_err("replace must refuse a body that never declares the target")
        .to_string();
    assert!(err.contains("declares 2 symbols"), "wrong refusal: {err}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap(),
        IMPL_METHOD_FIXTURE,
        "a refused replace must restore the original bytes"
    );
}

/// The allow control, and the one that matters: counting in the AST's dialect must not make
/// the guard refuse a legitimate edit. A body that keeps the method's name is replaced as
/// before. An unconditional refusal would pass the two tests above and fail this one.
#[tokio::test]
async fn replace_of_an_impl_method_that_keeps_its_name_still_succeeds() {
    let (dir, result) = replace_impl_method("fn old(&self) -> u32 {\n    7\n}").await;
    let value = result.expect("a same-name body is an ordinary replace");
    assert_eq!(value["status"], "ok");
    let content = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        content.contains("fn old(&self) -> u32 {\n        7\n    }") && !content.contains("fresh"),
        "the method body must be replaced in place; got:\n{content}"
    );
}

#[tokio::test]
async fn replace_stays_silent_when_the_new_body_is_proportionate() {
    // The allow control: an unconditional shrink refusal would block this
    // legitimate replacement as well as the incomplete body above.
    let (dir, ctx) = ctx_with_mock(&[("src/lib.rs", SHRINK_FIXTURE)], |root| {
        let file = root.join("src/lib.rs");
        MockLspClient::new().with_symbols(file.clone(), vec![sym("target", 5, 14, file)])
    })
    .await;

    let result = EditCode
        .call(
            json!({
                "path": "src/lib.rs",
                "symbol": "target",
                "action": "replace",
                // Nine lines against ten, and comparable bytes: a real edit, not a
                // truncation. Neither arm of the guard should trip.
                "body": "fn target() {\n    \
                         let first = compute_the_first_intermediate_value();\n    \
                         let second = compute_the_second_intermediate_value();\n    \
                         let third = combine_both_intermediates(first, second);\n    \
                         let fourth = refine_the_combined_value(third);\n    \
                         let fifth = validate_the_refined_value(fourth);\n    \
                         let sixth = normalise_the_validated_value(fifth);\n    \
                         sixth\n}"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let warning = result.get("warning").and_then(|w| w.as_str()).unwrap_or("");
    assert!(
        !warning.contains("shrink:"),
        "a proportionate replace must not warn — got: {warning}"
    );

    let on_disk = std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap();
    assert!(
        on_disk.contains("normalise_the_validated_value"),
        "sanity: the proportionate body must actually have been written"
    );
}
