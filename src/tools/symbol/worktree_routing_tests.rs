//! A file inside a linked worktree of the project must be served by a language server rooted at
//! that worktree. The server rooted at the project excludes `.worktrees` (`lsp::init_options`), so
//! it answers `null` for ever for such a file.
//!
//! Each test names a tool path that picks the root of the server on its own, and asserts the root
//! it asked for. A provider that ignores the root (`MockLspProvider`) cannot show this, so these
//! tests use `RootRecordingProvider`.
//!
//! docs/issues/archive/2026-11-18-documentsymbol-is-null-for-a-file-in-a-linked-worktree-because-the-main-rust-analyzer-excludes-dot-worktrees.md

use super::*;
use crate::agent::Agent;
use crate::lsp::mock::{MockLspClient, RootRecordingProvider};
use crate::symbol_model::{SymbolInfo, SymbolKind};
use crate::tools::{Tool, ToolContext};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const WT_REL: &str = ".worktrees/feat/src/in_wt.rs";
const MAIN_REL: &str = "src/in_main.rs";

struct Fixture {
    _dir: tempfile::TempDir,
    repo: PathBuf,
    wt: PathBuf,
    recorder: Arc<RootRecordingProvider>,
    ctx: ToolContext,
}

impl Fixture {
    /// The roots the tools asked for, consecutive repeats folded.
    fn asked_roots(&self) -> Vec<PathBuf> {
        let mut roots = self.recorder.roots();
        roots.dedup();
        roots
    }
}

fn function_f_in(file: &Path) -> SymbolInfo {
    SymbolInfo {
        name: "f".to_string(),
        name_path: "f".to_string(),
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

/// A repository whose `src/in_main.rs` and linked worktree `.worktrees/feat` (`src/in_wt.rs`) each
/// hold `pub fn f`, in the layout `git worktree add .worktrees/feat` leaves: the admin entry's
/// `gitdir` names the worktree. The language server is a recorder that answers for both files.
async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let repo = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(repo.join(".codescout")).unwrap();
    std::fs::create_dir_all(repo.join("src")).unwrap();
    let wt = repo.join(".worktrees").join("feat");
    std::fs::create_dir_all(wt.join("src")).unwrap();
    let main_file = repo.join(MAIN_REL);
    let wt_file = repo.join(WT_REL);
    for file in [&main_file, &wt_file] {
        std::fs::write(file, "pub fn f() -> i32 {\n    1\n}\n").unwrap();
    }
    let entry = repo.join(".git").join("worktrees").join("feat");
    std::fs::create_dir_all(&entry).unwrap();
    std::fs::write(entry.join("gitdir"), format!("{}/.git\n", wt.display())).unwrap();

    let client = MockLspClient::new()
        .with_symbols(&main_file, vec![function_f_in(&main_file)])
        .with_symbols(&wt_file, vec![function_f_in(&wt_file)]);
    let recorder = RootRecordingProvider::new(client);
    let ctx = ToolContext {
        agent: Agent::new(Some(repo.clone())).await.unwrap(),
        lsp: recorder.clone(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    Fixture {
        _dir: dir,
        repo,
        wt,
        recorder,
        ctx,
    }
}

/// The path of a `symbols(name=…, path=<file>)` call, the one the session `codescout-d0` hit.
#[tokio::test]
async fn a_name_search_in_a_file_of_a_linked_worktree_asks_for_the_worktree_root() {
    let fx = fixture().await;
    let _ = Symbols
        .call(json!({"name": "f", "path": WT_REL}), &fx.ctx)
        .await;
    assert_eq!(fx.asked_roots(), vec![fx.wt.clone()]);
}

#[tokio::test]
async fn a_name_search_in_a_file_of_the_project_asks_for_the_project_root() {
    let fx = fixture().await;
    let _ = Symbols
        .call(json!({"name": "f", "path": MAIN_REL}), &fx.ctx)
        .await;
    assert_eq!(fx.asked_roots(), vec![fx.repo.clone()]);
}

#[tokio::test]
async fn an_overview_of_a_file_of_a_linked_worktree_asks_for_the_worktree_root() {
    let fx = fixture().await;
    let _ = Symbols.call(json!({"path": WT_REL}), &fx.ctx).await;
    assert_eq!(fx.asked_roots(), vec![fx.wt.clone()]);
}

#[tokio::test]
async fn a_glob_that_names_a_linked_worktree_uses_its_files_and_language_server() {
    let fx = fixture().await;
    std::fs::write(fx.repo.join(".gitignore"), ".worktrees/\n").unwrap();
    let gitdir = fx.repo.join(".git/worktrees/feat");
    std::fs::write(
        fx.wt.join(".git"),
        format!("gitdir: {}\n", gitdir.display()),
    )
    .unwrap();
    std::fs::write(fx.wt.join(".gitignore"), "src/ignored.rs\n").unwrap();
    std::fs::write(fx.wt.join("src/ignored.rs"), "pub fn ignored() {}\n").unwrap();

    let pattern = ".worktrees/feat/src/*.rs";
    let overview = Symbols
        .call(json!({"path": pattern}), &fx.ctx)
        .await
        .unwrap();
    let files = overview["files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "{overview}");
    assert_eq!(files[0]["file"], WT_REL, "{overview}");
    assert_eq!(files[0]["symbols"][0]["name"], "f", "{overview}");
    assert_eq!(fx.asked_roots(), vec![fx.wt.clone()]);

    let requests_before_search = fx.recorder.roots().len();
    let matches = Symbols
        .call(json!({"path": pattern, "name": "f"}), &fx.ctx)
        .await
        .unwrap();
    assert_eq!(matches["total"], 1, "{matches}");
    assert_eq!(
        &fx.recorder.roots()[requests_before_search..],
        std::slice::from_ref(&fx.wt)
    );

    let err = Symbols
        .call(json!({"path": ".worktrees/feat/src/missing*.rs"}), &fx.ctx)
        .await
        .unwrap_err();
    assert!(
        err.to_string()
            .contains("searched the worktree `.worktrees/feat`"),
        "{err}"
    );
}

#[tokio::test]
async fn a_glob_with_a_wildcard_worktree_name_does_not_enter_hidden_worktrees() {
    let fx = fixture().await;
    let err = Symbols
        .call(json!({"path": ".worktrees/*/src/*.rs"}), &fx.ctx)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("no files matched"), "{err}");
    assert!(fx.asked_roots().is_empty());
    let overview = Symbols
        .call(json!({"path": "**/*.rs"}), &fx.ctx)
        .await
        .unwrap();
    let files = overview["files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "{overview}");
    assert_eq!(files[0]["file"], MAIN_REL, "{overview}");
    assert_eq!(fx.asked_roots(), vec![fx.repo.clone()]);
}

#[tokio::test]
async fn an_overview_of_a_file_of_the_project_asks_for_the_project_root() {
    let fx = fixture().await;
    let _ = Symbols.call(json!({"path": MAIN_REL}), &fx.ctx).await;
    assert_eq!(fx.asked_roots(), vec![fx.repo.clone()]);
}

#[tokio::test]
async fn resolving_a_range_for_a_symbol_of_a_linked_worktree_asks_for_the_worktree_root() {
    let fx = fixture().await;
    let file = fx.repo.join(WT_REL);
    let _ =
        super::symbols::resolve_range_via_document_symbols(&function_f_in(&file), &fx.ctx).await;
    assert_eq!(fx.asked_roots(), vec![fx.wt.clone()]);
}

#[tokio::test]
async fn resolving_a_range_for_a_symbol_of_the_project_asks_for_the_project_root() {
    let fx = fixture().await;
    let file = fx.repo.join(MAIN_REL);
    let _ =
        super::symbols::resolve_range_via_document_symbols(&function_f_in(&file), &fx.ctx).await;
    assert_eq!(fx.asked_roots(), vec![fx.repo.clone()]);
}
/// A directory overview picks the server per file, on its own loop in `list_overview`.
#[tokio::test]
async fn an_overview_of_a_directory_of_a_linked_worktree_asks_for_the_worktree_root() {
    let fx = fixture().await;
    let _ = Symbols
        .call(json!({"path": ".worktrees/feat/src"}), &fx.ctx)
        .await;
    assert_eq!(fx.asked_roots(), vec![fx.wt.clone()]);
}

#[tokio::test]
async fn an_overview_of_a_directory_of_the_project_asks_for_the_project_root() {
    let fx = fixture().await;
    let _ = Symbols.call(json!({"path": "src"}), &fx.ctx).await;
    assert_eq!(fx.asked_roots(), vec![fx.repo.clone()]);
}
