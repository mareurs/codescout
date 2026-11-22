//! `context` with a `topic` at scope `project` over an opted-in checkout with a derived vector store
//! (E5a-R9): the candidates are the old ids of the derived hits, in hit order, and the graph ranking
//! after them is the old catalog's, unchanged. Each test builds a temp project that is its own
//! opted-in git repository, stages vectors straight into an [`InMemoryDerivedStore`], and gives the
//! old catalog rows for the documents so the old ids resolve.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::call;
use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
use crate::librarian::artifact_store::ArtifactVectorStore;
use crate::librarian::catalog::artifact::{self, TestArtifactRowBuilder};
use crate::librarian::catalog::{chunk, Catalog};
use crate::librarian::derived::reader::open_fresh;
use crate::librarian::derived::testkit::opted_in;
use crate::librarian::derived_vectors::test_support::{
    InMemoryDerivedFactory, InMemoryDerivedStore,
};
use crate::librarian::derived_vectors::{DerivedVector, DerivedVectorStore};
use crate::librarian::embedding::EmbeddingService;
use crate::librarian::tools::find_derived::find_derived_tests::md;
use crate::librarian::tools::testfixture::{id_at, plain};
use crate::librarian::tools::{TestToolContextBuilder, ToolContext};
use crate::librarian::workspace::Root;

/// Substring of no title or topic: a call that fell to the title/topic fallback finds nothing.
const TOPIC: &str = "zzz-matches-no-title-or-topic-zzz";

/// Embeds every text as the unit vector of axis 0: the query is `[1, 0]`.
struct QueryEmbedder;

#[async_trait::async_trait]
impl codescout_embed::Embedder for QueryEmbedder {
    fn dimensions(&self) -> usize {
        2
    }
    async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<codescout_embed::Embedding>> {
        Ok(texts.iter().map(|_| vec![1.0, 0.0]).collect())
    }
}

/// A vector at distance `d` (0 to 1) from the query.
fn near(d: f32) -> Vec<f32> {
    vec![1.0 - d, 0.0]
}

fn embedding() -> Arc<EmbeddingService> {
    Arc::new(EmbeddingService::new(Arc::new(QueryEmbedder)))
}

/// The old catalog row of `rel` under `root`, its path where the file is.
fn old_row(root: &Path, rel: &str) -> artifact::ArtifactRow {
    TestArtifactRowBuilder::new(&id_at(root, rel))
        .with_abs_path(root.join(rel))
        .with_kind("spec")
        .with_title(rel)
        .build()
}

fn chunk_ids(root: &Path, rel: &str) -> Vec<String> {
    let fresh = open_fresh(root).unwrap();
    let mut stmt = fresh
        .conn
        .prepare("SELECT chunk_id FROM chunk WHERE rel_path = ?1 ORDER BY chunk_ix")
        .unwrap();
    let ids = stmt
        .query_map([rel], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    ids
}

struct Fx {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    ctx: ToolContext,
}

/// An opted-in checkout of `files`, its old catalog holding a row for each of `old`, and a derived
/// store holding, for each `(rel, distance)` of `staged`, every chunk of `rel` at that distance.
/// No old artifact store: a call that fell to the old semantic path is refused for the missing
/// backend, so an answer is the derived path's.
async fn fx(files: &[(&str, &str)], old: &[&str], staged: &[(&str, f32)]) -> Fx {
    let (tmp, root) = opted_in(files);
    let cat = Catalog::open_in_memory().unwrap();
    for rel in old {
        artifact::upsert(&cat, &old_row(&root, rel)).unwrap();
    }
    let store = Arc::new(InMemoryDerivedStore::new());
    for (rel, d) in staged {
        let ids = chunk_ids(&root, rel);
        assert!(!ids.is_empty(), "precondition: {rel} has chunks");
        let v = near(*d);
        let items: Vec<DerivedVector<'_>> = ids
            .iter()
            .map(|id| DerivedVector {
                chunk_id: id,
                rel_path: rel,
                vector: &v,
            })
            .collect();
        store.upsert(&items).await.unwrap();
    }
    let ctx = TestToolContextBuilder::new(cat)
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .with_derived_reads()
        .with_embedding(embedding())
        .with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(store)))
        .build();
    Fx {
        _tmp: tmp,
        root,
        ctx,
    }
}

fn included(v: &Value) -> Vec<String> {
    v["included_ids"]
        .as_array()
        .unwrap_or_else(|| panic!("no included_ids: {v}"))
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

/// The topic's candidates are the derived hits' old ids, nearest first: the nearest document leads
/// the pack, whatever its path sorts to, and the field naming dropped hits is present and zero.
// mutation: read the old catalog's semantic path (refused here: no artifact store); sort the derived
// hits by path; build the candidates from the derived ids instead of the old ones.
#[tokio::test]
async fn topic_candidates_come_from_the_derived_vectors_when_opted_in() {
    let doc = |t: &str| md("spec", "active", t, "");
    let fx = fx(
        &[
            ("docs/a.md", &doc("A")),
            ("docs/b.md", &doc("B")),
            ("docs/c.md", &doc("C")),
        ],
        &["docs/a.md", "docs/b.md", "docs/c.md"],
        &[("docs/c.md", 0.1), ("docs/a.md", 0.2), ("docs/b.md", 0.3)],
    )
    .await;

    let v = call(&fx.ctx, json!({"topic": TOPIC, "max_tokens": 5000}))
        .await
        .unwrap();
    assert_eq!(
        included(&v),
        [
            id_at(&fx.root, "docs/c.md"),
            id_at(&fx.root, "docs/a.md"),
            id_at(&fx.root, "docs/b.md")
        ],
        "{v}"
    );
    assert_eq!(v["derived_candidates_without_old_id"], json!(0), "{v}");
    assert_eq!(v["overflow"]["candidates"], json!(3), "{v}");
}

/// A derived hit the old catalog holds no row for is dropped and counted, and the rest of the pack
/// is as it would be.
// mutation: keep the hit in the pack (it has no row to pack: `candidates` would count it); drop it
// without counting it; count every hit.
#[tokio::test]
async fn a_derived_hit_with_no_old_id_is_dropped_and_counted() {
    let doc = |t: &str| md("spec", "active", t, "");
    let fx = fx(
        &[
            ("docs/a.md", &doc("A")),
            ("docs/b.md", &doc("B")),
            ("docs/c.md", &doc("C")),
        ],
        // The nearest document, c.md, has no old row.
        &["docs/a.md", "docs/b.md"],
        &[("docs/c.md", 0.1), ("docs/a.md", 0.2), ("docs/b.md", 0.3)],
    )
    .await;

    let v = call(&fx.ctx, json!({"topic": TOPIC, "max_tokens": 5000}))
        .await
        .unwrap();
    assert_eq!(
        included(&v),
        [id_at(&fx.root, "docs/a.md"), id_at(&fx.root, "docs/b.md")],
        "{v}"
    );
    assert_eq!(v["derived_candidates_without_old_id"], json!(1), "{v}");
    assert_eq!(v["overflow"]["candidates"], json!(2), "{v}");
}

/// The old-path context over `files`, with the old artifact store holding one chunk per file at
/// the vector of its position: `derived_reads` gives it the checkout's derived index (an opted-in
/// repository, but no derived vector store), without it it is a context that has not opted in.
async fn old_path_ctx(root: &Path, files: &[&str], derived_reads: bool) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    let store = InMemoryArtifactStore::default();
    for (i, rel) in files.iter().enumerate() {
        let row = old_row(root, rel);
        artifact::upsert(&cat, &row).unwrap();
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
        let chunks =
            chunk::replace_chunks(&cat, &row.id, &chunk::build_chunks(&row.id, &text, 2048, 0))
                .unwrap();
        for c in &chunks {
            store
                .upsert(
                    &root.to_string_lossy(),
                    &c.chunk_id,
                    &c.artifact_id,
                    // Off the query's axis by a distance of its own: the old store ranks by
                    // cosine, which ties every vector on one axis.
                    &[1.0, 0.1 * (i + 1) as f32],
                )
                .await
                .unwrap();
        }
    }
    let mut b = TestToolContextBuilder::new(cat)
        .with_root(Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(Arc::new(plain(root)))
        .with_embedding(embedding())
        .with_artifact_store(Arc::new(store));
    if derived_reads {
        b = b.with_derived_reads();
    }
    b.build()
}

/// Without a derived vector store (or without the opt-in) the topic path is the base's: the same
/// bytes as a context that never had derived reads, and no new field.
// mutation: take the derived path whenever the checkout is opted in, whatever the context holds;
// add the new field to every response.
#[tokio::test]
async fn not_opted_in_context_is_byte_identical_to_the_base() {
    let doc = |t: &str| md("spec", "active", t, "");
    let (_tmp, root) = opted_in(&[("docs/a.md", &doc("A")), ("docs/b.md", &doc("B"))]);
    let files = ["docs/a.md", "docs/b.md"];

    let base = old_path_ctx(&root, &files, false).await;
    let no_vectors = old_path_ctx(&root, &files, true).await;
    let args = json!({"topic": TOPIC, "max_tokens": 5000});
    let want = call(&base, args.clone()).await.unwrap();
    let got = call(&no_vectors, args).await.unwrap();

    assert_eq!(
        included(&want).len(),
        2,
        "precondition: the old path packs both: {want}"
    );
    assert!(want.get("derived_candidates_without_old_id").is_none());
    assert_eq!(
        serde_json::to_vec(&got).unwrap(),
        serde_json::to_vec(&want).unwrap()
    );
}
