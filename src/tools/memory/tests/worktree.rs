//! Semantic memory in a linked git worktree. The checkout reads its own points and the main
//! checkout's; it writes its own, and a remembered fact goes to main, where it outlives the
//! worktree. docs/boxes/quality/bugs/2026-12-08-memory-recall-in-a-linked-worktree-returns-nothing-because.md

use super::*;
use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
use crate::memory::semantic_store::{MemoryFilter, SemanticMemoryStore};
use crate::retrieval::embedder::DenseEmbedder;
use crate::retrieval::memory_payload::{point_id_for, SemanticMemory};

const MAIN: &str = "proj";
const OWN: &str = "proj@wtname";

/// `<tmp>/proj` (main, project `proj`) and `<tmp>/wt`, a linked worktree of it with no
/// `project.toml`, as a real worktree has none. One store stands for both, as Qdrant does.
async fn worktree_ctx() -> (
    tempfile::TempDir,
    ToolContext,
    Arc<InMemorySemanticMemoryStore>,
) {
    let dir = tempdir().unwrap();
    let main = dir.path().join("proj");
    let wt = dir.path().join("wt");
    let meta = main.join(".git/worktrees/wtname");
    std::fs::create_dir_all(&meta).unwrap();
    std::fs::write(meta.join("HEAD"), "ref: refs/heads/feature\n").unwrap();
    std::fs::create_dir_all(main.join(".codescout")).unwrap();
    std::fs::write(
        main.join(".codescout/project.toml"),
        "[project]\nname = \"proj\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(wt.join(".codescout")).unwrap();
    std::fs::write(wt.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();

    let agent = Agent::new(Some(wt)).await.unwrap();
    agent.set_code_search_for_test(
        Arc::new(NoCodeSearch) as Arc<dyn crate::retrieval::search::CodeChunkSearch>
    );
    agent
        .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .expect("set embedder");
    let store = Arc::new(InMemorySemanticMemoryStore::new());
    agent
        .set_semantic_memory_store_for_test(store.clone() as Arc<dyn SemanticMemoryStore>)
        .map_err(|_| ())
        .expect("set store");
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    (dir, ctx, store)
}

async fn seed(
    store: &InMemorySemanticMemoryStore,
    key: &str,
    bucket: &str,
    title: &str,
    text: &str,
) {
    let memory = SemanticMemory {
        project_id: key.into(),
        bucket: bucket.into(),
        title: title.into(),
        content: text.into(),
        anchors: Vec::new(),
        created_at: "0".into(),
        updated_at: "0".into(),
    };
    store
        .upsert(&memory, &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])
        .await
        .unwrap();
}

/// `(title, content)` of every point filed under `key`, sorted.
async fn under(store: &InMemorySemanticMemoryStore, key: &str) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = store
        .list(key, MemoryFilter::default())
        .await
        .unwrap()
        .into_iter()
        .map(|h| (h.memory.title, h.memory.content))
        .collect();
    rows.sort();
    rows
}

async fn recall(ctx: &ToolContext) -> Value {
    Memory
        .call(json!({ "action": "read", "query": "anything" }), ctx)
        .await
        .unwrap()
}

fn contents(answer: &Value) -> Vec<String> {
    let mut all: Vec<String> = answer["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["content"].as_str().unwrap().to_string())
        .collect();
    all.sort();
    all
}

fn row(title: &str, content: &str) -> (String, String) {
    (title.to_string(), content.to_string())
}

#[tokio::test]
async fn recall_finds_the_main_checkouts_memories() {
    let (_dir, ctx, store) = worktree_ctx().await;
    seed(&store, MAIN, "structured", "gotchas", "main gotcha").await;

    assert_eq!(contents(&recall(&ctx).await), vec!["main gotcha"]);
}

/// Would fail if: both copies of a topic were returned, or main's won.
#[tokio::test]
async fn a_worktree_point_hides_mains_point_of_the_same_title() {
    let (_dir, ctx, store) = worktree_ctx().await;
    seed(&store, MAIN, "structured", "gotchas", "main gotcha").await;
    seed(&store, MAIN, "structured", "conventions", "main convention").await;
    seed(&store, OWN, "structured", "gotchas", "branch gotcha").await;

    assert_eq!(
        contents(&recall(&ctx).await),
        vec!["branch gotcha", "main convention"]
    );
}

#[tokio::test]
async fn a_topic_write_and_delete_in_a_worktree_leave_mains_point_alone() {
    let (_dir, ctx, store) = worktree_ctx().await;
    seed(&store, MAIN, "structured", "gotchas", "main gotcha").await;

    Memory
        .call(
            json!({ "action": "write", "topic": "gotchas", "content": "branch gotcha" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(
        under(&store, MAIN).await,
        vec![row("gotchas", "main gotcha")]
    );
    assert_eq!(
        under(&store, OWN).await,
        vec![row("gotchas", "branch gotcha")]
    );

    Memory
        .call(json!({ "action": "delete", "topic": "gotchas" }), &ctx)
        .await
        .unwrap();
    assert_eq!(
        under(&store, MAIN).await,
        vec![row("gotchas", "main gotcha")]
    );
    assert_eq!(under(&store, OWN).await, Vec::new());
}

/// A remembered fact has no file for git to carry back, so it goes to main and the
/// answer says so.
#[tokio::test]
async fn remember_in_a_worktree_files_the_fact_in_main() {
    let (_dir, ctx, store) = worktree_ctx().await;

    let answer = Memory
        .call(
            json!({ "action": "remember", "content": "a fact", "title": "t" }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(under(&store, MAIN).await, vec![row("t", "a fact")]);
    assert_eq!(under(&store, OWN).await, Vec::new());
    assert!(answer.to_string().contains(MAIN), "{answer}");
}

/// The topic bucket mirrors files of this checkout, so it never goes to main.
#[tokio::test]
async fn remember_into_the_topic_bucket_stays_in_the_worktree() {
    let (_dir, ctx, store) = worktree_ctx().await;

    Memory
        .call(
            json!({ "action": "remember", "content": "x", "title": "t", "bucket": "structured" }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(under(&store, MAIN).await, Vec::new());
    assert_eq!(under(&store, OWN).await, vec![row("t", "x")]);
}

#[tokio::test]
async fn forget_removes_a_fact_from_main_but_never_mains_topic() {
    let (_dir, ctx, store) = worktree_ctx().await;
    seed(&store, MAIN, "unstructured", "t", "a fact").await;
    seed(&store, MAIN, "structured", "gotchas", "main gotcha").await;

    let fact = point_id_for(MAIN, "unstructured", "t").to_string();
    Memory
        .call(json!({ "action": "forget", "id": fact }), &ctx)
        .await
        .unwrap();
    assert_eq!(
        under(&store, MAIN).await,
        vec![row("gotchas", "main gotcha")]
    );

    let topic = point_id_for(MAIN, "structured", "gotchas").to_string();
    let refused = Memory
        .call(json!({ "action": "forget", "id": topic }), &ctx)
        .await;
    assert!(
        refused.is_err_and(|e| e.to_string().contains("main checkout")),
        "forgetting main's topic from a worktree must be refused by name"
    );
    assert_eq!(
        under(&store, MAIN).await,
        vec![row("gotchas", "main gotcha")]
    );
}

#[tokio::test]
async fn a_worktree_session_gets_mains_preferences() {
    let (_dir, ctx, store) = worktree_ctx().await;
    seed(&store, MAIN, "preferences", "tone", "be brief").await;

    let mut draft = String::new();
    crate::prompts::builders::append_preferences_section(&ctx.agent, None, &mut draft).await;

    assert!(draft.contains("be brief"), "{draft}");
}

/// An empty answer names both stores it searched.
#[tokio::test]
async fn a_zero_hit_in_a_worktree_names_both_stores() {
    let (_dir, ctx, _store) = worktree_ctx().await;

    let answer = recall(&ctx).await;

    let note = answer["note"].as_str().unwrap();
    assert!(note.contains(OWN) && note.contains("`proj`"), "{note}");
}

/// The code index is keyed by main's name; the worktree's directory name has no chunks.
#[tokio::test]
async fn a_topic_write_looks_for_anchors_in_mains_code_index() {
    struct Recording(Arc<std::sync::Mutex<Vec<String>>>);
    #[async_trait::async_trait]
    impl crate::retrieval::search::CodeChunkSearch for Recording {
        async fn search_code(
            &self,
            project_id: &str,
            _query: &str,
            _opts: crate::retrieval::search::SearchOpts,
        ) -> anyhow::Result<Vec<crate::retrieval::search::Hit>> {
            self.0.lock().unwrap().push(project_id.to_string());
            Ok(Vec::new())
        }
    }
    let (_dir, ctx, _store) = worktree_ctx().await;
    let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
    ctx.agent
        .set_code_search_for_test(Arc::new(Recording(asked.clone()))
            as Arc<dyn crate::retrieval::search::CodeChunkSearch>);

    Memory
        .call(
            json!({ "action": "write", "topic": "gotchas", "content": "text" }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(*asked.lock().unwrap(), vec![MAIN.to_string()]);
}

/// Under sqlite-vec each checkout has its own database, so main's points come from main's
/// directory.
#[tokio::test]
async fn under_sqlite_main_is_read_from_the_main_checkouts_directory() {
    use crate::memory::sqlite_semantic_store::SqliteVecSemanticMemoryStore;
    use crate::retrieval::code_store::VectorBackend;
    let (dir, ctx, _unused) = worktree_ctx().await;
    // An agent with no test store, so the sqlite arm builds real ones.
    let agent = Agent::new(Some(dir.path().join("wt"))).await.unwrap();
    drop(ctx);
    let dir_for = |root: Option<&std::path::Path>| Ok(root.unwrap().join(".codescout/embeddings"));
    let point = SemanticMemory {
        project_id: MAIN.into(),
        bucket: "structured".into(),
        title: "gotchas".into(),
        content: "main gotcha".into(),
        anchors: Vec::new(),
        created_at: "0".into(),
        updated_at: "0".into(),
    };
    SqliteVecSemanticMemoryStore::at(dir.path().join("proj/.codescout/embeddings"))
        .upsert(&point, &[1.0, 0.0])
        .await
        .unwrap();

    let keys = agent.checkout_keys(None, None).await.unwrap();
    let own = agent
        .semantic_memory_store_for_backend(VectorBackend::SqliteVec, None, dir_for)
        .await
        .unwrap();
    let memory = agent
        .checkout_memory_over(VectorBackend::SqliteVec, own, keys, None, dir_for)
        .await
        .unwrap();
    let hits = memory.search(&[1.0, 0.0], 5, None).await.unwrap();

    let contents: Vec<&str> = hits.iter().map(|h| h.memory.content.as_str()).collect();
    assert_eq!(contents, vec!["main gotcha"]);
}
