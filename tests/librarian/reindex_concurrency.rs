use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use anyhow::Result;
use codescout::librarian::{
    current_project::CurrentProject,
    derived_vectors::{DerivedVector, DerivedVectorStore, DerivedVectorsFactory, DistanceMetric},
    embedding::EmbeddingService,
    tools::{reindex, ToolContext},
    workspace::{Root, WorkspaceConfig},
};
use codescout_embed::Embedder;
use parking_lot::Mutex;
use serde_json::json;
use tempfile::TempDir;

const ARTIFACT_COUNT: usize = 70;

/// An embedder that records how many `embed` calls overlap. Each call yields to the scheduler a
/// number of times that shrinks with the batch's first artifact index, so a later batch can finish
/// before an earlier one: completion order differs from submission order, and a result filed under
/// the wrong chunk shows up as a wrong vector. Any batch containing `spec-03.md` fails so the
/// batched embedder's per-item fallback is exercised too, leaving only `spec-03.md` failed.
#[derive(Default)]
struct ConcurrentEmbedder {
    active: AtomicUsize,
    peak: AtomicUsize,
    calls: AtomicUsize,
}

#[async_trait::async_trait]
impl Embedder for ConcurrentEmbedder {
    fn dimensions(&self) -> usize {
        4
    }

    async fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        // The probe the service sends after a failure, to tell a refused text from a dead embedder.
        if !texts.iter().any(|text| text.contains("spec-")) {
            return Ok(vec![vec![1.0, 0.0, 0.0, 0.0]; texts.len()]);
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(active, Ordering::SeqCst);
        let indices: Vec<usize> = texts
            .iter()
            .map(|text| {
                (0..ARTIFACT_COUNT)
                    .find(|index| text.contains(&format!("spec-{index:02}.md")))
                    .unwrap()
            })
            .collect();
        for _ in 0..(ARTIFACT_COUNT - indices[0]) {
            tokio::task::yield_now().await;
        }
        self.active.fetch_sub(1, Ordering::SeqCst);
        if indices.contains(&3) {
            anyhow::bail!("one remote request failed");
        }
        Ok(indices
            .into_iter()
            .map(|index| vec![1.0, index as f32, 0.0, 0.0])
            .collect())
    }
}

/// A derived vector store that keeps what it is given: the vector and the file of each chunk.
#[derive(Default)]
struct RecordingStore {
    vectors: Mutex<HashMap<String, (String, Vec<f32>)>>,
}

#[async_trait::async_trait]
impl DerivedVectorStore for RecordingStore {
    fn store_id(&self) -> String {
        "recording".to_string()
    }

    fn max_knn_k(&self) -> usize {
        10
    }

    async fn upsert(&self, items: &[DerivedVector<'_>]) -> Result<()> {
        let mut vectors = self.vectors.lock();
        for item in items {
            assert!(vectors
                .insert(
                    item.chunk_id.to_string(),
                    (item.rel_path.to_string(), item.vector.to_vec())
                )
                .is_none());
        }
        Ok(())
    }

    async fn remove(&self, chunk_ids: &[String]) -> Result<()> {
        let mut vectors = self.vectors.lock();
        for id in chunk_ids {
            vectors.remove(id);
        }
        Ok(())
    }

    async fn knn(&self, _query: &[f32], _k: usize) -> Result<Vec<(String, f32)>> {
        Ok(Vec::new())
    }

    async fn stored_ids(&self) -> Result<Vec<String>> {
        Ok(self.vectors.lock().keys().cloned().collect())
    }

    async fn dimension(&self) -> Result<Option<usize>> {
        Ok(None)
    }

    async fn recreate(&self, _dim: usize) -> Result<()> {
        self.vectors.lock().clear();
        Ok(())
    }

    fn metric(&self) -> DistanceMetric {
        DistanceMetric::L2
    }
}

struct OneStore(Arc<RecordingStore>);

impl DerivedVectorsFactory for OneStore {
    fn for_checkout(&self, _root: &std::path::Path) -> Result<Arc<dyn DerivedVectorStore>> {
        Ok(self.0.clone())
    }
}

#[tokio::test]
async fn a_service_set_to_eight_runs_eight_requests_and_keeps_chunk_identity() {
    assert_reindex_concurrency(Some(8), 8).await;
}

#[tokio::test]
async fn the_default_service_keeps_one_request_in_flight() {
    // Load-bearing: this service is built WITHOUT `with_concurrency`, which is the state every
    // existing caller is in. It is what proves the default is the sequential loop, not merely
    // that `with_concurrency(1)` is.
    assert_reindex_concurrency(None, 1).await;
}

#[tokio::test]
async fn a_service_set_to_zero_runs_one_request_in_flight() {
    assert_reindex_concurrency(Some(0), 1).await;
}

/// Make `root` a git repository that has opted in to the derived index: its `.gitignore` carries
/// the catalog's ignore line and is committed alone.
fn opt_in(root: &std::path::Path) {
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .args([
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(root)
            .status()
            .expect("git runs");
        assert!(status.success(), "git {args:?} failed");
    };
    git(&["init", "--quiet"]);
    std::fs::write(root.join(".gitignore"), "/.codescout/derived.db*\n").unwrap();
    git(&["add", "--", ".gitignore"]);
    git(&["commit", "--quiet", "-m", "opt in"]);
}

async fn assert_reindex_concurrency(set_to: Option<usize>, expected_peak: usize) {
    let temp = TempDir::new().unwrap();
    let root = std::fs::canonicalize(temp.path()).unwrap();
    std::fs::create_dir_all(root.join("docs/specs")).unwrap();
    let body = "word ".repeat(300);
    for index in 0..ARTIFACT_COUNT {
        let name = format!("spec-{index:02}.md");
        std::fs::write(
            root.join("docs/specs").join(&name),
            format!("# {name}\n{body}\n"),
        )
        .unwrap();
    }
    opt_in(&root);
    let embedder = Arc::new(ConcurrentEmbedder::default());
    let store = Arc::new(RecordingStore::default());
    let service = EmbeddingService::new(embedder.clone());
    let service = match set_to {
        Some(n) => service.with_concurrency(n),
        None => service,
    };
    let ctx = ToolContext {
        workspace: Arc::new(WorkspaceConfig {
            roots: vec![Root {
                name: "r".into(),
                path: root.clone(),
            }],
            ignore: vec![],
            rules: vec![],
            umbrellas: vec![],
        }),
        rules: Arc::new(vec![]),
        embedding: Some(Arc::new(service)),
        derived_vectors: Some(Arc::new(OneStore(store.clone()))),
        current_project: Some(Arc::new(CurrentProject {
            abs_path: root.clone(),
            git_root: root.clone(),
            main_root: None,
            umbrella: None,
        })),
        lsp: codescout::lsp::MockLspProvider::with_client(codescout::lsp::MockLspClient::default()),
        progress: None,
        tool_timeout_secs: codescout::config::project::DEFAULT_TOOL_TIMEOUT_SECS,
        write_lock_timeout_secs: codescout::config::project::DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
    };

    let result = reindex::call(&ctx, json!({"scope": "project"}))
        .await
        .unwrap();

    assert_eq!(embedder.peak.load(Ordering::SeqCst), expected_peak);
    assert_eq!(embedder.active.load(Ordering::SeqCst), 0);
    let calls = embedder.calls.load(Ordering::SeqCst);
    assert!(
        calls < ARTIFACT_COUNT,
        "short chunks must be batched into fewer embed() calls than chunks: calls={calls}"
    );
    let derived = &result["derived_embed"];
    assert_eq!(derived["chunks"], 70, "{result}");
    assert_eq!(derived["embedded"], 69, "{result}");
    assert_eq!(derived["error_count"], 1, "{result}");
    // Every vector is filed under the chunk it was made from, whatever order the requests finished
    // in: the embedder's vector tells the index of the file it embedded, and the store records the
    // file of each chunk. The failed request left its chunk without a vector.
    let vectors = store.vectors.lock();
    assert_eq!(vectors.len(), 69);
    let mut seen = std::collections::BTreeSet::new();
    for (rel_path, vector) in vectors.values() {
        let index: usize = rel_path
            .strip_prefix("docs/specs/spec-")
            .unwrap()
            .strip_suffix(".md")
            .unwrap()
            .parse()
            .unwrap();
        assert_ne!(index, 3, "the failed request stored a vector");
        assert_eq!(*vector, vec![1.0, index as f32, 0.0, 0.0], "{rel_path}");
        seen.insert(index);
    }
    assert_eq!(seen.len(), 69);
}
