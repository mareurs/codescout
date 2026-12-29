//! Failing tests for mareurs/codescout#34: in a linked worktree on the sqlite-vec
//! backend, `codescout index --status` reports 0 chunks after a successful build, and
//! the worktree client cannot see the main checkout's chunks.
//!
//! Root cause (read from the source, see the issue thread):
//!
//! 1. `IndexStatus::call` asks the store about `ActiveProject::project_id()` — the
//!    worktree's own `project.toml` name (`proj-wt`). The build writes under
//!    `delta_project_id` (`proj@wtname`). Two ids, so status reads an empty file.
//! 2. `RetrievalClient::from_env(root)` puts the sqlite store at
//!    `<root>/.codescout/embeddings`, and `root` is the WORKTREE root. The worktree
//!    branch of `semantic_search` then asks that store whether main has chunks. Main's
//!    chunks live under `<main>/.codescout/embeddings`, so the answer is `false`.
//!
//! The tests drive the same calls production makes and read no process env: the
//! embedder section comes from the fixture's `project.toml`, per
//! `docs/conventions/test-env-isolation.md`.
//!
//! | Test | Today | Production change that turns it green |
//! |---|---|---|
//! | `status_in_a_plain_checkout_counts_its_own_chunks` | passes (positive control) | none |
//! | `status_in_a_linked_worktree_reports_the_delta_the_build_wrote` | FAILS | `IndexStatus` resolves the worktree's delta id |
//! | `a_worktree_client_sees_the_main_checkouts_chunks` | FAILS | worktree client reads main's store |

use super::{IndexStatus, IndexVerify};
use crate::agent::Agent;
use crate::lsp::LspManager;
use crate::memory::semantic_store::SemanticMemoryStore;
use crate::memory::sqlite_semantic_store::SqliteVecSemanticMemoryStore;
use crate::retrieval::client::RetrievalClient;
use crate::retrieval::code_store::{CodeVectorStore, VectorBackend};
use crate::retrieval::embedder::{EmbedOutput, SparseVector};
use crate::retrieval::payload::CodePayload;
use crate::retrieval::sqlite_code_store::SqliteVecCodeStore;
use crate::tools::{Tool, ToolContext};
use serde_json::json;
use std::path::{Path, PathBuf};

/// Git's own name for the linked worktree. Deliberately different from the checkout
/// directory's basename (`wt`) so a key read off the wrong end of the path fails.
const WORKTREE_NAME: &str = "wtname";

struct Layout {
    _dir: tempfile::TempDir,
    main: PathBuf,
    wt: PathBuf,
}

/// `project.toml` for a fixture root. The `[embeddings]` url is never contacted:
/// building the client only constructs the HTTP embedder, the probe is lazy. It is
/// here so `RetrievalClient::from_env` succeeds without ambient env vars.
fn project_toml(name: &str) -> String {
    format!(
        "[project]\nname = \"{name}\"\nlanguages = [\"markdown\"]\n\n\
         [embeddings]\nmodel = \"fixture-model\"\nurl = \"http://127.0.0.1:9/v1\"\n"
    )
}

/// `<tmp>/proj` (main, project `proj`) and `<tmp>/wt` (linked worktree, project
/// `proj-wt`, its own `project.toml` — the shape in the issue).
fn linked_worktree_layout() -> Layout {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("proj");
    let wt = dir.path().join("wt");

    let meta = main.join(".git").join("worktrees").join(WORKTREE_NAME);
    std::fs::create_dir_all(&meta).unwrap();
    std::fs::write(meta.join("HEAD"), "ref: refs/heads/feature\n").unwrap();
    std::fs::create_dir_all(main.join(".codescout")).unwrap();
    std::fs::write(main.join(".codescout/project.toml"), project_toml("proj")).unwrap();

    std::fs::create_dir_all(wt.join(".codescout")).unwrap();
    std::fs::write(wt.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
    std::fs::write(wt.join(".codescout/project.toml"), project_toml("proj-wt")).unwrap();

    Layout {
        _dir: dir,
        main,
        wt,
    }
}

/// Both bugs are specific to the per-root sqlite-vec stores. Qdrant keeps every
/// project in one collection, where the same code is correct. Fail loudly rather than
/// let a different backend turn a RED test green for the wrong reason.
fn assert_sqlite_backend() {
    assert!(
        matches!(VectorBackend::resolve(), VectorBackend::SqliteVec),
        "these tests need the sqlite-vec backend; unset CODESCOUT_VECTOR_BACKEND \
         or build without the `server-stack` feature"
    );
}

/// Write one chunk for `project_id` into the sqlite store at `dir` — what a finished
/// `sync_project` / `sync_worktree` leaves behind.
async fn seed_chunk(dir: &Path, project_id: &str, file: &str) {
    let store = SqliteVecCodeStore::at(dir.to_path_buf());
    let payload = CodePayload {
        project_id: project_id.into(),
        file_path: file.into(),
        language: "rust".into(),
        start_line: 1,
        end_line: 2,
        ast_header: String::new(),
        content: format!("content of {file}"),
        content_hash: "h1".into(),
        last_indexed_commit: String::new(),
        chunk_id: format!("{project_id}:{file}:h1"),
    };
    let embedding = EmbedOutput {
        dense: vec![1.0, 0.0, 0.0],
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

async fn seed_memory(root: &Path, project_id: &str, title: &str) {
    let point = crate::retrieval::memory_payload::SemanticMemory {
        project_id: project_id.into(),
        bucket: "structured".into(),
        title: title.into(),
        content: "text\n".into(),
        anchors: Vec::new(),
        created_at: "0".into(),
        updated_at: "0".into(),
    };
    SqliteVecSemanticMemoryStore::at(root.join(".codescout/embeddings"))
        .upsert(&point, &[1.0, 0.0, 0.0])
        .await
        .unwrap();
}

async fn ctx_for(root: &Path) -> ToolContext {
    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    ToolContext {
        agent,
        lsp: LspManager::new_arc(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    }
}

/// Positive control. A regular checkout has no delta id, so status must count the
/// chunks stored under the project's own id. This passes today. If it ever fails, the
/// fixture or the embedder setup is broken and the two RED tests below prove nothing.
#[tokio::test]
async fn status_in_a_plain_checkout_counts_its_own_chunks() {
    assert_sqlite_backend();
    let layout = linked_worktree_layout();
    seed_chunk(&layout.main.join(".codescout/embeddings"), "proj", "m.rs").await;

    let ctx = ctx_for(&layout.main).await;
    let result = IndexStatus.call(json!({}), &ctx).await.unwrap();

    assert_eq!(
        result["indexed"], true,
        "a plain checkout with chunks under its own project id must report indexed; \
         if this fails the fixture is wrong, not the worktree path: {result}"
    );
    assert_eq!(result["chunk_count"], 1, "{result}");
}

/// Issue #34, symptom 1. After a worktree build the chunks sit under the delta id.
/// `status` must count them. It reports `indexed: false` because it looks up the
/// worktree's own project name (`proj-wt`) instead.
///
/// Would fail if: `IndexStatus::call` keeps using `ActiveProject::project_id()` on a
/// linked worktree. Passes once it resolves the same `worktree_ids` pair that
/// `sync_worktree` writes under.
#[tokio::test]
async fn status_in_a_linked_worktree_reports_the_delta_the_build_wrote() {
    assert_sqlite_backend();
    let layout = linked_worktree_layout();

    // Preconditions: pin the ids this scenario depends on, so a change to the id
    // derivation fails here and not as a confusing status mismatch.
    let (main_id, delta_id) = crate::retrieval::sync::worktree_ids(&layout.main, &layout.wt);
    assert_eq!(main_id, "proj");
    assert_eq!(delta_id, "proj@wtname");
    RetrievalClient::from_env(Some(&layout.wt))
        .await
        .map(|_| ())
        .expect("fixture must build a retrieval client, or status cannot be observed");

    // What a finished `codescout index` leaves behind. The worktree client's code
    // store is the MAIN checkout's (`resolve_code_sqlite_dir`), so the delta lands there,
    // not under the worktree root.
    seed_chunk(
        &layout.main.join(".codescout/embeddings"),
        &delta_id,
        "a.rs",
    )
    .await;

    let ctx = ctx_for(&layout.wt).await;
    let result = IndexStatus.call(json!({}), &ctx).await.unwrap();

    assert_eq!(
        result["indexed"], true,
        "worktree status must count the delta chunks the build wrote under \
         '{delta_id}', not look up the worktree's own project name: {result}"
    );
    assert_eq!(result["chunk_count"], 1, "{result}");
}

/// Issue #34, symptom 2. `semantic_search`'s worktree branch asks
/// `client.project_has_chunks(collection, main_project_id)` on a client built from the
/// worktree root. Main is fully indexed in its own checkout, so the answer must be
/// `true`. Today it opens `<wt>/.codescout/embeddings/proj.db`, empty, and answers
/// `false` — which skips the main query and prints `main_never_indexed_note`.
///
/// Would fail if: the worktree client keeps resolving its sqlite store from the
/// worktree root. Passes once the worktree client can read main's store.
#[tokio::test]
async fn a_worktree_client_sees_the_main_checkouts_chunks() {
    assert_sqlite_backend();
    let layout = linked_worktree_layout();
    let (main_id, _delta_id) = crate::retrieval::sync::worktree_ids(&layout.main, &layout.wt);
    assert_eq!(main_id, "proj");

    // Main is fully indexed, in main's own store.
    seed_chunk(&layout.main.join(".codescout/embeddings"), &main_id, "m.rs").await;

    let client = RetrievalClient::from_env(Some(&layout.wt))
        .await
        .expect("fixture must build a retrieval client for the worktree root");
    let collection = client.config.collection("code_chunks");

    // The exact call `semantic_search` makes for `main_has_chunks`.
    let main_has_chunks = client
        .project_has_chunks(&collection, &main_id)
        .await
        .unwrap();

    assert!(
        main_has_chunks,
        "main's chunks exist in {}; the worktree client looked in {} and found none, \
         so semantic_search skips main and reports it as never indexed",
        layout.main.join(".codescout/embeddings").display(),
        client.config.sqlite_dir.display(),
    );
}

/// End-to-end through `SemanticSearch::call` on the NotIndexed branch, for the two paths that
/// return before any query is embedded (so no embedder is needed): they must keep the no-index
/// hint, carry no `approximate_note`, and return no results.
///
/// Would fail if: the fallback ran when main holds no chunks, or ran when the changed set cannot
/// be derived (this fixture's worktree is not a real git repo and main has no sidecar).
#[tokio::test]
async fn a_worktree_without_a_delta_and_without_main_chunks_keeps_the_hint() {
    assert_sqlite_backend();
    let layout = linked_worktree_layout();
    let ctx = ctx_for(&layout.wt).await;
    let out = crate::tools::semantic::SemanticSearch
        .call(json!({ "query": "anything" }), &ctx)
        .await
        .unwrap();
    assert!(
        out["hint"]
            .as_str()
            .is_some_and(|h| h.contains("No semantic results")),
        "{out}"
    );
    assert!(out.get("approximate_note").is_none(), "{out}");
    assert!(out["results"].as_array().unwrap().is_empty(), "{out}");
}

#[tokio::test]
async fn a_worktree_whose_changed_files_cannot_be_listed_keeps_the_hint() {
    assert_sqlite_backend();
    let layout = linked_worktree_layout();
    seed_chunk(&layout.main.join(".codescout/embeddings"), "proj", "m.rs").await;
    let ctx = ctx_for(&layout.wt).await;
    let out = crate::tools::semantic::SemanticSearch
        .call(json!({ "query": "anything" }), &ctx)
        .await
        .unwrap();
    assert!(
        out["hint"]
            .as_str()
            .is_some_and(|h| h.contains("No semantic results")),
        "main has chunks but git cannot list the changes: {out}"
    );
    assert!(out.get("approximate_note").is_none(), "{out}");
    assert!(out["results"].as_array().unwrap().is_empty(), "{out}");
}

// `codescout index --verify` in a linked worktree. It must compare the walk with what
// `semantic_search` reads there: main's chunks minus the excluded paths, plus the delta.

/// The sidecar a worktree build leaves: the paths main must not be asked for.
fn record_dirty(root: &Path, dirty: &[&str]) {
    let dirty: Vec<String> = dirty.iter().map(|s| s.to_string()).collect();
    crate::retrieval::index_state::write_index_state_with_dirty(
        root,
        &dirty,
        crate::retrieval::index_state::ModelStamp::Preserve,
        &[],
    )
    .unwrap();
}

async fn verify(root: &Path) -> serde_json::Value {
    let ctx = ctx_for(root).await;
    IndexVerify.call(json!({}), &ctx).await.unwrap()
}

/// Positive control: a plain checkout has one store id and names no main project.
#[tokio::test]
async fn verify_in_a_plain_checkout_reads_its_own_chunks() {
    assert_sqlite_backend();
    let layout = linked_worktree_layout();
    std::fs::write(layout.main.join("m.rs"), "fn m() {}\n").unwrap();
    seed_chunk(&layout.main.join(".codescout/embeddings"), "proj", "m.rs").await;

    let r = verify(&layout.main).await;

    assert_eq!(r["project_id"], "proj", "{r}");
    assert!(r.get("main_project_id").is_none(), "{r}");
    assert_eq!(r["verdict"], "complete", "{r}");
}

/// Would fail if: verify reads the worktree's own name (nothing is stored there), the
/// delta alone (`clean.rs` is missing), or main without the exclusions (`deleted.rs`
/// is an orphan).
#[tokio::test]
async fn verify_in_a_linked_worktree_covers_main_minus_dirty_plus_delta() {
    assert_sqlite_backend();
    let layout = linked_worktree_layout();
    let store = layout.main.join(".codescout/embeddings");
    std::fs::write(layout.wt.join("clean.rs"), "fn clean() {}\n").unwrap();
    std::fs::write(layout.wt.join("edited.rs"), "fn edited() {}\n").unwrap();
    for file in ["clean.rs", "edited.rs", "deleted.rs"] {
        seed_chunk(&store, "proj", file).await;
    }
    seed_chunk(&store, "proj@wtname", "edited.rs").await;
    record_dirty(&layout.wt, &["deleted.rs", "edited.rs"]);

    let r = verify(&layout.wt).await;

    assert_eq!(r["project_id"], "proj@wtname", "{r}");
    assert_eq!(r["main_project_id"], "proj", "{r}");
    assert_eq!(r["expected_files"], 2, "{r}");
    assert_eq!(r["stored_files"], 2, "{r}");
    assert_eq!(r["orphan_count"], 0, "{r}");
    assert_eq!(r["verdict"], "complete", "{r}");
}

/// Would fail if: main's older copy of a dirty file counted as coverage. The search
/// excludes it, so with no delta chunk the file cannot be found at all.
#[tokio::test]
async fn verify_reports_a_dirty_file_the_delta_lacks_though_main_holds_it() {
    assert_sqlite_backend();
    let layout = linked_worktree_layout();
    let store = layout.main.join(".codescout/embeddings");
    std::fs::write(layout.wt.join("clean.rs"), "fn clean() {}\n").unwrap();
    std::fs::write(layout.wt.join("edited.rs"), "fn edited() {}\n").unwrap();
    seed_chunk(&store, "proj", "clean.rs").await;
    seed_chunk(&store, "proj", "edited.rs").await;
    record_dirty(&layout.wt, &["edited.rs"]);

    let r = verify(&layout.wt).await;

    assert_eq!(r["missing_sample"], json!(["edited.rs"]), "{r}");
    assert_ne!(r["verdict"], "complete", "{r}");
}

/// A real repo with `a.rs` and `b.rs` committed, main's index sidecar at that commit,
/// and a real linked worktree of it. The approximate changed set needs git.
fn real_linked_worktree() -> Layout {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("proj");
    let wt = dir.path().join("wt");
    std::fs::create_dir_all(main.join(".codescout")).unwrap();
    std::fs::write(main.join(".codescout/project.toml"), project_toml("proj")).unwrap();
    let repo = git2::Repository::init(&main).unwrap();
    std::fs::write(main.join(".gitignore"), ".codescout/\n").unwrap();
    std::fs::write(main.join("a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(main.join("b.rs"), "fn b() {}\n").unwrap();
    let mut index = repo.index().unwrap();
    for file in [".gitignore", "a.rs", "b.rs"] {
        index.add_path(Path::new(file)).unwrap();
    }
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = git2::Signature::now("t", "t@e").unwrap();
    repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
        .unwrap();
    crate::retrieval::index_state::write_index_state(&main).unwrap();
    repo.worktree(WORKTREE_NAME, &wt, None).unwrap();
    std::fs::create_dir_all(wt.join(".codescout")).unwrap();
    std::fs::write(wt.join(".codescout/project.toml"), project_toml("proj-wt")).unwrap();
    Layout {
        _dir: dir,
        main,
        wt,
    }
}

#[tokio::test]
async fn verify_inherits_main_ignores_until_the_worktree_sets_patterns() {
    assert_sqlite_backend();
    let layout = real_linked_worktree();
    let main_toml = layout.main.join(".codescout/project.toml");
    let worktree_toml = layout.wt.join(".codescout/project.toml");
    std::fs::write(
        &main_toml,
        format!(
            "{}\n[ignored_paths]\npatterns = [\"b.rs\"]\n",
            project_toml("proj")
        ),
    )
    .unwrap();
    let ctx = ctx_for(&layout.wt).await;

    let report = IndexVerify.call(json!({}), &ctx).await.unwrap();
    assert_eq!(report["missing_sample"], json!(["a.rs"]), "{report}");

    // The same server must use main's changes even when the worktree file stays put.
    std::fs::write(
        &main_toml,
        format!(
            "{}\n[ignored_paths]\npatterns = [\"a.rs\"]\n",
            project_toml("proj")
        ),
    )
    .unwrap();
    let report = IndexVerify.call(json!({}), &ctx).await.unwrap();
    assert_eq!(report["missing_sample"], json!(["b.rs"]), "{report}");

    std::fs::write(
        &worktree_toml,
        format!(
            "{}\n[ignored_paths]\npatterns = []\n",
            project_toml("proj-wt")
        ),
    )
    .unwrap();
    let report = verify(&layout.wt).await;
    assert_eq!(
        report["missing_sample"],
        json!(["a.rs", "b.rs"]),
        "{report}"
    );
}

/// A worktree with no delta index: the search answers from main minus the changed files,
/// so verify reports exactly the changed file as missing.
#[tokio::test]
async fn verify_without_a_delta_covers_main_minus_the_changed_files() {
    assert_sqlite_backend();
    let layout = real_linked_worktree();
    let store = layout.main.join(".codescout/embeddings");
    seed_chunk(&store, "proj", "a.rs").await;
    seed_chunk(&store, "proj", "b.rs").await;
    std::fs::write(layout.wt.join("b.rs"), "fn b() { 1; }\n").unwrap();

    let r = verify(&layout.wt).await;

    assert_eq!(r["stored_files"], 1, "{r}");
    assert_eq!(r["missing_sample"], json!(["b.rs"]), "{r}");
    assert_eq!(r["orphan_count"], 0, "{r}");
}

/// A worktree searches its own memories and main's, so coverage is checked over both: a topic
/// is covered by either checkout's point, and a topic only main holds is not an orphan.
#[tokio::test]
async fn verify_in_a_linked_worktree_covers_memories_from_both_checkouts() {
    assert_sqlite_backend();
    let layout = linked_worktree_layout();
    let own_key = format!("proj@{WORKTREE_NAME}");
    for (root, topic) in [
        (&layout.wt, "gotchas"),
        (&layout.wt, "branch-only"),
        (&layout.main, "gotchas"),
        (&layout.main, "main-only"),
    ] {
        let memories = root.join(".codescout/memories");
        std::fs::create_dir_all(&memories).unwrap();
        std::fs::write(memories.join(format!("{topic}.md")), "text\n").unwrap();
    }
    for (root, key, title) in [
        (&layout.main, "proj", "gotchas"),
        (&layout.main, "proj", "main-only"),
        (&layout.wt, own_key.as_str(), "branch-only"),
    ] {
        seed_memory(root, key, title).await;
    }

    let r = verify(&layout.wt).await;

    assert_eq!(r["memories"]["on_disk"], 3, "{r}");
    assert_eq!(r["memories"]["in_store"], 3, "{r}");
    assert_eq!(r["memories"]["missing_count"], 0, "{r}");
    assert_eq!(r["memories"]["orphan_count"], 0, "{r}");

    // One name can have two files here, so the texts are compared from the main checkout only.
    std::fs::write(
        layout.main.join(".codescout/memories/gotchas.md"),
        "merged\n",
    )
    .unwrap();
    let r = verify(&layout.wt).await;
    assert_eq!(r["memories"]["stale_count"], json!(null), "{r}");
    let main = verify(&layout.main).await;
    assert_eq!(main["memories"]["stale_count"], 1, "{main}");
    assert_eq!(
        main["memories"]["stale_sample"],
        json!(["gotchas"]),
        "{main}"
    );
}

#[tokio::test]
async fn verify_in_a_linked_worktree_scopes_its_orphan_memory_hint() {
    assert_sqlite_backend();
    let layout = linked_worktree_layout();
    let own_key = format!("proj@{WORKTREE_NAME}");
    for (root, key, title) in [
        (&layout.main, "proj", "main-orphan"),
        (&layout.wt, own_key.as_str(), "branch-orphan"),
    ] {
        seed_memory(root, key, title).await;
    }

    let main_memories = layout.main.join(".codescout/memories");
    std::fs::create_dir_all(&main_memories).unwrap();
    std::fs::write(main_memories.join("main-missing.md"), "text\n").unwrap();

    let report = verify(&layout.wt).await;
    let memories = &report["memories"];
    assert_eq!(
        memories["missing_sample"],
        json!(["main-missing"]),
        "{report}"
    );
    assert_eq!(memories["orphan_count"], 2, "{report}");
    assert_eq!(
        memories["orphan_sample"],
        json!(["branch-orphan", "main-orphan"]),
        "{report}"
    );
    let hint = memories["hint"].as_str().unwrap();
    assert!(
        hint.contains("codescout index --verify") && hint.contains("main checkout"),
        "{hint}"
    );
    assert!(!hint.contains("memory(action='delete'"), "{hint}");
    assert!(!hint.contains("migrate-memories --in-place"), "{hint}");

    let main_report = verify(&layout.main).await;
    let memories = &main_report["memories"];
    assert_eq!(
        memories["orphan_sample"],
        json!(["main-orphan"]),
        "{main_report}"
    );
    let hint = memories["hint"].as_str().unwrap();
    assert!(hint.contains("memory(action='delete'"), "{hint}");
    assert!(hint.contains("migrate-memories --in-place"), "{hint}");
}

/// Delta chunks with no recorded dirty paths: the search warns that main may serve stale
/// copies, so verify must not report that state without the warning.
#[tokio::test]
async fn verify_carries_the_searchs_warning_for_a_delta_without_a_dirty_record() {
    assert_sqlite_backend();
    let layout = linked_worktree_layout();
    let store = layout.main.join(".codescout/embeddings");
    std::fs::write(layout.wt.join("a.rs"), "fn a() {}\n").unwrap();
    seed_chunk(&store, "proj", "a.rs").await;
    seed_chunk(&store, "proj@wtname", "a.rs").await;
    record_dirty(&layout.wt, &[]);

    let r = verify(&layout.wt).await;

    assert!(
        r["worktree_state_warning"]
            .as_str()
            .is_some_and(|w| w.contains("proj@wtname")),
        "{r}"
    );
}
