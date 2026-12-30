use crate::retrieval::archived::is_document_path;
use crate::retrieval::code_store::{ChunkKind, DOCUMENT_LANGUAGE};
use anyhow::{Context, Result};
use qdrant_client::qdrant::{
    Condition, DeletePointsBuilder, Distance, Filter, Fusion, Modifier, PointStruct, PointsIdsList,
    PrefetchQueryBuilder, Query, QueryPointsBuilder, ScrollPointsBuilder, SearchParamsBuilder,
    SparseVectorBuilder, UpsertPointsBuilder, Vector, VectorInput,
};
use qdrant_client::qdrant::{
    CountPointsBuilder, CreateFieldIndexCollectionBuilder, FacetCountsBuilder, FieldType,
    KeywordIndexParamsBuilder,
};
use qdrant_client::qdrant::{
    CreateCollectionBuilder, SparseVectorParamsBuilder, SparseVectorsConfigBuilder,
    VectorParamsBuilder, VectorsConfigBuilder,
};
use qdrant_client::Qdrant;

/// Ceiling for a Qdrant *bootstrap* operation — either `QdrantWrap::connect`'s
/// own connection handshake, or a first-use collection-ensure call such as
/// `ensure_memories_collection`. Distinct from the 120s *operation* timeout
/// baked into the qdrant-client builder, which bounds individual RPCs once
/// connected but does not cover connection establishment itself. A
/// reachable-but-hung Qdrant (TCP accepts, no reply) would otherwise block a
/// caller for the full 120s (or longer — connection establishment isn't
/// covered by that timeout at all), which can exceed a host's session-init
/// budget. See docs/issues/archive/2026-06-24-qdrant-hang-wedges-mcp-startup.md.
pub const QDRANT_BOOTSTRAP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

pub struct QdrantWrap {
    pub client: Qdrant,
}
/// Qdrant point IDs must be u64 or UUID — hash the chunk_id string to u64.
fn chunk_id_to_point_id(s: &str) -> u64 {
    use sha2::Digest;
    let hash = sha2::Sha256::digest(s.as_bytes());
    u64::from_le_bytes(hash[..8].try_into().unwrap())
}
/// One payload index a code collection must carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CodePayloadIndex {
    field: &'static str,
    /// Qdrant's multi-tenant layout: points of one `project_id` are stored together,
    /// which is the shape of every filter on this collection (one project per query).
    is_tenant: bool,
}

/// The keyword indexes every code collection carries, in creation order.
///
/// `project_id` is in every filter on the collection (`build_query_filter`,
/// `scroll_chunk_refs`, `project_has_chunks`, `project_index_stats`); `file_path` is in
/// the worktree exclusion (`must_not`) and is the key `project_index_stats` facets on.
/// Without them each filtered request scans every point of a collection shared by
/// every project on the host: measured 2026-10-30 on the live 737k-point
/// `code_chunks`, an exact filtered count took 5.7 s and one 1000-point scroll page
/// 0.58 s, where the `project_id`-indexed artifact collection answered in milliseconds.
/// docs/issues/2026-10-30-code-chunks-collection-has-no-payload-index-so-every-project-filter-scans-every-point.md
///
/// `language` splits a search into code and documents. The payload is on disk, so without the
/// index the exact scan of [`build_query_points`] reads it once for each chunk of the project:
/// 81 ms instead of 9 for a project of 153k chunks (2026-12-30).
const CODE_PAYLOAD_INDEXES: [CodePayloadIndex; 3] = [
    CodePayloadIndex {
        field: "project_id",
        is_tenant: true,
    },
    CodePayloadIndex {
        field: "file_path",
        is_tenant: false,
    },
    CodePayloadIndex {
        field: "language",
        is_tenant: false,
    },
];

/// The code indexes absent from a collection whose payload schema has `existing` keys.
///
/// Pure, so the "which writes does a shared collection get" decision is testable
/// without a live Qdrant. A key that is present counts as indexed whatever its type:
/// this never replaces an index someone else made.
fn missing_code_payload_indexes(existing: &[String]) -> Vec<CodePayloadIndex> {
    CODE_PAYLOAD_INDEXES
        .into_iter()
        .filter(|ix| !existing.iter().any(|k| k == ix.field))
        .collect()
}

/// The `Filter` every `hybrid_query` leg runs with.
///
/// Extracted as a pure function for two reasons. It is the ONE place the
/// filter shape is decided, so the dense prefetch, the sparse prefetch and the
/// dense-only branch cannot drift apart; and the shape is unit-testable
/// without a live Qdrant.
///
/// ## One `MatchAny`, not one condition per value (C2)
///
/// `exclude_paths` collapses into a **single** `MatchAny` condition. Qdrant
/// evaluates `must_not` conditions one at a time, and when this was measured the
/// collection carried no payload index on `file_path` (it gets one from
/// `ensure_collection` since 2026-10-30), so N conditions cost N passes. Measured on
/// the live 576k-point `code_chunks` collection, same query shape, identical
/// top-10 ids and scores both ways:
///
/// | excluded paths | one condition each | single `MatchAny` |
/// |---|---|---|
/// | 500   | 2.35 s  | 0.58 s |
/// | 2 000 | 9.32 s  | 0.56 s |
/// | 8 000 | 37.29 s | 0.57 s |
///
/// This is not a tail case. `sync_worktree` marks every file dirty whenever
/// main has never been indexed, so "every path in the repo lands in this
/// filter" is the *certain* state on a fresh main, not an unlucky one.
///
/// ## `overlay_project_id`: one ranking over two projects (C1)
///
/// With an overlay the filter covers **both** projects in a single query, and
/// the path exclusion is *nested* so it binds only to `project_id`:
///
/// ```text
/// must:     [ project_id MatchAny [primary, overlay] ]
/// must_not: [ language = markdown,                           // kind = Code
///             Filter { must_not: [ language = markdown ] },  // kind = Documents
///             Filter { must: [ project_id = primary,
///                              file_path MatchAny [...] ] } ] // primary only
/// ```
///
/// The nesting is the whole point. Flattening those two inner conditions up
/// into the outer `must_not` would exclude the paths from the **overlay** too
/// — and the overlay (a worktree delta) holds nothing *but* those paths, so
/// the flattened form silently returns main-minus-dirty and nothing else.
/// Dropping the nested `project_id` condition does the same thing.
///
/// Why one query rather than two merged lists: with `disable_sparse == false`
/// (the default) Qdrant's `Hit.score` is the RRF fusion score, a function of
/// **rank position only** — measured on the live collection as 0.5, 0.333,
/// 0.25, 0.2, 0.167 … = `1/(1 + rank)`. It carries no information about
/// content, corpus size or similarity, so a 3-chunk delta produces the same
/// top-3 scores as a 500k-chunk main index and a score-sorted merge hands the
/// delta half of every page regardless of relevance. Ranking both projects in
/// one query is what makes the scores mean the same thing. See
/// [`crate::retrieval::search::merge_hits`] and
/// [`crate::retrieval::code_store::CodeVectorStore::query_overlay`].
fn build_query_filter(
    project_id: &str,
    overlay_project_id: Option<&str>,
    kind: ChunkKind,
    exclude_paths: &[String],
) -> Filter {
    let must = match overlay_project_id {
        Some(overlay) => vec![Condition::matches(
            "project_id",
            vec![project_id.to_string(), overlay.to_string()],
        )],
        None => vec![Condition::matches("project_id", project_id.to_string())],
    };

    let mut must_not: Vec<Condition> = Vec::new();
    // Deliberately NOT nested: the kind applies to both projects of an overlay.
    if let Some(wanted) = kind.wants_document() {
        let is_document = Condition::matches("language", DOCUMENT_LANGUAGE.to_string());
        must_not.push(if wanted {
            // "Not a non-document", because a collection has no index on `language` until the next
            // `codescout index`: as a `must` without it, the same
            // condition took a sparse leg of 60 hits from 70 ms to 107 (2026-12-29, 152k chunks).
            Condition::from(Filter {
                must_not: vec![is_document],
                ..Default::default()
            })
        } else {
            is_document
        });
    }
    // Guarded on non-empty: `Condition::matches(field, vec![])` would emit a
    // `MatchAny` over an empty keyword set, which is a real condition Qdrant
    // still has to evaluate rather than the no-op an empty list means here.
    if !exclude_paths.is_empty() {
        must_not.push(match overlay_project_id {
            Some(_) => Condition::from(Filter {
                must: vec![
                    Condition::matches("project_id", project_id.to_string()),
                    Condition::matches("file_path", exclude_paths.to_vec()),
                ],
                ..Default::default()
            }),
            None => Condition::matches("file_path", exclude_paths.to_vec()),
        });
    }

    Filter {
        must,
        must_not,
        ..Default::default()
    }
}

/// Build the Qdrant `QueryPoints` request for `hybrid_query`.
///
/// Extracted as a pure function so the outer fusion limit and dense-only tie
/// margin are unit-testable without a live Qdrant:
///
/// - **Hybrid RRF (`disable_sparse == false`)**: keeps both prefetch limits
///   unchanged (`dense_limit = limit`, `sparse_limit = ceil(limit * max(bm25_boost, 0.1))`),
///   and raises the outer fusion limit to `dense_limit + sparse_limit` — the full
///   fused union of both prefetch legs — so Qdrant never cuts an RRF tie group
///   before [`decode_query_hits`] sorts deterministically and truncates to `limit`.
/// - **Dense-only (`disable_sparse == true`)**: adds a small tie-margin
///   (`min(limit, 16)`) so small cosine tie groups at the `limit` cut are seen
///   before [`decode_query_hits`] sorts and truncates to `limit`.
///
/// The dense leg is exact in both arms. The approximate search walks a graph over all projects, and
/// chunks that pass the filter can be out of its reach: one project of 11 got 0 of its 961 document
/// chunks for each query, and about one query in four missed one of its true first 10 (2026-12-30).
/// docs/boxes/quality/bugs/2026-12-30-search-by-description-shows-no-document-of-one-project-the.md
fn build_query_points(
    collection: &str,
    filter: Filter,
    dense: &[f32],
    sparse: &crate::retrieval::embedder::SparseVector,
    limit: usize,
    bm25_boost: f32,
    disable_sparse: bool,
) -> qdrant_client::qdrant::QueryPoints {
    let dense_limit = limit as u64;
    let exact = SearchParamsBuilder::default().exact(true);
    if disable_sparse {
        // Pure dense — no fusion, no sparse leg. Add a small tie-margin so
        // equal cosine scores at the `limit` cut can be tie-broken in Rust.
        let tie_margin = dense_limit.min(16);
        QueryPointsBuilder::new(collection)
            .query(Query::new_nearest(VectorInput::new_dense(dense.to_vec())))
            .using("dense")
            .params(exact)
            .filter(filter)
            .limit(dense_limit.saturating_add(tie_margin))
            .with_payload(true)
            .build()
    } else {
        let sparse_limit = ((limit as f32) * bm25_boost.max(0.1)).ceil() as u64;
        // Request the entire fused union of both prefetch legs so Qdrant never
        // cuts an RRF tie group arbitrarily before Rust sorts and truncates.
        let outer_limit = dense_limit.saturating_add(sparse_limit);

        let dense_prefetch = PrefetchQueryBuilder::default()
            .query(Query::new_nearest(VectorInput::new_dense(dense.to_vec())))
            .using("dense")
            .params(exact)
            .filter(filter.clone())
            .limit(dense_limit)
            .build();

        let sparse_prefetch = PrefetchQueryBuilder::default()
            .query(Query::new_nearest(VectorInput::new_sparse(
                sparse.indices.clone(),
                sparse.values.clone(),
            )))
            .using("sparse")
            .filter(filter)
            .limit(sparse_limit)
            .build();

        QueryPointsBuilder::new(collection)
            .add_prefetch(dense_prefetch)
            .add_prefetch(sparse_prefetch)
            .query(Query::new_fusion(Fusion::Rrf))
            .limit(outer_limit)
            .with_payload(true)
            .build()
    }
}

/// Decode Qdrant scored points into `Hit` values, sort deterministically, and
/// truncate to `limit`.
///
/// Qdrant returns points with identical RRF scores (e.g. `0.5`) in varying
/// order across identical calls. Sorting by `(score desc, file_path asc,
/// start_line asc, end_line asc, chunk_id asc)` before truncating to `limit`
/// stabilizes both the hybrid RRF and dense-only legs.
fn decode_query_hits(
    points: Vec<qdrant_client::qdrant::ScoredPoint>,
    limit: usize,
) -> Vec<crate::retrieval::search::Hit> {
    let mut hits: Vec<crate::retrieval::search::Hit> = points
        .into_iter()
        .filter_map(|pt| {
            let score = pt.score;
            let p = crate::retrieval::payload::map_to_payload(&pt.payload).ok()?;
            Some(crate::retrieval::search::Hit {
                chunk_id: p.chunk_id,
                file_path: p.file_path,
                start_line: p.start_line,
                end_line: p.end_line,
                content: p.content,
                score,
                rerank_score: None,
            })
        })
        .collect();
    crate::retrieval::search::sort_hits_by_score(&mut hits);
    hits.truncate(limit);
    hits
}

impl QdrantWrap {
    /// Build the Qdrant client. `Qdrant::from_url(...).build()` is a plain,
    /// synchronous call that — despite appearances — performs a blocking
    /// connection handshake: against a reachable-but-unresponsive Qdrant (TCP
    /// accepts, no reply), it blocks the calling thread indefinitely with no
    /// yield point, so an `await`-side `tokio::time::timeout` around it cannot
    /// preempt it. Routing it through `spawn_blocking` moves that blocking work
    /// off the async executor and makes it interruptible via `timeout` here.
    /// See docs/issues/archive/2026-06-24-qdrant-hang-wedges-mcp-startup.md.
    pub async fn connect(url: &str) -> Result<Self> {
        let owned_url = url.to_string();
        let client = tokio::time::timeout(
            QDRANT_BOOTSTRAP_TIMEOUT,
            tokio::task::spawn_blocking(move || {
                Qdrant::from_url(&owned_url)
                    .timeout(std::time::Duration::from_secs(120))
                    // Disarm qdrant-client's version probe. It is not just
                    // redundant work: on failure it `println!`s onto OUR
                    // stdout (qdrant-client 1.17 `qdrant_client/mod.rs:143`),
                    // which prepends prose to every `--json` CLI envelope
                    // whenever Qdrant is unreachable — and it blocks on a
                    // health check inside the very `build()` this function
                    // already wraps to survive. Both failure modes, one knob.
                    // docs/issues/archive/2026-08-08-qdrant-compat-check-printlns-to-stdout.md
                    .skip_compatibility_check()
                    .build()
                    .context("qdrant connect")
            }),
        )
        .await
        .map_err(|_| {
            anyhow::anyhow!(
                "timed out connecting to Qdrant at {url} after {QDRANT_BOOTSTRAP_TIMEOUT:?} \
                 (reachable but unresponsive?)"
            )
        })?
        .context("qdrant connect task panicked")??;
        Ok(Self { client })
    }

    pub async fn collection_exists(&self, name: &str) -> Result<bool> {
        self.client
            .collection_exists(name)
            .await
            .context("collection_exists")
    }

    /// Ensure a collection exists with a named dense vector ("dense", Cosine, `dim` dimensions),
    /// a named sparse vector ("sparse", IDF modifier) and the [`CODE_PAYLOAD_INDEXES`].
    /// Idempotent: an existing collection is not re-created, but it still gets any payload
    /// index it lacks — returning early before that step is how the live `code_chunks`
    /// went without one.
    pub async fn ensure_collection(&self, name: &str, dim: u64) -> Result<()> {
        if !self.collection_exists(name).await? {
            let mut vectors = VectorsConfigBuilder::default();
            vectors
                .add_named_vector_params("dense", VectorParamsBuilder::new(dim, Distance::Cosine));

            let mut sparse = SparseVectorsConfigBuilder::default();
            sparse.add_named_vector_params(
                "sparse",
                SparseVectorParamsBuilder::default().modifier(Modifier::Idf),
            );

            self.client
                .create_collection(
                    CreateCollectionBuilder::new(name)
                        .vectors_config(vectors)
                        .sparse_vectors_config(sparse),
                )
                .await
                .context("create_collection")?;
        }

        // Not `?`: the index is a speed-up, never a precondition, so a Qdrant that refuses
        // it (one older than 1.11 rejects `is_tenant`) must not turn into a failed sync.
        if let Err(e) = self.ensure_code_payload_indexes(name).await {
            tracing::warn!(collection = name, error = %e, "could not create code payload indexes; filtered queries will scan every point");
        }
        Ok(())
    }

    /// Create whichever [`CODE_PAYLOAD_INDEXES`] the collection's payload schema lacks.
    ///
    /// `wait(false)`: on a collection that already holds points, Qdrant builds the index
    /// in the background, so an index build is not held up by it. Nothing depends on the
    /// index for correctness — every filter answers the same without it, only slower, and
    /// `project_index_stats` falls back to a scroll while the facet's index is missing.
    pub async fn ensure_code_payload_indexes(&self, name: &str) -> Result<()> {
        let info = self
            .client
            .collection_info(name)
            .await
            .context("collection_info")?;
        let existing: Vec<String> = info
            .result
            .map(|r| r.payload_schema.into_keys().collect())
            .unwrap_or_default();

        for ix in missing_code_payload_indexes(&existing) {
            self.client
                .create_field_index(
                    CreateFieldIndexCollectionBuilder::new(name, ix.field, FieldType::Keyword)
                        .field_index_params(
                            KeywordIndexParamsBuilder::default().is_tenant(ix.is_tenant),
                        )
                        .wait(false),
                )
                .await
                .with_context(|| format!("create_field_index({})", ix.field))?;
        }
        Ok(())
    }

    /// Scroll all chunk refs for a project, paginating until exhausted.
    pub async fn scroll_chunk_refs(
        &self,
        collection: &str,
        project_id: &str,
    ) -> Result<Vec<crate::retrieval::drift::ChunkRef>> {
        let filter = Filter::must([Condition::matches("project_id", project_id.to_string())]);

        let mut refs = Vec::new();
        let mut offset: Option<qdrant_client::qdrant::PointId> = None;

        loop {
            let mut builder = ScrollPointsBuilder::new(collection)
                .filter(filter.clone())
                // Only these three keys are read below. `with_payload(true)` pulled
                // every chunk's `content` over the wire — on every sync, since
                // `stream_index` diffs against this — to compare two hashes.
                .with_payload(qdrant_client::qdrant::PayloadIncludeSelector {
                    fields: vec![
                        "chunk_id".to_string(),
                        "content_hash".to_string(),
                        "file_path".to_string(),
                    ],
                })
                .with_vectors(false)
                .limit(1000u32);

            if let Some(off) = offset.take() {
                builder = builder.offset(off);
            }

            let resp = self
                .client
                .scroll(builder)
                .await
                .context("scroll_chunk_refs")?;

            for pt in &resp.result {
                let chunk_id = pt
                    .get("chunk_id")
                    .as_str()
                    .map(|s| s.as_str().to_owned())
                    .unwrap_or_default();
                let content_hash = pt
                    .get("content_hash")
                    .as_str()
                    .map(|s| s.as_str().to_owned())
                    .unwrap_or_default();
                let file_path = pt
                    .get("file_path")
                    .as_str()
                    .map(|s| s.as_str().to_owned())
                    .unwrap_or_default();
                if !chunk_id.is_empty() {
                    refs.push(crate::retrieval::drift::ChunkRef {
                        chunk_id,
                        content_hash,
                        file_path,
                    });
                }
            }

            match resp.next_page_offset {
                None => break,
                Some(next) => offset = Some(next),
            }
        }

        Ok(refs)
    }

    /// Existence only: does this project have at least one chunk?
    ///
    /// One scroll, one page, no payloads, no vectors. Its cost is constant in the
    /// project's size only while the `project_id` index exists: without it Qdrant scans
    /// the whole shared collection for the first match (0.59 s measured 2026-10-30 on the
    /// unindexed 737k-point `code_chunks`). The sibling `project_index_stats` answers a
    /// bigger question (`count` + a `facet` on `file_path`).
    pub async fn project_has_chunks(&self, collection: &str, project_id: &str) -> Result<bool> {
        use qdrant_client::qdrant::{Condition, Filter, ScrollPointsBuilder};

        let filter = Filter::must([Condition::matches("project_id", project_id.to_string())]);
        let resp = self
            .client
            .scroll(
                ScrollPointsBuilder::new(collection)
                    .filter(filter)
                    .with_payload(false)
                    .with_vectors(false)
                    .limit(1u32),
            )
            .await
            .context("project_has_chunks")?;

        Ok(!resp.result.is_empty())
    }

    /// Summary stats for a project: `(chunk_count, file_count)` where `file_count` is the
    /// number of distinct `file_path` values. Used by IndexStatus and `workspace` status.
    ///
    /// Two indexed requests: an exact `count`, then a `facet` on `file_path`. The facet's
    /// `limit` is the chunk count, so it can never cut the distinct-file list (a project
    /// has at most one file per chunk). The facet needs the `file_path` index; while that
    /// is missing (an old collection before its next `ensure_collection`, or an index
    /// Qdrant is still building) this falls back to [`Self::project_index_stats_by_scroll`],
    /// which answers the same numbers by enumerating every chunk. Measured 2026-10-30 on
    /// the live collection without indexes: `workspace` status spent 29-39 s here.
    /// docs/issues/2026-10-30-workspace-and-index-status-scroll-every-chunk-of-the-project-to-count-them.md
    pub async fn project_index_stats(
        &self,
        collection: &str,
        project_id: &str,
    ) -> Result<(usize, usize)> {
        match self
            .project_index_stats_by_facet(collection, project_id)
            .await
        {
            Ok(stats) => Ok(stats),
            Err(e) => {
                tracing::debug!(collection, error = %e, "facet stats unavailable; scrolling the project instead");
                self.project_index_stats_by_scroll(collection, project_id)
                    .await
            }
        }
    }

    /// The indexed path of [`Self::project_index_stats`]: `count` + `facet`.
    pub async fn project_index_stats_by_facet(
        &self,
        collection: &str,
        project_id: &str,
    ) -> Result<(usize, usize)> {
        let filter = Filter::must([Condition::matches("project_id", project_id.to_string())]);

        // Check the index BEFORE counting. Without it the facet is refused, and the exact
        // count that precedes it would have cost a full scan for nothing (2.7-5.7 s
        // measured 2026-10-30 on the unindexed live collection), which made status slower
        // than the scroll alone until the next index build added the index.
        let has_file_path_index = self
            .client
            .collection_info(collection)
            .await
            .context("project_index_stats collection_info")?
            .result
            .is_some_and(|r| r.payload_schema.contains_key("file_path"));
        if !has_file_path_index {
            anyhow::bail!("{collection} has no file_path payload index to facet on");
        }

        let (chunks, files) = self.indexed_file_facets(collection, filter).await?;
        Ok((chunks as usize, files.len()))
    }

    /// The enumerating path of [`Self::project_index_stats`]: scroll every chunk of the
    /// project and count distinct `file_path` values. Kept as the fallback for a
    /// collection without a `file_path` index, and as the reference the facet path is
    /// tested against.
    pub async fn project_index_stats_by_scroll(
        &self,
        collection: &str,
        project_id: &str,
    ) -> Result<(usize, usize)> {
        let filter = Filter::must([Condition::matches("project_id", project_id.to_string())]);

        let mut chunk_count: usize = 0;
        let mut files: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut offset: Option<qdrant_client::qdrant::PointId> = None;

        loop {
            let mut builder = ScrollPointsBuilder::new(collection)
                .filter(filter.clone())
                // Only `file_path` is read below; `with_payload(true)` pulled every
                // chunk's `content` over the wire to count distinct files.
                .with_payload(qdrant_client::qdrant::PayloadIncludeSelector {
                    fields: vec!["file_path".to_string()],
                })
                .with_vectors(false)
                .limit(1000u32);

            if let Some(off) = offset.take() {
                builder = builder.offset(off);
            }

            let resp = self
                .client
                .scroll(builder)
                .await
                .context("project_index_stats")?;

            for pt in &resp.result {
                chunk_count += 1;
                if let Some(s) = pt.get("file_path").as_str() {
                    files.insert(s.as_str().to_string());
                }
            }

            match resp.next_page_offset {
                None => break,
                Some(next) => offset = Some(next),
            }
        }

        Ok((chunk_count, files.len()))
    }

    pub async fn upsert_points(
        &self,
        collection: &str,
        points: &[(
            String,
            std::collections::HashMap<String, qdrant_client::qdrant::Value>,
            crate::retrieval::embedder::EmbedOutput,
        )],
    ) -> Result<()> {
        if points.is_empty() {
            return Ok(());
        }

        let structs: Vec<PointStruct> = points
            .iter()
            .map(|(chunk_id, payload, embed)| {
                let mut named: std::collections::HashMap<String, Vector> =
                    std::collections::HashMap::new();
                named.insert("dense".to_owned(), embed.dense.clone().into());
                named.insert(
                    "sparse".to_owned(),
                    SparseVectorBuilder::new(
                        embed.sparse.indices.clone(),
                        embed.sparse.values.clone(),
                    )
                    .into(),
                );
                PointStruct::new(chunk_id_to_point_id(chunk_id), named, payload.clone())
            })
            .collect();

        // Upsert in bounded chunks: a single large upsert (thousands of
        // dense+sparse points) can exceed the Qdrant client timeout
        // ("operation was cancelled / Timeout expired"). Smaller batches keep
        // each gRPC call well under it.
        const UPSERT_BATCH: usize = 256;
        for batch in structs.chunks(UPSERT_BATCH) {
            self.client
                .upsert_points(UpsertPointsBuilder::new(collection, batch.to_vec()).wait(true))
                .await
                .context("upsert_points")?;
        }

        Ok(())
    }

    /// Hybrid RRF query: two prefetch legs (dense cosine + sparse BM25), fused
    /// with Reciprocal Rank Fusion. Returns decoded `Hit` values. Points whose
    /// payload cannot be decoded are silently skipped.
    ///
    /// `bm25_boost` multiplies the sparse candidate pool relative to dense.
    /// 1.0 = equal weight; 2.0 = sparse fetches 2× more candidates before RRF.
    /// `disable_sparse` skips the sparse leg entirely → pure dense ranking.
    /// `kind` filters on the payload `language` field, or on the file names when `path` is
    /// given. `exclude_paths` adds a
    /// `must_not` clause on the payload `file_path` field (empty = no filter), used
    /// by worktree search: exactly ONE `MatchAny` condition however long the list —
    /// see [`build_query_filter`], which owns the shape and carries the measurements.
    ///
    /// `overlay_project_id` unions a second project into the **same** RRF
    /// ranking, with `exclude_paths` nested so it binds only to `project_id`.
    /// That is the worktree main+delta query, and it must stay one query:
    /// running two and merging by score is what C1 was. Again, see
    /// [`build_query_filter`].
    #[allow(clippy::too_many_arguments)]
    pub async fn hybrid_query(
        &self,
        collection: &str,
        project_id: &str,
        overlay_project_id: Option<&str>,
        dense: &[f32],
        sparse: &crate::retrieval::embedder::SparseVector,
        limit: usize,
        bm25_boost: f32,
        disable_sparse: bool,
        kind: ChunkKind,
        exclude_paths: &[String],
        path: Option<&str>,
    ) -> Result<Vec<crate::retrieval::search::Hit>> {
        let filter = match path {
            None => build_query_filter(project_id, overlay_project_id, kind, exclude_paths),
            Some(path) => {
                let mut paths = self
                    .matching_indexed_paths(collection, project_id, overlay_project_id, path)
                    .await?;
                // The names of the files say their kind, so the query needs no condition on
                // `language`. In a collection with no index on that field, a query for the few
                // documents of a directory took 137 ms with it instead of 6 (2026-12-29, 152k chunks).
                paths.retain(|file| {
                    kind.wants_document()
                        .is_none_or(|wanted| wanted == is_document_path(file))
                });
                if paths.is_empty() {
                    return Ok(Vec::new());
                }
                let mut filter = build_query_filter(
                    project_id,
                    overlay_project_id,
                    ChunkKind::Any,
                    exclude_paths,
                );
                filter.must.push(Condition::matches("file_path", paths));
                filter
            }
        };

        let req = build_query_points(
            collection,
            filter,
            dense,
            sparse,
            limit,
            bm25_boost,
            disable_sparse,
        );
        let ctx_label = if disable_sparse {
            "hybrid_query (dense-only)"
        } else {
            "hybrid_query"
        };
        let resp = self.client.query(req).await.context(ctx_label)?;

        Ok(decode_query_hits(resp.result, limit))
    }

    async fn matching_indexed_paths(
        &self,
        collection: &str,
        project_id: &str,
        overlay_project_id: Option<&str>,
        path: &str,
    ) -> Result<Vec<String>> {
        use crate::retrieval::code_store::matches_path;
        use qdrant_client::qdrant::facet_value::Variant;

        // The keyword index supports exact values. Resolve the directory to the
        // file paths actually present in the searched index, including the delta.
        let scope = build_query_filter(project_id, overlay_project_id, ChunkKind::Any, &[]);
        let (_, facets) = match self.indexed_file_facets(collection, scope).await {
            Ok(inventory) => inventory,
            Err(err) => {
                tracing::debug!(error = %err, "file_path facet unavailable; reading indexed chunk refs");
                let mut paths = std::collections::BTreeSet::new();
                for id in [Some(project_id), overlay_project_id].into_iter().flatten() {
                    for entry in self.scroll_chunk_refs(collection, id).await? {
                        if matches_path(path, &entry.file_path) {
                            paths.insert(entry.file_path);
                        }
                    }
                }
                return Ok(paths.into_iter().collect());
            }
        };
        Ok(facets
            .into_iter()
            .filter_map(|hit| match hit.value?.variant? {
                Variant::StringValue(file) if matches_path(path, &file) => Some(file),
                _ => None,
            })
            .collect())
    }

    async fn indexed_file_facets(
        &self,
        collection: &str,
        filter: Filter,
    ) -> Result<(u64, Vec<qdrant_client::qdrant::FacetHit>)> {
        let count = self
            .client
            .count(
                CountPointsBuilder::new(collection)
                    .filter(filter.clone())
                    .exact(true),
            )
            .await
            .context("count chunks for file_path facet")?
            .result
            .map_or(0, |response| response.count);
        if count == 0 {
            return Ok((0, Vec::new()));
        }
        // Each chunk contributes at most one distinct file_path.
        let files = self
            .client
            .facet(
                FacetCountsBuilder::new(collection, "file_path")
                    .filter(filter)
                    .limit(count)
                    .exact(true),
            )
            .await
            .context("enumerate indexed file paths")?
            .hits;
        Ok((count, files))
    }

    pub async fn delete_points(&self, collection: &str, ids: &[String]) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }

        let point_ids: Vec<qdrant_client::qdrant::PointId> = ids
            .iter()
            .map(|id| chunk_id_to_point_id(id).into())
            .collect();

        self.client
            .delete_points(
                DeletePointsBuilder::new(collection)
                    .points(PointsIdsList { ids: point_ids })
                    .wait(true),
            )
            .await
            .context("delete_points")?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pure decision test for [`missing_code_payload_indexes`] — no Qdrant required.
    ///
    /// The case that carries the weight is the middle one: a collection that already
    /// has SOME indexes. `ensure_collection` used to return early for any existing
    /// collection, which is how the live `code_chunks` (737k points) went without a
    /// single payload index while the artifact and memory collections had theirs.
    /// docs/issues/2026-10-30-code-chunks-collection-has-no-payload-index-so-every-project-filter-scans-every-point.md
    #[test]
    fn missing_code_payload_indexes_names_only_the_fields_the_schema_lacks() {
        let none: Vec<String> = Vec::new();
        assert_eq!(
            missing_code_payload_indexes(&none),
            vec![
                CodePayloadIndex {
                    field: "project_id",
                    is_tenant: true
                },
                CodePayloadIndex {
                    field: "file_path",
                    is_tenant: false
                },
                CodePayloadIndex {
                    field: "language",
                    is_tenant: false
                },
            ],
            "a collection with no payload schema needs every code index"
        );

        // Every collection made before 2026-12-30.
        let partial = ["project_id", "file_path", "chunk_id"].map(String::from);
        assert_eq!(
            missing_code_payload_indexes(&partial),
            vec![CodePayloadIndex {
                field: "language",
                is_tenant: false
            }],
            "an existing index must not be re-requested, and an unrelated one is ignored"
        );

        let complete = ["language", "file_path", "project_id"].map(String::from);
        assert!(
            missing_code_payload_indexes(&complete).is_empty(),
            "a complete schema needs no write against the shared collection"
        );
    }

    /// Pure shape test for [`build_query_filter`] — no Qdrant required, so it
    /// runs in the ordinary suite rather than behind `--ignored`.
    ///
    /// The assertion that carries the weight is `must_not.len() == 2`: the
    /// shipped code emitted one condition **per excluded path**, which cost
    /// 37 s for 8 000 paths against the live collection (0.56 s collapsed).
    /// Re-expanding the list into per-path conditions — the natural thing for a
    /// later edit to do, since it reads more simply — fails right here instead
    /// of only showing up as latency nobody attributes to this function.
    #[test]
    fn build_query_filter_collapses_each_exclusion_list_into_one_match_any() {
        use qdrant_client::qdrant::{condition::ConditionOneOf, r#match::MatchValue};

        let paths: Vec<String> = (0..8000).map(|i| format!("src/f{i}.rs")).collect();
        let filter = build_query_filter("proj", None, ChunkKind::Code, &paths);

        assert_eq!(filter.must.len(), 1, "exactly one project_id condition");
        assert_eq!(
            filter.must_not.len(),
            2,
            "8000 paths must collapse to ONE condition beside the kind, not \
             8000 conditions — got {}",
            filter.must_not.len()
        );

        // …and each one really is a MatchAny carrying the whole list, not a
        // single-value Keyword condition that silently drops the rest.
        let keywords = |c: &Condition| -> (String, Vec<String>) {
            match c.condition_one_of.as_ref().expect("condition set") {
                ConditionOneOf::Field(f) => match f
                    .r#match
                    .as_ref()
                    .and_then(|m| m.match_value.as_ref())
                    .expect("match value set")
                {
                    MatchValue::Keywords(k) => (f.key.clone(), k.strings.clone()),
                    MatchValue::Keyword(s) => (f.key.clone(), vec![s.clone()]),
                    other => panic!("expected a keyword match, got {other:?}"),
                },
                other => panic!("expected a field condition, got {other:?}"),
            }
        };
        let (lang_key, lang_vals) = keywords(&filter.must_not[0]);
        assert_eq!(lang_key, "language");
        assert_eq!(lang_vals, ["markdown"]);
        let (path_key, path_vals) = keywords(&filter.must_not[1]);
        assert_eq!(path_key, "file_path");
        assert_eq!(path_vals.len(), 8000);
        assert_eq!(path_vals[7999], "src/f7999.rs");
    }

    /// The empty case is a no-op, not a `MatchAny` over nothing. An empty
    /// `Keywords` set is still a condition Qdrant evaluates, and — worse — it
    /// matches nothing, so an empty `must_not` entry is harmless only by
    /// accident. Pinned so the non-empty guard cannot be dropped as redundant.
    #[test]
    fn build_query_filter_emits_no_condition_for_an_empty_exclusion_list() {
        let filter = build_query_filter("proj", None, ChunkKind::Any, &[]);
        assert_eq!(filter.must.len(), 1);
        assert!(
            filter.must_not.is_empty(),
            "empty exclusion lists must produce zero must_not conditions, got {}",
            filter.must_not.len()
        );

        let only_paths = build_query_filter("proj", None, ChunkKind::Any, &["a.rs".to_string()]);
        assert_eq!(
            only_paths.must_not.len(),
            1,
            "a query for any kind must not leave a stray condition behind"
        );
    }

    /// C1's filter shape, pinned without a live Qdrant.
    ///
    /// With an overlay the query must cover BOTH projects (`must` is one
    /// `MatchAny` over the pair) while the path exclusion binds to the primary
    /// ONLY — expressed as a *nested* `Filter` inside `must_not`, whose inner
    /// `must` carries both `project_id = primary` and the path list.
    ///
    /// Two mutations this catches, both of which read as harmless
    /// simplifications:
    /// - flattening the nested conditions into the outer `must_not`: the paths
    ///   would then be excluded from the overlay too, and the overlay holds
    ///   *nothing but* those paths, so the worktree's own edits silently
    ///   disappear from every search;
    /// - dropping the inner `project_id` condition: same outcome, by the same
    ///   mechanism.
    #[test]
    fn build_query_filter_nests_the_path_exclusion_under_the_primary_project() {
        use qdrant_client::qdrant::{condition::ConditionOneOf, r#match::MatchValue};

        let keywords = |c: &Condition| -> (String, Vec<String>) {
            match c.condition_one_of.as_ref().expect("condition set") {
                ConditionOneOf::Field(f) => match f
                    .r#match
                    .as_ref()
                    .and_then(|m| m.match_value.as_ref())
                    .expect("match value set")
                {
                    MatchValue::Keywords(k) => (f.key.clone(), k.strings.clone()),
                    MatchValue::Keyword(s) => (f.key.clone(), vec![s.clone()]),
                    other => panic!("expected a keyword match, got {other:?}"),
                },
                other => panic!("expected a field condition, got {other:?}"),
            }
        };

        let paths = vec!["src/a.rs".to_string(), "src/b.rs".to_string()];
        let filter = build_query_filter("main", Some("main@wt"), ChunkKind::Code, &paths);

        // Both projects are in scope for the ranking.
        assert_eq!(filter.must.len(), 1);
        let (must_key, must_vals) = keywords(&filter.must[0]);
        assert_eq!(must_key, "project_id");
        assert_eq!(must_vals, vec!["main".to_string(), "main@wt".to_string()]);

        assert_eq!(filter.must_not.len(), 2);

        // The kind stays flat: it applies to both projects.
        let (lang_key, lang_vals) = keywords(&filter.must_not[0]);
        assert_eq!(lang_key, "language");
        assert_eq!(lang_vals, vec!["markdown".to_string()]);

        // The path exclusion is nested, and the nest names the primary.
        let nested = match filter.must_not[1]
            .condition_one_of
            .as_ref()
            .expect("condition set")
        {
            ConditionOneOf::Filter(f) => f,
            other => panic!(
                "path exclusion must be a NESTED Filter so it binds to the primary \
                 project only — got {other:?}"
            ),
        };
        assert_eq!(
            nested.must.len(),
            2,
            "the nest must carry BOTH project_id and file_path: dropping either \
             makes it exclude the paths from the overlay as well"
        );
        let (p_key, p_vals) = keywords(&nested.must[0]);
        assert_eq!(p_key, "project_id");
        assert_eq!(p_vals, vec!["main".to_string()]);
        let (f_key, f_vals) = keywords(&nested.must[1]);
        assert_eq!(f_key, "file_path");
        assert_eq!(f_vals, paths);
        assert!(
            nested.must_not.is_empty(),
            "the nest is a positive match on what to remove, not a double negation"
        );
    }

    /// The document group requires the language in `must`, beside BOTH projects of an
    /// overlay, and leaves `must_not` to the path exclusion.
    #[test]
    fn build_query_filter_requires_markdown_for_the_document_group() {
        let filter = build_query_filter("main", Some("main@wt"), ChunkKind::Documents, &[]);
        let expected = Condition::matches("language", "markdown".to_string());
        assert_eq!(filter.must.len(), 1);
        let not_a_document = Condition::from(Filter {
            must_not: vec![expected.clone()],
            ..Default::default()
        });
        assert_eq!(filter.must_not, [not_a_document]);

        let code = build_query_filter("main", Some("main@wt"), ChunkKind::Code, &[]);
        assert_eq!(code.must.len(), 1);
        assert_eq!(code.must_not, [expected]);
    }

    /// The no-overlay shape must stay flat. An overlay-less query has one
    /// project, so nesting there would be pure overhead — and, more usefully,
    /// this pins that the `Some`/`None` arms did not get collapsed into one.
    #[test]
    fn build_query_filter_without_an_overlay_stays_a_flat_single_project_filter() {
        use qdrant_client::qdrant::{condition::ConditionOneOf, r#match::MatchValue};

        let filter = build_query_filter("main", None, ChunkKind::Any, &["src/a.rs".to_string()]);
        assert_eq!(filter.must.len(), 1);
        assert_eq!(filter.must_not.len(), 1);
        match filter.must_not[0]
            .condition_one_of
            .as_ref()
            .expect("condition set")
        {
            ConditionOneOf::Field(f) => {
                assert_eq!(f.key, "file_path");
                assert!(matches!(
                    f.r#match.as_ref().and_then(|m| m.match_value.as_ref()),
                    Some(MatchValue::Keywords(_))
                ));
            }
            other => panic!("expected a flat field condition without an overlay, got {other:?}"),
        }
        match filter.must[0]
            .condition_one_of
            .as_ref()
            .expect("condition set")
        {
            ConditionOneOf::Field(f) => {
                assert_eq!(f.key, "project_id");
                assert!(
                    matches!(
                        f.r#match.as_ref().and_then(|m| m.match_value.as_ref()),
                        Some(MatchValue::Keyword(k)) if k == "main"
                    ),
                    "a single project must match one keyword, not a MatchAny pair"
                );
            }
            other => panic!("expected a field condition, got {other:?}"),
        }
    }

    /// Full E2E test — requires a running Qdrant instance (testcontainers).
    /// Run with: cargo test -- --ignored qdrant_creates_collection_with_dense_and_sparse
    #[tokio::test]
    #[ignore]
    async fn qdrant_creates_collection_with_dense_and_sparse() {
        let wrap = QdrantWrap::connect("http://localhost:6334")
            .await
            .expect("connect");

        let coll = "test_ensure_collection";

        // Clean up from any previous run.
        let _ = wrap.client.delete_collection(coll).await;

        assert!(
            !wrap.collection_exists(coll).await.unwrap(),
            "should not exist yet"
        );

        wrap.ensure_collection(coll, 384).await.expect("ensure");

        assert!(
            wrap.collection_exists(coll).await.unwrap(),
            "should exist after ensure"
        );

        // Idempotent — second call must not error.
        wrap.ensure_collection(coll, 384).await.expect("idempotent");

        // Cleanup.
        wrap.client.delete_collection(coll).await.unwrap();
    }

    /// Full E2E test — requires a running Qdrant instance. `hybrid_query`'s
    /// `must_not` clause has no coverage anywhere else in the suite (the
    /// contract tests in code_store.rs run only against `InMemoryCodeStore`),
    /// so this is what stands between a broken filter and a silent regression
    /// on the backend most worktree-search users run.
    /// Run with: cargo test --features server-stack -- --ignored qdrant_hybrid_query_excludes_paths
    #[tokio::test]
    #[ignore]
    async fn qdrant_hybrid_query_excludes_paths() {
        use crate::retrieval::embedder::{EmbedOutput, SparseVector};
        use crate::retrieval::payload::{payload_to_map, CodePayload};

        let wrap = QdrantWrap::connect("http://localhost:6334")
            .await
            .expect("connect");

        let coll = "test_hybrid_query_excludes_paths";

        // Clean up from any previous run.
        let _ = wrap.client.delete_collection(coll).await;
        wrap.ensure_collection(coll, 2).await.expect("ensure");

        let payload = |file: &str, chunk_id: &str| CodePayload {
            project_id: "proj".into(),
            file_path: file.into(),
            language: "rust".into(),
            start_line: 1,
            end_line: 2,
            ast_header: String::new(),
            content: format!("content of {chunk_id}"),
            content_hash: "h".into(),
            last_indexed_commit: String::new(),
            chunk_id: chunk_id.into(),
        };
        let embed = |dense: Vec<f32>| EmbedOutput {
            dense,
            sparse: SparseVector {
                indices: vec![],
                values: vec![],
            },
        };

        let points = vec![
            (
                "keep".to_string(),
                payload_to_map(&payload("src/keep.rs", "keep")),
                embed(vec![1.0, 0.0]),
            ),
            (
                "drop".to_string(),
                payload_to_map(&payload("src/drop.rs", "drop")),
                embed(vec![1.0, 0.0]),
            ),
        ];
        wrap.upsert_points(coll, &points).await.expect("upsert");

        let hits = wrap
            .hybrid_query(
                coll,
                "proj",
                None,
                &[1.0, 0.0],
                &SparseVector {
                    indices: vec![],
                    values: vec![],
                },
                10,
                3.0,
                true,
                ChunkKind::Any,
                &["src/drop.rs".to_string()],
                None,
            )
            .await
            .expect("query");

        assert!(
            hits.iter().all(|h| h.file_path != "src/drop.rs"),
            "excluded path must not appear in results"
        );
        assert!(
            hits.iter().any(|h| h.file_path == "src/keep.rs"),
            "exclusion must not empty the result set — the accepting case needs pinning too"
        );

        // Cleanup.
        wrap.client.delete_collection(coll).await.unwrap();
    }
    /// A collection in the shape `ensure_collection` made before 2026-10-30: vectors, no
    /// payload index. Test helper for the upgrade path.
    async fn create_pre_index_collection(wrap: &QdrantWrap, coll: &str) {
        let _ = wrap.client.delete_collection(coll).await;
        let mut vectors = VectorsConfigBuilder::default();
        vectors.add_named_vector_params("dense", VectorParamsBuilder::new(2, Distance::Cosine));
        let mut sparse = SparseVectorsConfigBuilder::default();
        sparse.add_named_vector_params(
            "sparse",
            SparseVectorParamsBuilder::default().modifier(Modifier::Idf),
        );
        wrap.client
            .create_collection(
                CreateCollectionBuilder::new(coll)
                    .vectors_config(vectors)
                    .sparse_vectors_config(sparse),
            )
            .await
            .expect("create pre-index collection");
    }

    /// The payload schema once every requested index is visible. `ensure_code_payload_indexes`
    /// does not wait for Qdrant to apply its writes, so a test polls (10 s ceiling).
    async fn payload_schema_with(
        wrap: &QdrantWrap,
        coll: &str,
        fields: &[&str],
    ) -> std::collections::HashMap<String, qdrant_client::qdrant::PayloadSchemaInfo> {
        for _ in 0..100 {
            let schema = wrap
                .client
                .collection_info(coll)
                .await
                .expect("collection_info")
                .result
                .expect("collection info result")
                .payload_schema;
            if fields.iter().all(|f| schema.contains_key(*f)) {
                return schema;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("payload indexes {fields:?} never appeared on {coll}");
    }

    /// Three chunks of project `a` across two files, and one chunk of project `b`.
    async fn upsert_stats_fixture(wrap: &QdrantWrap, coll: &str) {
        use crate::retrieval::embedder::{EmbedOutput, SparseVector};
        use crate::retrieval::payload::{payload_to_map, CodePayload};

        let point = |project: &str, file: &str, chunk_id: &str| {
            let p = CodePayload {
                project_id: project.into(),
                file_path: file.into(),
                language: "rust".into(),
                start_line: 1,
                end_line: 2,
                ast_header: String::new(),
                content: format!("content of {chunk_id}"),
                content_hash: "h".into(),
                last_indexed_commit: String::new(),
                chunk_id: chunk_id.into(),
            };
            (
                chunk_id.to_string(),
                payload_to_map(&p),
                EmbedOutput {
                    dense: vec![1.0, 0.0],
                    sparse: SparseVector {
                        indices: vec![],
                        values: vec![],
                    },
                },
            )
        };
        let points = vec![
            point("a", "src/one.rs", "a1"),
            point("a", "src/one.rs", "a2"),
            point("a", "src/two.rs", "a3"),
            point("b", "src/one.rs", "b1"),
        ];
        wrap.upsert_points(coll, &points).await.expect("upsert");
    }

    /// Full E2E test — requires a running Qdrant instance.
    /// Run with: cargo test --features server-stack -- --ignored qdrant_ensure_collection_adds_payload_indexes
    ///
    /// The upgrade path: a collection made before the indexes existed must get them from
    /// the next `ensure_collection`, which is the only call that reaches a live deployment.
    #[tokio::test]
    #[ignore]
    async fn qdrant_ensure_collection_adds_payload_indexes_to_a_collection_that_predates_them() {
        use qdrant_client::qdrant::payload_index_params::IndexParams;

        let wrap = QdrantWrap::connect("http://localhost:6334")
            .await
            .expect("connect");
        let coll = "test_ensure_collection_adds_payload_indexes";
        create_pre_index_collection(&wrap, coll).await;

        wrap.ensure_collection(coll, 2).await.expect("ensure");

        let fields = ["project_id", "file_path", "language"];
        let schema = payload_schema_with(&wrap, coll, &fields).await;
        let tenant = |field: &str| match schema[field]
            .params
            .as_ref()
            .and_then(|p| p.index_params.as_ref())
        {
            Some(IndexParams::KeywordIndexParams(k)) => k.is_tenant,
            other => panic!("{field}: expected keyword index params, got {other:?}"),
        };
        assert_eq!(
            tenant("project_id"),
            Some(true),
            "project_id is the tenant key"
        );
        assert_ne!(
            tenant("file_path"),
            Some(true),
            "file_path is not a tenant key"
        );

        // Idempotent on a fully indexed collection.
        wrap.ensure_collection(coll, 2).await.expect("idempotent");

        wrap.client.delete_collection(coll).await.unwrap();
    }

    /// Full E2E test — requires a running Qdrant instance.
    /// Run with: cargo test --features server-stack -- --ignored qdrant_project_index_stats_facet_agrees_with_the_scroll
    ///
    /// The facet path must answer exactly what the enumerating scroll answers, for a
    /// project with chunks, for a project another project's chunks share files with, and
    /// for a project with none.
    #[tokio::test]
    #[ignore]
    async fn qdrant_project_index_stats_facet_agrees_with_the_scroll() {
        let wrap = QdrantWrap::connect("http://localhost:6334")
            .await
            .expect("connect");
        let coll = "test_project_index_stats_facet";
        let _ = wrap.client.delete_collection(coll).await;
        wrap.ensure_collection(coll, 2).await.expect("ensure");
        payload_schema_with(&wrap, coll, &["project_id", "file_path"]).await;
        upsert_stats_fixture(&wrap, coll).await;

        for (project, want) in [("a", (3, 2)), ("b", (1, 1)), ("absent", (0, 0))] {
            let by_facet = wrap
                .project_index_stats_by_facet(coll, project)
                .await
                .expect("facet path on an indexed collection");
            let by_scroll = wrap
                .project_index_stats_by_scroll(coll, project)
                .await
                .expect("scroll path");
            assert_eq!(by_facet, want, "{project}: facet path");
            assert_eq!(by_scroll, want, "{project}: scroll path");
            assert_eq!(
                wrap.project_index_stats(coll, project)
                    .await
                    .expect("stats"),
                want,
                "{project}: public entry point"
            );
        }

        wrap.client.delete_collection(coll).await.unwrap();
    }

    /// Full E2E test — requires a running Qdrant instance.
    /// Run with: cargo test --features server-stack -- --ignored qdrant_artifact_upsert_points
    ///
    /// A batch of artifact points must land in ONE call, each under its chunk-derived id, and a
    /// second batch over the same chunks must overwrite in place rather than add points.
    #[tokio::test]
    #[ignore]
    async fn qdrant_artifact_upsert_points_lands_a_batch_and_is_idempotent_on_chunk_id() {
        let wrap = QdrantWrap::connect("http://localhost:6334")
            .await
            .expect("connect");
        let coll = "test_artifact_upsert_points_batch";
        let _ = wrap.client.delete_collection(coll).await;
        wrap.ensure_artifacts_collection(coll, 2)
            .await
            .expect("ensure");

        let batch = |v: f32| {
            ["c1", "c2", "c3"]
                .iter()
                .map(|c| QdrantWrap::artifact_point("p", c, "art", vec![v, 1.0 - v]))
                .collect::<Vec<_>>()
        };
        wrap.artifact_upsert_points(coll, batch(0.25))
            .await
            .expect("first batch");
        assert_eq!(wrap.collection_point_count(coll).await.unwrap(), 3);
        wrap.artifact_upsert_points(coll, batch(0.75))
            .await
            .expect("second batch over the same chunks");
        assert_eq!(
            wrap.collection_point_count(coll).await.unwrap(),
            3,
            "the same chunk ids overwrite in place; they do not add points"
        );
        wrap.artifact_upsert_points(coll, Vec::new())
            .await
            .expect("an empty batch is a no-op, not a request");

        let _ = wrap.client.delete_collection(coll).await;
    }

    /// Full E2E test — requires a running Qdrant instance.
    /// Run with: cargo test --features server-stack -- --ignored qdrant_project_index_stats_falls_back
    ///
    /// On a collection with no `file_path` index the facet is refused, and the public entry
    /// point must still answer correctly through the scroll. The `is_err` assertion is what
    /// makes the fallback reachable rather than dead code: if Qdrant ever facets an
    /// unindexed key, this test says so.
    #[tokio::test]
    #[ignore]
    async fn qdrant_project_index_stats_falls_back_to_the_scroll_without_an_index() {
        let wrap = QdrantWrap::connect("http://localhost:6334")
            .await
            .expect("connect");
        let coll = "test_project_index_stats_fallback";
        create_pre_index_collection(&wrap, coll).await;
        upsert_stats_fixture(&wrap, coll).await;

        assert!(
            wrap.project_index_stats_by_facet(coll, "a").await.is_err(),
            "a facet on an unindexed key should be refused, which is what the fallback is for"
        );
        assert_eq!(
            wrap.project_index_stats(coll, "a").await.expect("stats"),
            (3, 2)
        );

        wrap.client.delete_collection(coll).await.unwrap();
    }

    /// The **hybrid/RRF arm** of `hybrid_query` — the DEFAULT production path.
    /// `RetrievalConfig::disable_sparse` is `false` unless `CODESCOUT_DISABLE_SPARSE`
    /// is set (`src/retrieval/config.rs`), so this is the branch nearly every real
    /// `semantic_search` call takes, and `qdrant_hybrid_query_excludes_paths` above
    /// covers only the `disable_sparse: true` branch.
    ///
    /// Measured before this test existed: deleting `.filter(...)` from EITHER
    /// prefetch leg left the entire 3701-test suite green. The exclusion has to
    /// hold on BOTH legs — the fused result is the union of the two prefetches,
    /// so one unfiltered leg is enough to leak an excluded path back into the
    /// page. `drop` is given the stronger sparse vector precisely so the sparse
    /// leg would retrieve it if its filter went missing.
    ///
    /// Run with: cargo test --features server-stack -- --ignored qdrant_hybrid_rrf
    #[tokio::test]
    #[ignore]
    async fn qdrant_hybrid_rrf_query_excludes_paths_on_both_prefetch_legs() {
        use crate::retrieval::embedder::{EmbedOutput, SparseVector};
        use crate::retrieval::payload::{payload_to_map, CodePayload};

        let wrap = QdrantWrap::connect("http://localhost:6334")
            .await
            .expect("connect");

        let coll = "test_hybrid_rrf_excludes_paths";

        // Clean up from any previous run.
        let _ = wrap.client.delete_collection(coll).await;
        wrap.ensure_collection(coll, 2).await.expect("ensure");

        let payload = |file: &str, chunk_id: &str| CodePayload {
            project_id: "proj".into(),
            file_path: file.into(),
            language: "rust".into(),
            start_line: 1,
            end_line: 2,
            ast_header: String::new(),
            content: format!("content of {chunk_id}"),
            content_hash: "h".into(),
            last_indexed_commit: String::new(),
            chunk_id: chunk_id.into(),
        };
        let embed = |dense: Vec<f32>, values: Vec<f32>| EmbedOutput {
            dense,
            sparse: SparseVector {
                indices: vec![1, 2],
                values,
            },
        };

        let points = vec![
            (
                "keep".to_string(),
                payload_to_map(&payload("src/keep.rs", "keep")),
                embed(vec![1.0, 0.0], vec![1.0, 1.0]),
            ),
            (
                // Ranks FIRST on the sparse leg (stronger term weights) and is
                // retrievable on the dense leg too, so a missing filter on
                // either prefetch surfaces it in the fused page.
                "drop".to_string(),
                payload_to_map(&payload("src/drop.rs", "drop")),
                embed(vec![0.9, 0.1], vec![5.0, 5.0]),
            ),
        ];
        wrap.upsert_points(coll, &points).await.expect("upsert");

        let hits = wrap
            .hybrid_query(
                coll,
                "proj",
                None,
                &[1.0, 0.0],
                &SparseVector {
                    indices: vec![1, 2],
                    values: vec![1.0, 1.0],
                },
                10,
                3.0,
                // The whole point of this test: the hybrid/RRF arm.
                false,
                ChunkKind::Any,
                &["src/drop.rs".to_string()],
                None,
            )
            .await
            .expect("query");

        assert!(
            hits.iter().all(|h| h.file_path != "src/drop.rs"),
            "excluded path leaked through the RRF fusion — the exclusion filter is \
             missing from at least one prefetch leg. Got: {:?}",
            hits.iter().map(|h| &h.file_path).collect::<Vec<_>>()
        );
        assert!(
            hits.iter().any(|h| h.file_path == "src/keep.rs"),
            "exclusion must not empty the result set — the accepting case needs \
             pinning too, or an always-empty result would pass the assertion above"
        );

        // Cleanup.
        wrap.client.delete_collection(coll).await.unwrap();
    }

    #[tokio::test]
    #[ignore]
    async fn qdrant_hybrid_query_path_filter_restricts_both_overlay_legs() {
        use crate::retrieval::code_store::CodeVectorStore;
        use crate::retrieval::embedder::{EmbedOutput, SparseVector};
        use crate::retrieval::payload::CodePayload;

        let wrap = QdrantWrap::connect("http://localhost:6334").await.unwrap();
        let coll = format!("test_hybrid_path_filter_{}", uuid::Uuid::new_v4());
        wrap.ensure_collection(&coll, 2).await.unwrap();
        let changed = "buddy/changed.rs";
        let make = |scope: &str, file: &str, dense, weight| {
            (
                CodePayload {
                    project_id: scope.into(),
                    file_path: file.into(),
                    language: "rust".into(),
                    start_line: 1,
                    end_line: 2,
                    ast_header: String::new(),
                    content: format!("{scope}:{file}"),
                    content_hash: "h".into(),
                    last_indexed_commit: String::new(),
                    chunk_id: format!("{scope}:{file}"),
                },
                EmbedOutput {
                    dense,
                    sparse: SparseVector {
                        indices: vec![1],
                        values: vec![weight],
                    },
                },
            )
        };
        wrap.upsert_chunks(
            &coll,
            &[
                make("main", "buddy-old/outside.rs", vec![1.0, 0.0], 9.0),
                make("main", changed, vec![1.0, 0.0], 8.0),
                make("delta", "other/overflow.rs", vec![1.0, 0.0], 7.0),
                make("delta", changed, vec![0.0, 1.0], 1.0),
            ],
        )
        .await
        .unwrap();

        let sparse = SparseVector {
            indices: vec![1],
            values: vec![1.0],
        };
        let mut runs = Vec::new();
        for (dense_only, limit) in [(true, 1), (false, 1), (false, 8)] {
            runs.push(
                wrap.query_overlay(
                    &coll,
                    "main",
                    "delta",
                    &[1.0, 0.0],
                    &sparse,
                    limit,
                    1.0,
                    dense_only,
                    ChunkKind::Any,
                    &[changed.to_string()],
                    Some("buddy"),
                )
                .await,
            );
        }
        // The kind narrows the same scope. It comes from the file name: `make` stores every
        // chunk with the language `rust`.
        let note = "buddy/note.md";
        wrap.upsert_chunks(&coll, &[make("main", note, vec![1.0, 0.0], 5.0)])
            .await
            .unwrap();
        let mut kinds = Vec::new();
        for (kind, scope) in [
            (ChunkKind::Documents, "buddy"),
            (ChunkKind::Code, "buddy"),
            (ChunkKind::Documents, "other"),
        ] {
            let hits = wrap
                .query_overlay(
                    &coll,
                    "main",
                    "delta",
                    &[1.0, 0.0],
                    &sparse,
                    8,
                    1.0,
                    false,
                    kind,
                    &[changed.to_string()],
                    Some(scope),
                )
                .await;
            kinds.push(hits);
        }
        wrap.client.delete_collection(&coll).await.unwrap();
        let kinds: Vec<Vec<String>> = kinds
            .into_iter()
            .map(|hits| hits.unwrap().into_iter().map(|h| h.chunk_id).collect())
            .collect();
        assert_eq!(
            kinds,
            [
                vec![format!("main:{note}")],
                vec![format!("delta:{changed}")],
                vec![]
            ]
        );
        for run in runs {
            let hits = run.unwrap();
            assert_eq!(
                hits.iter()
                    .map(|hit| hit.chunk_id.as_str())
                    .collect::<Vec<_>>(),
                [format!("delta:{changed}")]
            );
        }
    }

    /// C1, end to end against a live Qdrant: the worktree delta must earn its
    /// place on the page by relevance, not collect a fixed share of it.
    ///
    /// The fixture is deliberately lopsided — 12 relevant main chunks, plus a
    /// delta holding ONE relevant chunk and five that match neither the dense
    /// nor the sparse query at all. A relevance-ranked page owes the delta
    /// exactly one slot.
    ///
    /// The test asserts BOTH shapes, because the contrast is the evidence:
    ///
    /// - `two_query_merge` reproduces the shipped composition (two
    ///   `hybrid_query` calls fused by `merge_hits`). Qdrant's RRF score is
    ///   `1/(1 + rank)` — a function of rank position only — so the delta's
    ///   6-chunk ranking produces the same score ladder as main's 12-chunk one
    ///   and a score sort interleaves them across each tied rank rung. The delta
    ///   takes roughly half the page whatever it contains.
    /// - the union query ranks all 18 chunks once, and the five irrelevant
    ///   delta chunks sink below main's.
    ///
    /// Run with: cargo test --features server-stack -- --ignored qdrant_worktree_union
    #[tokio::test]
    #[ignore]
    async fn qdrant_worktree_union_ranks_the_delta_by_relevance_not_by_rank_position() {
        use crate::retrieval::embedder::{EmbedOutput, SparseVector};
        use crate::retrieval::payload::{payload_to_map, CodePayload};

        let wrap = QdrantWrap::connect("http://localhost:6334")
            .await
            .expect("connect");

        let coll = "test_worktree_union_ranking";
        const MAIN: &str = "m";
        const DELTA: &str = "m@wt";
        const DIRTY: &str = "src/dirty.rs";
        // cap-class: NOT_A_CAP — a test's own query argument inside a tokio test; it bounds no shipped path
        const LIMIT: usize = 12;

        let _ = wrap.client.delete_collection(coll).await;
        wrap.ensure_collection(coll, 2).await.expect("ensure");

        let payload = |project: &str, file: &str, chunk_id: &str| CodePayload {
            project_id: project.into(),
            file_path: file.into(),
            language: "rust".into(),
            start_line: 1,
            end_line: 2,
            ast_header: String::new(),
            content: format!("content of {chunk_id}"),
            content_hash: "h".into(),
            last_indexed_commit: String::new(),
            chunk_id: chunk_id.into(),
        };
        let embed = |dense: Vec<f32>, idx: Vec<u32>| EmbedOutput {
            dense,
            sparse: SparseVector {
                indices: idx,
                values: vec![1.0, 1.0],
            },
        };

        let mut points = Vec::new();
        // Main: 12 relevant chunks, all close to the query on both legs.
        for i in 0..12 {
            let id = format!("main-{i}");
            points.push((
                id.clone(),
                payload_to_map(&payload(MAIN, &format!("src/m{i}.rs"), &id)),
                embed(vec![1.0, 0.01 * i as f32], vec![1, 2]),
            ));
        }
        // Main's stale copy of the worktree-changed file. Maximally relevant,
        // so if the exclusion ever stops working it lands at the very top.
        points.push((
            "main-dirty".to_string(),
            payload_to_map(&payload(MAIN, DIRTY, "main-dirty")),
            embed(vec![1.0, 0.0], vec![1, 2]),
        ));
        // The delta's own copy of that file — genuinely relevant, must appear.
        points.push((
            "delta-dirty".to_string(),
            payload_to_map(&payload(DELTA, DIRTY, "delta-dirty")),
            embed(vec![1.0, 0.005], vec![1, 2]),
        ));
        // Five delta chunks that match nothing: orthogonal dense vector and
        // disjoint sparse terms. A relevance ranking owes them nothing.
        for i in 0..5 {
            let id = format!("delta-noise-{i}");
            points.push((
                id.clone(),
                payload_to_map(&payload(DELTA, &format!("src/noise{i}.rs"), &id)),
                embed(vec![0.0, 1.0], vec![90, 91]),
            ));
        }
        wrap.upsert_points(coll, &points).await.expect("upsert");

        let q_dense = [1.0f32, 0.0];
        let q_sparse = SparseVector {
            indices: vec![1, 2],
            values: vec![1.0, 1.0],
        };
        let excl = [DIRTY.to_string()];
        let is_delta = |h: &crate::retrieval::search::Hit| h.chunk_id.starts_with("delta-");

        // --- The shipped composition: two queries fused by score. ---
        let main_hits = wrap
            .hybrid_query(
                coll,
                MAIN,
                None,
                &q_dense,
                &q_sparse,
                LIMIT,
                3.0,
                false,
                ChunkKind::Any,
                &excl,
                None,
            )
            .await
            .expect("main query");
        let delta_hits = wrap
            .hybrid_query(
                coll,
                DELTA,
                None,
                &q_dense,
                &q_sparse,
                LIMIT,
                3.0,
                false,
                ChunkKind::Any,
                &[],
                None,
            )
            .await
            .expect("delta query");
        let merged = crate::retrieval::search::merge_hits(main_hits, delta_hits, LIMIT);
        let noise = |h: &crate::retrieval::search::Hit| h.chunk_id.starts_with("delta-noise");
        let delta_share_merged = merged.iter().filter(|h| is_delta(h)).count();
        let noise_merged = merged.iter().filter(|h| noise(h)).count();
        let main_share_merged = merged.len() - delta_share_merged;
        eprintln!(
            "two-query merge: delta {delta_share_merged}/{} (noise {noise_merged}) — {:?}",
            merged.len(),
            merged
                .iter()
                .map(|h| (h.chunk_id.clone(), h.score))
                .collect::<Vec<_>>()
        );
        // This arm documents C1 rather than guarding it: it is a measurement of
        // the composition the fix replaced. The threshold-free statement of the
        // defect is that chunks matching NEITHER leg of the query reach the
        // page at all -- they are there purely because rank 4 in a 6-chunk
        // corpus scores the same as rank 4 in a 500k one.
        assert!(
            noise_merged > 0,
            "expected the score merge to seat delta chunks that match nothing \
             (delta share {delta_share_merged}/{}). If this ever stops \
             reproducing, Qdrant's fusion scoring changed and the reasoning in \
             `merge_hits` and `query_overlay` needs re-deriving, not deleting.",
            merged.len()
        );

        // --- The fix: one ranking over the union. ---
        //
        // Deliberately through the TRAIT method, not `hybrid_query` directly.
        // `CodeVectorStore::query_overlay` has a default (two queries +
        // `merge_hits`) that `QdrantWrap` overrides; calling the inherent
        // method would bypass the override and test a path production never
        // takes, leaving "someone deletes the override" — i.e. C1 returning in
        // full — caught by nothing at all. `RetrievalClient::search_in` is the
        // only production caller and no test constructs a Qdrant-backed client,
        // so this call is the entire regression net for that override.
        use crate::retrieval::code_store::CodeVectorStore;
        let union = wrap
            .query_overlay(
                coll,
                MAIN,
                DELTA,
                &q_dense,
                &q_sparse,
                LIMIT,
                3.0,
                false,
                ChunkKind::Any,
                &excl,
                None,
            )
            .await
            .expect("union query");
        let delta_share_union = union.iter().filter(|h| is_delta(h)).count();
        let noise_union = union.iter().filter(|h| noise(h)).count();
        let main_share_union = union.len() - delta_share_union;
        eprintln!(
            "union query:     delta {delta_share_union}/{} (noise {noise_union}) — {:?}",
            union.len(),
            union
                .iter()
                .map(|h| (h.chunk_id.clone(), h.score))
                .collect::<Vec<_>>()
        );

        assert_eq!(
            noise_union,
            0,
            "delta chunks matching neither leg must not reach the page: {:?}",
            union.iter().map(|h| &h.chunk_id).collect::<Vec<_>>()
        );
        assert_eq!(
            delta_share_union,
            1,
            "the delta holds exactly one relevant chunk, so it earns exactly one \
             slot — got {delta_share_union}. Page: {:?}",
            union.iter().map(|h| &h.chunk_id).collect::<Vec<_>>()
        );
        assert!(
            union.iter().any(|h| h.chunk_id == "delta-dirty"),
            "the delta's relevant chunk must still be served — the worktree's own \
             edits are the entire reason the delta exists. Page: {:?}",
            union.iter().map(|h| &h.chunk_id).collect::<Vec<_>>()
        );
        assert!(
            union.iter().all(|h| h.chunk_id != "main-dirty"),
            "main's stale copy of the changed path must be excluded — serving both \
             copies is the double-serve this design prevents. Page: {:?}",
            union.iter().map(|h| &h.chunk_id).collect::<Vec<_>>()
        );
        assert!(
            main_share_union > main_share_merged,
            "main's genuine results were being truncated to make room for the \
             delta: {main_share_merged}/{} slots under the score merge vs \
             {main_share_union}/{} under the union",
            merged.len(),
            union.len()
        );

        // Cleanup.
        wrap.client.delete_collection(coll).await.unwrap();
    }

    /// Pure tie-breaking test for [`decode_query_hits`] — no Qdrant required.
    ///
    /// Qdrant's RRF fusion returns points sharing an identical score (e.g. `0.5`)
    /// in varying order across identical calls. Every permutation of the same
    /// scored points must decode into the exact same `(score desc, file_path asc,
    /// start_line asc, end_line asc, chunk_id asc)` sequence.
    #[test]
    fn decode_query_hits_breaks_rrf_score_ties_deterministically_across_permutations() {
        use crate::retrieval::payload::{payload_to_map, CodePayload};
        use qdrant_client::qdrant::ScoredPoint;

        let point = |chunk_id: &str, file_path: &str, start: i64, end: i64, score: f32| {
            let p = CodePayload {
                project_id: "proj".into(),
                file_path: file_path.into(),
                language: "rust".into(),
                start_line: start,
                end_line: end,
                ast_header: String::new(),
                content: format!("fn {chunk_id}() {{}}"),
                content_hash: chunk_id.into(),
                last_indexed_commit: String::new(),
                chunk_id: chunk_id.into(),
            };
            ScoredPoint {
                payload: payload_to_map(&p),
                score,
                ..Default::default()
            }
        };

        let expected = vec![
            "top",
            "a-10-15-1",
            "a-10-15-2",
            "a-10-20",
            "a-30-40",
            "b-1-5",
            "low",
        ];
        let base = vec![
            point("top", "src/z.rs", 99, 100, 0.75),
            point("b-1-5", "src/b.rs", 1, 5, 0.5),
            point("a-30-40", "src/a.rs", 30, 40, 0.5),
            point("a-10-20", "src/a.rs", 10, 20, 0.5),
            point("a-10-15-2", "src/a.rs", 10, 15, 0.5),
            point("a-10-15-1", "src/a.rs", 10, 15, 0.5),
            point("low", "src/a.rs", 1, 2, 0.25),
        ];

        // Try multiple distinct input permutations (forward, reversed, rotations,
        // interleaved swaps) to prove output order is completely independent of
        // Qdrant's wire order.
        let mut permutations: Vec<Vec<ScoredPoint>> =
            vec![base.clone(), base.iter().cloned().rev().collect()];
        for rot in 1..base.len() {
            let mut rotated = base.clone();
            rotated.rotate_left(rot);
            permutations.push(rotated);
        }
        let mut swapped = base.clone();
        swapped.swap(1, 5);
        swapped.swap(2, 4);
        swapped.swap(0, 6);
        permutations.push(swapped);

        for (idx, input) in permutations.into_iter().enumerate() {
            let decoded = decode_query_hits(input.clone(), expected.len());
            let ids: Vec<&str> = decoded.iter().map(|h| h.chunk_id.as_str()).collect();
            assert_eq!(
                ids, expected,
                "permutation {idx} produced nondeterministic order"
            );

            // Truncating mid-tie-group (limit = 3 cuts right inside the five 0.5 ties)
            // must also return the exact same prefix across every permutation.
            let truncated = decode_query_hits(input, 3);
            let trunc_ids: Vec<&str> = truncated.iter().map(|h| h.chunk_id.as_str()).collect();
            assert_eq!(
                trunc_ids,
                &expected[..3],
                "permutation {idx} produced nondeterministic truncated prefix"
            );
        }
    }

    /// Pure request-shape test for [`build_query_points`] — no Qdrant required.
    ///
    /// Pins that the hybrid RRF arm keeps prefetch limits unchanged while raising
    /// the outer fusion limit to `dense_limit + sparse_limit` so Qdrant returns
    /// the entire fused union and never cuts an RRF tie group before Rust sorts.
    #[test]
    fn build_query_points_raises_outer_limit_so_qdrant_does_not_cut_ties_before_sorting() {
        let sparse = crate::retrieval::embedder::SparseVector {
            indices: vec![1, 2],
            values: vec![0.5, 0.25],
        };
        let filter = build_query_filter("proj", None, ChunkKind::Any, &[]);

        // Hybrid arm: limit = 10, bm25_boost = 2.0 -> dense=10, sparse=20, outer=30.
        let hybrid = build_query_points(
            "code_chunks",
            filter.clone(),
            &[1.0, 0.0],
            &sparse,
            10,
            2.0,
            false,
        );
        let exact = |p: &Option<qdrant_client::qdrant::SearchParams>| p.and_then(|p| p.exact);
        assert_eq!(hybrid.prefetch.len(), 2);
        assert_eq!(
            exact(&hybrid.prefetch[0].params),
            Some(true),
            "the dense leg"
        );
        assert_eq!(
            exact(&hybrid.prefetch[1].params),
            None,
            "a sparse search is exact by itself"
        );
        assert_eq!(hybrid.prefetch[0].limit, Some(10));
        assert_eq!(hybrid.prefetch[1].limit, Some(20));
        assert_eq!(
            hybrid.limit,
            Some(30),
            "outer fusion limit must cover the full dense+sparse union so Qdrant cannot cut ties"
        );

        // Dense-only arm: limit = 10 -> outer = 10 + min(10, 16) = 20.
        let dense_only =
            build_query_points("code_chunks", filter, &[1.0, 0.0], &sparse, 10, 2.0, true);
        assert!(dense_only.prefetch.is_empty());
        assert_eq!(exact(&dense_only.params), Some(true));
        assert_eq!(dense_only.limit, Some(20));
    }
}
