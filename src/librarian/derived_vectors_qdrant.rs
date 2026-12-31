//! Qdrant backend of the derived vector store (E5a-R5): ONE collection per checkout root, named
//! `{prefix}{basename}_{hash}` with `prefix` = `config.collection(DERIVED_COLLECTION_PREFIX)`,
//! cosine, created lazily at the first upsert with that batch's dimension. Constructing the store
//! neither connects nor creates anything.

use anyhow::Context;
use async_trait::async_trait;
use qdrant_client::qdrant::{
    DeletePointsBuilder, PayloadIncludeSelector, PointId, PointStruct, PointsIdsList,
    ScrollPointsBuilder, Value,
};
use std::collections::HashMap;

use super::derived_vectors::{
    artifact_collection_name, DerivedVector, DerivedVectorStore, DistanceMetric, StoreUnreachable,
};
use crate::retrieval::artifact::artifact_point_id;
use crate::retrieval::qdrant::{QdrantWrap, QDRANT_BOOTSTRAP_TIMEOUT};

/// The kind part of every derived collection's name, after the config's collection prefix. It must
/// stay disjoint from [`ARTIFACT_COLLECTION_PREFIX`], so a listing by that prefix never sweeps the derived ones in.
///
/// [`ARTIFACT_COLLECTION_PREFIX`]: super::derived_vectors::ARTIFACT_COLLECTION_PREFIX
pub const DERIVED_COLLECTION_PREFIX: &str = "derived_chunks_";

/// `prefix` is `config.collection(DERIVED_COLLECTION_PREFIX)`, which must stay disjoint from
/// `{cfg}artifact_chunks_` (a listing by that prefix must not sweep the derived ones in); the collection of the
/// checkout at `project_root` is that, the sanitized basename and [`artifact_id_from_abs`] of the root.
///
/// [`artifact_id_from_abs`]: crate::librarian::ids::artifact_id_from_abs
pub fn derived_collection_name(prefix: &str, project_root: &str) -> String {
    artifact_collection_name(prefix, project_root)
}

/// The point of one chunk: id derived from the chunk id, payload `chunk_id`, `rel_path` and
/// `project_id` (the checkout root), the vector under the name `dense`.
pub fn derived_point(
    project_id: &str,
    chunk_id: &str,
    rel_path: &str,
    vector: &[f32],
) -> PointStruct {
    let mut payload: HashMap<String, Value> = HashMap::new();
    payload.insert("chunk_id".into(), Value::from(chunk_id.to_string()));
    payload.insert("rel_path".into(), Value::from(rel_path.to_string()));
    payload.insert("project_id".into(), Value::from(project_id.to_string()));
    let mut named: HashMap<String, qdrant_client::qdrant::Vector> = HashMap::new();
    named.insert("dense".to_string(), vector.to_vec().into());
    PointStruct::new(artifact_point_id(chunk_id), named, payload)
}

pub struct QdrantDerivedStore {
    url: String,
    project_id: String,
    collection: String,
    /// Connected at the first operation that needs the server.
    qdrant: tokio::sync::OnceCell<QdrantWrap>,
    /// Set once the collection is known to exist in this process.
    ensured: tokio::sync::Mutex<bool>,
}

impl QdrantDerivedStore {
    /// A store for the checkout at `project_root`. Touches no server.
    pub fn new(url: &str, prefix: &str, project_root: &str) -> Self {
        Self {
            url: url.to_string(),
            project_id: project_root.to_string(),
            collection: derived_collection_name(prefix, project_root),
            qdrant: tokio::sync::OnceCell::new(),
            ensured: tokio::sync::Mutex::new(false),
        }
    }

    async fn client(&self) -> anyhow::Result<&QdrantWrap> {
        self.qdrant
            .get_or_try_init(|| QdrantWrap::connect(&self.url))
            .await
    }

    /// Whether the collection exists: the first request of most calls, so it has the short limit.
    async fn exists(&self, qdrant: &QdrantWrap) -> anyhow::Result<bool> {
        first_contact("asking for", qdrant.collection_exists(&self.collection)).await
    }

    /// Create the collection when it is absent.
    async fn ensure(&self, qdrant: &QdrantWrap, dim: usize) -> anyhow::Result<()> {
        first_contact(
            "creating",
            qdrant.ensure_artifacts_collection(&self.collection, dim as u64),
        )
        .await
    }
}

/// `request` with the limit [`QDRANT_BOOTSTRAP_TIMEOUT`]. The connection is lazy, so a server that
/// accepts it and never answers is met here, and without the limit the call waits for the client's
/// 120 s. The requests after it keep the client's limit: a page of a scroll, a write or a delete can
/// take longer than this on a healthy server.
async fn first_contact<T>(
    doing: &str,
    request: impl std::future::Future<Output = anyhow::Result<T>>,
) -> anyhow::Result<T> {
    tokio::time::timeout(QDRANT_BOOTSTRAP_TIMEOUT, request)
        .await
        .map_err(|_| {
            anyhow::anyhow!(
                "timed out {doing} the derived collection in Qdrant after \
                 {QDRANT_BOOTSTRAP_TIMEOUT:?} (reachable but unresponsive?)"
            )
        })?
}

#[async_trait]
impl DerivedVectorStore for QdrantDerivedStore {
    fn store_id(&self) -> String {
        self.collection.clone()
    }

    /// Qdrant answers any `k`.
    fn max_knn_k(&self) -> usize {
        usize::MAX
    }

    async fn upsert(&self, items: &[DerivedVector<'_>]) -> anyhow::Result<()> {
        let Some(first) = items.first() else {
            return Ok(());
        };
        let dim = first.vector.len();
        if dim == 0 {
            anyhow::bail!(
                "a derived vector has dimension 0 (the embedder returned an empty vector)"
            );
        }
        if let Some(bad) = items.iter().find(|i| i.vector.len() != dim) {
            anyhow::bail!(
                "derived vectors of one batch differ in dimension: chunk {} has {}, expected {dim}",
                bad.chunk_id,
                bad.vector.len()
            );
        }
        let qdrant = self.client().await?;
        {
            let mut ensured = self.ensured.lock().await;
            if !*ensured {
                self.ensure(qdrant, dim).await?;
                *ensured = true;
            }
        }
        let points = items
            .iter()
            .map(|i| derived_point(&self.project_id, i.chunk_id, i.rel_path, i.vector))
            .collect();
        qdrant
            .artifact_upsert_points(&self.collection, points)
            .await
    }

    async fn remove(&self, chunk_ids: &[String]) -> anyhow::Result<()> {
        if chunk_ids.is_empty() {
            return Ok(());
        }
        let qdrant = self.client().await?;
        if !self.exists(qdrant).await? {
            return Ok(());
        }
        let ids: Vec<PointId> = chunk_ids.iter().map(|c| artifact_point_id(c)).collect();
        qdrant
            .client
            .delete_points(
                DeletePointsBuilder::new(&self.collection)
                    .points(PointsIdsList { ids })
                    .wait(true),
            )
            .await
            .context("delete_points(derived)")?;
        Ok(())
    }

    async fn knn(&self, query: &[f32], k: usize) -> anyhow::Result<Vec<(String, f32)>> {
        if k == 0 {
            return Ok(Vec::new());
        }
        // Every step talks to the server, which connects lazily (a Qdrant that is down passes
        // `client()` and fails at the first call), so each failure carries the unreachable mark;
        // a dimension error still reads as one through the chain.
        let unreachable = |e: anyhow::Error| e.context(StoreUnreachable);
        let qdrant = self.client().await.map_err(unreachable)?;
        if !self.exists(qdrant).await.map_err(unreachable)? {
            return Ok(Vec::new());
        }
        // Cosine distance (`1 - similarity`), lower is closer; see `artifact_knn_scored`.
        qdrant
            .artifact_knn_scored(&self.collection, None, query.to_vec(), k)
            .await
            .map_err(unreachable)
    }
    /// A scroll over the collection's `chunk_id` payloads, a page at a time; empty when the
    /// collection is absent.
    async fn stored_ids(&self) -> anyhow::Result<Vec<String>> {
        let qdrant = self.client().await?;
        if !self.exists(qdrant).await? {
            return Ok(Vec::new());
        }
        let mut ids = Vec::new();
        let mut offset: Option<PointId> = None;
        loop {
            let mut builder = ScrollPointsBuilder::new(&self.collection)
                .with_payload(PayloadIncludeSelector {
                    fields: vec!["chunk_id".to_string()],
                })
                .with_vectors(false)
                .limit(1000u32);
            if let Some(off) = offset.take() {
                builder = builder.offset(off);
            }
            let resp = qdrant
                .client
                .scroll(builder)
                .await
                .context("scroll(derived)")?;
            ids.extend(resp.result.iter().filter_map(|pt| {
                pt.get("chunk_id")
                    .as_str()
                    .map(|s| s.as_str().to_owned())
                    .filter(|s| !s.is_empty())
            }));
            match resp.next_page_offset {
                None => break,
                Some(next) => offset = Some(next),
            }
        }
        Ok(ids)
    }

    /// The server's exact count; 0 when the collection is absent. A read asks it after its KNN, so
    /// a failure carries the unreachable mark as the KNN's does.
    async fn count(&self) -> anyhow::Result<u64> {
        let unreachable = |e: anyhow::Error| e.context(StoreUnreachable);
        let qdrant = self.client().await.map_err(unreachable)?;
        if !self.exists(qdrant).await.map_err(unreachable)? {
            return Ok(0);
        }
        qdrant
            .collection_point_count(&self.collection)
            .await
            .map_err(unreachable)
    }

    /// The `dense` size of the collection; `None` when it is absent or the server could not
    /// tell (fail-open: the upsert then fails loudly and the caller stops after one batch).
    async fn dimension(&self) -> anyhow::Result<Option<usize>> {
        let qdrant = self.client().await?;
        Ok(first_contact(
            "asking for the vector size of",
            qdrant.collection_dense_size(&self.collection),
        )
        .await?
        .map(|d| d as usize))
    }

    /// Delete the collection and create it empty at `dim`. Only this checkout's collection is
    /// touched: the derived collection is per checkout.
    async fn recreate(&self, dim: usize) -> anyhow::Result<()> {
        if dim == 0 {
            anyhow::bail!("cannot recreate the derived collection at dimension 0");
        }
        let qdrant = self.client().await?;
        let mut ensured = self.ensured.lock().await;
        // Held across both calls, so no upsert of this store sees the gap.
        *ensured = false;
        if self.exists(qdrant).await? {
            qdrant
                .client
                .delete_collection(self.collection.clone())
                .await
                .context("delete_collection(derived)")?;
        }
        self.ensure(qdrant, dim).await?;
        *ensured = true;
        Ok(())
    }

    fn metric(&self) -> DistanceMetric {
        DistanceMetric::Cosine
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived_vectors::DerivedVectorStore;

    // mutation: drop the `derived_` segment, the hash, or the prefix.
    #[test]
    fn the_collection_name_is_per_checkout_and_starts_with_the_prefix() {
        let a = derived_collection_name("pfx_derived_chunks_", "/home/u/work/foo");
        let b = derived_collection_name("pfx_derived_chunks_", "/home/u/archive/foo");
        assert_ne!(a, b, "same basename, different checkout");
        assert!(a.starts_with("pfx_derived_chunks_foo_"), "{a}");
        assert!(
            a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
            "{a}"
        );
        assert_eq!(
            a,
            derived_collection_name("pfx_derived_chunks_", "/home/u/work/foo")
        );
        let hash =
            crate::librarian::ids::artifact_id_from_abs(std::path::Path::new("/home/u/work/foo"));
        assert!(a.ends_with(&format!("_{hash}")), "{a}");
    }

    // mutation: set `DERIVED_COLLECTION_PREFIX` to `artifact_chunks_` again (the old fan-outs
    // would enumerate these collections).
    #[test]
    fn a_derived_collection_never_starts_with_the_artifact_prefix() {
        use crate::librarian::derived_vectors::ARTIFACT_COLLECTION_PREFIX;
        for cfg in ["", "bench7_"] {
            // As `RetrievalConfig::collection` composes both prefixes.
            let artifact_prefix = format!("{cfg}{ARTIFACT_COLLECTION_PREFIX}");
            let derived_prefix = format!("{cfg}{DERIVED_COLLECTION_PREFIX}");
            for root in ["/home/u/work/foo", "/home/u/work/derived_data"] {
                let name = derived_collection_name(&derived_prefix, root);
                assert!(name.starts_with(&derived_prefix), "{name}");
                assert!(!name.starts_with(&artifact_prefix), "{name}");
            }
        }
        assert!(
            !DERIVED_COLLECTION_PREFIX.starts_with(ARTIFACT_COLLECTION_PREFIX)
                && !ARTIFACT_COLLECTION_PREFIX.starts_with(DERIVED_COLLECTION_PREFIX),
            "{DERIVED_COLLECTION_PREFIX} vs {ARTIFACT_COLLECTION_PREFIX}"
        );
    }

    // mutation: key the point on something other than the chunk id, or drop a payload key.
    #[test]
    fn a_point_carries_the_chunk_id_rel_path_and_project_id() {
        let p = derived_point("/r", "c1", "docs/a.md", &[0.5, 0.5]);
        assert_eq!(
            p.id,
            Some(crate::retrieval::artifact::artifact_point_id("c1"))
        );
        for (k, want) in [
            ("chunk_id", "c1"),
            ("rel_path", "docs/a.md"),
            ("project_id", "/r"),
        ] {
            assert_eq!(
                p.payload
                    .get(k)
                    .and_then(|v| v.as_str())
                    .map(|s| s.as_str()),
                Some(want),
                "{k}"
            );
        }
    }

    // mutation: change the ids or the unbounded k.
    #[test]
    fn the_store_id_is_the_collection_and_knn_is_not_bounded() {
        let store = QdrantDerivedStore::new("http://127.0.0.1:1", "pfx_derived_chunks_", "/r");
        assert_eq!(
            store.store_id(),
            derived_collection_name("pfx_derived_chunks_", "/r")
        );
        assert_eq!(store.max_knn_k(), usize::MAX);
    }

    // mutation: connect in `new`. Port 1 refuses; construction must not try.
    #[tokio::test]
    async fn an_empty_batch_and_construction_do_not_connect() {
        let store = QdrantDerivedStore::new("http://127.0.0.1:1", "pfx_", "/r");
        store.upsert(&[]).await.unwrap();
        store.remove(&[]).await.unwrap();
    }

    /// A Qdrant that is down (port 1 refuses) fails the query, and the error carries the mark that
    /// tells a caller the server cannot be reached, with the cause still in the chain.
    // mutation: return the query's error without the mark.
    #[tokio::test]
    async fn a_knn_against_a_server_that_is_down_is_marked_unreachable() {
        let store = QdrantDerivedStore::new("http://127.0.0.1:1", "pfx_", "/r");
        let e = store.knn(&[1.0, 0.0], 5).await.unwrap_err();
        assert!(
            crate::librarian::derived_vectors::is_store_unreachable(&e),
            "{e:#}"
        );
        assert!(format!("{e:#}").len() > "the vector store's server cannot be reached".len());
    }

    /// The url of a server that accepts every connection and never answers.
    async fn silent_server() -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((stream, _)) = listener.accept().await {
                held.push(stream);
            }
        });
        url
    }

    /// A server that accepts the connection and never answers ends the first request of each call
    /// at the bootstrap limit, not at the client's 120 s. A reindex asks for the dimension and the
    /// stored ids before its first upsert.
    // mutation: make one of the first requests without the limit.
    #[tokio::test]
    async fn each_call_to_a_silent_server_ends_at_the_bootstrap_limit() {
        let url = silent_server().await;
        // One store for each call: they would wait for each other at the lock of one store.
        let store = || QdrantDerivedStore::new(&url, "pfx_", "/r");
        let (upsert, recreate) = (store(), store());
        let (dimension, ids, remove, knn, count) = (store(), store(), store(), store(), store());
        let item = DerivedVector {
            chunk_id: "a",
            rel_path: "x.md",
            vector: &[1.0, 0.0],
        };
        let (items, chunks) = ([item], ["a".to_string()]);
        async fn ended<T>(call: impl std::future::Future<Output = anyhow::Result<T>>) -> String {
            match tokio::time::timeout(QDRANT_BOOTSTRAP_TIMEOUT * 4, call).await {
                Err(_) => "still blocked".to_string(),
                Ok(Ok(_)) => "answered".to_string(),
                Ok(Err(e)) => format!("{e:#}"),
            }
        }
        let got = tokio::join!(
            ended(upsert.upsert(&items)),
            ended(recreate.recreate(2)),
            ended(dimension.dimension()),
            ended(ids.stored_ids()),
            ended(remove.remove(&chunks)),
            ended(knn.knn(&[1.0, 0.0], 1)),
            ended(count.count()),
        );
        let got = [got.0, got.1, got.2, got.3, got.4, got.5, got.6];
        assert!(got.iter().all(|e| e.contains("timed out")), "{got:#?}");
        assert!(!*upsert.ensured.lock().await, "the next upsert asks again");
        assert!(
            !*recreate.ensured.lock().await,
            "the next upsert asks again"
        );
    }

    /// Needs a running Qdrant: `cargo test --features server-stack -- --ignored qdrant_derived`.
    #[tokio::test]
    #[ignore]
    async fn qdrant_derived_store_round_trips_against_a_live_server() {
        use crate::librarian::derived_vectors::DerivedVector;
        let root = format!("/tmp/derived-vectors-live-{}", std::process::id());
        let store = QdrantDerivedStore::new("http://localhost:6334", "test_", &root);
        let items = [
            DerivedVector {
                chunk_id: "a",
                rel_path: "x.md",
                vector: &[1.0, 0.0],
            },
            DerivedVector {
                chunk_id: "b",
                rel_path: "x.md",
                vector: &[0.0, 1.0],
            },
        ];
        assert_eq!(store.count().await.expect("count"), 0, "no collection");
        store.upsert(&items).await.expect("upsert");
        assert_eq!(store.count().await.expect("count"), 2);
        let hits = store.knn(&[1.0, 0.0], 2).await.expect("knn");
        assert_eq!(hits[0].0, "a");
        store.remove(&["a".to_string()]).await.expect("remove");
        let hits = store.knn(&[1.0, 0.0], 2).await.expect("knn");
        assert_eq!(hits.len(), 1);
        assert_eq!(store.count().await.expect("count"), 1);
        // The probe and the recreate: a collection of size 2 reports 2, and `recreate(3)` leaves
        // it empty at 3.
        assert_eq!(store.dimension().await.expect("dimension"), Some(2));
        store.recreate(3).await.expect("recreate");
        assert_eq!(store.dimension().await.expect("dimension"), Some(3));
        assert_eq!(
            store.count().await.expect("count"),
            0,
            "an empty collection"
        );
        assert!(store
            .knn(&[1.0, 0.0, 0.0], 2)
            .await
            .expect("knn")
            .is_empty());
        store
            .upsert(&[DerivedVector {
                chunk_id: "c",
                rel_path: "x.md",
                vector: &[0.0, 0.0, 1.0],
            }])
            .await
            .expect("upsert at the new size");
        assert_eq!(store.knn(&[0.0, 0.0, 1.0], 2).await.expect("knn")[0].0, "c");
        let wrap = crate::retrieval::qdrant::QdrantWrap::connect("http://localhost:6334")
            .await
            .unwrap();
        wrap.client
            .delete_collection(store.store_id())
            .await
            .unwrap();
    }
}
