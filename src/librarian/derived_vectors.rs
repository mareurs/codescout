//! The vector store of a checkout's derived index (E5a-R5, R10): the chunk vectors the embed pass
//! of a derived build writes and the semantic read asks. One trait, two backends, chosen per
//! checkout by [`ArtifactBackend::resolve`]: the sqlite-vec sidecar [`vectors::open_in`] opens,
//! and one Qdrant collection per checkout ([`super::derived_vectors_qdrant`]).
//!
//! A distance is lower-is-closer on both, and is comparable within one response only: sqlite-vec
//! answers L2, Qdrant cosine distance. The store holds no catalog lock; a caller must not hold one
//! across a call into it either.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use rusqlite::{Connection, OptionalExtension};

use super::derived::vectors;

/// Which vector backend the librarian artifact index uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactBackend {
    /// Default on a `server-stack` build — one Qdrant collection per project, named by
    /// [`artifact_collection_name`]. The older shared `artifacts` collection is
    /// superseded, not read. Needs a reachable Qdrant daemon.
    Qdrant,
    /// Escape hatch — the in-process sqlite-vec `chunk_vec` table in the per-checkout
    /// sidecar ([`SqliteVecDerivedStore`]). No daemon; works fully offline on low-end /
    /// locked-down machines.
    SqliteVec,
}

/// The env var that outranks every other layer of [`ArtifactBackend::resolve`].
pub const BACKEND_ENV: &str = "CODESCOUT_ARTIFACT_BACKEND";

impl ArtifactBackend {
    /// Resolve the backend. Layered, highest-priority first:
    /// 1. `CODESCOUT_ARTIFACT_BACKEND=qdrant|sqlite-vec` env var.
    /// 2. `[librarian] vector_backend = "qdrant"|"sqlite-vec"` in
    ///    `<project>/.codescout/project.toml`.
    /// 3. Default: Qdrant on the server build; the daemon-free sqlite-vec store
    ///    on a lean build (no `server-stack` feature — Qdrant isn't compiled in).
    ///
    /// Mirrors `crate::server::librarian_enabled_at_runtime`.
    pub fn resolve(project_path: Option<&str>) -> Self {
        Self::resolve_with(std::env::var(BACKEND_ENV).ok().as_deref(), project_path)
    }

    /// [`Self::resolve`] with the env var's value passed in, so a test can state it
    /// rather than race on process env (`docs/conventions/test-env-isolation.md`).
    pub fn resolve_with(env: Option<&str>, project_path: Option<&str>) -> Self {
        if let Some(b) = env.and_then(Self::parse) {
            return b;
        }
        if let Some(root) = project_path {
            let cfg = std::path::Path::new(root)
                .join(".codescout")
                .join("project.toml");
            // Through the read door, judged against the project; a refused file reads as absent.
            if let Ok(text) =
                crate::librarian::read_door::for_project(std::path::Path::new(root)).text(&cfg)
            {
                if let Ok(parsed) = toml::from_str::<toml::Value>(&text) {
                    if let Some(v) = parsed
                        .get("librarian")
                        .and_then(|t| t.get("vector_backend"))
                        .and_then(|v| v.as_str())
                    {
                        if let Some(b) = Self::parse(v) {
                            return b;
                        }
                    }
                }
            }
        }
        #[cfg(feature = "server-stack")]
        {
            ArtifactBackend::Qdrant
        }
        #[cfg(not(feature = "server-stack"))]
        {
            ArtifactBackend::SqliteVec
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "qdrant" => Some(Self::Qdrant),
            "sqlite-vec" | "sqlite_vec" | "sqlite" | "local" => Some(Self::SqliteVec),
            _ => None,
        }
    }
}

/// The kind part of every artifact collection's name, after the config's collection prefix: the
/// callers build the store's prefix as `config.collection(ARTIFACT_COLLECTION_PREFIX)`.
pub const ARTIFACT_COLLECTION_PREFIX: &str = "artifact_chunks_";

/// Qdrant collection name for one project's artifact chunk vectors.
///
/// `prefix` already carries `RetrievalConfig`'s benchmark-isolation prefix — the
/// callers build it as `config.collection(ARTIFACT_COLLECTION_PREFIX)`, so a
/// `CODESCOUT_QDRANT_COLLECTION_PREFIX` still isolates a bench run.
///
/// **Basename AND hash, not either alone.** The basename is what makes the name
/// readable in the Qdrant UI, and it is not unique: a worktree, a clone, or
/// `work/foo` beside `archive/foo` all share one. Two projects silently sharing
/// a collection is the failure this exists to prevent, and it would look exactly
/// like working software. The hash is [`artifact_id_from_abs`] — the same
/// derivation artifact ids use, reused rather than re-invented so there is one
/// path-hashing rule in this codebase and not two.
///
/// Non-alphanumeric bytes in the basename become `_`: Qdrant collection names
/// admit no `/`, `.` or spaces, and a directory name may hold all three.
pub fn artifact_collection_name(prefix: &str, project_root: &str) -> String {
    let path = std::path::Path::new(project_root);
    let base = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown");
    let sanitized: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let hash = crate::librarian::ids::artifact_id_from_abs(path);
    format!("{prefix}{sanitized}_{hash}")
}

/// How many embedded vectors go to the store in one request.
///
/// A durable single-point write costs a sync (24.7 ms per point on this host's Qdrant) that a
/// batch of 64 pays once (0.66 ms per point), measured 2026-10-30. 64 vectors of 768 floats are
/// ~200 KB, comfortably under a gRPC message limit, and a larger batch buys little: the
/// per-request cost is already under a millisecond per point.
pub const UPSERT_BATCH: usize = 64;

/// One chunk vector to store: the chunk it belongs to, the file of that chunk (a payload for
/// backends that keep one), and the vector.
pub struct DerivedVector<'a> {
    pub chunk_id: &'a str,
    pub rel_path: &'a str,
    pub vector: &'a [f32],
}

#[async_trait]
pub trait DerivedVectorStore: Send + Sync {
    /// Names this store in the sidecar's markers, so a marker of one store is never read as another's.
    fn store_id(&self) -> String;

    /// The largest `k` [`knn`](Self::knn) answers. A caller asks for at most this many.
    fn max_knn_k(&self) -> usize;

    /// Insert or replace one vector per chunk id.
    async fn upsert(&self, items: &[DerivedVector<'_>]) -> anyhow::Result<()>;

    /// Drop the vectors of these chunk ids; an id with none is not an error.
    async fn remove(&self, chunk_ids: &[String]) -> anyhow::Result<()>;

    /// The `k` nearest chunk ids to `query`, closest first, each with its distance (lower is closer).
    async fn knn(&self, query: &[f32], k: usize) -> anyhow::Result<Vec<(String, f32)>>;

    /// Every chunk id the store holds a vector for, empty when it holds none (no table, no
    /// collection). A reindex removes the ones no live chunk names, marker or not, and forgets the
    /// markers of the ones that are not here.
    async fn stored_ids(&self) -> anyhow::Result<Vec<String>>;

    /// How many vectors the store holds, 0 when it holds none (no table, no collection). A read
    /// compares it with the store's markers on every page, so a backend must override this listing
    /// with a count of its own; the default is for a test's store.
    async fn count(&self) -> anyhow::Result<u64> {
        Ok(self.stored_ids().await?.len() as u64)
    }

    /// The vector size the store holds, or `None` when it holds none yet (no table, no
    /// collection) or cannot tell. A caller compares it with the embedder's before writing.
    async fn dimension(&self) -> anyhow::Result<Option<usize>>;

    /// Drop every vector the store holds and make it empty at `dim`. The caller forgets the
    /// store's markers in the sidecar first, so a crash between the two leaves vectors without
    /// markers (a re-embed), never markers without vectors.
    async fn recreate(&self, dim: usize) -> anyhow::Result<()>;

    /// What [`knn`](Self::knn)'s distance measures. Distances of two metrics are not comparable.
    fn metric(&self) -> DistanceMetric;
}

/// The distance a [`DerivedVectorStore`] answers; lower is closer on both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistanceMetric {
    /// Euclidean distance (sqlite-vec's vec0 default).
    L2,
    /// Cosine distance, `1 - similarity` (Qdrant).
    Cosine,
}

/// Whether `e` is a store refusing a vector for its size: the shape of the message of sqlite-vec
/// ("Dimension mismatch for inserted vector ... Expected 4 dimensions but received 8"), of Qdrant
/// ("Wrong input: Vector dimension error: expected dim: 4, got 8") and of the batch check of
/// these stores ("derived vectors of one batch differ in dimension"). The whole error chain is
/// read. A message of another shape is not recognised, and the caller treats it as any failure.
pub fn is_dimension_error(e: &anyhow::Error) -> bool {
    let msg = format!("{e:#}").to_lowercase();
    msg.contains("dimension")
        && (msg.contains("mismatch")
            || msg.contains("expected")
            || msg.contains("differ")
            || msg.contains("wrong"))
}

/// The mark of a store that could not reach its server: a store attaches it with
/// `anyhow::Error::context` to the errors of an operation that failed for want of the server (a
/// Qdrant that is down), keeping the error chain. A store that talks to no server never attaches
/// it, so a local fault (a sidecar that is not a database, a refusal of the safety guard) is never
/// taken for an unreachable backend.
#[derive(Debug)]
pub struct StoreUnreachable;

impl std::fmt::Display for StoreUnreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the vector store's server cannot be reached")
    }
}

/// Whether `e` carries the [`StoreUnreachable`] mark: `anyhow` finds a context type anywhere in
/// the chain of contexts, however many contexts a caller adds above it.
pub fn is_store_unreachable(e: &anyhow::Error) -> bool {
    e.is::<StoreUnreachable>()
}

/// Makes the [`DerivedVectorStore`] of one checkout. Building the factory touches no file and no
/// server; the store it makes touches them at its first operation.
pub trait DerivedVectorsFactory: Send + Sync {
    fn for_checkout(&self, root: &Path) -> anyhow::Result<Arc<dyn DerivedVectorStore>>;
}

/// The factory of the MCP server: the backend of each checkout is [`ArtifactBackend::resolve`] of
/// its root.
pub struct ProductionDerivedVectors;

impl ProductionDerivedVectors {
    /// [`DerivedVectorsFactory::for_checkout`] with the backend stated, so a test need not read
    /// the environment.
    pub fn for_checkout_with(
        &self,
        backend: ArtifactBackend,
        root: &Path,
    ) -> anyhow::Result<Arc<dyn DerivedVectorStore>> {
        match backend {
            ArtifactBackend::SqliteVec => Ok(Arc::new(SqliteVecDerivedStore::new(root))),
            #[cfg(feature = "server-stack")]
            ArtifactBackend::Qdrant => {
                let config = crate::retrieval::config::RetrievalConfig::from_env()?;
                Ok(Arc::new(
                    super::derived_vectors_qdrant::QdrantDerivedStore::new(
                        &config.qdrant_url,
                        // Must stay disjoint from `{cfg}artifact_chunks_`: the old cross-project
                        // fan-outs enumerate collections by that prefix and would sweep these in.
                        &config
                            .collection(super::derived_vectors_qdrant::DERIVED_COLLECTION_PREFIX),
                        &root.to_string_lossy(),
                    ),
                ))
            }
            #[cfg(not(feature = "server-stack"))]
            ArtifactBackend::Qdrant => anyhow::bail!(
                "this checkout's vector backend is `qdrant` but this build lacks the \
                 `server-stack` feature; set `[librarian] vector_backend = \"sqlite-vec\"`"
            ),
        }
    }
}

impl DerivedVectorsFactory for ProductionDerivedVectors {
    fn for_checkout(&self, root: &Path) -> anyhow::Result<Arc<dyn DerivedVectorStore>> {
        let backend = ArtifactBackend::resolve(Some(&root.to_string_lossy()));
        self.for_checkout_with(backend, root)
    }
}

/// The sqlite-vec store's id: the key of its markers in the sidecar.
const SQLITE_STORE_ID: &str = "sqlite-vec";

// cap-class: NOT_A_CAP — sqlite-vec 0.1.9 refuses a larger k (measured 2026-11-22)
const SQLITE_VEC_MAX_K: usize = 4096;

const VEC_TABLE: &str = "chunk_vec";

/// The vectors in the sidecar's `chunk_vec` vec0 table, beside the markers. The sidecar is opened
/// at the first operation, through the guarded [`vectors::open_in`], never at construction.
pub struct SqliteVecDerivedStore {
    root: PathBuf,
    conn: Arc<parking_lot::Mutex<Option<Connection>>>,
}
/// Run `f` on the sidecar connection of the checkout at `root`, opening it (guarded) on first use.
fn run_on_conn<T>(
    conn: &parking_lot::Mutex<Option<Connection>>,
    root: &Path,
    f: impl FnOnce(&mut Connection) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let mut guard = conn.lock();
    if guard.is_none() {
        *guard = Some(vectors::open_in(root)?);
    }
    match guard.as_mut() {
        Some(conn) => f(conn),
        None => unreachable!("the connection was opened above"),
    }
}

impl SqliteVecDerivedStore {
    /// A store over the checkout at `root`. Touches nothing.
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            conn: Arc::new(parking_lot::Mutex::new(None)),
        }
    }

    fn with_conn<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        run_on_conn(&self.conn, &self.root, f)
    }

    /// [`Self::with_conn`] on a blocking-pool thread: the open, the guards and the query are
    /// synchronous, and an async caller that polls several stores in one task (the umbrella
    /// fan-out) would otherwise run them one after another, past the deadline that can only be
    /// checked between polls. A panic or cancellation of the thread is an error that names no
    /// path.
    async fn with_conn_blocking<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Connection) -> anyhow::Result<T> + Send + 'static,
    ) -> anyhow::Result<T> {
        let conn = Arc::clone(&self.conn);
        let root = self.root.clone();
        tokio::task::spawn_blocking(move || run_on_conn(&conn, &root, f))
            .await
            .map_err(|e| anyhow::anyhow!("the derived vector store's query did not finish: {e}"))?
    }
}

/// The dimension `chunk_vec` was created with, from its own schema text; `None` when absent.
fn table_dim(conn: &Connection) -> anyhow::Result<Option<usize>> {
    let sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [VEC_TABLE],
            |r| r.get(0),
        )
        .optional()?;
    let Some(sql) = sql else {
        return Ok(None);
    };
    let dim = sql
        .split_once("FLOAT[")
        .and_then(|(_, rest)| rest.split_once(']'))
        .and_then(|(n, _)| n.parse::<usize>().ok());
    match dim {
        Some(d) => Ok(Some(d)),
        None => anyhow::bail!("the vectors sidecar's {VEC_TABLE} table has no FLOAT[N] column"),
    }
}

fn blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

#[async_trait]
impl DerivedVectorStore for SqliteVecDerivedStore {
    fn store_id(&self) -> String {
        SQLITE_STORE_ID.to_string()
    }

    fn max_knn_k(&self) -> usize {
        SQLITE_VEC_MAX_K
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
        self.with_conn(|conn| {
            // Immediate, with the dimension read inside it: two stores over one checkout cannot
            // both see no table and both create it, and the markers go in the same transaction as
            // the drop, so no marker outlives the vectors it vouched for.
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let existing = table_dim(&tx)?;
            if existing.is_some_and(|d| d != dim) {
                // The same statement as `vectors::forget_model`, which needs a `&mut Connection`
                // a transaction cannot lend.
                tx.execute("DELETE FROM marker WHERE store_id = ?1", [SQLITE_STORE_ID])?;
                tx.execute_batch(&format!("DROP TABLE {VEC_TABLE}"))?;
            }
            if existing != Some(dim) {
                tx.execute_batch(&format!(
                    "CREATE VIRTUAL TABLE {VEC_TABLE} USING vec0(chunk_id TEXT PRIMARY KEY, \
                     embedding FLOAT[{dim}])"
                ))?;
            }
            for item in items {
                // vec0 does not honour INSERT OR REPLACE: delete the key first.
                tx.execute(
                    &format!("DELETE FROM {VEC_TABLE} WHERE chunk_id = ?1"),
                    [item.chunk_id],
                )?;
                tx.execute(
                    &format!("INSERT INTO {VEC_TABLE} (chunk_id, embedding) VALUES (?1, ?2)"),
                    rusqlite::params![item.chunk_id, blob(item.vector)],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    async fn remove(&self, chunk_ids: &[String]) -> anyhow::Result<()> {
        if chunk_ids.is_empty() {
            return Ok(());
        }
        self.with_conn(|conn| {
            if table_dim(conn)?.is_none() {
                return Ok(());
            }
            let tx = conn.transaction()?;
            for id in chunk_ids {
                tx.execute(
                    &format!("DELETE FROM {VEC_TABLE} WHERE chunk_id = ?1"),
                    [id],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    async fn knn(&self, query: &[f32], k: usize) -> anyhow::Result<Vec<(String, f32)>> {
        // vec0 refuses a k above its limit: bound it here too, for a caller that ignores
        // `max_knn_k`. Ranking and smaller requests are unchanged.
        let k = k.min(self.max_knn_k());
        if k == 0 {
            return Ok(Vec::new());
        }
        let query = query.to_vec();
        self.with_conn_blocking(move |conn| {
            if table_dim(conn)?.is_none() {
                return Ok(Vec::new());
            }
            // vec0's default metric is L2: lower is closer.
            let mut stmt = conn.prepare(&format!(
                "SELECT chunk_id, distance FROM {VEC_TABLE} WHERE embedding MATCH vec_f32(?1) \
                 ORDER BY distance LIMIT ?2"
            ))?;
            let hits = stmt
                .query_map(rusqlite::params![blob(&query), k as i64], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)? as f32))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(hits)
        })
        .await
    }
    async fn stored_ids(&self) -> anyhow::Result<Vec<String>> {
        self.with_conn_blocking(|conn| {
            if table_dim(conn)?.is_none() {
                return Ok(Vec::new());
            }
            let mut stmt = conn.prepare(&format!("SELECT chunk_id FROM {VEC_TABLE}"))?;
            let ids = stmt
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(ids)
        })
        .await
    }

    async fn count(&self) -> anyhow::Result<u64> {
        self.with_conn_blocking(|conn| {
            if table_dim(conn)?.is_none() {
                return Ok(0);
            }
            let n: i64 = conn.query_row(&format!("SELECT count(*) FROM {VEC_TABLE}"), [], |r| {
                r.get(0)
            })?;
            Ok(n as u64)
        })
        .await
    }

    async fn dimension(&self) -> anyhow::Result<Option<usize>> {
        self.with_conn(|conn| table_dim(conn))
    }

    async fn recreate(&self, dim: usize) -> anyhow::Result<()> {
        if dim == 0 {
            anyhow::bail!("cannot recreate the vector table at dimension 0");
        }
        self.with_conn(|conn| {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            // As `upsert` does on a new dimension: no marker outlives the vectors it vouched for.
            tx.execute("DELETE FROM marker WHERE store_id = ?1", [SQLITE_STORE_ID])?;
            tx.execute_batch(&format!("DROP TABLE IF EXISTS {VEC_TABLE}"))?;
            tx.execute_batch(&format!(
                "CREATE VIRTUAL TABLE {VEC_TABLE} USING vec0(chunk_id TEXT PRIMARY KEY, \
                 embedding FLOAT[{dim}])"
            ))?;
            tx.commit()?;
            Ok(())
        })
    }

    fn metric(&self) -> DistanceMetric {
        DistanceMetric::L2
    }
}

#[cfg(test)]
pub mod test_support {
    //! An in-memory [`DerivedVectorStore`] for tests of what calls one: exact L2, records every
    //! call, and can be made to fail on its Nth upsert.
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct State {
        vectors: BTreeMap<String, Vec<f32>>,
        upserts: Vec<Vec<String>>,
        removes: Vec<Vec<String>>,
        knn_ks: Vec<usize>,
        /// The size the store reports; set by `with_dimension` and by a landed upsert.
        dimension: Option<usize>,
        /// The `dim` of each `recreate` call.
        recreates: Vec<usize>,
        /// How many times `stored_ids` was asked.
        listings: usize,
        /// Every `stored_ids` fails.
        fail_listings: bool,
    }

    pub struct InMemoryDerivedStore {
        state: parking_lot::Mutex<State>,
        fail_on_upsert: Option<usize>,
        /// The message every `knn` call fails with.
        fail_on_knn: Option<&'static str>,
        max_k: usize,
    }

    impl Default for InMemoryDerivedStore {
        fn default() -> Self {
            Self {
                state: parking_lot::Mutex::new(State::default()),
                fail_on_upsert: None,
                fail_on_knn: None,
                max_k: usize::MAX,
            }
        }
    }

    impl InMemoryDerivedStore {
        pub fn new() -> Self {
            Self::default()
        }

        /// The `n`th upsert (counting from 1, failed calls included) returns an error and writes
        /// nothing; every other one succeeds.
        pub fn failing_on_upsert(n: usize) -> Self {
            Self {
                fail_on_upsert: Some(n),
                ..Self::default()
            }
        }

        /// A store whose every `knn` fails with `message`, marked [`StoreUnreachable`]: what a
        /// Qdrant that is down does (the factory made the store, the first query fails).
        pub fn failing_knn(message: &'static str) -> Self {
            Self {
                fail_on_knn: Some(message),
                ..Self::default()
            }
        }

        pub fn with_max_knn_k(mut self, k: usize) -> Self {
            self.max_k = k;
            self
        }
        /// A store that already holds vectors of size `dim` (as far as `dimension` tells).
        pub fn with_dimension(self, dim: usize) -> Self {
            self.state.lock().dimension = Some(dim);
            self
        }

        /// The `dim` of each `recreate` call.
        pub fn recreated(&self) -> Vec<usize> {
            self.state.lock().recreates.clone()
        }

        /// How many times `stored_ids` was asked; `count` is not a listing.
        pub fn listings(&self) -> usize {
            self.state.lock().listings
        }

        /// Every later `stored_ids` fails.
        pub fn fail_listings(&self) {
            self.state.lock().fail_listings = true;
        }

        /// The chunk ids held, sorted.
        pub fn chunk_ids(&self) -> Vec<String> {
            self.state.lock().vectors.keys().cloned().collect()
        }

        /// The chunk ids of each upsert call, failed ones included.
        pub fn upsert_batches(&self) -> Vec<Vec<String>> {
            self.state.lock().upserts.clone()
        }

        /// The ids of each remove call.
        pub fn removed(&self) -> Vec<Vec<String>> {
            self.state.lock().removes.clone()
        }

        /// The `k` of each knn call, as asked.
        pub fn knn_ks(&self) -> Vec<usize> {
            self.state.lock().knn_ks.clone()
        }
    }

    #[async_trait]
    impl DerivedVectorStore for InMemoryDerivedStore {
        fn store_id(&self) -> String {
            "in-memory".to_string()
        }

        fn max_knn_k(&self) -> usize {
            self.max_k
        }

        async fn upsert(&self, items: &[DerivedVector<'_>]) -> anyhow::Result<()> {
            let mut s = self.state.lock();
            s.upserts
                .push(items.iter().map(|i| i.chunk_id.to_string()).collect());
            if self.fail_on_upsert == Some(s.upserts.len()) {
                anyhow::bail!("injected failure on upsert {}", s.upserts.len());
            }
            for i in items {
                s.vectors.insert(i.chunk_id.to_string(), i.vector.to_vec());
                s.dimension = Some(i.vector.len());
            }
            Ok(())
        }

        async fn remove(&self, chunk_ids: &[String]) -> anyhow::Result<()> {
            let mut s = self.state.lock();
            s.removes.push(chunk_ids.to_vec());
            for id in chunk_ids {
                s.vectors.remove(id);
            }
            Ok(())
        }

        async fn knn(&self, query: &[f32], k: usize) -> anyhow::Result<Vec<(String, f32)>> {
            let mut s = self.state.lock();
            s.knn_ks.push(k);
            if let Some(message) = self.fail_on_knn {
                return Err(anyhow::anyhow!("{message}").context(StoreUnreachable));
            }
            let mut hits: Vec<(String, f32)> = s
                .vectors
                .iter()
                .map(|(id, v)| {
                    let d2: f32 = v.iter().zip(query).map(|(a, b)| (a - b) * (a - b)).sum();
                    (id.clone(), d2.sqrt())
                })
                .collect();
            hits.sort_by(|a, b| a.1.total_cmp(&b.1));
            hits.truncate(k);
            Ok(hits)
        }
        async fn stored_ids(&self) -> anyhow::Result<Vec<String>> {
            {
                let mut s = self.state.lock();
                s.listings += 1;
                if s.fail_listings {
                    anyhow::bail!("injected failure of the listing");
                }
            }
            Ok(self.chunk_ids())
        }

        async fn count(&self) -> anyhow::Result<u64> {
            Ok(self.state.lock().vectors.len() as u64)
        }

        async fn dimension(&self) -> anyhow::Result<Option<usize>> {
            Ok(self.state.lock().dimension)
        }

        async fn recreate(&self, dim: usize) -> anyhow::Result<()> {
            let mut s = self.state.lock();
            s.recreates.push(dim);
            s.vectors.clear();
            s.dimension = Some(dim);
            Ok(())
        }

        fn metric(&self) -> DistanceMetric {
            DistanceMetric::L2
        }
    }

    /// A factory that hands every checkout the same store and records which roots asked.
    pub struct InMemoryDerivedFactory {
        store: Arc<dyn DerivedVectorStore>,
        roots: parking_lot::Mutex<Vec<PathBuf>>,
    }

    impl InMemoryDerivedFactory {
        pub fn new(store: Arc<dyn DerivedVectorStore>) -> Self {
            Self {
                store,
                roots: parking_lot::Mutex::new(Vec::new()),
            }
        }

        pub fn roots(&self) -> Vec<PathBuf> {
            self.roots.lock().clone()
        }
    }

    impl DerivedVectorsFactory for InMemoryDerivedFactory {
        fn for_checkout(&self, root: &Path) -> anyhow::Result<Arc<dyn DerivedVectorStore>> {
            self.roots.lock().push(root.to_path_buf());
            Ok(Arc::clone(&self.store))
        }
    }

    /// A factory whose every checkout's vector backend cannot be reached.
    pub struct UnreachableDerivedFactory;

    impl DerivedVectorsFactory for UnreachableDerivedFactory {
        fn for_checkout(&self, _root: &Path) -> anyhow::Result<Arc<dyn DerivedVectorStore>> {
            anyhow::bail!("the vector backend refused the connection")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{InMemoryDerivedFactory, InMemoryDerivedStore};
    use super::*;
    use crate::librarian::derived::testkit::opted_in;
    use crate::librarian::derived::vectors;

    fn item<'a>(chunk_id: &'a str, vector: &'a [f32]) -> DerivedVector<'a> {
        DerivedVector {
            chunk_id,
            rel_path: "docs/a.md",
            vector,
        }
    }

    fn ids(hits: &[(String, f32)]) -> Vec<&str> {
        hits.iter().map(|(id, _)| id.as_str()).collect()
    }

    // mutation: list only the marked ids, or answer an error when the table is absent.
    #[tokio::test]
    async fn stored_ids_lists_every_vector_whatever_its_marker() {
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let store = SqliteVecDerivedStore::new(&root);
        assert!(
            store.stored_ids().await.unwrap().is_empty(),
            "no table yet: no ids"
        );
        store
            .upsert(&[item("one", &[1.0, 0.0]), item("two", &[0.0, 1.0])])
            .await
            .unwrap();
        let mut ids = store.stored_ids().await.unwrap();
        ids.sort();
        assert_eq!(ids, vec!["one".to_string(), "two".to_string()]);
        store.remove(&["one".to_string()]).await.unwrap();
        assert_eq!(store.stored_ids().await.unwrap(), vec!["two".to_string()]);
    }

    // mutation: count the markers instead of the vectors, or answer an error when the table is
    // absent.
    #[tokio::test]
    async fn count_is_the_number_of_vectors_whatever_the_markers() {
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let store = SqliteVecDerivedStore::new(&root);
        let mut conn = vectors::open_in(&root).unwrap();
        let marked = ["one", "two", "three"].map(|id| (id.to_string(), "h".to_string()));
        vectors::record(&mut conn, &store.store_id(), "", &marked).unwrap();
        assert_eq!(store.count().await.unwrap(), 0, "no table yet");
        store
            .upsert(&[item("one", &[1.0, 0.0]), item("two", &[0.0, 1.0])])
            .await
            .unwrap();
        assert_eq!(store.count().await.unwrap(), 2);
        store.remove(&["one".to_string()]).await.unwrap();
        assert_eq!(store.count().await.unwrap(), 1);
    }

    // mutation: order the knn by distance descending, or drop the ORDER BY.
    #[tokio::test]
    async fn knn_returns_the_nearest_chunk_first() {
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let store = SqliteVecDerivedStore::new(&root);
        store
            .upsert(&[
                item("far", &[0.0, 1.0]),
                item("near", &[1.0, 0.1]),
                item("mid", &[1.0, 1.0]),
            ])
            .await
            .unwrap();
        let hits = store.knn(&[1.0, 0.0], 3).await.unwrap();
        assert_eq!(ids(&hits), vec!["near", "mid", "far"]);
        assert!(
            hits[0].1 <= hits[1].1 && hits[1].1 <= hits[2].1,
            "lower is closer"
        );
    }
    /// The sqlite-vec store's `knn` waits for its connection off the async worker: on a one-thread
    /// runtime a sibling task keeps running while the connection is held elsewhere (the umbrella
    /// fan-out polls every member's store in one task and bounds them by one deadline, which a
    /// query blocking the polling thread would defeat). The ordering is the proof, not a duration:
    /// the sibling wakes after 20 ms, the connection is held for 800 ms.
    // mutation: run the query body directly on the async task (no `spawn_blocking`).
    #[tokio::test]
    async fn knn_waits_for_the_connection_off_the_async_worker() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let store = SqliteVecDerivedStore::new(&root);
        let held = Arc::clone(&store.conn);
        let (locked_tx, locked_rx) = std::sync::mpsc::channel();
        let holder = std::thread::spawn(move || {
            let _guard = held.lock();
            locked_tx.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(800));
        });
        locked_rx.recv().unwrap();

        let knn_done = AtomicBool::new(false);
        let (hits, done_when_sibling_woke) = tokio::join!(
            async {
                let hits = store.knn(&[1.0, 0.0], 3).await;
                knn_done.store(true, Ordering::SeqCst);
                hits
            },
            async {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                knn_done.load(Ordering::SeqCst)
            },
        );
        holder.join().unwrap();
        assert!(
            hits.unwrap().is_empty(),
            "a store with no table answers nothing"
        );
        assert!(
            !done_when_sibling_woke,
            "the sibling task ran while the query waited: the wait is off the async worker"
        );
    }

    // mutation: INSERT without the DELETE first (vec0 refuses a duplicate key, or keeps both).
    #[tokio::test]
    async fn upsert_twice_keeps_one_vector_per_chunk() {
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let store = SqliteVecDerivedStore::new(&root);
        store.upsert(&[item("c", &[1.0, 0.0])]).await.unwrap();
        store.upsert(&[item("c", &[0.0, 1.0])]).await.unwrap();
        let hits = store.knn(&[0.0, 1.0], 10).await.unwrap();
        assert_eq!(ids(&hits), vec!["c"]);
        assert!(
            hits[0].1 < 1e-6,
            "the second vector replaced the first: {hits:?}"
        );
    }

    // mutation: remove a different chunk, or none.
    #[tokio::test]
    async fn remove_drops_the_vectors() {
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let store = SqliteVecDerivedStore::new(&root);
        store
            .upsert(&[
                item("a", &[1.0, 0.0]),
                item("b", &[0.0, 1.0]),
                item("c", &[1.0, 1.0]),
            ])
            .await
            .unwrap();
        store
            .remove(&["a".to_string(), "c".to_string(), "absent".to_string()])
            .await
            .unwrap();
        let hits = store.knn(&[1.0, 0.0], 10).await.unwrap();
        assert_eq!(ids(&hits), vec!["b"]);
    }

    // mutation: skip `forget_model` on a dimension change, or keep the old table.
    #[tokio::test]
    async fn a_new_dimension_recreates_the_table_and_forgets_the_markers() {
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let store = SqliteVecDerivedStore::new(&root);
        store.upsert(&[item("old", &[1.0, 0.0])]).await.unwrap();
        let mut side = vectors::open_in(&root).unwrap();
        let sid = store.store_id();
        vectors::record(
            &mut side,
            &sid,
            "m",
            &[("old".to_string(), "h".to_string())],
        )
        .unwrap();
        vectors::record(
            &mut side,
            "other-store",
            "m",
            &[("x".to_string(), "h".to_string())],
        )
        .unwrap();

        store
            .upsert(&[item("new", &[1.0, 0.0, 0.0])])
            .await
            .unwrap();

        assert!(vectors::markers(&side, &sid, "m").unwrap().is_empty());
        assert_eq!(
            vectors::markers(&side, "other-store", "m").unwrap().len(),
            1,
            "another store's markers are untouched"
        );
        let hits = store.knn(&[1.0, 0.0, 0.0], 10).await.unwrap();
        assert_eq!(ids(&hits), vec!["new"], "the old-dimension vector is gone");
        // The same dimension again keeps what is there.
        store
            .upsert(&[item("new2", &[0.0, 1.0, 0.0])])
            .await
            .unwrap();
        assert_eq!(store.knn(&[1.0, 0.0, 0.0], 10).await.unwrap().len(), 2);
    }

    // mutation: change the constant, or stop clamping `k` in `knn`.
    #[tokio::test]
    async fn k_above_4096_is_clamped_by_the_caller_contract() {
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let store = SqliteVecDerivedStore::new(&root);
        assert_eq!(store.max_knn_k(), 4096);
        assert_eq!(store.store_id(), "sqlite-vec");
        store.upsert(&[item("c", &[1.0, 0.0])]).await.unwrap();
        // A direct caller that ignores the contract still gets an answer, not a vec0 error.
        let hits = store.knn(&[1.0, 0.0], 100_000).await.unwrap();
        assert_eq!(ids(&hits), vec!["c"]);
    }

    // mutation: accept a batch of mixed dimensions, or an empty vector.
    #[tokio::test]
    async fn a_batch_of_mixed_or_zero_dimension_is_refused_and_writes_nothing() {
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let store = SqliteVecDerivedStore::new(&root);
        assert!(store
            .upsert(&[item("a", &[1.0, 0.0]), item("b", &[1.0])])
            .await
            .is_err());
        assert!(store.upsert(&[item("a", &[])]).await.is_err());
        assert!(store.upsert(&[]).await.is_ok(), "an empty batch is a no-op");
        assert!(store.knn(&[1.0, 0.0], 10).await.unwrap().is_empty());
    }

    // mutation: open the sidecar in `new` or in `for_checkout`.
    #[tokio::test]
    async fn constructing_the_store_or_the_factory_touches_no_file() {
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let factory = ProductionDerivedVectors;
        let _ = SqliteVecDerivedStore::new(&root);
        let store = factory
            .for_checkout_with(
                crate::librarian::derived_vectors::ArtifactBackend::SqliteVec,
                &root,
            )
            .unwrap();
        assert!(!vectors::vectors_in(&root).exists());
        store.upsert(&[item("c", &[1.0])]).await.unwrap();
        assert!(vectors::vectors_in(&root).exists());
    }

    // mutation: open the sidecar unguarded (`vectors::open`) instead of `open_in`.
    #[tokio::test]
    async fn the_sqlite_store_goes_through_the_guarded_open() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        crate::librarian::derived::testkit::committed_checkout(&root, &[("a.md", "# A\n")]);
        // The checkout does not ignore the sidecar: the guard refuses.
        let store = SqliteVecDerivedStore::new(&root);
        let err = store
            .upsert(&[item("c", &[1.0])])
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("does not ignore"), "{err}");
        assert!(!vectors::vectors_in(&root).exists());
    }

    // mutation: read the dimension before the write transaction, or create without checking.
    #[tokio::test]
    async fn two_stores_over_one_checkout_with_different_first_dimensions_do_not_collide() {
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let a = SqliteVecDerivedStore::new(&root);
        let b = SqliteVecDerivedStore::new(&root);
        // Both open the sidecar before either creates the table.
        a.knn(&[1.0, 0.0], 1).await.unwrap();
        b.knn(&[1.0, 0.0], 1).await.unwrap();
        a.upsert(&[item("x", &[1.0, 0.0])]).await.unwrap();
        b.upsert(&[item("y", &[1.0, 0.0, 0.0])]).await.unwrap();
        assert_eq!(ids(&a.knn(&[1.0, 0.0, 0.0], 10).await.unwrap()), vec!["y"]);
        // And concurrently.
        let (c, d) = (
            std::sync::Arc::new(SqliteVecDerivedStore::new(&root)),
            std::sync::Arc::new(SqliteVecDerivedStore::new(&root)),
        );
        let (c2, d2) = (c.clone(), d.clone());
        let t1 = tokio::task::spawn_blocking(move || {
            for _ in 0..20 {
                tokio::runtime::Handle::current()
                    .block_on(c2.upsert(&[item("p", &[1.0, 0.0])]))
                    .unwrap();
            }
        });
        let t2 = tokio::task::spawn_blocking(move || {
            for _ in 0..20 {
                tokio::runtime::Handle::current()
                    .block_on(d2.upsert(&[item("q", &[1.0, 0.0, 0.0, 0.0])]))
                    .unwrap();
            }
        });
        t1.await.unwrap();
        t2.await.unwrap();
    }

    // mutation: drop the builder's field copy in `build`.
    #[tokio::test]
    async fn the_test_builder_carries_the_factory_into_the_context() {
        use crate::librarian::tools::TestToolContextBuilder;
        let bare = TestToolContextBuilder::new().build();
        assert!(bare.derived_vectors.is_none());
        let factory = Arc::new(InMemoryDerivedFactory::new(Arc::new(
            InMemoryDerivedStore::new(),
        )));
        let ctx = TestToolContextBuilder::new()
            .with_derived_vectors(factory.clone())
            .build();
        ctx.derived_vectors
            .as_ref()
            .expect("the factory is set")
            .for_checkout(Path::new("/r"))
            .unwrap();
        assert_eq!(factory.roots(), vec![PathBuf::from("/r")]);
    }

    // mutation: read the dimension from the wrong table, or have `recreate` keep the old table.
    #[tokio::test]
    async fn sqlite_dimension_reads_the_table_and_recreate_drops_it() {
        let (_tmp, root) = opted_in(&[("a.md", "# A\n")]);
        let store = SqliteVecDerivedStore::new(&root);
        assert_eq!(store.dimension().await.unwrap(), None, "no table yet");
        store.upsert(&[item("c", &[1.0, 0.0])]).await.unwrap();
        assert_eq!(store.dimension().await.unwrap(), Some(2));
        store.recreate(3).await.unwrap();
        assert_eq!(store.dimension().await.unwrap(), Some(3));
        assert!(
            store.knn(&[1.0, 0.0, 0.0], 10).await.unwrap().is_empty(),
            "the recreated table is empty"
        );
        // And it takes vectors of the new size.
        store.upsert(&[item("d", &[1.0, 0.0, 0.0])]).await.unwrap();
        assert_eq!(ids(&store.knn(&[1.0, 0.0, 0.0], 10).await.unwrap()), ["d"]);
    }

    // mutation: answer the same metric for both backends.
    #[cfg(feature = "server-stack")]
    #[test]
    fn metrics_are_l2_for_sqlite_and_cosine_for_qdrant() {
        let sqlite = SqliteVecDerivedStore::new(Path::new("/r"));
        assert_eq!(sqlite.metric(), DistanceMetric::L2);
        // Constructed, never connected: port 1 refuses.
        let qdrant = super::super::derived_vectors_qdrant::QdrantDerivedStore::new(
            "http://127.0.0.1:1",
            "pfx_",
            "/r",
        );
        assert_eq!(qdrant.metric(), DistanceMetric::Cosine);
    }

    // mutation: drop one of the message shapes, or match every error that says "dimension".
    #[test]
    fn a_dimension_error_is_recognised_by_the_stores_message_shapes() {
        for msg in [
            "Dimension mismatch for inserted vector for the \"embedding\" column. Expected 4 dimensions but received 8.",
            "status: InvalidArgument, message: \"Wrong input: Vector dimension error: expected dim: 4, got 8\"",
            "derived vectors of one batch differ in dimension: chunk c has 3, expected 2",
        ] {
            assert!(is_dimension_error(&anyhow::anyhow!("{msg}")), "{msg}");
        }
        assert!(is_dimension_error(
            &anyhow::anyhow!("Wrong input: Vector dimension error: expected dim: 4, got 8")
                .context("upsert(derived)")
        ));
        for msg in [
            "connection refused",
            "a derived vector has dimension 0 (the embedder returned an empty vector)",
        ] {
            assert!(!is_dimension_error(&anyhow::anyhow!("{msg}")), "{msg}");
        }
    }

    // mutation: compare with the wrong sign, or drop the failure counter.
    #[tokio::test]
    async fn the_in_memory_double_is_exact_l2_and_records_and_fails_on_the_nth_upsert() {
        let store = InMemoryDerivedStore::failing_on_upsert(2);
        store
            .upsert(&[item("a", &[0.0, 0.0]), item("b", &[3.0, 4.0])])
            .await
            .unwrap();
        assert!(store.upsert(&[item("c", &[1.0, 1.0])]).await.is_err());
        assert_eq!(store.chunk_ids(), vec!["a".to_string(), "b".to_string()]);
        store.upsert(&[item("c", &[1.0, 1.0])]).await.unwrap();
        let hits = store.knn(&[0.0, 0.0], 2).await.unwrap();
        assert_eq!(ids(&hits), vec!["a", "c"]);
        assert!((hits[1].1 - 2.0f32.sqrt()).abs() < 1e-6);
        store.remove(&["a".to_string()]).await.unwrap();
        assert_eq!(
            store.upsert_batches().len(),
            3,
            "the failed call is recorded too"
        );
        assert_eq!(store.removed(), vec![vec!["a".to_string()]]);
        assert_eq!(store.knn_ks(), vec![2]);
        let factory = InMemoryDerivedFactory::new(std::sync::Arc::new(store));
        let root = std::path::Path::new("/r");
        factory.for_checkout(root).unwrap();
        assert_eq!(factory.roots(), vec![root.to_path_buf()]);
    }
}

#[cfg(test)]
mod backend_tests {
    use super::*;

    #[test]
    fn parse_recognizes_known_backends() {
        assert_eq!(
            ArtifactBackend::parse("qdrant"),
            Some(ArtifactBackend::Qdrant)
        );
        assert_eq!(
            ArtifactBackend::parse("sqlite-vec"),
            Some(ArtifactBackend::SqliteVec)
        );
        assert_eq!(
            ArtifactBackend::parse("  SQLite  "),
            Some(ArtifactBackend::SqliteVec)
        );
        assert_eq!(
            ArtifactBackend::parse("local"),
            Some(ArtifactBackend::SqliteVec)
        );
        assert_eq!(ArtifactBackend::parse("nonsense"), None);
    }

    /// Each project's file picks its own backend, and the env var outranks the file. Two projects
    /// with opposite settings, so a resolver that reads one project's file for both fails.
    // mutation: read the project file before the env var in `resolve_with`.
    #[test]
    fn the_env_var_outranks_the_project_file_and_each_project_takes_its_own() {
        let project = |backend: &str| {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir(dir.path().join(".codescout")).unwrap();
            std::fs::write(
                dir.path().join(".codescout/project.toml"),
                format!("[librarian]\nvector_backend = \"{backend}\"\n"),
            )
            .unwrap();
            dir
        };
        let (qdrant, sqlite) = (project("qdrant"), project("sqlite-vec"));
        let (q, s) = (qdrant.path().to_str(), sqlite.path().to_str());

        assert_eq!(
            ArtifactBackend::resolve_with(None, q),
            ArtifactBackend::Qdrant
        );
        assert_eq!(
            ArtifactBackend::resolve_with(None, s),
            ArtifactBackend::SqliteVec
        );
        assert_eq!(
            ArtifactBackend::resolve_with(Some("sqlite-vec"), q),
            ArtifactBackend::SqliteVec,
            "the env var outranks the project file"
        );
        assert_eq!(
            ArtifactBackend::resolve_with(Some("qdrant"), s),
            ArtifactBackend::Qdrant
        );
    }

    /// Two projects sharing a basename get DIFFERENT collections.
    ///
    /// This is the whole reason the name carries a hash as well as a basename.
    /// `work/foo` beside `archive/foo`, a clone, or a git worktree all share a
    /// directory name, and two projects silently sharing one collection would
    /// look exactly like working software: queries return, results are
    /// plausible, and one project's artifacts answer the other's questions.
    #[test]
    fn two_projects_sharing_a_basename_get_different_collections() {
        let a = artifact_collection_name("pfx_", "/home/u/work/foo");
        let b = artifact_collection_name("pfx_", "/home/u/archive/foo");
        assert_ne!(a, b, "same basename must not collapse to one collection");
        // Both still READ as `foo`, which is the point of keeping the basename:
        // the hash disambiguates without making the name opaque.
        assert!(a.starts_with("pfx_foo_"), "got {a}");
        assert!(b.starts_with("pfx_foo_"), "got {b}");
    }

    /// The name is stable across calls and legal as a Qdrant collection name.
    #[test]
    fn a_collection_name_is_deterministic_and_has_no_illegal_characters() {
        let root = "/home/u/my project.v2/repo-name";
        let first = artifact_collection_name("pfx_", root);
        assert_eq!(first, artifact_collection_name("pfx_", root), "not stable");
        assert!(
            first.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
            "Qdrant admits no '/', '.' or space in a collection name, and a \
             directory may hold all three: {first}"
        );
        // The prefix is what the cross-project fan-out enumerates on, so it has
        // to survive verbatim — sanitising it away would make `knn(None)` find
        // nothing while every single-project query kept working.
        assert!(
            first.starts_with("pfx_"),
            "prefix must be verbatim: {first}"
        );
    }
}
