//! The text sweep that follows `edit_code` (`rename` and `remove`) must walk the tree that holds the
//! edited file. With the main project active and the file in a linked worktree, it walked the
//! project: it counted the main checkout's copy of the same relative path as a file that still
//! names the symbol (a false INCOMPLETE), and it never looked at the worktree's other files, which
//! `.worktrees` hides from the walk (a real miss, reported as `ok`).
//!
//! The paths a reply names stay relative to the PROJECT, so that one copied from a reply points at
//! the worktree's file and not at the main checkout's.
//!
//! docs/issues/archive/2026-11-18-rename-and-references-sweep-the-project-root-so-an-edit-in-a-linked-worktree-meets-the-main-checkouts-copy-of-the-file.md

use super::*;
use crate::agent::Agent;
use crate::lsp::mock::{MockLspClient, MockLspProvider};
use crate::symbol_model::{SymbolInfo, SymbolKind};
use crate::tools::{Tool, ToolContext};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;

const SRC: &str = "pub fn handle_request() -> i32 {\n    1\n}\n";
const MAIN_REL: &str = "src/lib.rs";
const WT_REL: &str = ".worktrees/feat/src/lib.rs";
const CALLER: &str = "fn caller() -> i32 {\n    handle_request()\n}\n";

fn handler_in(file: &Path) -> SymbolInfo {
    SymbolInfo {
        name: "handle_request".to_string(),
        name_path: "handle_request".to_string(),
        kind: SymbolKind::Function,
        file: file.to_path_buf(),
        start_line: 0,
        end_line: 2,
        start_col: 7,
        children: vec![],
        range_start_line: None,
        detail: None,
    }
}

/// What a language server answers to a rename of `handle_request` that reaches only `file`.
fn rename_edit(file: &Path) -> lsp_types::WorkspaceEdit {
    let uri: lsp_types::Uri = url::Url::from_file_path(file)
        .unwrap()
        .as_str()
        .parse()
        .unwrap();
    lsp_types::WorkspaceEdit {
        changes: Some(std::collections::HashMap::from([(
            uri,
            vec![lsp_types::TextEdit {
                range: lsp_types::Range {
                    start: lsp_types::Position {
                        line: 0,
                        character: 7,
                    },
                    end: lsp_types::Position {
                        line: 0,
                        character: 21,
                    },
                },
                new_text: "handle_job".to_string(),
            }],
        )])),
        ..Default::default()
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    ctx: ToolContext,
}

/// A repository whose `src/lib.rs` and linked worktree `.worktrees/feat` (`src/lib.rs`) both hold
/// `handle_request`, in the layout `git worktree add .worktrees/feat` leaves. `extra` is a second
/// file, written under `<root>/<rel>` for each `(root, rel)` given, with a caller of the name in it.
/// The language server knows the symbol in both `lib.rs` files and renames it in `edited_rel` only.
async fn fixture(edited_rel: &str, extra: &[&str]) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let repo = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(repo.join(".codescout")).unwrap();
    for rel in [MAIN_REL, WT_REL] {
        let file = repo.join(rel);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, SRC).unwrap();
    }
    for rel in extra {
        let file = repo.join(rel);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, CALLER).unwrap();
    }
    let wt = repo.join(".worktrees").join("feat");
    let entry = repo.join(".git").join("worktrees").join("feat");
    std::fs::create_dir_all(&entry).unwrap();
    std::fs::write(entry.join("gitdir"), format!("{}/.git\n", wt.display())).unwrap();

    let main_file = repo.join(MAIN_REL);
    let wt_file = repo.join(WT_REL);
    let client = MockLspClient::new()
        .with_symbols(&main_file, vec![handler_in(&main_file)])
        .with_symbols(&wt_file, vec![handler_in(&wt_file)])
        .with_rename_edit(rename_edit(&repo.join(edited_rel)));
    let ctx = ToolContext {
        agent: Agent::new(Some(repo.clone())).await.unwrap(),
        lsp: MockLspProvider::with_client(client),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: Arc::new(parking_lot::Mutex::new(Default::default())),
        // A write in a repository that has linked worktrees needs the tree named: the pin is the
        // consent the server asks for, and it resolves to the project root, as an activation does.
        workspace_override: Some(repo.clone()),
    };
    Fixture { _dir: dir, ctx }
}

async fn rename(fx: &Fixture, rel: &str) -> Value {
    EditCode
        .call(
            json!({
                "action": "rename", "symbol": "handle_request", "path": rel,
                "new_name": "handle_job",
            }),
            &fx.ctx,
        )
        .await
        .expect("the rename call should answer")
}

async fn remove(fx: &Fixture, rel: &str) -> Value {
    EditCode
        .call(
            json!({"action": "remove", "symbol": "handle_request", "path": rel}),
            &fx.ctx,
        )
        .await
        .expect("the remove call should answer")
}

fn uncovered(result: &Value) -> Vec<String> {
    result["uncovered_source_files"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// The main checkout's `src/lib.rs` names `handle_request` too, but the rename never touched it
/// and it is not this rename's file to reach: it is the same file in another tree.
#[tokio::test]
async fn a_rename_in_a_linked_worktree_is_not_incomplete_because_the_main_checkout_names_the_symbol(
) {
    let fx = fixture(WT_REL, &[]).await;
    let result = rename(&fx, WT_REL).await;
    assert_eq!(result["status"], "ok", "{result}");
    assert!(result.get("completeness_warning").is_none(), "{result}");
}

/// The worktree's own `src/other.rs` calls the symbol and the language server did not reach it:
/// that is the miss the sweep exists to report, and `.worktrees` hid it from the walk.
#[tokio::test]
async fn a_rename_in_a_linked_worktree_reports_a_source_file_of_that_worktree_that_names_the_symbol(
) {
    let fx = fixture(WT_REL, &[".worktrees/feat/src/other.rs"]).await;
    let result = rename(&fx, WT_REL).await;
    assert_eq!(result["status"], "incomplete", "{result}");
    assert_eq!(
        uncovered(&result),
        vec![".worktrees/feat/src/other.rs".to_string()],
        "the path must be relative to the project, so it names the worktree's file: {result}"
    );
}

/// Guard: a rename in the project still reports a file of the project that names the symbol.
#[tokio::test]
async fn a_rename_in_the_project_reports_a_source_file_of_the_project_that_names_the_symbol() {
    let fx = fixture(MAIN_REL, &["src/other.rs"]).await;
    let result = rename(&fx, MAIN_REL).await;
    assert_eq!(result["status"], "incomplete", "{result}");
    assert_eq!(
        uncovered(&result),
        vec!["src/other.rs".to_string()],
        "{result}"
    );
}

/// `remove` sweeps for the name it deleted. The main checkout's copy still names it, and that is
/// not a reference left behind by this removal.
#[tokio::test]
async fn a_remove_in_a_linked_worktree_does_not_warn_about_the_main_checkouts_copy() {
    let fx = fixture(WT_REL, &[]).await;
    let result = remove(&fx, WT_REL).await;
    assert!(result.get("completeness_warning").is_none(), "{result}");
    assert!(result.get("remaining_references").is_none(), "{result}");
}

/// A remove in a linked worktree still reports a leftover caller in that worktree.
#[tokio::test]
async fn a_remove_in_a_linked_worktree_reports_a_caller_left_in_that_worktree() {
    let fx = fixture(WT_REL, &[".worktrees/feat/src/other.rs"]).await;
    let result = remove(&fx, WT_REL).await;
    let refs = result["remaining_references"].to_string();
    assert!(
        refs.contains(".worktrees/feat/src/other.rs"),
        "the leftover caller must be named by its project-relative path: {result}"
    );
}

/// Run `f` inside a cause-sink scope and return the cause the call recorded.
async fn recorded_cause<F: std::future::Future<Output = Value>>(
    f: F,
) -> Option<crate::usage::completeness_cause::Cause> {
    use crate::usage::completeness_cause::CAUSE_SINK;
    CAUSE_SINK
        .scope(std::cell::RefCell::new(None), async {
            let _ = f.await;
            CAUSE_SINK.with(|s| *s.borrow())
        })
        .await
}

/// `usage.db` could not tell the `edit_code` answers that warn of an incomplete edit from the
/// rest. A rename that reached only the declaration file records `rename_declaration_only`; a
/// removal that left a source file naming the symbol records `removed_still_named`; a clean edit
/// records no cause.
#[tokio::test]
async fn an_edit_that_warns_of_an_incomplete_result_records_its_cause() {
    use crate::usage::completeness_cause::Cause;

    let fx = fixture(MAIN_REL, &["src/other.rs"]).await;
    assert_eq!(
        recorded_cause(rename(&fx, MAIN_REL)).await,
        Some(Cause::RenameDeclarationOnly),
        "a rename that left src/other.rs naming the old identifier"
    );

    let fx = fixture(WT_REL, &[".worktrees/feat/src/other.rs"]).await;
    assert_eq!(
        recorded_cause(remove(&fx, WT_REL)).await,
        Some(Cause::RemovedStillNamed),
        "a removal that left a caller in the worktree"
    );

    // Guards: nothing left behind, nothing recorded.
    let fx = fixture(WT_REL, &[]).await;
    assert_eq!(
        recorded_cause(rename(&fx, WT_REL)).await,
        None,
        "a rename with no other file naming the symbol"
    );
    let fx = fixture(WT_REL, &[]).await;
    assert_eq!(
        recorded_cause(remove(&fx, WT_REL)).await,
        None,
        "a removal with no file naming the symbol"
    );
}
