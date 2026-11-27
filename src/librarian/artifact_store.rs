//! Backend-agnostic artifact vector storage with a configurable backend:
//! **Qdrant** (default) or **sqlite-vec** (the daemon-free escape hatch for
//! low-end / locked-down machines that can't run a Qdrant daemon — e.g. the
//! `vdi-windows` worktree).
//!
//! Both backends return identical, **project-scoped** results: the
//! authoritative scope is the catalog's filter AST applied at hydration (see
//! [`crate::librarian::catalog::find::find_by_ids_filtered`]). The Qdrant
//! backend additionally pre-filters its KNN by `project_id` for efficiency; the
//! sqlite-vec KNN is unscoped (the catalog filter narrows it). Selection is via
//! [`ArtifactBackend::resolve`] — env `CODESCOUT_ARTIFACT_BACKEND`, then
//! `[librarian] vector_backend` in `project.toml`, else the default (Qdrant).

use anyhow::Result;
use async_trait::async_trait;
use std::sync::Arc;

use crate::librarian::catalog::Catalog;
#[cfg(feature = "server-stack")]
use crate::retrieval::qdrant::QdrantWrap;

/// Which vector backend the librarian artifact index uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactBackend {
    /// Default on a `server-stack` build — one Qdrant collection per project, named by
    /// [`artifact_collection_name`]. The older shared `artifacts` collection is
    /// superseded, not read. Needs a reachable Qdrant daemon.
    Qdrant,
    /// Escape hatch — the in-process sqlite-vec `artifact_vec_v2` table. No
    /// daemon; works fully offline on low-end / locked-down machines.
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
/// callers build the store's prefix as `config.collection(ARTIFACT_COLLECTION_PREFIX)`, and the
/// cross-project fan-out enumerates collections by it.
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

/// A vector collection this backend's naming scheme has RETIRED but which still exists.
///
/// Reported, never reclaimed: see [`ArtifactVectorStore::retired_collections`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetiredCollection {
    pub name: String,
    /// Exact point count at the time of the call.
    pub points: u64,
}

/// The collection names the Qdrant scheme has retired, derived from the store's own
/// `prefix` (`{config_prefix}artifact_chunks_`) rather than hard-coded, so a
/// `CODESCOUT_QDRANT_COLLECTION_PREFIX`-isolated run looks for ITS legacy collection and
/// not a neighbour's. Before `6f032dbd` the single shared collection was
/// `config.collection("artifacts")`.
///
/// Empty when `prefix` does not end in `artifact_chunks_`: then the config prefix cannot be
/// recovered, and guessing one could name a collection that belongs to someone else — an
/// absent finding is the honest answer to a question this function cannot ask.
///
/// Compiled for `server-stack` (its only non-test caller) **and for tests**, so its unit test
/// runs in the default build rather than only under a feature no default gate lane enables.
#[cfg(any(feature = "server-stack", test))]
pub(crate) fn retired_collection_names(prefix: &str) -> Vec<String> {
    match prefix.strip_suffix(ARTIFACT_COLLECTION_PREFIX) {
        Some(base) => vec![format!("{base}artifacts")],
        None => Vec::new(),
    }
}

/// One chunk's vector, borrowed, for [`ArtifactVectorStore::upsert_many`].
#[derive(Debug, Clone, Copy)]
pub struct ChunkVector<'a> {
    pub chunk_id: &'a str,
    pub artifact_id: &'a str,
    pub vector: &'a [f32],
}
/// How many embedded vectors go to the store in one request.
///
/// A durable single-point write costs a sync (24.7 ms per point on this host's Qdrant) that a
/// batch of 64 pays once (0.66 ms per point), measured 2026-10-30. 64 vectors of 768 floats are
/// ~200 KB, comfortably under a gRPC message limit, and a larger batch buys little: the
/// per-request cost is already under a millisecond per point.
pub const UPSERT_BATCH: usize = 64;

/// Write `items` to `store` in requests of at most [`UPSERT_BATCH`] vectors.
///
/// For a caller that holds a list of any length (a backfill page, an indexing flush) and must
/// stop at the first store error: a single request over the whole list would grow with the page
/// and could pass the server's message limit. A failure stops at its batch, so the vectors of
/// earlier batches have landed; upsert is idempotent on `chunk_id`, so a retry rewrites them.
pub async fn upsert_in_batches(
    store: &dyn ArtifactVectorStore,
    project_id: &str,
    items: &[ChunkVector<'_>],
) -> Result<()> {
    for part in items.chunks(UPSERT_BATCH) {
        store.upsert_many(project_id, part).await?;
    }
    Ok(())
}

/// Backend-agnostic artifact vector store. Implementations:
/// - [`QdrantArtifactStore`] — default.
/// - [`SqliteVecArtifactStore`] — the daemon-free escape hatch.
///
/// **Grain, stated once because the two ids are easy to swap and nothing
/// downstream would notice.** Vectors are CHUNK-grain: one per `artifact_chunk`
/// row. Everything the catalog then does with a result — filtering, project
/// scope, hydration — is ARTIFACT-grain. So `upsert` takes both ids, `knn`
/// returns the chunk id, and `delete` takes the artifact id and removes every
/// chunk vector under it.
///
/// Until 2026-09-03 `upsert` had a single `id` slot holding, in practice, a
/// chunk id — while `delete`'s held an artifact id, and these docs called both
/// "an artifact's embedding". sqlite-vec tolerated the ambiguity because it can
/// recover the artifact id by joining `artifact_chunk`; Qdrant has no join and
/// silently spent its one id twice. See
/// `docs/issues/archive/2026-09-03-editing-an-artifact-removes-it-from-qdrant-backed-semantic-search.md`.
#[async_trait]
pub trait ArtifactVectorStore: Send + Sync {
    /// Upsert one CHUNK's embedding. `chunk_id` is the vector's identity;
    /// `artifact_id` is the catalog key it belongs to and is what `delete`
    /// later matches on. Idempotent on `chunk_id` — a second call with the same
    /// one overwrites the vector in place.
    async fn upsert(
        &self,
        project_id: &str,
        chunk_id: &str,
        artifact_id: &str,
        vector: &[f32],
    ) -> Result<()>;
    /// Upsert several chunks' embeddings of ONE project; the same contract as [`Self::upsert`]
    /// for each, idempotent on `chunk_id`.
    ///
    /// The default loops [`Self::upsert`], so a backend that gains nothing from batching, and
    /// every test double, need not implement it. A backend whose write costs a round trip and a
    /// sync per call (Qdrant: 24.7 ms per point as single requests, 0.66 ms as one batch of 64,
    /// measured 2026-10-30) overrides it.
    ///
    /// All-or-nothing is NOT promised: an error means "at least one did not land". A caller that
    /// must know which one retries the items singly.
    async fn upsert_many(&self, project_id: &str, items: &[ChunkVector<'_>]) -> Result<()> {
        for it in items {
            self.upsert(project_id, it.chunk_id, it.artifact_id, it.vector)
                .await?;
        }
        Ok(())
    }

    /// Delete EVERY chunk vector belonging to `artifact_id`. Idempotent — an
    /// artifact with no vectors is a no-op.
    ///
    /// Artifact-grain on purpose: an artifact owns N chunk vectors, so a
    /// chunk-grain delete would leave N−1 orphans that no sweep collects.
    async fn delete(&self, artifact_id: &str) -> Result<()>;

    /// Re-point every chunk vector of `old_artifact_id` at `new_artifact_id`.
    /// Returns how many were re-filed; 0 when the artifact had no vectors.
    ///
    /// **Carries no project, deliberately.** An artifact id does not say which
    /// project it belongs to, and a caller that holds a root could pass
    /// it — which is exactly the reason not to take one. Two call sites
    /// deriving the same project by their own routes, and disagreeing, is the
    /// mechanism that filed every non-active project's vectors under the active
    /// one (`99558134`). A signature that never claims to know the project
    /// cannot be wrong about it; implementations locate the vectors by id.
    ///
    /// Exists because a move is a RE-KEY, not a removal: the content is
    /// unchanged, so deleting would drop the artifact out of semantic search
    /// until the next `reembed` — a different silent degradation, not a fix.
    async fn refile(&self, old_artifact_id: &str, new_artifact_id: &str) -> Result<u64>;

    /// Largest positive K accepted by this backend. A full response at this
    /// boundary does not prove that the corpus contains no farther neighbors.
    fn max_knn_k(&self) -> usize {
        usize::MAX
    }

    /// Vector collections this backend's naming scheme has RETIRED that still exist, with
    /// their exact point counts. **Read-only by contract — no implementation may delete,
    /// and there is deliberately no `drop_retired` sibling.**
    ///
    /// The default is empty: a backend that never renamed its storage (sqlite-vec) has
    /// nothing retired, and an in-memory test store has nothing to report. Only the Qdrant
    /// backend overrides it, because its scheme is addressed by a name prefix that can
    /// leave an old collection outside the namespace with no code path left to reach it
    /// (`docs/issues/archive/2026-09-06-the-legacy-artifacts-qdrant-collection-is-orphaned-not-cleaned-up.md`).
    ///
    /// Same lock rule as every method here: never call it while holding the catalog lock.
    async fn retired_collections(&self) -> Result<Vec<RetiredCollection>> {
        Ok(Vec::new())
    }

    /// Dense KNN → ranked `(chunk_id, distance)` pairs, closest first.
    /// Returns at most `k` pairs, subject to the backend's search budget
    /// (sqlite-vec accepts at most 4096 neighbors per query). A short result
    /// may therefore mean budget exhaustion rather than the entire corpus.
    ///
    /// **The returned id is a CHUNK id**, which the caller resolves to its
    /// artifact through `artifact_chunk` — see `semantic_find`. (This doc
    /// promised `artifact_id` until 2026-09-03, a claim the sqlite backend had
    /// already stopped honouring.)
    ///
    /// `project_id = Some` narrows to one project (single-project scope); `None`
    /// searches all (the catalog's scoped filter narrows after hydration either
    /// way).
    ///
    /// **`distance` is LOWER-IS-CLOSER on every backend, by contract.** The two
    /// implementations disagree natively — Qdrant's cosine `score` is a similarity
    /// (higher is better), sqlite-vec's `distance` column is L2 (lower is better)
    /// — so each converts to this polarity before returning. Returning the raw
    /// value would make the number's meaning depend on which backend answered,
    /// with Qdrant's default status hiding it from almost everyone.
    ///
    /// The SCALE remains backend-defined (cosine distance vs L2). Values are
    /// comparable **within one response**, which is what ranking and
    /// starvation-detection need; they are NOT comparable across backends, so no
    /// caller may threshold on an absolute number.
    async fn knn(
        &self,
        project_id: Option<&str>,
        query: &[f32],
        k: usize,
    ) -> Result<Vec<(String, f32)>>;
}

// ---------------------------------------------------------------------------
// Qdrant backend (default)
// ---------------------------------------------------------------------------

#[cfg(feature = "server-stack")]
pub struct QdrantArtifactStore {
    qdrant: QdrantWrap,
    /// `{config_prefix}artifact_chunks_` — every artifact collection starts with
    /// this, which is also how the cross-project fan-out enumerates them.
    prefix: String,
    /// Collections already bootstrapped in this process. Was a `OnceCell<()>`
    /// when there was exactly one collection; a set, now that there is one per
    /// project and a single reindex can touch a sub-project's.
    ensured: tokio::sync::Mutex<std::collections::HashSet<String>>,
}

#[cfg(feature = "server-stack")]
impl QdrantArtifactStore {
    /// Construct over a connected Qdrant. `prefix` is
    /// `config.collection(ARTIFACT_COLLECTION_PREFIX)`.
    ///
    /// **The store deliberately does NOT know the active project.** It used to, purely
    /// to serve as the fallback collection when a caller passed an empty `project_id` —
    /// and that fallback silently filed every non-active target's vectors under the
    /// active project
    /// (`docs/issues/2026-09-03-per-project-vector-collections-follow-the-server-cwd-not-the-workspace-param.md`).
    ///
    /// Removing the field does more than delete dead code. With no notion of an active
    /// project, defaulting to one becomes *unrepresentable* rather than merely unused,
    /// so the defect cannot come back by someone restoring a fallback branch — the
    /// same shape as `read_only.unwrap_or(!is_home)`, where the fix was a form in which
    /// the wrong arm could not be written.
    ///
    /// Every collection name is therefore derived from the `project_id` the caller
    /// passes. Collections are bootstrapped lazily on first write (dim taken from the
    /// first vector), so a remote embedder whose dimension is only known after the
    /// first embed still works.
    pub fn new(qdrant: QdrantWrap, prefix: impl Into<String>) -> Self {
        Self {
            qdrant,
            prefix: prefix.into(),
            ensured: tokio::sync::Mutex::new(std::collections::HashSet::new()),
        }
    }

    /// Which collection a write or a project-scoped read for `project_id` belongs in.
    ///
    /// **An empty `project_id` is a BUG and is refused.** It used to fall back to the
    /// active project's collection, and that fallback is what let
    /// `docs/issues/2026-09-03-per-project-vector-collections-follow-the-server-cwd-not-the-workspace-param.md`
    /// ship: `reindex` computed the id by looking its target up in the deprecated
    /// `[[roots]]` registry, missed for every project under the `[[project]]` model,
    /// and passed `""` — so vectors for any target that was not the active project were
    /// filed under the active one and the call reported success.
    ///
    /// The earlier note here cited "4395 of the 5388 live points carry an empty
    /// `project_id`" as evidence the empty case was real and had to be tolerated. That
    /// count was taken by scrolling the pre-rewrite `artifacts` collection, where the
    /// empty id was the DEFECT being characterised — not a supported input. Restated
    /// here at its author's request, because the original sentence reads as
    /// "legitimate and common" and is the reason the fallback looked deliberate.
    ///
    /// Refusing is safe because the caller set is bounded and known: `upsert` has
    /// exactly one production caller (`tools::reindex`), which now derives the id from
    /// the target it is indexing, and project-scoped `knn` passes
    /// `current_project.abs_path`. Neither can be empty. A future caller that forgets
    /// gets an error naming the problem instead of a silently misfiled vector — which
    /// is the whole difference this class turns on.
    fn collection_for(&self, project_id: &str) -> Result<String> {
        if project_id.is_empty() {
            anyhow::bail!(
                "artifact vector write/read with an EMPTY project_id. The collection is \
                 named from the project path, so there is no correct collection for \
                 this call and the previous fallback (the active project's) silently \
                 misfiled it. Derive the id from the project being indexed or read."
            );
        }
        Ok(artifact_collection_name(&self.prefix, project_id))
    }

    async fn ensure(&self, collection: &str, dim: u64) -> Result<()> {
        if self.ensured.lock().await.contains(collection) {
            return Ok(());
        }
        self.qdrant
            .ensure_artifacts_collection(collection, dim)
            .await?;
        self.ensured.lock().await.insert(collection.to_string());
        Ok(())
    }
}

#[cfg(feature = "server-stack")]
#[async_trait]
impl ArtifactVectorStore for QdrantArtifactStore {
    async fn upsert(
        &self,
        project_id: &str,
        chunk_id: &str,
        artifact_id: &str,
        vector: &[f32],
    ) -> Result<()> {
        if vector.is_empty() {
            anyhow::bail!("artifact embedding dim is 0 (embedder returned an empty vector)");
        }
        // The 16-hex grain guard that stood here until 2026-09-03 is GONE, and
        // its absence is the fix rather than a relaxation. It existed because
        // this backend could not represent a chunk id — one id slot, spent as
        // both the point id and the payload's `artifact_id`. Now that both ids
        // travel, the input it refused is exactly the input this path is for.
        let collection = self.collection_for(project_id)?;
        self.ensure(&collection, vector.len() as u64).await?;
        self.qdrant
            .artifact_upsert(
                &collection,
                project_id,
                chunk_id,
                artifact_id,
                vector.to_vec(),
            )
            .await
    }
    async fn upsert_many(&self, project_id: &str, items: &[ChunkVector<'_>]) -> Result<()> {
        let Some(first) = items.first() else {
            return Ok(());
        };
        if items.iter().any(|i| i.vector.is_empty()) {
            anyhow::bail!("artifact embedding dim is 0 (embedder returned an empty vector)");
        }
        let collection = self.collection_for(project_id)?;
        self.ensure(&collection, first.vector.len() as u64).await?;
        // One request for the whole batch: a single `wait(true)` upsert costs a WAL fsync, which
        // as one request per chunk was ~25 ms of every ~43 ms the reindex spent on a chunk.
        let points = items
            .iter()
            .map(|i| {
                QdrantWrap::artifact_point(project_id, i.chunk_id, i.artifact_id, i.vector.to_vec())
            })
            .collect();
        self.qdrant
            .artifact_upsert_points(&collection, points)
            .await
    }

    async fn delete(&self, artifact_id: &str) -> Result<()> {
        // Fans out over EVERY artifact collection, because the trait's `delete`
        // carries no project and an artifact id does not say which project it
        // belongs to. Deriving one here instead would be a second call site
        // reasoning about the project independently, which is what `99558134`
        // fixed — so the fan-out is the design, not a placeholder.
        //
        // Cost is now real rather than hypothetical: as of 2026-09-04 this has
        // two production callers (`doc(action="delete")` and reindex's
        // removed-file sweep), where it previously had none. Still affordable —
        // `delete` runs ~15 times per 30 days, the sweep only fires for files
        // that actually vanished, and `artifact_id` carries a keyword index, so
        // each probe is an index lookup rather than a scan.
        for collection in self.qdrant.artifact_collections(&self.prefix).await? {
            // Delete by payload FILTER, not by derived point id: an artifact
            // owns N chunk points now, and the old form would remove at most one
            // and leave the rest as orphans no sweep collects.
            self.qdrant
                .artifact_delete(&collection, artifact_id)
                .await?;
        }
        Ok(())
    }

    async fn refile(&self, old_artifact_id: &str, new_artifact_id: &str) -> Result<u64> {
        // Fans out for the same reason `delete` does: an artifact id does not
        // name its project. Unlike `delete` it has no production caller today
        // (`doc(move)` leaves the vector cache to the next index run), so a
        // caller would pay one exact count per collection per move. Affordable
        // because a move is rare
        // (measured over 30 days: `delete` 15, `graft` 1, against `update`'s
        // 2,555) and because `artifact_id` carries a keyword index, so each
        // probe is an index lookup rather than a scan.
        //
        // The alternative — take the project from a caller that holds a root —
        // is the shape that caused `99558134`: a second call site deriving the
        // same value by its own route. Not repeating that for one saved probe.
        let mut total = 0u64;
        for collection in self.qdrant.artifact_collections(&self.prefix).await? {
            total += self
                .qdrant
                .artifact_refile(&collection, old_artifact_id, new_artifact_id)
                .await?;
        }
        Ok(total)
    }

    async fn retired_collections(&self) -> Result<Vec<RetiredCollection>> {
        let mut out = Vec::new();
        for name in retired_collection_names(&self.prefix) {
            if !self.qdrant.collection_exists(&name).await? {
                continue;
            }
            let points = self.qdrant.collection_point_count(&name).await?;
            out.push(RetiredCollection { name, points });
        }
        Ok(out)
    }

    /// `project_id = Some` reads the active project's collection; `None` fans
    /// out across every artifact collection and merges.
    ///
    /// **`None` is not "no filter" here, it is "all projects", and that
    /// distinction is what per-project collections would otherwise have eaten.**
    /// `Find::call` passes `Some` only for `Scope::Project` and `None` for
    /// `repo` / `umbrella` / `all` — the scopes CLAUDE.md documents as reaching
    /// across repos. With one collection per project, honouring `None` by
    /// dropping a payload filter would have silently narrowed those scopes to
    /// the active project, returning a plausible short page and no error.
    ///
    /// Merging is sound because every artifact collection is created by
    /// `ensure_artifacts_collection` with the same `Distance::Cosine`, so the
    /// distances compare directly. A future collection on another metric would
    /// break that silently — which is why the metric lives in one place.
    async fn knn(
        &self,
        project_id: Option<&str>,
        query: &[f32],
        k: usize,
    ) -> Result<Vec<(String, f32)>> {
        let collections: Vec<String> = match project_id {
            Some(pid) => vec![self.collection_for(pid)?],
            None => self.qdrant.artifact_collections(&self.prefix).await?,
        };

        let mut merged: Vec<(String, f32)> = Vec::new();
        for collection in collections {
            if !self.qdrant.collection_exists(&collection).await? {
                continue;
            }
            // `artifact_knn_scored` performs the similarity→distance flip; see
            // its doc comment for why that conversion lives there and not here.
            // Each collection is asked for the full `k`: a project holding all
            // the best hits must be able to supply all of them.
            merged.extend(
                self.qdrant
                    .artifact_knn_scored(&collection, None, query.to_vec(), k)
                    .await?,
            );
        }
        merged.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        merged.truncate(k);
        Ok(merged)
    }
}

// ---------------------------------------------------------------------------
// sqlite-vec backend (escape hatch)
// ---------------------------------------------------------------------------

/// ⚠ **The compile error you may be reading this because of is LOAD-BEARING. It is a
/// deadlock guard.**
///
/// `parking_lot`'s mutex is not reentrant, so a caller that enters these methods
/// while already holding the catalog lock deadlocks outright. `mv` did exactly that
/// in 2026-09 — held the guard and called `refile` — and what stopped it shipping was
/// `error: future cannot be sent between threads safely`. The fix is to **end the
/// guard's scope before the await** (`049c6c97`), never to relax the bound.
///
/// **Two independent things produce that error, and silencing either one leaves the
/// deadlock:**
///
/// | change | what it removes |
/// |---|---|
/// | `parking_lot::Mutex` → `tokio::sync::Mutex` | the guard stops being `!Send` |
/// | `#[async_trait]` → `#[async_trait(?Send)]`, or dropping `: Send + Sync` from `ArtifactVectorStore` (:134) | the requirement that the future BE `Send` |
///
/// **The second is the dangerous one, and the asymmetry is worth naming.** The first
/// is a stray bullet: someone tidying lock types, who never reads this code. The
/// second is what a developer reaches for *when they hit this very error and want it
/// to stop* — so the guard hands them the tool to disable it, at the moment it fires,
/// phrased as the obvious fix. Correct behaviour and the disabling change are
/// prompted by the same event.
///
/// No test covers any of this: no `mv` test drives this backend at all. And note the
/// shape a `?Send` "fix" would have had, because one of the two dead ends on the way
/// to `049c6c97` already had it — dropping the guard inside the `if` branch compiles,
/// and then deadlocks only on the `new_id == a.id` path, the quiet one nobody
/// exercises. Green, shipped, waiting.
///
/// If you must change either, replace the protection rather than remove it.
pub struct SqliteVecArtifactStore {
    catalog: Arc<parking_lot::Mutex<Catalog>>,
}

impl SqliteVecArtifactStore {
    pub fn new(catalog: Arc<parking_lot::Mutex<Catalog>>) -> Self {
        Self { catalog }
    }
}

#[async_trait]
impl ArtifactVectorStore for SqliteVecArtifactStore {
    async fn upsert(
        &self,
        _project_id: &str,
        chunk_id: &str,
        // ACCEPTED AND DELIBERATELY UNUSED — do not "clean this up" by dropping
        // it from the trait. `artifact_vec_v2` is keyed by `chunk_id`, and this
        // backend recovers the artifact id whenever it needs one by joining
        // `artifact_chunk` (see `delete` below, and `semantic_find`). Qdrant has
        // no join, so the trait must carry both; that this impl can ignore one
        // is a property of sqlite, not a redundancy in the signature.
        _artifact_id: &str,
        vector: &[f32],
    ) -> Result<()> {
        // Delegate to the catalog's batch writer — reuses its dimension
        // validation and the BUG-045 DELETE-then-INSERT idempotency contract
        // verbatim (so the sqlite-vec backend behaves exactly as before).
        let cat = self.catalog.lock();
        // Chunk-grain: the embed queue is keyed by `chunk_id` (see
        // `indexer::embed_queue_items`), so vectors belong in the chunk-keyed
        // `artifact_vec_v2`, never the artifact-keyed v1 table.
        crate::librarian::indexer::write_embeddings_v2(
            &cat,
            &[(chunk_id.to_string(), vector.to_vec())],
        )
    }

    async fn delete(&self, id: &str) -> Result<()> {
        let cat = self.catalog.lock();
        // `id` here is an ARTIFACT id — the trait's delete is artifact-grain —
        // so the chunk vectors must be reached via `artifact_chunk` rather than
        // deleted by id. The `artifact_vec_v2_cascade_delete` trigger is NOT
        // available on this path: it fires on `artifact_chunk` deletion, and no
        // artifact row is removed here. Missing this reds nothing; the cost is
        // an accumulating orphan set that no sweep collects.
        crate::librarian::indexer::delete_chunk_vectors(&cat, id)?;
        Ok(())
    }

    async fn refile(&self, old_artifact_id: &str, new_artifact_id: &str) -> Result<u64> {
        // sqlite-vec keys vectors by `chunk_id` in `artifact_vec_v2` and reaches
        // the artifact through `artifact_chunk`, so re-filing is a re-point of
        // that join row — the vectors themselves are never touched or recomputed.
        //
        // THIS BACKEND'S FAILURE IS THE MIRROR OF QDRANT'S, not the same one.
        // `artifact_chunk.artifact_id` is `REFERENCES artifact(id) ON DELETE
        // CASCADE`, and `artifact_vec_v2_cascade_delete` fires AFTER DELETE ON
        // artifact_chunk. So when a graft (`graft_rows`) drops the old artifact row, the
        // chunks cascade away and take their vectors with them: Qdrant strands
        // vectors under a dead id, sqlite DELETES them and leaves the artifact
        // unsearchable until someone reindexes. Both silent, opposite directions.
        //
        // ORDERING IS LOAD-BEARING and is the caller's contract: this must run
        // AFTER the new artifact row exists (the FK above rejects it otherwise)
        // and BEFORE the graft drops the old one (after, there is nothing left
        // to re-point). A caller runs it between those two steps; none does today.
        let cat = self.catalog.lock();
        let n = cat.conn.execute(
            "UPDATE artifact_chunk SET artifact_id = ?1 WHERE artifact_id = ?2",
            rusqlite::params![new_artifact_id, old_artifact_id],
        )?;
        Ok(n as u64)
    }

    fn max_knn_k(&self) -> usize {
        4096
    }

    async fn knn(
        &self,
        _project_id: Option<&str>,
        query: &[f32],
        k: usize,
    ) -> Result<Vec<(String, f32)>> {
        // sqlite-vec has no project_id column; the catalog's scoped filter does
        // the project narrowing after hydration (results match the Qdrant path).
        //
        // sqlite-vec rejects KNN requests above 4096. Direct callers may ask
        // for more, so enforce this backend's bound before issuing SQL too.
        // The coordinator also reads max_knn_k to distinguish this budget
        // from corpus exhaustion. Ranking and smaller requests are unchanged.
        let k = k.min(self.max_knn_k());
        // artifact_vec_v2 uses sqlite-vec's default L2 distance: lower is closer,
        // matching the trait contract without Qdrant's similarity conversion.
        let blob: Vec<u8> = query.iter().flat_map(|f| f.to_le_bytes()).collect();
        let cat = self.catalog.lock();
        let mut stmt = cat.conn.prepare(
            "SELECT id, distance FROM artifact_vec_v2 WHERE embedding MATCH vec_f32(?1) ORDER BY distance LIMIT ?2",
        )?;
        let hits = stmt
            .query_map(rusqlite::params![blob, k as i64], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)? as f32))
            })?
            .collect::<rusqlite::Result<Vec<(String, f32)>>>()?;
        Ok(hits)
    }
}

#[cfg(test)]
pub mod test_support {
    //! In-memory artifact store for trait-level + coordinator tests.
    use super::*;
    use std::collections::HashMap;

    /// `(project_id, artifact_id, vector)`, keyed by chunk id.
    ///
    /// `artifact_id` is not bookkeeping: `delete` is artifact-grain by contract,
    /// so without it this fixture could only ever remove one point and would
    /// silently pass a chunk-grain delete that leaves orphans — the exact defect
    /// the Qdrant filtered delete exists to avoid.
    type StoredPoint = (String, String, Vec<f32>);

    #[derive(Default)]
    pub struct InMemoryArtifactStore {
        points: parking_lot::Mutex<HashMap<String, StoredPoint>>,
    }

    /// Wraps [`InMemoryArtifactStore`] and records HOW it was written to: single `upsert` calls,
    /// and the size of every `upsert_many` request. For a test that asserts a caller batches,
    /// which no count of what landed can express.
    #[derive(Default)]
    pub struct BatchRecordingStore {
        inner: InMemoryArtifactStore,
        pub single_calls: std::sync::atomic::AtomicUsize,
        pub batch_sizes: parking_lot::Mutex<Vec<usize>>,
    }

    #[async_trait]
    impl ArtifactVectorStore for BatchRecordingStore {
        async fn upsert(
            &self,
            project_id: &str,
            chunk_id: &str,
            artifact_id: &str,
            vector: &[f32],
        ) -> Result<()> {
            self.single_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.inner
                .upsert(project_id, chunk_id, artifact_id, vector)
                .await
        }

        async fn upsert_many(&self, project_id: &str, items: &[ChunkVector<'_>]) -> Result<()> {
            self.batch_sizes.lock().push(items.len());
            for i in items {
                self.inner
                    .upsert(project_id, i.chunk_id, i.artifact_id, i.vector)
                    .await?;
            }
            Ok(())
        }

        async fn delete(&self, artifact_id: &str) -> Result<()> {
            self.inner.delete(artifact_id).await
        }

        async fn refile(&self, old_artifact_id: &str, new_artifact_id: &str) -> Result<u64> {
            self.inner.refile(old_artifact_id, new_artifact_id).await
        }

        async fn knn(
            &self,
            project_id: Option<&str>,
            query: &[f32],
            k: usize,
        ) -> Result<Vec<(String, f32)>> {
            self.inner.knn(project_id, query, k).await
        }
    }

    impl InMemoryArtifactStore {
        /// Every distinct `project_id` this store was written with, sorted.
        ///
        /// Exists so a coordinator test can assert WHICH project a write was filed
        /// under, not merely that a write happened. That distinction is the whole of
        /// `docs/issues/2026-09-03-per-project-vector-collections-follow-the-server-cwd-not-the-workspace-param.md`:
        /// the misfiling reindex reported `embedded: N` and `embed_error_count: 0`, so
        /// every count-shaped assertion passed while the vectors went to another
        /// project's collection. A test reading only counters cannot fail on it.
        pub fn project_ids(&self) -> Vec<String> {
            let mut ids: Vec<String> = self
                .points
                .lock()
                .values()
                .map(|(pid, _, _)| pid.clone())
                .collect();
            ids.sort();
            ids.dedup();
            ids
        }

        /// `(artifact_id, vector)` for the chunk stored under `chunk_id`, if any.
        ///
        /// The sibling of `project_ids` and there for the same reason: a coordinator
        /// test needs to assert WHICH artifact a chunk now belongs to and that its
        /// vector is byte-unchanged, neither of which any count can express. Re-filing
        /// is defined precisely by "the owner moved and the vector did not", so a
        /// test that could only count would pass against an implementation that
        /// deleted and re-embedded — the outcome re-filing exists to avoid.
        pub fn chunk(&self, chunk_id: &str) -> Option<(String, Vec<f32>)> {
            self.points
                .lock()
                .get(chunk_id)
                .map(|(_, aid, v)| (aid.clone(), v.clone()))
        }

        /// How many stored chunks currently belong to `artifact_id`.
        ///
        /// Deliberately a per-ARTIFACT count rather than a total: the two backends'
        /// pre-fix failures are opposite (vectors stranded under the old id vs.
        /// deleted outright), and only a count that names the id can tell those
        /// apart. A store-wide total is equal under both.
        pub fn chunks_under(&self, artifact_id: &str) -> usize {
            self.points
                .lock()
                .values()
                .filter(|(_, aid, _)| aid == artifact_id)
                .count()
        }
    }

    fn cosine(a: &[f32], b: &[f32]) -> f32 {
        let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        let na = a.iter().map(|x| x * x).sum::<f32>().sqrt();
        let nb = b.iter().map(|x| x * x).sum::<f32>().sqrt();
        if na == 0.0 || nb == 0.0 {
            0.0
        } else {
            dot / (na * nb)
        }
    }

    #[async_trait]
    impl ArtifactVectorStore for InMemoryArtifactStore {
        async fn upsert(
            &self,
            project_id: &str,
            chunk_id: &str,
            artifact_id: &str,
            vector: &[f32],
        ) -> Result<()> {
            self.points.lock().insert(
                chunk_id.to_string(),
                (
                    project_id.to_string(),
                    artifact_id.to_string(),
                    vector.to_vec(),
                ),
            );
            Ok(())
        }

        async fn delete(&self, artifact_id: &str) -> Result<()> {
            // Artifact-grain: remove EVERY chunk point under this artifact, which
            // is what the trait promises and what the Qdrant filtered delete and
            // sqlite's `delete_chunk_vectors` both do. Removing by key would make
            // this fixture agree with a one-point delete and hide the orphan bug.
            self.points
                .lock()
                .retain(|_, (_, aid, _)| aid != artifact_id);
            Ok(())
        }

        async fn refile(&self, old_artifact_id: &str, new_artifact_id: &str) -> Result<u64> {
            // Artifact-grain and IN PLACE, mirroring `delete` above: re-point
            // EVERY chunk point under the artifact and keep its vector and
            // chunk_id untouched. Re-inserting under a fresh key instead would
            // let a fixture agree with an implementation that silently
            // re-embeds, which is the exact behaviour re-filing exists to avoid.
            let mut pts = self.points.lock();
            let mut n = 0u64;
            for (_, aid, _) in pts.values_mut() {
                if aid == old_artifact_id {
                    *aid = new_artifact_id.to_string();
                    n += 1;
                }
            }
            Ok(n)
        }

        async fn knn(
            &self,
            project_id: Option<&str>,
            query: &[f32],
            k: usize,
        ) -> Result<Vec<(String, f32)>> {
            let pts = self.points.lock();
            // Cosine SIMILARITY internally, converted to the trait's
            // lower-is-closer distance on the way out — the same flip the Qdrant
            // backend does, so a test fixture cannot accidentally encode the
            // opposite polarity from production.
            let mut scored: Vec<(String, f32)> = pts
                .iter()
                .filter(|(_, (pid, _, _))| project_id.is_none_or(|p| p == pid))
                .map(|(id, (_, _, v))| (id.clone(), 1.0 - cosine(query, v)))
                .collect();
            scored.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
            scored.truncate(k);
            Ok(scored)
        }
    }
}

#[cfg(test)]
mod batching_tests {
    use super::test_support::BatchRecordingStore;
    use super::*;

    fn items(n: usize) -> (Vec<String>, Vec<Vec<f32>>) {
        (
            (0..n).map(|i| format!("c{i}")).collect(),
            vec![vec![1.0, 0.0]; n],
        )
    }

    /// 150 vectors are three requests of 64, 64 and 22, in order: the slice size is the cap, the
    /// remainder is not dropped, and nothing is sent singly.
    #[tokio::test]
    async fn a_long_list_is_sliced_into_requests_of_at_most_the_batch_size() {
        let (ids, vecs) = items(150);
        let chunk_vectors: Vec<ChunkVector<'_>> = ids
            .iter()
            .zip(&vecs)
            .map(|(c, v)| ChunkVector {
                chunk_id: c,
                artifact_id: "a",
                vector: v,
            })
            .collect();
        let store = BatchRecordingStore::default();
        upsert_in_batches(&store, "p", &chunk_vectors)
            .await
            .unwrap();
        assert_eq!(store.batch_sizes.lock().clone(), vec![64, 64, 22]);
        assert_eq!(
            store.single_calls.load(std::sync::atomic::Ordering::SeqCst),
            0
        );
    }

    /// An empty list is no request at all, not an empty one.
    #[tokio::test]
    async fn an_empty_list_sends_nothing() {
        let store = BatchRecordingStore::default();
        upsert_in_batches(&store, "p", &[]).await.unwrap();
        assert!(store.batch_sizes.lock().is_empty());
    }
}

#[cfg(test)]
mod backend_tests {
    use super::test_support::InMemoryArtifactStore;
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

    /// The retired name is derived from the store's own prefix, so an isolated bench run
    /// (`CODESCOUT_QDRANT_COLLECTION_PREFIX`) looks for ITS legacy collection, and a prefix that
    /// cannot be traced back to the per-project scheme names nothing rather than guessing.
    #[test]
    fn the_retired_collection_name_follows_the_config_prefix_and_never_guesses() {
        assert_eq!(
            retired_collection_names("artifact_chunks_"),
            vec!["artifacts".to_string()]
        );
        assert_eq!(
            retired_collection_names("bench7_artifact_chunks_"),
            vec!["bench7_artifacts".to_string()],
            "an isolated run must not report the shared host's collection as its own"
        );
        assert!(
            retired_collection_names("something_else_").is_empty(),
            "a prefix that is not the per-project scheme's cannot yield a config prefix"
        );
    }

    /// The default is empty — the sqlite-vec backend and the in-memory store have no retired
    /// naming scheme, and must be silent without opting out. Pins the contract the doctor check's
    /// control relies on.
    #[tokio::test]
    async fn a_store_that_keeps_the_default_has_nothing_retired() {
        assert!(InMemoryArtifactStore::default()
            .retired_collections()
            .await
            .unwrap()
            .is_empty());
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

    #[tokio::test]
    async fn knn_filters_by_project_id() {
        let store = InMemoryArtifactStore::default();
        store.upsert("p1", "a", "art-a", &[1.0, 0.0]).await.unwrap();
        store.upsert("p2", "b", "art-b", &[1.0, 0.0]).await.unwrap();

        // Scoped to p1 → only "a".
        let scoped: Vec<String> = store
            .knn(Some("p1"), &[1.0, 0.0], 10)
            .await
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(scoped, vec!["a".to_string()]);
        // Unscoped → both.
        let mut all: Vec<String> = store
            .knn(None, &[1.0, 0.0], 10)
            .await
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        all.sort();
        assert_eq!(all, vec!["a".to_string(), "b".to_string()]);
    }

    /// The trait's polarity contract: `knn` returns a DISTANCE, lower-is-closer,
    /// on every backend. The in-memory store computes cosine similarity natively
    /// and must flip it, exactly as the Qdrant backend flips `ScoredPoint.score`.
    ///
    /// Without this, a fixture encoding the OPPOSITE polarity from production
    /// would let every downstream ranking test pass while the two real backends
    /// disagreed about which direction is good — and Qdrant's default status
    /// would keep that hidden from all but escape-hatch users.
    ///
    /// BUG docs/issues/archive/2026-08-27-semantic-find-fills-the-page-past-relevance-with-no-score.md
    #[tokio::test]
    async fn knn_returns_lower_is_closer_distance() {
        let store = InMemoryArtifactStore::default();
        store
            .upsert("p", "near", "art-near", &[1.0, 0.0])
            .await
            .unwrap();
        store
            .upsert("p", "far", "art-far", &[0.0, 1.0])
            .await
            .unwrap();

        let hits = store.knn(Some("p"), &[1.0, 0.0], 10).await.unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].0, "near", "closest must sort first");
        assert!(
            hits[0].1 < hits[1].1,
            "distance must ASCEND with dissimilarity, got {hits:?}"
        );
        assert!(
            hits[0].1.abs() < 1e-6,
            "an identical vector is distance ~0, got {}",
            hits[0].1
        );
    }

    #[tokio::test]
    async fn delete_is_idempotent() {
        let store = InMemoryArtifactStore::default();
        // `delete` is ARTIFACT-grain: the id it takes is deliberately NOT the id
        // `upsert` keyed the point on. Using one value for both here would let a
        // chunk-grain delete pass this test unchanged.
        store.upsert("p", "chunk-a", "art-a", &[1.0]).await.unwrap();
        store.delete("art-a").await.unwrap();
        store.delete("art-a").await.unwrap(); // already gone → no-op
        assert!(store.knn(None, &[1.0], 10).await.unwrap().is_empty());
    }

    /// `delete` removes EVERY chunk point under one artifact, not just one.
    ///
    /// The failure this exists for is silent: an artifact owns N points, so a
    /// delete that removes one leaves N-1 orphans that still answer queries and
    /// that no sweep collects. A single-chunk fixture cannot express it — one
    /// point behaves identically under "delete all" and "delete first" — so the
    /// THREE chunks below are load-bearing, and so is the fourth point under a
    /// DIFFERENT artifact, which is what stops a delete-everything from passing.
    #[tokio::test]
    async fn deleting_an_artifact_removes_every_one_of_its_chunk_points() {
        let store = InMemoryArtifactStore::default();
        for c in ["c1", "c2", "c3"] {
            store.upsert("p", c, "art-a", &[1.0, 0.0]).await.unwrap();
        }
        store.upsert("p", "c9", "art-b", &[1.0, 0.0]).await.unwrap();

        store.delete("art-a").await.unwrap();

        let left: Vec<String> = store
            .knn(None, &[1.0, 0.0], 10)
            .await
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(
            left,
            vec!["c9".to_string()],
            "every chunk of art-a must go, and art-b's must stay"
        );
    }

    /// Re-filing moves EVERY chunk of one artifact and leaves the others alone.
    ///
    /// The decoy artifact is load-bearing in the same way the three chunks are: a
    /// `refile` that re-pointed every row in the store would satisfy an assertion
    /// that only checked the target, and over-reach is the direction that costs
    /// something here — it would silently merge two artifacts' vectors.
    #[tokio::test]
    async fn refile_moves_every_chunk_of_one_artifact_and_no_others() {
        let store = InMemoryArtifactStore::default();
        for c in ["c1", "c2", "c3"] {
            store.upsert("p", c, "art-old", &[1.0, 0.0]).await.unwrap();
        }
        store.upsert("p", "c9", "art-b", &[1.0, 0.0]).await.unwrap();

        assert_eq!(store.refile("art-old", "art-new").await.unwrap(), 3);

        assert_eq!(store.chunks_under("art-new"), 3);
        assert_eq!(
            store.chunks_under("art-b"),
            1,
            "an unrelated artifact moved"
        );
        assert_eq!(
            store.chunks_under("art-old"),
            0,
            "a chunk still answers under the dead id -- exactly the orphan this fixes"
        );
    }

    /// The whole point of re-filing over deleting: the VECTORS survive.
    ///
    /// Asserted by value, not by count. A `refile` implemented as delete-then-
    /// reinsert-with-a-zero-vector, or one that dropped the chunk and let a later
    /// reindex recreate it, both keep the count at 3 and pass any test that only
    /// counts. What distinguishes re-filing from deleting is that no embedder ran,
    /// and the observable proof of that is the bytes being unchanged.
    #[tokio::test]
    async fn refile_preserves_the_vectors_and_the_chunk_ids() {
        let store = InMemoryArtifactStore::default();
        store
            .upsert("p", "c1", "art-old", &[0.25, 0.75])
            .await
            .unwrap();
        store
            .upsert("p", "c2", "art-old", &[0.5, 0.5])
            .await
            .unwrap();

        store.refile("art-old", "art-new").await.unwrap();

        // Chunk ids are the point KEYS and must be untouched: the catalog's
        // `artifact_chunk` rows still name them, so a re-keyed point is an orphan
        // wearing the right artifact id.
        assert_eq!(
            store.chunk("c1"),
            Some(("art-new".to_string(), vec![0.25, 0.75]))
        );
        assert_eq!(
            store.chunk("c2"),
            Some(("art-new".to_string(), vec![0.5, 0.5]))
        );
    }

    /// An artifact with no vectors re-files zero, and says so rather than erroring.
    ///
    /// `mv` calls this on every id-changing move, including for artifacts that were
    /// never embedded (a lean build, an unreachable Qdrant, a file added since the
    /// last reindex). A `refile` that failed there would turn a working archive into
    /// a refused one.
    #[tokio::test]
    async fn refile_of_an_artifact_with_no_vectors_is_zero_not_an_error() {
        let store = InMemoryArtifactStore::default();
        store.upsert("p", "c1", "art-b", &[1.0, 0.0]).await.unwrap();

        assert_eq!(store.refile("art-ghost", "art-new").await.unwrap(), 0);
        assert_eq!(
            store.chunk("c1").map(|(aid, _)| aid),
            Some("art-b".to_string()),
            "a no-op refile must not touch an unrelated artifact"
        );
    }

    #[tokio::test]
    async fn the_sqlite_store_writes_a_chunk_id_into_v2_and_never_into_v1() {
        // LOAD-BEARING: this drives `SqliteVecArtifactStore::upsert` — the
        // PRODUCTION writer — and NOT `write_embeddings_v2` directly. A test
        // that calls the new function proves the function works and says
        // nothing about whether anything calls it, which is exactly how this
        // task would otherwise have shipped `write_embeddings_v2` as dead code.
        //
        // The ids MUST come from `embed_queue_items`, never a literal. Every
        // existing `semantic_find` test hand-feeds an ARTIFACT id, which is
        // precisely why none of them noticed when the queue was re-keyed to
        // chunk ids. Replace the queue with literals here and this test
        // silently rejoins that population.
        let cat = Catalog::open_in_memory().unwrap();
        crate::librarian::catalog::artifact::upsert(
            &cat,
            &crate::librarian::catalog::artifact::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        let queue = crate::librarian::indexer::embed_queue_items(
            &cat,
            "a",
            Some("T".into()),
            "# T\n\n## W-1 — x\n\nalpha\n\n## W-2 — y\n\nbeta\n",
            crate::librarian::catalog::chunk::ChunkGrain::Chunk,
        )
        .unwrap();
        // Without >1 chunk the grain bug is UNREPRESENTABLE by this fixture: a
        // single-chunk artifact's chunk id and artifact id fail the same way,
        // so the test would pass under both the broken and the fixed writer.
        assert!(
            queue.len() > 1,
            "fixture must yield >1 chunk, got {}",
            queue.len()
        );

        let cat = std::sync::Arc::new(parking_lot::Mutex::new(cat));
        let store = SqliteVecArtifactStore::new(cat.clone());
        for item in &queue {
            store
                .upsert(
                    "proj",
                    &item.chunk_id,
                    &item.artifact_id,
                    &vec![0.5f32; 768],
                )
                .await
                .unwrap();
        }

        let guard = cat.lock();
        for item in &queue {
            let id = &item.chunk_id;
            let n: i64 = guard
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM artifact_vec_v2 WHERE id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "chunk {id} must reach artifact_vec_v2");
        }
        // The half above is monotone under a writer that writes v2 AND v1. That
        // used to be checked as `COUNT(*) FROM artifact_vec == 0`; since schema
        // v13 the v1 table does not exist, so such a writer fails with "no such
        // table" at upsert, and what is left to guard is the table returning.
        let v1_tables: i64 = guard
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name = 'artifact_vec'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v1_tables, 0, "the retired v1 table must not be re-created");
    }

    #[tokio::test]
    async fn sqlite_knn_bounds_large_requests_without_losing_nearest_chunks() {
        let cat = std::sync::Arc::new(parking_lot::Mutex::new(Catalog::open_in_memory().unwrap()));
        let store = SqliteVecArtifactStore::new(cat);
        // More rows than SQLite's KNN ceiling distinguishes a safe bound from an
        // arbitrary small cap. Unique distances also pin ranking and membership.
        for i in 0..4100 {
            let mut vector = vec![0.0; 768];
            vector[0] = i as f32;
            store
                .upsert("p", &format!("chunk-{i}"), "a", &vector)
                .await
                .unwrap();
        }
        let query = vec![0.0; 768];
        for requested in [8000, usize::MAX] {
            let hits = store.knn(None, &query, requested).await.unwrap();
            assert_eq!(hits.len(), 4096);
            for (i, (id, distance)) in hits.iter().enumerate() {
                assert_eq!(id, &format!("chunk-{i}"));
                assert_eq!(*distance, i as f32);
            }
        }
        let small = store.knn(None, &query, 3).await.unwrap();
        assert_eq!(
            small.iter().map(|h| h.0.as_str()).collect::<Vec<_>>(),
            ["chunk-0", "chunk-1", "chunk-2"]
        );
    }
}
