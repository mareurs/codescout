//! `SemanticSearch` driven end to end with an injected client: the real `prepare` and
//! `execute`, a real sqlite-vec store and a fixed-vector embedder. Only the
//! `RetrievalClient::from_env` call in `call` is replaced, so no process env is read.
//!
//! The fixture is a real linked git worktree of a real repository: the no-delta-index
//! fallback asks git for the paths that changed since main's indexed commit.

use super::semantic_search::{execute, prepare};
use crate::agent::Agent;
use crate::lsp::LspManager;
use crate::retrieval::code_store::CodeVectorStore;
use crate::retrieval::embedder::{BatchEmbedder, CodeEmbedder, EmbedOutput, SparseVector};
use crate::retrieval::payload::CodePayload;
use crate::retrieval::search::dim_guard_tests::client_with_store_and_embedder;
use crate::retrieval::sqlite_code_store::SqliteVecCodeStore;
use crate::tools::ToolContext;
use async_trait::async_trait;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PROJECT: &str = "proj";
const CHANGED: &str = "src/changed.rs";
const LIVE: &str = "src/live.rs";
const ARCHIVED: &str = "docs/archive/old.md";
/// More archived chunks than the largest search window of a `limit=1` query
/// (`overfetch` 2, doubled over `ARCHIVED_REFETCH_ROUNDS` rounds: 16).
const FLOOD: usize = 20;

struct ConstEmbedder;

#[async_trait]
impl BatchEmbedder for ConstEmbedder {
    async fn embed_batch_dyn(&self, _texts: &[String]) -> anyhow::Result<Vec<EmbedOutput>> {
        unreachable!("ConstEmbedder answers embed_one only")
    }
}

#[async_trait]
impl CodeEmbedder for ConstEmbedder {
    async fn embed_one(&self, _text: &str) -> anyhow::Result<EmbedOutput> {
        Ok(EmbedOutput {
            dense: vec![1.0, 0.0, 0.0],
            sparse: SparseVector {
                indices: Vec::new(),
                values: Vec::new(),
            },
        })
    }
    async fn embed_dense_one(&self, _text: &str) -> anyhow::Result<Vec<f32>> {
        unreachable!("ConstEmbedder answers embed_one only")
    }
    async fn embed_document_one(&self, _text: &str) -> anyhow::Result<Vec<f32>> {
        unreachable!("ConstEmbedder answers embed_one only")
    }
    fn known_dim(&self) -> Option<usize> {
        None
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    main: PathBuf,
    wt: PathBuf,
    store_dir: PathBuf,
}

fn commit_all(repo: &git2::Repository) {
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = git2::Signature::now("t", "t@example.invalid").unwrap();
    repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
        .unwrap();
}

/// Main checkout `<tmp>/proj` with one commit and an index sidecar naming it, plus a
/// linked worktree `<tmp>/wt` that has edited `CHANGED` and has no delta index.
fn linked_worktree_with_main_index() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join(PROJECT);
    let repo = git2::Repository::init(&main).unwrap();
    for (file, body) in [
        (
            ".codescout/project.toml",
            format!("[project]\nname = \"{PROJECT}\"\nlanguages = [\"rust\", \"markdown\"]\n"),
        ),
        (LIVE, "fn live() {}\n".to_string()),
        (CHANGED, "fn before() {}\n".to_string()),
        (ARCHIVED, "# old\n".to_string()),
    ] {
        let path = main.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    commit_all(&repo);
    crate::retrieval::index_state::write_index_state(&main).unwrap();

    let wt = dir.path().join("wt");
    repo.worktree("wtname", &wt, None).unwrap();
    std::fs::write(wt.join(CHANGED), "fn after() {}\n").unwrap();

    let store_dir = dir.path().join("store");
    Fixture {
        _dir: dir,
        main,
        wt,
        store_dir,
    }
}

async fn seed_with(store: &SqliteVecCodeStore, file: &str, language: &str, dense: Vec<f32>) {
    seed_project(store, PROJECT, file, language, dense).await;
}

async fn seed_project(
    store: &SqliteVecCodeStore,
    project_id: &str,
    file: &str,
    language: &str,
    dense: Vec<f32>,
) {
    let payload = CodePayload {
        project_id: project_id.into(),
        file_path: file.into(),
        language: language.into(),
        start_line: 1,
        end_line: 2,
        ast_header: String::new(),
        content: format!("content of {file}"),
        content_hash: "h1".into(),
        last_indexed_commit: String::new(),
        chunk_id: format!("{project_id}:{file}:h1"),
    };
    let embedding = EmbedOutput {
        dense,
        sparse: SparseVector {
            indices: vec![],
            values: vec![],
        },
    };
    store
        .upsert_chunks("code_chunks", &[(payload, embedding)])
        .await
        .unwrap();
}

async fn seed(store: &SqliteVecCodeStore, file: &str, language: &str) {
    seed_with(store, file, language, vec![1.0, 0.0, 0.0]).await;
}

async fn ctx_for(root: &Path) -> ToolContext {
    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    ToolContext {
        agent,
        lsp: LspManager::new_arc(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    }
}

/// What main's index holds.
#[derive(Clone, Copy)]
enum Index {
    /// One live chunk, the changed file and one archived chunk, all at the query vector.
    Normal,
    /// No chunk at all.
    Empty,
    /// `FLOOD` archived chunks at the query vector and one live chunk away from it:
    /// every window of a `limit=1` query holds archived chunks only.
    Flood,
    /// Higher-ranked live chunks before one archived match.
    LiveBeforeArchive(usize),
}

/// Run the real tool body from `root` with main's chunks in the store.
async fn run(fx: &Fixture, root: &Path, extra: Value, index: Index) -> Value {
    let store = Arc::new(SqliteVecCodeStore::at(fx.store_dir.clone()));
    match index {
        Index::Normal => {
            seed(&store, LIVE, "rust").await;
            seed(&store, CHANGED, "rust").await;
            seed(&store, ARCHIVED, "markdown").await;
        }
        Index::Empty => {}
        Index::Flood => {
            for i in 0..FLOOD {
                seed(&store, &format!("docs/archive/a{i}.md"), "markdown").await;
            }
            seed_with(&store, LIVE, "rust", vec![0.0, 1.0, 0.0]).await;
        }
        Index::LiveBeforeArchive(count) => {
            for i in 0..count {
                seed(&store, &format!("src/live{i}.rs"), "rust").await;
            }
            seed_with(&store, ARCHIVED, "markdown", vec![0.0, 1.0, 0.0]).await;
        }
    }
    let client = client_with_store_and_embedder(store, Arc::new(ConstEmbedder), Some(3));
    let ctx = ctx_for(root).await;
    let mut input = json!({ "query": "anything" });
    for (k, v) in extra.as_object().unwrap() {
        input[k] = v.clone();
    }
    let prepared = prepare(&input, &ctx).await.unwrap();
    execute(&input, &ctx, &client, prepared).await.unwrap()
}

/// `run` from the worktree.
async fn search_with(fx: &Fixture, extra: Value, index: Index) -> Value {
    run(fx, &fx.wt, extra, index).await
}

async fn search(fx: &Fixture, extra: Value) -> Value {
    search_with(fx, extra, Index::Normal).await
}

fn files(out: &Value) -> Vec<String> {
    out["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["file_path"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn path_filter_ranks_within_the_directory_before_paging() {
    let fx = linked_worktree_with_main_index();
    let store = SqliteVecCodeStore::at(fx.store_dir.clone());
    for i in 0..8 {
        seed(&store, &format!("buddy-old/outside{i}.rs"), "rust").await;
    }
    let inside = "buddy/scripts/inside.rs";
    let second = "buddy/scripts/second.rs";
    seed_with(&store, inside, "rust", vec![0.0, 1.0, 0.0]).await;
    seed_with(&store, second, "rust", vec![-1.0, 0.0, 0.0]).await;

    let page = run(
        &fx,
        &fx.main,
        json!({ "path": "./buddy/", "limit": 1 }),
        Index::Normal,
    )
    .await;
    assert_eq!(files(&page), [inside], "{page}");
    let page_two = run(
        &fx,
        &fx.main,
        json!({ "path": "buddy", "limit": 1, "offset": 1 }),
        Index::Normal,
    )
    .await;
    assert_eq!(files(&page_two), [second], "{page_two}");

    let exact = run(&fx, &fx.main, json!({ "path": second }), Index::Normal).await;
    assert_eq!(files(&exact), [second], "{exact}");
}

#[tokio::test]
async fn path_filter_names_the_scope_on_an_empty_first_page() {
    let fx = linked_worktree_with_main_index();
    std::fs::create_dir(fx.main.join("unindexed")).unwrap();

    let page = run(
        &fx,
        &fx.main,
        json!({ "path": "unindexed/" }),
        Index::Normal,
    )
    .await;
    assert!(files(&page).is_empty(), "{page}");
    assert!(
        page["hint"].as_str().unwrap_or("").contains("unindexed"),
        "{page}"
    );
}

#[tokio::test]
async fn path_filter_composes_with_worktree_and_doc_filters() {
    let fx = linked_worktree_with_main_index();
    let store = SqliteVecCodeStore::at(fx.store_dir.clone());
    seed(&store, "src/readme.md", "markdown").await;
    let docs = search(&fx, json!({ "path": "docs/", "archived": "only" })).await;
    assert_eq!(files(&docs), [ARCHIVED], "{docs}");
    let code = search(&fx, json!({ "path": "src/", "include_docs": false })).await;
    assert_eq!(files(&code), [LIVE], "{code}");
    let modified = search(&fx, json!({ "path": CHANGED })).await;
    assert!(files(&modified).is_empty(), "{modified}");
}

#[tokio::test]
async fn path_filter_rejects_non_relative_paths() {
    let fx = linked_worktree_with_main_index();
    let ctx = ctx_for(&fx.main).await;

    for path in ["../buddy", "/home/buddy", "C:\\buddy"] {
        let result = prepare(&json!({ "query": "cleanup", "path": path }), &ctx).await;
        assert!(result.is_err(), "accepted {path:?}");
    }
}

#[tokio::test]
async fn includes_live_trackers_by_default_and_can_search_only_code() {
    let fx = linked_worktree_with_main_index();
    let store = SqliteVecCodeStore::at(fx.store_dir.clone());
    let tracker = "docs/trackers/live.md";
    seed(&store, tracker, "markdown").await;

    let default = run(&fx, &fx.main, json!({}), Index::Normal).await;
    assert!(files(&default).contains(&tracker.to_string()), "{default}");
    assert!(files(&default).contains(&LIVE.to_string()), "{default}");

    let code = run(
        &fx,
        &fx.main,
        json!({ "include_docs": false }),
        Index::Normal,
    )
    .await;
    assert!(files(&code).contains(&LIVE.to_string()), "{code}");
    assert!(!files(&code).contains(&tracker.to_string()), "{code}");
}

#[tokio::test]
async fn worktree_without_a_delta_index_hides_archived_and_changed_chunks() {
    let fx = linked_worktree_with_main_index();
    let out = search(&fx, json!({})).await;

    assert!(
        out["approximate_note"].as_str().is_some(),
        "the no-delta fallback must have run, or nothing below is evidence: {out}"
    );
    assert_eq!(files(&out), vec![LIVE.to_string()], "{out}");
    assert!(out["hidden_archived"].as_u64().unwrap() >= 1, "{out}");
    assert_eq!(
        out["include_archived_hint"],
        "pass archived=\"include\" to include them"
    );
}

#[tokio::test]
async fn include_archived_true_reaches_the_search_through_the_tool() {
    let fx = linked_worktree_with_main_index();
    let out = search(&fx, json!({ "include_archived": true })).await;

    assert!(out["approximate_note"].as_str().is_some(), "{out}");
    let got = files(&out);
    assert!(got.contains(&ARCHIVED.to_string()), "{out}");
    assert!(!got.contains(&CHANGED.to_string()), "{out}");
    assert!(out.get("hidden_archived").is_none(), "{out}");
    assert_eq!(out["archived"], "include", "{out}");
}

#[tokio::test]
async fn archive_filter_selects_live_or_archived_documents() {
    let fx = linked_worktree_with_main_index();
    for (archived, mode, expected) in [
        ("only", "code", vec![ARCHIVED]),
        ("include", "full", vec![ARCHIVED, LIVE]),
        ("exclude", "full", vec![LIVE]),
    ] {
        let out = search(
            &fx,
            json!({ "archived": archived, "mode": mode, "include_archived": true }),
        )
        .await;
        let mut got = files(&out);
        got.sort();
        let mut expected = expected.into_iter().map(str::to_string).collect::<Vec<_>>();
        expected.sort();
        assert_eq!(got, expected, "{out}");
        assert_eq!(out["archived"], archived, "{out}");
    }
}

#[tokio::test]
async fn archive_only_refetches_past_higher_ranked_live_hits() {
    let fx = linked_worktree_with_main_index();
    let out = run(
        &fx,
        &fx.main,
        json!({ "archived": "only", "mode": "code", "limit": 2 }),
        Index::LiveBeforeArchive(5),
    )
    .await;
    assert_eq!(files(&out), vec![ARCHIVED.to_string()], "{out}");
    assert_eq!(out["truncated"], false, "{out}");
}

#[tokio::test]
async fn archive_only_reports_truncation_when_live_hits_fill_every_window() {
    let fx = linked_worktree_with_main_index();
    let out = run(
        &fx,
        &fx.main,
        json!({ "archived": "only", "limit": 1 }),
        Index::LiveBeforeArchive(FLOOD),
    )
    .await;
    assert!(files(&out).is_empty(), "{out}");
    assert_eq!(out["archived"], "only", "{out}");
    assert_eq!(out["truncated"], true, "{out}");
    assert!(out.get("hidden_archived").is_none(), "{out}");
    assert!(
        out["truncated_hint"]
            .as_str()
            .unwrap()
            .contains("Live chunks filled"),
        "{out}"
    );
}

#[tokio::test]
async fn a_worktree_whose_main_index_is_empty_is_told_to_build_main() {
    let fx = linked_worktree_with_main_index();
    let out = search_with(&fx, json!({}), Index::Empty).await;

    assert!(files(&out).is_empty(), "{out}");
    let hint = out["hint"].as_str().unwrap();
    assert!(hint.contains("in the main checkout"), "{hint}");
    assert!(!hint.contains("cannot be listed"), "{hint}");
}

/// A short page the refetch rounds left behind must read as truncated at every response
/// site of the tool, not only in `search_in`.
fn assert_short_page_is_truncated(out: &Value) {
    assert!(
        files(out).is_empty(),
        "the live chunk is out of reach: {out}"
    );
    assert!(out["hidden_archived"].as_u64().unwrap() >= 1, "{out}");
    assert_eq!(out["truncated"], true, "{out}");
    assert!(
        out["truncated_hint"].as_str().unwrap().contains("archived"),
        "{out}"
    );
}

#[tokio::test]
async fn a_short_page_is_truncated_in_a_worktree_without_a_delta_index() {
    let fx = linked_worktree_with_main_index();
    let out = search_with(&fx, json!({ "limit": 1 }), Index::Flood).await;
    assert!(out["approximate_note"].as_str().is_some(), "{out}");
    assert_short_page_is_truncated(&out);
}

#[tokio::test]
async fn a_short_page_is_truncated_in_a_plain_checkout() {
    let fx = linked_worktree_with_main_index();
    let out = run(&fx, &fx.main, json!({ "limit": 1 }), Index::Flood).await;
    assert!(out.get("approximate_note").is_none(), "{out}");
    assert_short_page_is_truncated(&out);
}

#[tokio::test]
async fn a_short_page_is_truncated_in_a_worktree_with_a_delta_index() {
    let fx = linked_worktree_with_main_index();
    // A recorded dirty set is what makes the worktree's delta index "healthy": the
    // search then takes the main-plus-delta overlay branch.
    crate::retrieval::index_state::write_index_state_with_dirty(
        &fx.wt,
        &[CHANGED.to_string()],
        crate::retrieval::index_state::ModelStamp::Preserve,
        &[],
    )
    .unwrap();
    let out = search_with(&fx, json!({ "limit": 1 }), Index::Flood).await;
    assert!(out.get("approximate_note").is_none(), "{out}");
    assert_short_page_is_truncated(&out);
}

/// A workspace `proj` with the members `worker` and `worker-old`, whose root index holds one chunk
/// of each member and one of its own. `worker_store` seeds an index of `worker` itself.
async fn search_a_workspace(extra: Value, worker_store: bool) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join(PROJECT);
    for (file, body) in [
        (
            ".codescout/project.toml",
            format!("[project]\nname = \"{PROJECT}\"\nlanguages = [\"python\"]\n"),
        ),
        ("main.py", "def top(): pass\n".into()),
        (
            "worker/pyproject.toml",
            "[project]\nname = \"worker\"\n".into(),
        ),
        ("worker/jobs/app.py", "def run(): pass\n".into()),
        ("worker/util.py", "def util(): pass\n".into()),
        (
            "worker-old/pyproject.toml",
            "[project]\nname = \"worker-old\"\n".into(),
        ),
        ("worker-old/app.py", "def old(): pass\n".into()),
    ] {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }
    let store = Arc::new(SqliteVecCodeStore::at(dir.path().join("store")));
    for file in [
        "main.py",
        "worker/jobs/app.py",
        "worker/util.py",
        "worker-old/app.py",
    ] {
        seed(&store, file, "python").await;
    }
    if worker_store {
        seed_project(&store, "worker", "own.py", "python", vec![1.0, 0.0, 0.0]).await;
    }
    let client = client_with_store_and_embedder(store, Arc::new(ConstEmbedder), Some(3));
    let ctx = ctx_for(&root).await;
    let mut input = json!({ "query": "anything" });
    for (k, v) in extra.as_object().unwrap() {
        input[k] = v.clone();
    }
    if input["project_id"] == "<the root project>" {
        let projects = ctx.agent.discovered_projects_at(None).await;
        let top = projects
            .iter()
            .find(|p| p.relative_root == Path::new("."))
            .unwrap_or_else(|| panic!("the fixture lists its root: {projects:?}"));
        assert_ne!(top.id, PROJECT, "the root is listed by another name");
        input["project_id"] = json!(top.id);
    }
    let prepared = prepare(&input, &ctx).await.unwrap();
    execute(&input, &ctx, &client, prepared).await.unwrap()
}

fn sorted_files(out: &Value) -> Vec<String> {
    let mut files = files(out);
    files.sort();
    files
}

/// `codescout index` at the workspace root indexes the files of every member under the root's
/// key. A search by the member's id reads them there, under the member's directory only.
#[tokio::test]
async fn a_member_with_no_index_of_its_own_is_searched_in_the_index_of_the_root() {
    let out = search_a_workspace(json!({ "project_id": "worker" }), false).await;
    assert_eq!(
        sorted_files(&out),
        vec!["worker/jobs/app.py", "worker/util.py"],
        "{out}"
    );
    let note = out["scope_note"]
        .as_str()
        .unwrap_or_else(|| panic!("{out}"));
    assert!(note.contains("`worker`"), "{note}");
    assert!(note.contains(&format!("`{PROJECT}`")), "{note}");
    assert!(out.get("hint").is_none(), "{out}");

    // The caller's `path` stays relative to the member.
    let out = search_a_workspace(json!({ "project_id": "worker", "path": "jobs" }), false).await;
    assert_eq!(files(&out), vec!["worker/jobs/app.py"], "{out}");
}

#[tokio::test]
async fn a_member_with_an_index_of_its_own_is_searched_there() {
    let out = search_a_workspace(json!({ "project_id": "worker" }), true).await;
    assert_eq!(files(&out), vec!["worker/own.py"], "{out}");
    assert!(out.get("scope_note").is_none(), "{out}");
}

/// A root with no manifest is listed as `root`, and its index is stored under the project name.
#[tokio::test]
async fn the_listed_id_of_the_root_project_searches_the_index_of_the_root() {
    let out = search_a_workspace(json!({ "project_id": "<the root project>" }), false).await;
    assert_eq!(
        sorted_files(&out),
        vec![
            "main.py",
            "worker-old/app.py",
            "worker/jobs/app.py",
            "worker/util.py"
        ],
        "{out}"
    );
}

#[tokio::test]
async fn an_id_that_names_no_member_still_finds_nothing_and_says_who_holds_chunks() {
    let out = search_a_workspace(json!({ "project_id": "nobody" }), false).await;
    assert!(files(&out).is_empty(), "{out}");
    let hint = out["hint"].as_str().unwrap_or_else(|| panic!("{out}"));
    assert!(
        hint.contains("`nobody`") && hint.contains(&format!("`{PROJECT}`")),
        "{hint}"
    );
    assert!(out.get("scope_note").is_none(), "{out}");
}
