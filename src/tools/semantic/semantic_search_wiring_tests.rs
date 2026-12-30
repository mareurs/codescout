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
/// (an `overfetch` of `SPREAD_BLOCK`, doubled over the three `ARCHIVED_REFETCH_ROUNDS`).
const FLOOD: usize = 8 * crate::retrieval::search::SPREAD_BLOCK + 10;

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
    /// `FLOOD` archived chunks at the query vector and one live document away from it:
    /// every window of a `limit=1` query for documents holds archived chunks only.
    Flood,
    /// Higher-ranked live documents before one archived match.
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
            seed_with(&store, "docs/live.md", "markdown", vec![0.0, 1.0, 0.0]).await;
        }
        Index::LiveBeforeArchive(count) => {
            for i in 0..count {
                seed(&store, &format!("docs/live{i}.md"), "markdown").await;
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
        // More than the first window holds, so only a refetch reaches the archived document.
        Index::LiveBeforeArchive(crate::retrieval::search::SPREAD_BLOCK + 5),
    )
    .await;
    assert_eq!(files(&out), vec![ARCHIVED.to_string()], "{out}");
    assert_eq!(out["truncated"], false, "{out}");
}

#[tokio::test]
async fn archive_only_is_not_starved_by_code() {
    let fx = linked_worktree_with_main_index();
    let store = SqliteVecCodeStore::at(fx.store_dir.clone());
    for i in 0..FLOOD {
        seed(&store, &format!("src/live{i}.rs"), "rust").await;
    }
    seed_with(&store, ARCHIVED, "markdown", vec![0.0, 1.0, 0.0]).await;
    let out = main_search(&fx, json!({ "archived": "only", "limit": 1 })).await;
    assert_eq!(files(&out), vec![ARCHIVED.to_string()], "{out}");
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

/// A sidecar that names changed files and a delta with no chunks: the state of a checkout whose
/// index key changed. Main leaves those files out, so the answer must say that they are missing.
#[tokio::test]
async fn a_delta_with_no_chunks_is_named_when_a_changed_file_is_there() {
    let fx = linked_worktree_with_main_index();
    std::fs::write(fx.wt.join("src/emptied.rs"), "").unwrap();
    let (_, delta) = crate::retrieval::sync::worktree_ids(&fx.main, &fx.wt);
    let with_dirty = |paths: &[&str]| {
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        crate::retrieval::index_state::write_index_state_with_dirty(
            &fx.wt,
            &paths,
            crate::retrieval::index_state::ModelStamp::Preserve,
            &[],
        )
        .unwrap();
    };

    with_dirty(&["src/deleted.rs", CHANGED]);
    let out = search(&fx, json!({})).await;
    assert_eq!(files(&out), vec![LIVE], "{out}");
    let warning = out["worktree_state_warning"].as_str().unwrap_or_default();
    assert!(warning.contains(&format!("`{delta}`")), "{out}");
    assert!(warning.contains("codescout index"), "{out}");

    // Files that are deleted or empty here give no chunks, so an empty delta is complete.
    with_dirty(&["src/deleted.rs", "src/emptied.rs"]);
    let out = search(&fx, json!({})).await;
    assert!(out.get("worktree_state_warning").is_none(), "{out}");

    with_dirty(&["src/deleted.rs", CHANGED]);
    let store = SqliteVecCodeStore::at(fx.store_dir.clone());
    seed_project(&store, &delta, CHANGED, "rust", vec![1.0, 0.0, 0.0]).await;
    let out = search(&fx, json!({})).await;
    assert!(files(&out).contains(&CHANGED.to_string()), "{out}");
    assert!(out.get("worktree_state_warning").is_none(), "{out}");
}

/// Documents that all rank above every code file: `d0` is at the query vector, each later chunk is
/// farther away, and the first code file comes after the last document.
async fn seed_documents_above_code(fx: &Fixture, project_id: &str, documents: usize, code: usize) {
    let store = SqliteVecCodeStore::at(fx.store_dir.clone());
    let step = |i: usize| vec![1.0, 0.01 * i as f32, 0.0];
    for i in 0..documents {
        let file = format!("docs/d{i:02}.md");
        seed_project(&store, project_id, &file, "markdown", step(i)).await;
    }
    for i in 0..code {
        let file = format!("src/c{i:02}.rs");
        seed_project(&store, project_id, &file, "rust", step(documents + i)).await;
    }
}

fn numbered(prefix: &str, suffix: &str, n: usize) -> Vec<String> {
    (0..n).map(|i| format!("{prefix}{i:02}{suffix}")).collect()
}

async fn main_search(fx: &Fixture, extra: Value) -> Value {
    run(fx, &fx.main, extra, Index::Empty).await
}

#[tokio::test]
async fn documents_that_rank_higher_do_not_push_code_off_the_page() {
    let fx = linked_worktree_with_main_index();
    seed_documents_above_code(&fx, PROJECT, 12, 12).await;

    let out = main_search(&fx, json!({})).await;
    let want = [numbered("src/c", ".rs", 5), numbered("docs/d", ".md", 5)].concat();
    assert_eq!(files(&out), want, "{out}");
    assert_eq!(out["total"], 10, "`limit` stays the total: {out}");

    // An odd limit gives the spare place to code, so a page of one is a code page.
    let odd = main_search(&fx, json!({ "limit": 3 })).await;
    assert_eq!(
        files(&odd),
        ["src/c00.rs", "src/c01.rs", "docs/d00.md"],
        "{odd}"
    );
}

#[tokio::test]
async fn a_group_with_too_few_hits_leaves_its_places_to_the_other() {
    let few_code = linked_worktree_with_main_index();
    seed_documents_above_code(&few_code, PROJECT, 12, 2).await;
    let out = main_search(&few_code, json!({})).await;
    let want = [numbered("src/c", ".rs", 2), numbered("docs/d", ".md", 8)].concat();
    assert_eq!(files(&out), want, "{out}");

    let few_documents = linked_worktree_with_main_index();
    seed_documents_above_code(&few_documents, PROJECT, 2, 12).await;
    let out = main_search(&few_documents, json!({})).await;
    let want = [numbered("src/c", ".rs", 8), numbered("docs/d", ".md", 2)].concat();
    assert_eq!(files(&out), want, "{out}");
}

#[tokio::test]
async fn pages_of_two_groups_repeat_no_hit_and_lose_none() {
    let fx = linked_worktree_with_main_index();
    seed_documents_above_code(&fx, PROJECT, 11, 4).await;
    let mut all = Vec::new();
    // Page sizes differ on purpose: a caller may change `limit` between two pages.
    for limit in [3, 1, 4, 2, 5, 3] {
        let page = main_search(&fx, json!({ "limit": limit, "offset": all.len() })).await;
        let page = files(&page);
        assert!(
            page.is_sorted_by_key(|f| f.ends_with(".md")),
            "code comes first on every page: {page:?}"
        );
        all.extend(page);
    }
    all.sort();
    let want = [numbered("docs/d", ".md", 11), numbered("src/c", ".rs", 4)].concat();
    assert_eq!(all, want);
}

fn more_files(out: &Value) -> Vec<&str> {
    let list = out["more_files"].as_array();
    list.into_iter()
        .flatten()
        .map(|f| f.as_str().unwrap())
        .collect()
}

/// After the page, the answer names the files of the next places, without their text.
#[tokio::test]
async fn the_answer_names_the_files_that_rank_after_the_page() {
    let fx = linked_worktree_with_main_index();
    seed_documents_above_code(&fx, PROJECT, 12, 12).await;
    let out = main_search(&fx, json!({})).await;
    let next =
        |prefix: &str, suffix: &str| -> Vec<String> { numbered(prefix, suffix, 10)[5..].to_vec() };
    let want = [next("src/c", ".rs:1-2"), next("docs/d", ".md:1-2")].concat();
    assert_eq!(more_files(&out), want, "{out}");
    assert_eq!(out["total"], 10, "the list is not part of the page: {out}");

    // A list after the second page starts where that page ends.
    let out = main_search(&fx, json!({ "limit": 2, "offset": 2 })).await;
    assert_eq!(files(&out), ["src/c01.rs", "docs/d01.md"], "{out}");
    assert_eq!(more_files(&out)[0], "src/c02.rs:1-2", "{out}");

    // Nothing is left after the page: no empty list.
    let out = main_search(&fx, json!({ "limit": 30 })).await;
    assert_eq!(files(&out).len(), 24, "{out}");
    assert!(out.get("more_files").is_none(), "{out}");
}

/// The tool asks for the spread order, and pages cut from it neither repeat a file nor lose one.
#[tokio::test]
async fn tests_come_after_the_code_on_every_page() {
    let fx = linked_worktree_with_main_index();
    let store = SqliteVecCodeStore::at(fx.store_dir.clone());
    for i in 0..12 {
        // Each test ranks right above the file it tests.
        for (k, file) in [format!("tests/t{i:02}.rs"), format!("src/c{i:02}.rs")]
            .iter()
            .enumerate()
        {
            let dense = vec![1.0, 0.01 * (2 * i + k) as f32, 0.0];
            seed_project(&store, PROJECT, file, "rust", dense).await;
        }
    }
    let first = main_search(&fx, json!({ "limit": 5 })).await;
    assert_eq!(files(&first), numbered("src/c", ".rs", 5), "{first}");
    let named = main_search(&fx, json!({ "limit": 2, "query": "tests of c" })).await;
    assert_eq!(files(&named), ["tests/t00.rs", "src/c00.rs"], "{named}");

    let mut all = Vec::new();
    for _ in 0..5 {
        let page = main_search(&fx, json!({ "limit": 5, "offset": all.len() })).await;
        all.extend(files(&page));
    }
    all.sort();
    let want = [numbered("src/c", ".rs", 12), numbered("tests/t", ".rs", 12)].concat();
    assert_eq!(all, want);
}

#[tokio::test]
async fn a_path_scope_with_one_kind_fills_the_page_with_it() {
    let fx = linked_worktree_with_main_index();
    seed_documents_above_code(&fx, PROJECT, 12, 12).await;
    let docs = main_search(&fx, json!({ "path": "docs", "limit": 6 })).await;
    assert_eq!(files(&docs), numbered("docs/d", ".md", 6), "{docs}");
    let code = main_search(&fx, json!({ "path": "src", "limit": 6 })).await;
    assert_eq!(files(&code), numbered("src/c", ".rs", 6), "{code}");
}

#[tokio::test]
async fn both_groups_of_a_worktree_read_main_and_its_delta() {
    const CHANGED_DOC: &str = "docs/d00.md";
    let fx = linked_worktree_with_main_index();
    crate::retrieval::index_state::write_index_state_with_dirty(
        &fx.wt,
        &["src/c00.rs".to_string(), CHANGED_DOC.to_string()],
        crate::retrieval::index_state::ModelStamp::Preserve,
        &[],
    )
    .unwrap();
    seed_documents_above_code(&fx, PROJECT, 12, 12).await;
    // The delta holds the changed files, now the farthest of their kind that still fit the page.
    let store = SqliteVecCodeStore::at(fx.store_dir.clone());
    let (_, delta) = crate::retrieval::sync::worktree_ids(&fx.main, &fx.wt);
    seed_project(&store, &delta, "src/c00.rs", "rust", vec![1.0, 0.135, 0.0]).await;
    seed_project(
        &store,
        &delta,
        CHANGED_DOC,
        "markdown",
        vec![1.0, 0.015, 0.0],
    )
    .await;

    let out = search_with(&fx, json!({ "limit": 6 }), Index::Empty).await;
    assert_eq!(
        files(&out),
        [
            "src/c01.rs",
            "src/c00.rs",
            "src/c02.rs",
            "docs/d01.md",
            CHANGED_DOC,
            "docs/d02.md"
        ],
        "each group ranks main and the delta as one list: {out}"
    );
}

#[tokio::test]
async fn the_text_answer_names_the_two_groups() {
    use super::semantic_search::format_semantic_search;
    let fx = linked_worktree_with_main_index();
    seed_documents_above_code(&fx, PROJECT, 2, 2).await;
    let text = format_semantic_search(&main_search(&fx, json!({})).await);
    let at = |needle: &str| {
        text.find(needle)
            .unwrap_or_else(|| panic!("{needle}: {text}"))
    };
    assert!(at("\n  Code:") < at("src/c00.rs"), "{text}");
    assert!(at("src/c01.rs") < at("\n  Documents:"), "{text}");
    assert!(at("\n  Documents:") < at("docs/d00.md"), "{text}");

    let one = format_semantic_search(&main_search(&fx, json!({ "include_docs": false })).await);
    assert!(!one.contains("Code:"), "one kind needs no heading: {one}");
}

/// A workspace `proj` with the members `worker`, `worker-old` and `proj` (named like the root),
/// and an index of the root over the files of all of them. A root with no manifest is listed as
/// `root`, and its index is stored under the project name.
struct Members {
    dir: tempfile::TempDir,
    root: PathBuf,
    store: Arc<SqliteVecCodeStore>,
    /// The client is that of the sqlite-vec backend.
    lite: bool,
}

const MEMBER_FILES: [&str; 5] = [
    "main.py",
    "worker/jobs/app.py",
    "worker/util.py",
    "worker-old/app.py",
    "proj/same.py",
];

async fn members(index_the_root: bool) -> Members {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join(PROJECT);
    let write = |file: &str, body: String| {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    };
    write(
        ".codescout/project.toml",
        format!("[project]\nname = \"{PROJECT}\"\nlanguages = [\"python\"]\n"),
    );
    for member in ["worker", "worker-old", PROJECT] {
        write(
            &format!("{member}/pyproject.toml"),
            format!("[project]\nname = \"{member}\"\n"),
        );
    }
    let store = Arc::new(SqliteVecCodeStore::at(dir.path().join("store")));
    for file in MEMBER_FILES {
        write(file, "def f(): pass\n".into());
        if index_the_root {
            seed(&store, file, "python").await;
        }
    }
    Members {
        dir,
        root,
        store,
        lite: false,
    }
}

impl Members {
    fn client(&self) -> crate::retrieval::client::RetrievalClient {
        let mut client =
            client_with_store_and_embedder(self.store.clone(), Arc::new(ConstEmbedder), Some(3));
        client.index_owner_dir = Some(self.owners());
        client.lite = self.lite;
        client
    }

    async fn search(&self, ctx: &ToolContext, extra: Value) -> Value {
        let client = self.client();
        let mut input = json!({ "query": "anything" });
        for (k, v) in extra.as_object().unwrap() {
            input[k] = v.clone();
        }
        let prepared = prepare(&input, ctx).await.unwrap();
        execute(&input, ctx, &client, prepared).await.unwrap()
    }

    fn owners(&self) -> PathBuf {
        self.dir.path().join("owners")
    }

    /// Index one file of another repository, `<tmp>/<name>`, under the key `project_id`.
    async fn index_another_repository(&self, name: &str, project_id: &str) -> PathBuf {
        let other = self.dir.path().join(name);
        std::fs::create_dir_all(&other).unwrap();
        crate::retrieval::index_owner::claim(&self.owners(), project_id, &other).unwrap();
        let at_query = vec![1.0, 0.0, 0.0];
        seed_project(&self.store, project_id, "theirs.py", "python", at_query).await;
        std::fs::canonicalize(other).unwrap()
    }

    async fn search_at_the_root(&self, extra: Value) -> Value {
        self.search(&ctx_for(&self.root).await, extra).await
    }
}

/// A path of the list opens from the same root as a path of the page.
#[tokio::test]
async fn the_paths_of_the_list_are_relative_to_the_focused_member() {
    let ws = members(true).await;
    let ctx = ctx_for(&ws.root).await;
    ctx.agent.activate_within_workspace("worker").await.unwrap();
    let out = ws.search(&ctx, json!({ "limit": 1 })).await;
    assert!(out["scope_note"].is_string(), "{out}");
    assert_eq!(files(&out), ["jobs/app.py"], "{out}");
    assert_eq!(more_files(&out), ["util.py:1-2"], "{out}");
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
    let ws = members(true).await;
    let out = ws
        .search_at_the_root(json!({ "project_id": "worker" }))
        .await;
    assert_eq!(
        sorted_files(&out),
        vec!["worker/jobs/app.py", "worker/util.py"],
        "{out}"
    );
    let note = out["scope_note"]
        .as_str()
        .unwrap_or_else(|| panic!("{out}"));
    assert!(note.contains("`worker`"), "{note}");
    assert!(out.get("hint").is_none(), "{out}");

    // The caller's `path` stays relative to the member.
    let out = ws
        .search_at_the_root(json!({ "project_id": "worker", "path": "jobs" }))
        .await;
    assert_eq!(files(&out), vec!["worker/jobs/app.py"], "{out}");

    // An empty page says where it looked, and gives no advice to build a second index.
    let out = ws
        .search_at_the_root(json!({ "project_id": "worker", "path": "absent" }))
        .await;
    let hint = out["hint"].as_str().unwrap_or_else(|| panic!("{out}"));
    assert!(hint.contains("worker/absent"), "{hint}");
    assert!(!hint.contains("index -p"), "{hint}");
}

#[tokio::test]
async fn a_member_with_an_index_of_its_own_is_searched_there() {
    let ws = members(true).await;
    let at_query = vec![1.0, 0.0, 0.0];
    seed_project(&ws.store, "worker", "own.py", "python", at_query).await;
    let out = ws
        .search_at_the_root(json!({ "project_id": "worker" }))
        .await;
    assert_eq!(files(&out), vec!["worker/own.py"], "{out}");
    assert!(out.get("scope_note").is_none(), "{out}");
}

/// Another workspace has a member `worker` too, and `codescout index -p worker` ran there.
#[tokio::test]
async fn a_member_does_not_read_the_index_of_a_namesake_in_another_workspace() {
    let ws = members(true).await;
    ws.index_another_repository("elsewhere/worker", "worker")
        .await;
    let out = ws
        .search_at_the_root(json!({ "project_id": "worker" }))
        .await;
    let expected = vec!["worker/jobs/app.py", "worker/util.py"];
    assert_eq!(sorted_files(&out), expected, "{out}");
    assert!(out["scope_note"].is_string(), "{out}");

    // The same from a session focused on the member, which names no id.
    let ctx = ctx_for(&ws.root).await;
    ctx.agent.activate_within_workspace("worker").await.unwrap();
    let out = ws.search(&ctx, json!({})).await;
    assert_eq!(sorted_files(&out), vec!["jobs/app.py", "util.py"], "{out}");
}

#[tokio::test]
async fn a_member_whose_only_index_is_a_namesakes_gets_the_owner_and_the_remedy() {
    let ws = members(false).await;
    let other = ws
        .index_another_repository("elsewhere/worker", "worker")
        .await;
    let out = ws
        .search_at_the_root(json!({ "project_id": "worker" }))
        .await;
    assert!(files(&out).is_empty(), "{out}");
    let hint = out["hint"].as_str().unwrap_or_else(|| panic!("{out}"));
    assert!(hint.contains(&other.display().to_string()), "{hint}");
    assert!(hint.contains("codescout index"), "{hint}");
    assert!(!hint.contains("[project]"), "{hint}");

    // A sibling with no index is not sent to the namesake's chunks either.
    let out = ws
        .search_at_the_root(json!({ "project_id": "worker-old" }))
        .await;
    let hint = out["hint"].as_str().unwrap_or_else(|| panic!("{out}"));
    assert!(!hint.contains("`worker`"), "{hint}");
}

/// Two repositories with one `[project] name`: the second cannot index, and must not be answered
/// with the files of the first.
#[tokio::test]
async fn a_project_does_not_read_the_index_of_another_repository_with_its_name() {
    let ws = members(false).await;
    let other = ws.index_another_repository("clone", PROJECT).await;
    for input in [json!({}), json!({ "project_id": PROJECT })] {
        let out = ws.search_at_the_root(input).await;
        assert!(files(&out).is_empty(), "{out}");
        let hint = out["hint"].as_str().unwrap_or_else(|| panic!("{out}"));
        assert!(hint.contains(&other.display().to_string()), "{hint}");
        assert!(hint.contains("[project]"), "{hint}");
    }
    // A member is not sent to that index as the one of its root.
    let out = ws
        .search_at_the_root(json!({ "project_id": "worker" }))
        .await;
    assert!(files(&out).is_empty(), "{out}");
    assert!(out.get("scope_note").is_none(), "{out}");

    // An id that names no project of this workspace is a request for that index.
    ws.index_another_repository("third", "third").await;
    let out = ws
        .search_at_the_root(json!({ "project_id": "third" }))
        .await;
    assert_eq!(files(&out), vec!["theirs.py"], "{out}");
}

/// Two members of one workspace have the directory name `app`: the workspace calls the second one
/// `b-app`. `a/app` is indexed, so a server started in `b/app` asks for a name that is not its own.
/// A shared sqlite-vec store and Qdrant give one answer.
// mutation: drop the `two.name == key` branch of `other_repository_hint`, its look at the chunks, or
// the `member_id` of a directory that is itself the root.
#[tokio::test]
async fn a_member_with_two_names_is_told_the_edit_and_never_to_choose_a_name() {
    let edit = "name = \"b-app\"";
    for lite in [false, true] {
        let mut ws = members(false).await;
        let toml = |body: &str| std::fs::write(ws.root.join(".codescout/workspace.toml"), body);
        toml("[workspace]\nname = \"proj\"\n").unwrap();
        for member in ["a/app", "b/app"] {
            std::fs::create_dir_all(ws.root.join(member)).unwrap();
            std::fs::write(ws.root.join(member).join("go.mod"), "").unwrap();
        }
        let (a, b) = (ws.root.join("a/app"), ws.root.join("b/app"));
        let claim = crate::retrieval::index_owner::claim;
        claim(&ws.owners(), "app", &a).unwrap();
        let at_query = || vec![1.0, 0.0, 0.0];
        seed_project(&ws.store, "app", "theirs.py", "python", at_query()).await;
        ws.lite = lite;
        let hint_in = |out: &Value| {
            assert!(files(out).is_empty(), "{out}");
            out["hint"]
                .as_str()
                .unwrap_or_else(|| panic!("{out}"))
                .to_string()
        };

        let hint = hint_in(&ws.search(&ctx_for(&b).await, json!({})).await);
        assert!(hint.contains(&a.display().to_string()), "{hint}");
        assert!(hint.contains(edit), "{hint}");
        assert!(!hint.contains("its own name"), "{hint}");
        assert!(
            !hint.contains("as project_id"),
            "nothing to pass yet: {hint}"
        );
        // The control: `a/app` has one name, and reads its index.
        let out = ws.search(&ctx_for(&a).await, json!({})).await;
        assert_eq!(files(&out), ["theirs.py"], "{out}");

        // The index under the id is another project's: the id is not offered, and asking for it
        // gives no file.
        let namesake = ws.root.with_file_name("namesake");
        std::fs::create_dir_all(&namesake).unwrap();
        claim(&ws.owners(), "b-app", &namesake).unwrap();
        seed_project(&ws.store, "b-app", "mine.py", "python", at_query()).await;
        let ctx = ctx_for(&b).await;
        let hint = hint_in(&ws.search(&ctx, json!({})).await);
        assert!(!hint.contains("as project_id"), "{hint}");
        let held = "in the workspace root and not in the member";
        assert!(hint.contains(held), "{hint}");
        let by_id = json!({ "project_id": "b-app" });
        let hint = hint_in(&ws.search(&ctx, by_id.clone()).await);
        assert!(hint.contains(&namesake.display().to_string()), "{hint}");
        assert!(hint.contains("root of the workspace above"), "{hint}");
        // The same when nobody holds the member's own name.
        let record = crate::retrieval::index_owner::record_path(&ws.owners(), "app");
        std::fs::remove_file(&record).unwrap();
        let ids = ["app:theirs.py:h1".to_string()];
        let gone = ws.store.delete_chunks("code_chunks", "app", &ids).await;
        gone.unwrap();
        let hint = hint_in(&ws.search(&ctx, json!({})).await);
        assert!(hint.contains(edit), "{hint}");
        assert!(!hint.contains("as project_id"), "{hint}");
        assert!(hint.contains(held), "{hint}");
        std::fs::remove_dir_all(&namesake).unwrap();
        claim(&ws.owners(), "app", &a).unwrap();
        seed_project(&ws.store, "app", "theirs.py", "python", at_query()).await;

        // With an index under the id, the answer names the id that reads it now.
        claim(&ws.owners(), "b-app", &b).unwrap();
        let hint = hint_in(&ws.search(&ctx, json!({})).await);
        assert!(hint.contains(edit), "{hint}");
        assert!(hint.contains("pass `b-app` as project_id"), "{hint}");
        assert!(!hint.contains(held), "{hint}");
        let out = ws.search(&ctx, by_id).await;
        assert_eq!(files(&out), ["mine.py"], "{out}");
    }
}

/// The name that a workspace gives a member is no name to change: another repository that holds it
/// sends the member to the index of the workspace root, and two names are said beside that.
// mutation: drop the `member_id.is_some()` branch, or `also`.
#[tokio::test]
async fn a_member_whose_id_another_repository_holds_is_sent_to_the_workspace_root() {
    let ws = members(false).await;
    std::fs::write(
        ws.root.join(".codescout/workspace.toml"),
        "[workspace]\nname = \"proj\"\n\n[[project]]\nid = \"declared\"\nroot = \"addon\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(ws.root.join("addon")).unwrap();
    ws.index_another_repository("elsewhere/worker", "worker")
        .await;
    ws.index_another_repository("elsewhere/addon", "declared")
        .await;

    // Opened by its directory, with one name.
    let ctx = ctx_for(&ws.root.join("worker")).await;
    let out = ws.search(&ctx, json!({})).await;
    assert!(files(&out).is_empty(), "{out}");
    let hint = out["hint"].as_str().unwrap_or_else(|| panic!("{out}"));
    assert!(hint.contains("root of the workspace above"), "{hint}");
    assert!(!hint.contains("[project]"), "{hint}");

    // From the workspace, with two names.
    let out = ws
        .search_at_the_root(json!({ "project_id": "declared" }))
        .await;
    assert!(files(&out).is_empty(), "{out}");
    let hint = out["hint"].as_str().unwrap_or_else(|| panic!("{out}"));
    let root = format!("in the workspace root {}", ws.root.display());
    assert!(hint.contains(&root), "{hint}");
    assert!(hint.contains("name = \"declared\""), "{hint}");
}

/// An index that was built in a member of a linked worktree is not the main checkout's to read, and
/// the member has the same name in both.
// mutation: drop `other_checkout_remedy` from `other_repository_hint`.
#[tokio::test]
async fn a_member_whose_twin_in_a_worktree_holds_the_name_is_not_told_to_choose_another() {
    let ws = members(false).await;
    let twin = ws.dir.path().join("feat");
    let meta = ws.root.join(".git/worktrees/feat");
    std::fs::create_dir_all(&meta).unwrap();
    std::fs::create_dir_all(twin.join("worker")).unwrap();
    std::fs::write(twin.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
    crate::retrieval::index_owner::claim(&ws.owners(), "worker", &twin.join("worker")).unwrap();

    let out = ws
        .search(&ctx_for(&ws.root.join("worker")).await, json!({}))
        .await;
    let hint = out["hint"].as_str().unwrap_or_else(|| panic!("{out}"));
    assert!(hint.contains("linked worktree"), "{hint}");
    assert!(!hint.contains("[project]"), "{hint}");
}

#[tokio::test]
async fn the_listed_id_of_the_root_project_searches_the_index_of_the_root() {
    let ws = members(true).await;
    let out = ws.search_at_the_root(json!({ "project_id": "root" })).await;
    let mut all = MEMBER_FILES.to_vec();
    all.sort();
    assert_eq!(sorted_files(&out), all, "{out}");
}

/// Such a member has an id of its own; the shared name is the root's.
#[tokio::test]
async fn a_member_named_like_the_root_is_searched_by_its_own_id() {
    let ws = members(true).await;
    let mut all = MEMBER_FILES.to_vec();
    all.sort();
    for root_has_a_manifest in [false, true] {
        if root_has_a_manifest {
            std::fs::write(
                ws.root.join("pyproject.toml"),
                "[project]\nname = \"top\"\n",
            )
            .unwrap();
        }
        let out = ws
            .search_at_the_root(json!({ "project_id": "proj-proj" }))
            .await;
        assert_eq!(files(&out), vec!["proj/same.py"], "{out}");
        let out = ws
            .search_at_the_root(json!({ "project_id": PROJECT }))
            .await;
        assert_eq!(sorted_files(&out), all, "{out}");
    }
}

/// `project.toml` can give the root the name of a member. The key of that member is the root's
/// own then, so the chunks under it are the root's.
#[tokio::test]
async fn a_member_with_the_configured_name_of_the_root_is_searched_under_its_directory() {
    let mut ws = members(true).await;
    let renamed = ws.dir.path().join("checkout");
    std::fs::rename(&ws.root, &renamed).unwrap();
    ws.root = std::fs::canonicalize(renamed).unwrap();
    let out = ws
        .search_at_the_root(json!({ "project_id": PROJECT }))
        .await;
    assert_eq!(files(&out), vec!["proj/same.py"], "{out}");
}

#[tokio::test]
async fn an_id_that_names_no_member_still_finds_nothing_and_says_who_holds_chunks() {
    let ws = members(true).await;
    let out = ws
        .search_at_the_root(json!({ "project_id": "nobody" }))
        .await;
    assert!(files(&out).is_empty(), "{out}");
    let hint = out["hint"].as_str().unwrap_or_else(|| panic!("{out}"));
    assert!(
        hint.contains("`nobody`") && hint.contains(&format!("`{PROJECT}`")),
        "{hint}"
    );
    assert!(out.get("scope_note").is_none(), "{out}");
}

/// With nothing indexed there is no index of the root to name.
#[tokio::test]
async fn a_member_of_a_workspace_with_no_index_is_told_to_build_one() {
    let ws = members(false).await;
    let out = ws
        .search_at_the_root(json!({ "project_id": "worker" }))
        .await;
    assert!(out.get("scope_note").is_none(), "{out}");
    let hint = out["hint"].as_str().unwrap_or_else(|| panic!("{out}"));
    assert!(
        hint.contains("`worker`") && hint.contains("codescout index"),
        "{hint}"
    );
}

/// The generated system prompt sends a longer exploration into the member, where a search names
/// no id. Paths resolve against the member then, as `read_file` does.
#[tokio::test]
async fn a_session_focused_on_a_member_searches_the_index_of_the_root() {
    let ws = members(true).await;
    let ctx = ctx_for(&ws.root).await;
    ctx.agent.activate_within_workspace("worker").await.unwrap();

    let out = ws.search(&ctx, json!({})).await;
    assert_eq!(sorted_files(&out), vec!["jobs/app.py", "util.py"], "{out}");
    assert!(out["scope_note"].is_string(), "{out}");

    let out = ws.search(&ctx, json!({ "project_id": "worker" })).await;
    assert_eq!(sorted_files(&out), vec!["jobs/app.py", "util.py"], "{out}");

    let sibling = ws.search(&ctx, json!({ "project_id": "worker-old" })).await;
    assert_eq!(files(&sibling), vec!["../worker-old/app.py"], "{sibling}");
}

/// A pinned call reads the pinned workspace, not the one the session stands in.
#[tokio::test]
async fn a_pinned_call_searches_the_members_of_the_pinned_workspace() {
    let ws = members(true).await;
    let elsewhere = ws.dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let mut ctx = ctx_for(&elsewhere).await;
    ctx.workspace_override = Some(ws.root.clone());
    let out = ws.search(&ctx, json!({ "project_id": "worker" })).await;
    assert_eq!(
        sorted_files(&out),
        vec!["worker/jobs/app.py", "worker/util.py"],
        "{out}"
    );
}

/// In a linked worktree the member search is the search without an id, narrowed to the member: a
/// file the worktree changed never comes back with the content of the main checkout.
#[tokio::test]
async fn a_member_search_in_a_linked_worktree_leaves_the_changed_files_out() {
    let fx = linked_worktree_with_main_index();
    std::fs::write(
        fx.wt.join("src/pyproject.toml"),
        "[project]\nname = \"src\"\n",
    )
    .unwrap();
    let out = search(&fx, json!({ "project_id": "src" })).await;
    assert_eq!(files(&out), vec![LIVE], "{out}");
    assert!(out["approximate_note"].is_string(), "{out}");
    assert!(out["scope_note"].is_string(), "{out}");
}

/// A repository that ignores `.codescout/` has no project name in a linked worktree: the keys
/// come from the main checkout, as for a search without an id.
#[tokio::test]
async fn a_member_search_in_a_linked_worktree_needs_no_project_config_there() {
    let fx = linked_worktree_with_main_index();
    std::fs::write(
        fx.wt.join("src/pyproject.toml"),
        "[project]\nname = \"src\"\n",
    )
    .unwrap();
    std::fs::remove_file(fx.wt.join(".codescout/project.toml")).unwrap();
    let out = search(&fx, json!({ "project_id": "src" })).await;
    // `project.toml` itself now counts as changed; the file under `src/` still does not appear.
    assert_eq!(files(&out), vec![LIVE], "{out}");
}

/// A member that is a linked worktree of another repository has an index: its main checkout's
/// plus its own changes. A session focused on it keeps that search.
#[tokio::test]
async fn a_session_focused_on_a_member_that_is_a_linked_worktree_keeps_its_own_search() {
    let fx = linked_worktree_with_main_index();
    let ws = fx.main.parent().unwrap().to_path_buf();
    std::fs::write(fx.wt.join("pyproject.toml"), "[project]\nname = \"wt\"\n").unwrap();
    std::fs::create_dir_all(ws.join(".codescout")).unwrap();
    std::fs::write(
        ws.join(".codescout/project.toml"),
        "[project]\nname = \"outer\"\nlanguages = [\"python\"]\n",
    )
    .unwrap();
    std::fs::write(
        ws.join(".codescout/workspace.toml"),
        "[workspace]\nname = \"outer\"\n\n[[project]]\nid = \"wt\"\nroot = \"wt\"\n",
    )
    .unwrap();
    let store = Arc::new(SqliteVecCodeStore::at(fx.store_dir.clone()));
    seed(&store, LIVE, "rust").await;
    let outer = vec![1.0, 0.0, 0.0];
    seed_project(&store, "outer", "wt/src/outer.rs", "rust", outer).await;
    let ctx = ctx_for(&ws).await;
    ctx.agent.activate_within_workspace("wt").await.unwrap();

    let client = client_with_store_and_embedder(store, Arc::new(ConstEmbedder), Some(3));
    let input = json!({ "query": "anything" });
    let prepared = prepare(&input, &ctx).await.unwrap();
    let out = execute(&input, &ctx, &client, prepared).await.unwrap();
    assert_eq!(files(&out), vec![LIVE], "{out}");
    assert!(out.get("scope_note").is_none(), "{out}");
}

/// The answer of a topic write in `ctx`, and the semantic anchors that the memory was filed with.
async fn write_topic_in(
    client: crate::retrieval::client::RetrievalClient,
    ctx: &ToolContext,
    store_key: &str,
    input: Value,
) -> (Value, Vec<String>) {
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::{MemoryFilter, SemanticMemoryStore};
    use crate::retrieval::embedder::DenseEmbedder;
    use crate::tools::Tool;

    struct OneVector;
    #[async_trait]
    impl DenseEmbedder for OneVector {
        async fn embed(&self, _text: &str) -> anyhow::Result<Vec<f32>> {
            Ok(vec![1.0, 0.0, 0.0])
        }
        async fn embed_document(&self, text: &str) -> anyhow::Result<Vec<f32>> {
            self.embed(text).await
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    let store = Arc::new(InMemorySemanticMemoryStore::new());
    ctx.agent.set_code_search_for_test(Arc::new(client));
    ctx.agent
        .set_memory_embedder_for_test(Arc::new(OneVector) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .unwrap();
    ctx.agent
        .set_semantic_memory_store_for_test(store.clone() as Arc<dyn SemanticMemoryStore>)
        .map_err(|_| ())
        .unwrap();
    let out = crate::tools::memory::Memory.call(input, ctx).await.unwrap();
    let filed = store
        .list(store_key, MemoryFilter::default())
        .await
        .unwrap();
    assert_eq!(filed.len(), 1, "the memory itself is always filed: {out}");
    let anchors = filed[0].memory.anchors.iter().map(|a| a.path.clone());
    (out, anchors.collect())
}

/// The answer of a topic write, and the semantic anchors that the memory was filed with.
async fn write_topic(ws: &Members, extra: Value) -> (Value, Vec<String>) {
    let ctx = ctx_for(&ws.root).await;
    let mut input = json!({ "action": "write", "topic": "jobs", "content": "How a job runs." });
    for (k, v) in extra.as_object().unwrap() {
        input[k] = v.clone();
    }
    let key = extra["project_id"].as_str().unwrap_or(PROJECT);
    write_topic_in(ws.client(), &ctx, key, input).await
}

#[tokio::test]
async fn a_memory_takes_no_anchors_from_the_index_of_another_repository() {
    let ws = members(false).await;
    let clone = ws.index_another_repository("clone", PROJECT).await;
    let worker = ws
        .index_another_repository("elsewhere/worker", "worker")
        .await;
    for (extra, owner) in [
        (json!({}), clone),
        (json!({ "project_id": "worker" }), worker),
    ] {
        let (out, anchors) = write_topic(&ws, extra).await;
        assert!(anchors.is_empty(), "{anchors:?}");
        let warning = out["warnings"][0]
            .as_str()
            .unwrap_or_else(|| panic!("{out}"));
        assert!(warning.contains(&owner.display().to_string()), "{warning}");
    }
}

/// The owner is compared with the directory of the project the call names, not with the root.
#[tokio::test]
async fn a_memory_takes_its_anchors_from_the_index_its_own_project_holds() {
    let ws = members(true).await;
    let claim = crate::retrieval::index_owner::claim;
    claim(&ws.owners(), PROJECT, &ws.root).unwrap();
    claim(&ws.owners(), "worker", &ws.root.join("worker")).unwrap();
    let at_query = vec![1.0, 0.0, 0.0];
    seed_project(&ws.store, "worker", "own.py", "python", at_query).await;

    let (out, anchors) = write_topic(&ws, json!({ "project_id": "worker" })).await;
    assert_eq!(anchors, vec!["own.py"], "{out}");
    let (out, anchors) = write_topic(&ws, json!({})).await;
    assert!(!anchors.is_empty(), "{out}");
    assert!(!anchors.contains(&"own.py".to_string()), "{anchors:?}");
}

/// A member with no index of its own gets semantic anchors from the workspace root's index,
/// narrowed to the member's directory with that prefix stripped — both by explicit `project_id`
/// and when the session is focused on the member, and through intent verbs too.
#[tokio::test]
async fn a_member_with_no_index_of_its_own_gets_semantic_anchors_from_the_root_index() {
    let ws = members(true).await;

    let (out, anchors) = write_topic(&ws, json!({ "project_id": "worker" })).await;
    assert_eq!(out, json!("ok"), "{out}");
    assert_eq!(anchors, vec!["jobs/app.py", "util.py"], "{out}");

    // Focused on the member (no explicit `project_id`): same member-relative anchors.
    let ctx = ctx_for(&ws.root).await;
    ctx.agent.activate_within_workspace("worker").await.unwrap();
    let (out, anchors) = write_topic_in(
        ws.client(),
        &ctx,
        "worker",
        json!({ "action": "write", "topic": "focused-jobs", "content": "How a job runs." }),
    )
    .await;
    assert_eq!(out, json!("ok"), "{out}");
    assert_eq!(anchors, vec!["jobs/app.py", "util.py"], "{out}");

    // Files already covered by a path anchor (member-relative) are excluded after prefix stripping.
    let helper = ws.root.join("worker/src/helper.py");
    std::fs::create_dir_all(helper.parent().unwrap()).unwrap();
    std::fs::write(&helper, "def h(): pass\n").unwrap();
    seed(&ws.store, "worker/src/helper.py", "python").await;
    let (out, anchors) = write_topic(
        &ws,
        json!({
            "project_id": "worker",
            "topic": "path-anchored",
            "content": "See `src/helper.py` for helpers."
        }),
    )
    .await;
    assert_eq!(out, json!("ok"), "{out}");
    assert_eq!(anchors, vec!["jobs/app.py", "util.py"], "{out}");

    // Intent verbs (`add` -> `reembed` -> `cross_embed_memory`) go through the same path.
    let ctx = ctx_for(&ws.root).await;
    let (out, anchors) = write_topic_in(
        ws.client(),
        &ctx,
        "worker",
        json!({
            "action": "add",
            "topic": "jobs",
            "project_id": "worker",
            "subject": "Extra",
            "content": "How a job runs."
        }),
    )
    .await;
    assert!(out.get("warnings").is_none(), "{out}");
    assert_eq!(
        anchors,
        vec!["jobs/app.py", "src/helper.py", "util.py"],
        "{out}"
    );
}

/// Another workspace indexed its own `worker`, while THIS workspace indexed its root: our member
/// ignores the namesake and takes its anchors from THIS workspace's root index.
#[tokio::test]
async fn a_member_gets_root_anchors_even_when_another_workspace_indexed_its_id() {
    let ws = members(true).await;
    ws.index_another_repository("elsewhere/worker", "worker")
        .await;
    let (out, anchors) = write_topic(&ws, json!({ "project_id": "worker" })).await;
    assert_eq!(out, json!("ok"), "{out}");
    assert_eq!(anchors, vec!["jobs/app.py", "util.py"], "{out}");
}

/// With neither member nor root indexed — or when another repository holds the root's name — the
/// member gets empty anchors and never reads another repository's chunks.
#[tokio::test]
async fn a_member_gets_no_anchors_when_root_is_unindexed_or_owned_elsewhere() {
    let ws = members(false).await;
    let (out, anchors) = write_topic(&ws, json!({ "project_id": "worker" })).await;
    assert_eq!(out, json!("ok"), "{out}");
    assert!(anchors.is_empty(), "{anchors:?}");

    ws.index_another_repository("clone", PROJECT).await;
    // Seed a path inside `worker/` under the foreign-owned root key so removing the root-owner
    // check would actually leak `theirs.py` into `worker`'s anchors.
    seed_project(
        &ws.store,
        PROJECT,
        "worker/theirs.py",
        "python",
        vec![1.0, 0.0, 0.0],
    )
    .await;
    let (out, anchors) = write_topic(&ws, json!({ "project_id": "worker" })).await;
    assert_eq!(out, json!("ok"), "{out}");
    assert!(
        anchors.is_empty(),
        "must not fall back to another repository's root index: {anchors:?}"
    );
}

/// A member whose id matches the workspace root's configured name gets only anchors under its
/// own subdirectory, never files from the root or sibling members.
#[tokio::test]
async fn a_member_named_like_the_root_gets_only_its_own_directorys_anchors() {
    let mut ws = members(true).await;
    let renamed = ws.dir.path().join("checkout");
    std::fs::rename(&ws.root, &renamed).unwrap();
    ws.root = std::fs::canonicalize(renamed).unwrap();

    let (out, anchors) = write_topic(&ws, json!({ "project_id": PROJECT })).await;
    assert_eq!(out, json!("ok"), "{out}");
    assert_eq!(anchors, vec!["same.py"], "{out}");
}

/// In a linked worktree (even when `.codescout/project.toml` is gitignored there), a member with
/// no index of its own gets member-relative semantic anchors from the main checkout's root index.
#[tokio::test]
async fn a_member_in_a_linked_worktree_gets_semantic_anchors_from_mains_root_index() {
    let fx = linked_worktree_with_main_index();
    std::fs::write(
        fx.wt.join("src/pyproject.toml"),
        "[project]\nname = \"src\"\n",
    )
    .unwrap();
    std::fs::remove_file(fx.wt.join(".codescout/project.toml")).unwrap();

    let store = Arc::new(SqliteVecCodeStore::at(fx.store_dir.clone()));
    seed(&store, LIVE, "rust").await;
    let client = client_with_store_and_embedder(store, Arc::new(ConstEmbedder), Some(3));
    let ctx = ctx_for(&fx.wt).await;
    let keys = ctx.agent.checkout_keys(None, Some("src")).await.unwrap();
    let (out, anchors) = write_topic_in(
        client,
        &ctx,
        &keys.own,
        json!({
            "action": "write",
            "topic": "wt-member",
            "project_id": "src",
            "content": "Live behaviour in src."
        }),
    )
    .await;
    assert_eq!(out, json!("ok"), "{out}");
    let expected = LIVE.strip_prefix("src/").unwrap();
    assert_eq!(anchors, vec![expected], "{out}");
}

/// A member that is itself a linked worktree of another repository:
/// - `search_by_description(project_id="wt")` from the outer workspace still falls back to the
///   outer workspace root's index narrowed to `wt/` (no regression vs. pre-change behavior);
/// - a memory write for `wt` (explicit `project_id="wt"` or focused on `wt`) keeps `wt`'s own
///   main checkout index because `checkout_keys_and_dir` derives main's key.
#[tokio::test]
async fn a_linked_worktree_member_keeps_explicit_search_fallback_and_memory_own_index() {
    let fx = linked_worktree_with_main_index();
    let ws = fx.main.parent().unwrap().to_path_buf();
    std::fs::write(fx.wt.join("pyproject.toml"), "[project]\nname = \"wt\"\n").unwrap();
    std::fs::create_dir_all(ws.join(".codescout")).unwrap();
    std::fs::write(
        ws.join(".codescout/project.toml"),
        "[project]\nname = \"outer\"\nlanguages = [\"python\"]\n",
    )
    .unwrap();
    std::fs::write(
        ws.join(".codescout/workspace.toml"),
        "[workspace]\nname = \"outer\"\n\n[[project]]\nid = \"wt\"\nroot = \"wt\"\n",
    )
    .unwrap();
    let store = Arc::new(SqliteVecCodeStore::at(fx.store_dir.clone()));
    seed(&store, LIVE, "rust").await;
    seed_project(
        &store,
        "outer",
        "wt/src/outer.rs",
        "rust",
        vec![1.0, 0.0, 0.0],
    )
    .await;

    // Explicit `project_id="wt"` in `search_by_description` from the outer root falls back to
    // `outer`'s index narrowed to `wt/`.
    let ctx = ctx_for(&ws).await;
    let client = client_with_store_and_embedder(store.clone(), Arc::new(ConstEmbedder), Some(3));
    let input = json!({ "query": "anything", "project_id": "wt" });
    let prepared = prepare(&input, &ctx).await.unwrap();
    let out = execute(&input, &ctx, &client, prepared).await.unwrap();
    assert_eq!(files(&out), vec!["wt/src/outer.rs"], "{out}");
    assert!(out["scope_note"].is_string(), "{out}");

    // Memory write with explicit `project_id="wt"` reads `wt`'s own main checkout index (`LIVE`),
    // not `outer`'s index (`src/outer.rs`).
    let keys = ctx.agent.checkout_keys(None, Some("wt")).await.unwrap();
    let client = client_with_store_and_embedder(store.clone(), Arc::new(ConstEmbedder), Some(3));
    let (out, anchors) = write_topic_in(
        client,
        &ctx,
        &keys.own,
        json!({
            "action": "write",
            "topic": "wt-explicit",
            "project_id": "wt",
            "content": "Live behaviour in linked worktree member."
        }),
    )
    .await;
    assert_eq!(out, json!("ok"), "{out}");
    assert_eq!(anchors, vec![LIVE], "{out}");

    // Same when focused on `wt` without `project_id`.
    let ctx_focused = ctx_for(&ws).await;
    ctx_focused
        .agent
        .activate_within_workspace("wt")
        .await
        .unwrap();
    let client = client_with_store_and_embedder(store, Arc::new(ConstEmbedder), Some(3));
    let (out, anchors) = write_topic_in(
        client,
        &ctx_focused,
        &keys.own,
        json!({
            "action": "write",
            "topic": "wt-focused",
            "content": "Live behaviour when focused on linked worktree member."
        }),
    )
    .await;
    assert_eq!(out, json!("ok"), "{out}");
    assert_eq!(anchors, vec![LIVE], "{out}");

    // Even when `wt`'s own main checkout has NO chunks while `outer` holds chunks under `wt/`,
    // an explicit `project_id="wt"` memory write must stay on `wt`'s own checkout and take no
    // anchors from `outer` (kills flipping `keep_member_worktree_on_own_index` to `false`).
    let outer_only_dir = tempfile::tempdir().unwrap();
    let outer_only_store = Arc::new(SqliteVecCodeStore::at(outer_only_dir.path().to_path_buf()));
    seed_project(
        &outer_only_store,
        "outer",
        "wt/src/outer.rs",
        "rust",
        vec![1.0, 0.0, 0.0],
    )
    .await;
    let ctx_outer_only = ctx_for(&ws).await;
    let client = client_with_store_and_embedder(outer_only_store, Arc::new(ConstEmbedder), Some(3));
    let (out, anchors) = write_topic_in(
        client,
        &ctx_outer_only,
        &keys.own,
        json!({
            "action": "write",
            "topic": "wt-unindexed-own",
            "project_id": "wt",
            "content": "Linked worktree member with no main index yet."
        }),
    )
    .await;
    assert_eq!(out, json!("ok"), "{out}");
    assert!(
        anchors.is_empty(),
        "a linked-worktree member must not pull anchors from the outer workspace: {anchors:?}"
    );
}

/// On `sqlite-vec` (per-root stores under `<root>/.codescout/embeddings`, no shared
/// `CODESCOUT_SQLITE_DIR`), a session focused on an unindexed member must open the workspace
/// root's own `.codescout/embeddings` store to find semantic anchors; once the member has its own
/// index under `<member>/.codescout/embeddings`, that index takes precedence.
#[tokio::test]
async fn a_focused_member_reads_the_workspace_roots_sqlite_vec_store_per_root() {
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::{MemoryFilter, SemanticMemoryStore};
    use crate::retrieval::config::resolve_code_sqlite_dir;
    use crate::retrieval::embedder::DenseEmbedder;
    use crate::retrieval::search::CodeChunkSearch;
    use crate::tools::Tool;

    struct OneVector;
    #[async_trait]
    impl DenseEmbedder for OneVector {
        async fn embed(&self, _text: &str) -> anyhow::Result<Vec<f32>> {
            Ok(vec![1.0, 0.0, 0.0])
        }
        async fn embed_document(&self, text: &str) -> anyhow::Result<Vec<f32>> {
            self.embed(text).await
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join(PROJECT);
    let write = |file: &str, body: String| {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    };
    write(
        ".codescout/project.toml",
        format!("[project]\nname = \"{PROJECT}\"\nlanguages = [\"python\"]\n"),
    );
    write(
        "worker/pyproject.toml",
        "[project]\nname = \"worker\"\n".into(),
    );
    write(
        "worker-old/pyproject.toml",
        "[project]\nname = \"worker-old\"\n".into(),
    );
    for file in [
        "main.py",
        "worker/jobs/app.py",
        "worker/util.py",
        "worker-old/app.py",
    ] {
        write(file, "def f(): pass\n".into());
    }

    // Index ONLY the workspace root's own per-root sqlite-vec directory (`<root>/.codescout/embeddings`).
    let root_store_dir = resolve_code_sqlite_dir(None, Some(&root)).unwrap();
    let root_store = Arc::new(SqliteVecCodeStore::at(root_store_dir));
    for file in [
        "main.py",
        "worker/jobs/app.py",
        "worker/util.py",
        "worker-old/app.py",
    ] {
        seed(&root_store, file, "python").await;
    }

    // Root-aware factory matching `RetrievalClient::from_env(req_root)` under `VectorBackend::SqliteVec`:
    // opens `<req_root>/.codescout/embeddings` with `lite = true`.
    let per_root_factory: crate::agent::CodeSearchFactory = Arc::new(|req_root| {
        let store_dir = resolve_code_sqlite_dir(None, req_root).unwrap();
        let store = Arc::new(SqliteVecCodeStore::at(store_dir));
        let mut client = client_with_store_and_embedder(store, Arc::new(ConstEmbedder), Some(3));
        client.lite = true;
        Arc::new(client) as Arc<dyn CodeChunkSearch>
    });

    let ctx = ctx_for(&root).await;
    ctx.agent.activate_within_workspace("worker").await.unwrap();
    let mem_store = Arc::new(InMemorySemanticMemoryStore::new());
    ctx.agent.set_code_search_factory_for_test(per_root_factory);
    ctx.agent
        .set_memory_embedder_for_test(Arc::new(OneVector) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .unwrap();
    ctx.agent
        .set_semantic_memory_store_for_test(mem_store.clone() as Arc<dyn SemanticMemoryStore>)
        .map_err(|_| ())
        .unwrap();

    // Member `<root>/worker/.codescout/embeddings` has no chunks: must fall back to
    // `<root>/.codescout/embeddings` and produce member-relative anchors.
    let out = crate::tools::memory::Memory
        .call(
            json!({
                "action": "write",
                "topic": "per-root-fallback",
                "content": "How worker jobs run."
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(out, json!("ok"), "{out}");
    let filed = mem_store
        .list("worker", MemoryFilter::default())
        .await
        .unwrap();
    assert_eq!(filed.len(), 1);
    let anchors: Vec<String> = filed[0]
        .memory
        .anchors
        .iter()
        .map(|a| a.path.clone())
        .collect();
    assert_eq!(anchors, vec!["jobs/app.py", "util.py"], "{out}");

    // Now populate the member's own `<root>/worker/.codescout/embeddings` store: the member's own
    // index must win without falling back to the workspace root.
    let member_store_dir = resolve_code_sqlite_dir(None, Some(&root.join("worker"))).unwrap();
    let member_store = Arc::new(SqliteVecCodeStore::at(member_store_dir));
    seed_project(
        &member_store,
        "worker",
        "own.py",
        "python",
        vec![1.0, 0.0, 0.0],
    )
    .await;
    let out = crate::tools::memory::Memory
        .call(
            json!({
                "action": "write",
                "topic": "per-root-own",
                "content": "Member now owns its own index."
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(out, json!("ok"), "{out}");
    let filed = mem_store
        .list("worker", MemoryFilter::default())
        .await
        .unwrap();
    let own_topic = filed
        .iter()
        .find(|m| m.memory.title == "per-root-own")
        .unwrap();
    let own_anchors: Vec<String> = own_topic
        .memory
        .anchors
        .iter()
        .map(|a| a.path.clone())
        .collect();
    assert_eq!(own_anchors, vec!["own.py"], "{out}");
}

/// A git submodule workspace (`.git` file pointing at `<super>/.git/modules/sub`):
/// - `find_semantic_anchors` uses strict `worktree_main_root`, so a memory write in the
///   submodule's member never adopts the superproject's index name or leaks its chunks;
/// - `search_by_description` matches `project_sync` / `search_index` (`detect_worktree_info`),
///   so an existing submodule index under `<super>@modules%2Fsub` remains searchable with no regression.
#[tokio::test]
async fn a_submodule_workspace_never_adopts_its_superprojects_index() {
    let dir = tempfile::tempdir().unwrap();
    let super_root = std::fs::canonicalize(dir.path()).unwrap().join("super");
    let sub_root = super_root.join("sub");
    std::fs::create_dir_all(super_root.join(".git/modules/sub")).unwrap();
    std::fs::create_dir_all(super_root.join(".codescout")).unwrap();
    std::fs::write(
        super_root.join(".codescout/project.toml"),
        "[project]\nname = \"super\"\nlanguages = [\"python\"]\n",
    )
    .unwrap();

    std::fs::create_dir_all(sub_root.join(".codescout")).unwrap();
    // Use an absolute gitdir pointing into the superproject's `.git/modules/sub` so
    // `detect_worktree_info` resolves `main_repo = Some(super_root)` (matching `project_sync`
    // and `search_index`) while `worktree_main_root` rejects it as a submodule.
    std::fs::write(
        sub_root.join(".git"),
        format!(
            "gitdir: {}\n",
            super_root.join(".git/modules/sub").display()
        ),
    )
    .unwrap();
    std::fs::write(
        sub_root.join(".codescout/project.toml"),
        "[project]\nname = \"sub\"\nlanguages = [\"python\"]\n",
    )
    .unwrap();
    std::fs::create_dir_all(sub_root.join("worker")).unwrap();
    std::fs::write(
        sub_root.join("worker/pyproject.toml"),
        "[project]\nname = \"worker\"\n",
    )
    .unwrap();
    std::fs::write(sub_root.join("worker/app.py"), "def f(): pass\n").unwrap();

    // Superproject is indexed under `"super"` (owned by `super_root`, as Qdrant records), and
    // `project_sync` wrote the submodule's own chunks under `"super@modules%2Fsub"` with
    // `.codescout/index-state.json`; `"sub"` and `"worker"` have no separate index.
    let owners = dir.path().join("owners");
    crate::retrieval::index_owner::claim(&owners, "super", &super_root).unwrap();
    let store = Arc::new(SqliteVecCodeStore::at(dir.path().join("store")));
    seed_project(
        &store,
        "super",
        "worker/super_secret.py",
        "python",
        vec![1.0, 0.0, 0.0],
    )
    .await;
    seed_project(
        &store,
        "super@modules%2Fsub",
        "worker/app.py",
        "python",
        vec![1.0, 0.0, 0.0],
    )
    .await;
    crate::retrieval::index_state::write_index_state_with_dirty(
        &sub_root,
        &["worker/app.py".to_string()],
        crate::retrieval::index_state::ModelStamp::Preserve,
        &[],
    )
    .unwrap();

    let ctx = ctx_for(&sub_root).await;

    // A search without an id reads the keys of the superproject and of the submodule. The first is
    // the superproject's own, not another repository's.
    // mutation: ask `other_index_owner` for `dir` in `other_repository_hint`.
    for lite in [false, true] {
        let mut client =
            client_with_store_and_embedder(store.clone(), Arc::new(ConstEmbedder), Some(3));
        client.index_owner_dir = Some(owners.clone());
        client.lite = lite;
        let input = json!({ "query": "anything" });
        let prepared = prepare(&input, &ctx).await.unwrap();
        let out = execute(&input, &ctx, &client, prepared).await.unwrap();
        assert!(
            files(&out).contains(&"worker/app.py".to_string()),
            "lite={lite}: {out}"
        );
    }

    // `search_by_description(project_id="worker")` still finds the submodule's `super@modules%2Fsub` chunk
    // even with index ownership enabled and `"super"` recorded as owned by `super_root`.
    let mut client =
        client_with_store_and_embedder(store.clone(), Arc::new(ConstEmbedder), Some(3));
    client.index_owner_dir = Some(owners.clone());
    let input = json!({ "query": "anything", "project_id": "worker" });
    let prepared = prepare(&input, &ctx).await.unwrap();
    let out = execute(&input, &ctx, &client, prepared).await.unwrap();
    assert!(
        files(&out).contains(&"worker/app.py".to_string()),
        "submodule search must still find its own super@modules%2Fsub chunks: {out}"
    );
    assert!(out["scope_note"].is_string(), "{out}");

    // Memory write in the submodule's `worker` member never adopts `"super"` or leaks
    // `worker/super_secret.py`.
    let mut client = client_with_store_and_embedder(store, Arc::new(ConstEmbedder), Some(3));
    client.index_owner_dir = Some(owners);
    let (out, anchors) = write_topic_in(
        client,
        &ctx,
        "worker",
        json!({
            "action": "write",
            "topic": "sub-member",
            "project_id": "worker",
            "content": "Submodule worker notes."
        }),
    )
    .await;
    assert_eq!(out, json!("ok"), "{out}");
    assert!(
        anchors.is_empty(),
        "submodule memory must never take anchors from superproject's index: {anchors:?}"
    );
}

/// Bind an ephemeral localhost port and drop the listener immediately so any HTTP
/// connection to it fails fast with ECONNREFUSED and zero DNS latency.
#[cfg(feature = "remote-embed")]
fn closed_localhost_url() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{addr}")
}

/// End-to-end wiring test for all three rerank outcomes (`Disabled`, `Applied`, `Failed`)
/// through `SemanticSearch`'s real `prepare` + `execute` path, including plain checkout,
/// worktree approximate-main, and worktree overlay branches.
#[cfg(feature = "remote-embed")]
#[tokio::test]
async fn score_note_reflects_disabled_applied_and_failed_reranker_across_all_search_paths() {
    use crate::retrieval::reranker::{Protocol, RerankerHttp};

    let fx = linked_worktree_with_main_index();
    let store = Arc::new(SqliteVecCodeStore::at(fx.store_dir.clone()));
    seed(&store, LIVE, "rust").await;
    seed(&store, "src/other.rs", "rust").await;

    let run_with_client = |root: PathBuf, client: crate::retrieval::client::RetrievalClient| async move {
        let ctx = ctx_for(&root).await;
        let input = json!({ "query": "anything" });
        let prepared = prepare(&input, &ctx).await.unwrap();
        execute(&input, &ctx, &client, prepared).await.unwrap()
    };

    // 1. Disabled (`rerank = false`, hybrid stack): emits standard NO_SCORE_NOTE,
    //    which does not advise CODESCOUT_RERANK=1.
    let c_disabled =
        client_with_store_and_embedder(store.clone(), Arc::new(ConstEmbedder), Some(3));
    let out_disabled = run_with_client(fx.main.clone(), c_disabled).await;
    let note = out_disabled["score_note"]
        .as_str()
        .unwrap_or_else(|| panic!("expected score_note: {out_disabled}"));
    assert!(
        note.contains("rank fusion") && !note.contains("CODESCOUT_RERANK"),
        "disabled reranker must say why there is no score, and no more: {note}"
    );
    assert!(out_disabled["results"][0].get("score").is_none());

    // 2. Applied (`rerank = true`, mockito 200): stamps cross-encoder scores and omits score_note.
    let mut ok_server = mockito::Server::new_async().await;
    ok_server
        .mock("POST", "/rerank")
        .with_status(200)
        .with_body(r#"[{"index":0,"score":0.42},{"index":1,"score":0.95}]"#)
        .create_async()
        .await;
    let mut c_applied =
        client_with_store_and_embedder(store.clone(), Arc::new(ConstEmbedder), Some(3));
    c_applied.config.rerank = true;
    c_applied.reranker = RerankerHttp::with_protocol(ok_server.url(), Protocol::Tei, None);
    let out_applied = run_with_client(fx.main.clone(), c_applied).await;
    assert!(
        out_applied.get("score_note").is_none(),
        "successful rerank must omit score_note: {out_applied}"
    );
    assert_eq!(out_applied["results"][0]["score"].as_f64(), Some(0.95));
    assert_eq!(out_applied["results"][1]["score"].as_f64(), Some(0.42));

    // 3. Failed (`rerank = true`, unreachable reranker URL) on ALL three response paths:
    //    plain checkout, worktree without delta (approximate-main), and worktree with delta (overlay).
    let dead_url = closed_localhost_url();
    let assert_honest_failure = |out: &Value, label: &str| {
        assert!(
            !out["results"].as_array().unwrap().is_empty(),
            "{label}: fallback hits must still be returned: {out}"
        );
        assert!(
            out["results"][0].get("score").is_none(),
            "{label}: hybrid fallback must not emit RRF score: {out}"
        );
        let note = out["score_note"]
            .as_str()
            .unwrap_or_else(|| panic!("{label}: expected score_note: {out}"));
        assert!(
            note.contains("CODESCOUT_RERANK=1 is enabled") && note.contains("reranker failed"),
            "{label}: note must report reranker failure: {note}"
        );
        assert!(
            note.contains("rerank send"),
            "{label}: note must carry the failure cause: {note}"
        );
        assert!(
            !note.contains("Set CODESCOUT_RERANK=1"),
            "{label}: note must NOT advise setting CODESCOUT_RERANK=1: {note}"
        );
    };

    // 3a. Plain checkout
    let mut c_plain_fail =
        client_with_store_and_embedder(store.clone(), Arc::new(ConstEmbedder), Some(3));
    c_plain_fail.config.rerank = true;
    c_plain_fail.reranker = RerankerHttp::with_protocol(&dead_url, Protocol::Tei, None);
    let out_plain_fail = run_with_client(fx.main.clone(), c_plain_fail).await;
    assert_honest_failure(&out_plain_fail, "plain checkout");

    // 3b. Worktree without delta (approximate-main path)
    let mut c_approx_fail =
        client_with_store_and_embedder(store.clone(), Arc::new(ConstEmbedder), Some(3));
    c_approx_fail.config.rerank = true;
    c_approx_fail.reranker = RerankerHttp::with_protocol(&dead_url, Protocol::Tei, None);
    let out_approx_fail = run_with_client(fx.wt.clone(), c_approx_fail).await;
    assert!(
        out_approx_fail["approximate_note"].is_string(),
        "must have exercised the approximate-main branch: {out_approx_fail}"
    );
    assert_honest_failure(&out_approx_fail, "worktree approximate-main");

    // 3c. Worktree with delta (overlay path)
    crate::retrieval::index_state::write_index_state_with_dirty(
        &fx.wt,
        &[CHANGED.to_string()],
        crate::retrieval::index_state::ModelStamp::Preserve,
        &[],
    )
    .unwrap();
    let mut c_overlay_fail =
        client_with_store_and_embedder(store.clone(), Arc::new(ConstEmbedder), Some(3));
    c_overlay_fail.config.rerank = true;
    c_overlay_fail.reranker = RerankerHttp::with_protocol(&dead_url, Protocol::Tei, None);
    let out_overlay_fail = run_with_client(fx.wt.clone(), c_overlay_fail).await;
    assert!(
        out_overlay_fail.get("approximate_note").is_none(),
        "must have exercised the overlay branch: {out_overlay_fail}"
    );
    assert_honest_failure(&out_overlay_fail, "worktree overlay");

    // 4. Failed reranker on dense-only stack (`disable_sparse = true`): keeps similarity scores
    //    AND still emits the honest failure score_note.
    let mut c_dense_fail = client_with_store_and_embedder(store, Arc::new(ConstEmbedder), Some(3));
    c_dense_fail.config.rerank = true;
    c_dense_fail.config.disable_sparse = true;
    c_dense_fail.reranker = RerankerHttp::with_protocol(&dead_url, Protocol::Tei, None);
    let out_dense_fail = run_with_client(fx.main.clone(), c_dense_fail).await;
    assert!(
        out_dense_fail["results"][0]["score"].as_f64().is_some(),
        "dense-only fallback keeps similarity scores: {out_dense_fail}"
    );
    let note = out_dense_fail["score_note"]
        .as_str()
        .unwrap_or_else(|| panic!("expected score_note: {out_dense_fail}"));
    assert!(
        note.contains("CODESCOUT_RERANK=1 is enabled")
            && note.contains("un-reranked dense similarity order")
            && !note.contains("Set CODESCOUT_RERANK=1"),
        "dense-only degraded note: {note}"
    );
}
