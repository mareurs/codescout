use anyhow::Result;

use crate::retrieval::archived::{is_document_path, ArchiveMode};
use crate::retrieval::client::RetrievalClient;
use crate::retrieval::code_store::ChunkKind;
use crate::retrieval::embedder::EmbedOutput;

/// Should `search_in` run the cross-encoder rerank step?
///
/// All four conditions must hold, and each vetoes for a different reason:
///
/// - `caller_wants` — the per-call [`SearchOpts::rerank`]. A caller may suppress.
/// - `operator_enabled` — [`RetrievalConfig::rerank`], from `CODESCOUT_RERANK`, **default
///   off**. This is the outer bound: a caller cannot enable reranking against the
///   operator's configuration. Off by default because it measured ~569 ms per query for
///   no gain in score (2026-08-07; see that field's docs).
/// - `lite` — the daemon-free sqlite-vec stack runs no reranker server at all.
/// - `n_candidates` — nothing to reorder.
///
/// Extracted as a pure fn so the precedence is exhaustively testable without an async
/// client, a mock server, or process-env mutation. The composition is the part worth
/// pinning: reading `caller_wants && operator_enabled` as either one alone is the
/// mistake that would either ignore the operator or ignore the caller.
pub(crate) fn should_rerank(
    caller_wants: bool,
    operator_enabled: bool,
    lite: bool,
    n_candidates: usize,
) -> bool {
    caller_wants && operator_enabled && !lite && n_candidates > 0
}

/// Which chunks a search returns, and in how many ranked lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chunks {
    /// One ranked list.
    One(ChunkKind),
    /// Code and documents, each ranked on its own; [`alternate`] shares out the places.
    CodeAndDocuments,
}

impl Default for Chunks {
    fn default() -> Self {
        Self::One(ChunkKind::Any)
    }
}

/// Options controlling search behaviour.
#[derive(Debug, Clone)]
pub struct SearchOpts {
    /// Number of final hits to return after reranking.
    pub limit: usize,
    /// Number of candidates fetched from Qdrant before reranking.
    pub overfetch: usize,
    /// Whether this CALLER objects to reranking. Degrades gracefully on reranker
    /// failure.
    ///
    /// `true` means "no objection", **not** "will rerank": the operator's
    /// `CODESCOUT_RERANK` opt-in (`RetrievalConfig::rerank`, default off) is the outer
    /// bound, so a caller can suppress reranking but cannot enable it against the
    /// operator's configuration. See `should_rerank`.
    pub rerank: bool,
    /// Code, documents, or both.
    pub chunks: Chunks,
    /// Payload `file_path` values to exclude (Qdrant `must_not`; post-filtered in
    /// the lite store). Set by worktree search to paths the worktree changed;
    /// empty = no filter.
    pub exclude_paths: Vec<String>,
    /// Exact file or directory relative to the index root.
    pub path: Option<String>,
    /// Which archived paths may contribute to this page.
    pub archived: ArchiveMode,
    /// Show more files on a page: see [`spread_files`]. For a reader who picks a file to open;
    /// off for a caller that wants every chunk in rank order.
    pub spread_files: bool,
}

impl SearchOpts {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            overfetch: limit * 2,
            rerank: true,
            chunks: Chunks::default(),
            exclude_paths: Vec::new(),
            path: None,
            archived: ArchiveMode::Exclude,
            spread_files: false,
        }
    }
}

impl Default for SearchOpts {
    fn default() -> Self {
        Self {
            limit: 10,
            overfetch: 20,
            rerank: true,
            chunks: Chunks::default(),
            exclude_paths: Vec::new(),
            path: None,
            archived: ArchiveMode::Exclude,
            spread_files: false,
        }
    }
}

/// Outcome of the cross-encoder rerank step for a [`SearchPage`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RerankOutcome {
    /// Reranking was not attempted (`CODESCOUT_RERANK` is off, the caller
    /// suppressed it, the lite stack runs no reranker, or there were zero candidates).
    Disabled,
    /// The cross-encoder reranked the candidates and populated `Hit::rerank_score`.
    Applied,
    /// `CODESCOUT_RERANK=1` was active and reranking was attempted, but failed
    /// (or this build has no HTTP transport), so hits fell back to vector-query order.
    Failed(String),
}

/// One page of search results and what the archived-path rule hid from it.
#[derive(Debug, Clone)]
pub struct SearchPage {
    pub hits: Vec<Hit>,
    /// The ranked hits after `hits` that the same fetch returned: up to `overfetch` in all, none
    /// when the fetch was not larger than the page.
    pub further: Vec<Hit>,
    /// Archived hits that would have affected the page in `Exclude` mode.
    pub hidden_archived: usize,
    /// The page is short and the bounded refetch did not reach all eligible hits.
    pub more_unseen: bool,
    /// Whether the cross-encoder reranker was disabled, applied, or failed and degraded.
    pub rerank_outcome: RerankOutcome,
}

/// Upper bound on the extra fetches `search_in` makes when dropping archived hits
/// leaves a page short. Each round doubles the candidate count.
// cap-class: NOT_A_CAP — bounds refetch rounds, not results; after the last round a page can still end short, and `SearchPage::hidden_archived` then says archived chunks were left out
const ARCHIVED_REFETCH_ROUNDS: usize = 3;

/// How many places code takes before a document takes one.
const CODE_PER_DOCUMENT: usize = 1;

/// The places documents get in a page of `limit` when both groups can fill theirs.
fn document_places(limit: usize) -> usize {
    limit / (CODE_PER_DOCUMENT + 1)
}

/// One sequence out of two ranked groups: [`CODE_PER_DOCUMENT`] code hits, then a document, and
/// so on. A group that runs out leaves its places to the other. The groups are not merged by
/// score, because a rank-fusion score says nothing across two queries.
///
/// The first `n` places do not depend on `n`, so pages cut from the sequence neither repeat a hit
/// nor lose one while the two rankings stay the same. Three things can change a ranking with the
/// number of hits asked for:
/// - rank fusion: a hit that only one leg returned gains when the other leg reaches it;
/// - archived documents that fill every window of one page (`ARCHIVED_REFETCH_ROUNDS`): the wider
///   windows of the next page reach live documents that this page could not show;
/// - a rerank: the next page hands more candidates to the cross-encoder.
fn alternate(code: Vec<Hit>, documents: Vec<Hit>) -> Vec<Hit> {
    let mut out = Vec::with_capacity(code.len() + documents.len());
    let (mut code, mut documents) = (code.into_iter(), documents.into_iter());
    loop {
        let before = out.len();
        out.extend(code.by_ref().take(CODE_PER_DOCUMENT));
        out.extend(documents.next());
        if out.len() == before {
            return out;
        }
    }
}

/// How many ranked hits [`spread_files`] orders at a time. A caller that sets
/// [`SearchOpts::spread_files`] fetches at least this many.
// cap-class: NOT_A_CAP — the size of the blocks that are reordered; every hit stays in the list
pub const SPREAD_BLOCK: usize = 20;

/// Order one ranked group for a reader who picks a file to open: a second chunk of a file goes
/// after the first chunk of every file, and a test file goes after the files that are not tests,
/// unless the query names tests. No hit is dropped, and hits of one class keep their rank order.
///
/// It orders blocks of [`SPREAD_BLOCK`] ranks, not the whole list. The length of the list grows
/// with `offset + limit`, so an order over all of it would move hits between two pages.
///
/// The words of a query match a test as well as the code it tests, often better, and one long
/// file can fill a page.
fn spread_files(query: &str, hits: Vec<Hit>) -> Vec<Hit> {
    let tests_wanted = names_tests(query);
    let mut out: Vec<Hit> = Vec::with_capacity(hits.len());
    let mut hits = hits.into_iter().peekable();
    while hits.peek().is_some() {
        let mut seen = std::collections::HashSet::new();
        let mut block: Vec<(bool, bool, Hit)> = hits
            .by_ref()
            .take(SPREAD_BLOCK)
            .map(|h| {
                let repeat = !seen.insert(h.file_path.clone());
                (repeat, !tests_wanted && is_test_path(&h.file_path), h)
            })
            .collect();
        block.sort_by_key(|(repeat, test, _)| (*repeat, *test));
        out.extend(block.into_iter().map(|(_, _, h)| h));
    }
    out
}

/// Whether a query asks for tests by name.
fn names_tests(query: &str) -> bool {
    query.split(|c: char| !c.is_alphanumeric()).any(|w| {
        ["test", "tests", "testing"]
            .iter()
            .any(|t| w.eq_ignore_ascii_case(t))
    })
}

/// Whether a path names a test file, by the usual folder and file names of Rust, Python, Go,
/// JavaScript, TypeScript, Java and Kotlin. A Rust `mod tests` inside a source file is not seen.
fn is_test_path(path: &str) -> bool {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let stem = name.split('.').next().unwrap_or(name);
    dir.split('/').any(|d| {
        matches!(
            d,
            "test" | "tests" | "__tests__" | "androidTest" | "commonTest"
        )
    }) || matches!(stem, "test" | "tests")
        || ["test_", "test-"].iter().any(|p| stem.starts_with(p))
        || ["_test", "_tests", "Test", "Tests"]
            .iter()
            .any(|p| stem.ends_with(p))
        || [".test.", ".spec."].iter().any(|p| name.contains(p))
}

/// The candidates handed to the reranker: at most `overfetch` (never fewer than `limit`),
/// so a refetch for archived hits does not widen the cross-encoder's batch.
fn rerank_pool(mut kept: Vec<Hit>, overfetch: usize, limit: usize) -> Vec<Hit> {
    kept.truncate(overfetch.max(limit));
    kept
}

/// A single search result returned by any `search_*` method.
#[derive(Debug, Clone)]
pub struct Hit {
    pub chunk_id: String,
    pub file_path: String,
    pub start_line: i64,
    pub end_line: i64,
    pub content: String,
    /// RRF score from Qdrant (before reranking).
    pub score: f32,
    /// Cross-encoder score, populated when reranking succeeds.
    pub rerank_score: Option<f32>,
}

/// Compare two scores descending, placing `NaN` last and equating `-0.0` with
/// `+0.0` so `slice::sort_by` always sees a strict weak order and never panics.
pub(crate) fn cmp_score_desc(a: f32, b: f32) -> std::cmp::Ordering {
    let norm = |x: f32| if x == 0.0 { 0.0 } else { x };
    match (a.is_nan(), b.is_nan()) {
        (true, true) => std::cmp::Ordering::Equal,
        (true, false) => std::cmp::Ordering::Greater,
        (false, true) => std::cmp::Ordering::Less,
        (false, false) => norm(b).total_cmp(&norm(a)),
    }
}

/// Deterministic tie-breaker for two hits with equal scores:
/// `(file_path, start_line, end_line, chunk_id)` ascending.
pub(crate) fn cmp_hit_tie_break(a: &Hit, b: &Hit) -> std::cmp::Ordering {
    a.file_path
        .cmp(&b.file_path)
        .then_with(|| a.start_line.cmp(&b.start_line))
        .then_with(|| a.end_line.cmp(&b.end_line))
        .then_with(|| a.chunk_id.cmp(&b.chunk_id))
}

/// Sort hits by `score` descending, breaking ties deterministically by
/// `(file_path, start_line, end_line, chunk_id)` ascending.
pub(crate) fn sort_hits_by_score(hits: &mut [Hit]) {
    hits.sort_by(|a, b| cmp_score_desc(a.score, b.score).then_with(|| cmp_hit_tie_break(a, b)));
}

/// Pair reranker scores with their candidate hits, sort by cross-encoder score
/// descending, preserving retrieval `Hit::score` on cross-encoder ties before
/// falling back to `(file_path, start_line, end_line, chunk_id)` ascending.
#[cfg_attr(not(feature = "remote-embed"), allow(dead_code))]
fn order_reranked_hits(candidates: Vec<Hit>, scores: Vec<f32>) -> Vec<Hit> {
    let mut zipped: Vec<(Hit, f32)> = candidates.into_iter().zip(scores).collect();
    zipped.sort_by(|a, b| {
        cmp_score_desc(a.1, b.1)
            .then_with(|| cmp_score_desc(a.0.score, b.0.score))
            .then_with(|| cmp_hit_tie_break(&a.0, &b.0))
    });
    zipped
        .into_iter()
        .map(|(mut h, s)| {
            h.rerank_score = Some(s);
            h
        })
        .collect()
}

impl RetrievalClient {
    /// The rerank tail of [`Self::search_in`], split out so a build with no HTTP
    /// transport has no `RerankerHttp` call to compile.
    ///
    /// The lean arm is a reachable degradation, not an `unreachable!()`:
    /// `should_rerank` gates on `lite`, not on the feature, so a
    /// `--no-default-features` build running a non-lite stack with
    /// `[retrieval].rerank = true` still arrives here. It returns the
    /// vector-query order, which is exactly what the `Err` arm of the
    /// remote-embed version does when the reranker is unreachable at runtime.
    ///
    /// Returns every candidate, not one page: [`Self::search_in`] splits the two groups first, and
    /// a cut before that would drop a group that the cross-encoder ranks low.
    #[cfg(feature = "remote-embed")]
    async fn rerank_or_passthrough(
        &self,
        query: &str,
        candidates: Vec<Hit>,
        mut timer: crate::perf::PhaseTimer,
    ) -> (Vec<Hit>, RerankOutcome) {
        let texts: Vec<String> = candidates.iter().map(|h| h.content.clone()).collect();
        match self.reranker.rerank(query, &texts).await {
            Ok(scores) => {
                timer.lap("rerank");
                timer.finish();
                (
                    order_reranked_hits(candidates, scores),
                    RerankOutcome::Applied,
                )
            }
            Err(e) => {
                timer.lap("rerank_degraded");
                timer.finish();
                let reason = format!("{e:#}");
                tracing::warn!("reranker degraded: {reason}");
                (candidates, RerankOutcome::Failed(reason))
            }
        }
    }

    #[cfg(not(feature = "remote-embed"))]
    async fn rerank_or_passthrough(
        &self,
        _query: &str,
        candidates: Vec<Hit>,
        timer: crate::perf::PhaseTimer,
    ) -> (Vec<Hit>, RerankOutcome) {
        timer.finish();
        (
            candidates,
            RerankOutcome::Failed(
                "this build has no HTTP reranker transport (remote-embed feature disabled)"
                    .to_string(),
            ),
        )
    }

    /// Core helper: embed → query (hybrid or dense-only) → optional rerank.
    ///
    /// `overlay_project_id`, when present, unions a second project into the
    /// same ranking with `opts.exclude_paths` applied to `project_id` only —
    /// the worktree main+delta query. It is deliberately handed to the store
    /// as one call rather than composed here from two: see
    /// [`crate::retrieval::code_store::CodeVectorStore::query_overlay`] for why
    /// a caller cannot merge two lists correctly without knowing the backend.
    async fn search_in(
        &self,
        collection: &str,
        project_id: &str,
        overlay_project_id: Option<&str>,
        query: &str,
        opts: SearchOpts,
    ) -> Result<SearchPage> {
        self.guard_index_dim(collection, project_id).await?;
        let mut timer = crate::perf::PhaseTimer::start("semantic_search");
        let q = self.embedder.embed_one(query).await?;
        timer.lap("embed");
        let source = Source {
            client: self,
            collection,
            project_id,
            overlay_project_id,
            query: &q,
            opts: &opts,
        };
        let ordered = |hits: Vec<Hit>| {
            if opts.spread_files {
                spread_files(query, hits)
            } else {
                hits
            }
        };
        let (candidates, hidden_archived, more_unseen) = match opts.chunks {
            Chunks::One(kind) => {
                let first = source.fetch(kind, opts.overfetch).await?;
                let group = source.fill(kind, first, opts.limit).await?;
                (
                    ordered(group.hits),
                    group.hidden_archived,
                    group.more_unseen,
                )
            }
            Chunks::CodeAndDocuments => {
                let (code, documents) = tokio::try_join!(
                    source.fetch(ChunkKind::Code, opts.overfetch),
                    source.fetch(ChunkKind::Documents, opts.overfetch),
                )?;
                let code = source.fill(ChunkKind::Code, code, opts.limit).await?;
                // Documents need their own places and those that code cannot fill.
                let code_places = opts.limit - document_places(opts.limit);
                let places = opts.limit - code.hits.len().min(code_places);
                let documents = source.fill(ChunkKind::Documents, documents, places).await?;
                (
                    alternate(ordered(code.hits), ordered(documents.hits)),
                    code.hidden_archived + documents.hidden_archived,
                    code.more_unseen || documents.more_unseen,
                )
            }
        };
        let mut hits = rerank_pool(candidates, opts.overfetch, opts.limit);
        timer.lap("vector_query");

        let mut rerank_outcome = RerankOutcome::Disabled;
        if should_rerank(opts.rerank, self.config.rerank, self.lite, hits.len()) {
            let (ranked, outcome) = self.rerank_or_passthrough(query, hits, timer).await;
            rerank_outcome = outcome;
            hits = match opts.chunks {
                Chunks::One(_) => ordered(ranked),
                Chunks::CodeAndDocuments => {
                    let (documents, code) = ranked
                        .into_iter()
                        .partition(|h| is_document_path(&h.file_path));
                    alternate(ordered(code), ordered(documents))
                }
            };
        } else {
            timer.finish();
        }
        let further = hits.split_off(hits.len().min(opts.limit));
        Ok(SearchPage {
            hits,
            further,
            hidden_archived,
            more_unseen,
            rerank_outcome,
        })
    }

    pub async fn search_code(
        &self,
        project_id: &str,
        query: &str,
        opts: SearchOpts,
    ) -> Result<SearchPage> {
        self.search_in(
            &self.config.collection("code_chunks"),
            project_id,
            None,
            query,
            opts,
        )
        .await
    }

    /// The worktree main+delta search: `project_id` (main) with
    /// `opts.exclude_paths` applied, unioned with `overlay_project_id` (the
    /// worktree's delta project) which excludes nothing, returned as ONE
    /// relevance ranking.
    ///
    /// Callers stay backend-agnostic on purpose — whether this costs one
    /// round trip or two is the store's business. See
    /// [`crate::retrieval::code_store::CodeVectorStore::query_overlay`].
    pub async fn search_code_overlay(
        &self,
        project_id: &str,
        overlay_project_id: &str,
        query: &str,
        opts: SearchOpts,
    ) -> Result<SearchPage> {
        self.search_in(
            &self.config.collection("code_chunks"),
            project_id,
            Some(overlay_project_id),
            query,
            opts,
        )
        .await
    }
}

/// One search as the store sees it, whatever the kind of chunk.
struct Source<'a> {
    client: &'a RetrievalClient,
    collection: &'a str,
    project_id: &'a str,
    overlay_project_id: Option<&'a str>,
    query: &'a EmbedOutput,
    opts: &'a SearchOpts,
}

/// The ranked hits of one kind that the archived rule lets through.
struct Group {
    hits: Vec<Hit>,
    hidden_archived: usize,
    more_unseen: bool,
}

impl Source<'_> {
    /// One ranked store query for `count` hits. An overlay stays one query per kind: see
    /// [`crate::retrieval::code_store::CodeVectorStore::query_overlay`].
    async fn fetch(&self, kind: ChunkKind, count: usize) -> Result<Vec<Hit>> {
        let store = &self.client.code_store;
        let config = &self.client.config;
        let (dense, sparse) = (&self.query.dense, &self.query.sparse);
        let path = self.opts.path.as_deref();
        match self.overlay_project_id {
            Some(overlay) => {
                store
                    .query_overlay(
                        self.collection,
                        self.project_id,
                        overlay,
                        dense,
                        sparse,
                        count,
                        config.bm25_boost,
                        config.disable_sparse,
                        kind,
                        &self.opts.exclude_paths,
                        path,
                    )
                    .await
            }
            None => {
                store
                    .query(
                        self.collection,
                        self.project_id,
                        dense,
                        sparse,
                        count,
                        config.bm25_boost,
                        config.disable_sparse,
                        kind,
                        &self.opts.exclude_paths,
                        path,
                    )
                    .await
            }
        }
    }

    /// Apply the archived rule before paging. If it leaves fewer than `places` hits, widen the
    /// search window while the store may have more candidates. `fetched` is the answer to a
    /// [`Self::fetch`] of `overfetch` hits.
    async fn fill(&self, kind: ChunkKind, mut fetched: Vec<Hit>, places: usize) -> Result<Group> {
        let archived = self.opts.archived;
        if archived == ArchiveMode::Include {
            return Ok(Group {
                hits: fetched,
                hidden_archived: 0,
                more_unseen: false,
            });
        }
        let mut fetch = self.opts.overfetch;
        let mut round = 0;
        loop {
            let exhausted = fetched.len() < fetch;
            let mut hits = Vec::new();
            let mut hidden = 0;
            for hit in fetched {
                if archived.allows(&hit.file_path) {
                    hits.push(hit);
                } else if hits.len() < places {
                    // Only skipped hits ahead of the last place could change this page.
                    hidden += 1;
                }
            }
            let more_unseen = hits.len() < places && !exhausted && hidden > 0;
            if !more_unseen || round >= ARCHIVED_REFETCH_ROUNDS {
                return Ok(Group {
                    hits,
                    hidden_archived: if archived == ArchiveMode::Exclude {
                        hidden
                    } else {
                        0
                    },
                    more_unseen,
                });
            }
            round += 1;
            fetch = fetch.saturating_mul(2).max(1);
            fetched = self.fetch(kind, fetch).await?;
        }
    }
}

/// Merge two score-ordered hit lists and truncate to `limit`.
///
/// Exact for top-`limit` when each source was queried at `limit`: a hit in the
/// global top-`limit` is necessarily within its own source's top-`limit`.
///
/// # This is only valid when the two sources' scores are comparable
///
/// **It is not universally.** This docstring used to assert "Scores are cosine
/// from the same model, so they are comparable across sources", and that
/// sentence was false on the default backend — it is what made C1 look safe.
///
/// - `InMemoryCodeStore` returns cosine and `SqliteVecCodeStore` returns
///   `1 / (1 + distance)`. Both are absolute functions of content, so merging
///   two of their lists is meaningful. This function is correct there.
/// - `QdrantWrap` with `disable_sparse == false` — the **default**
///   configuration ([`crate::retrieval::config::RetrievalConfig`]) — returns
///   the **RRF fusion score**, which depends on *rank position only*.
///   Measured on the live collection: 0.5, 0.333, 0.25, 0.2, 0.167 … =
///   `1 / (1 + rank)`, identical whether the queried project holds three
///   chunks or half a million. Feeding two such lists in here sorts a
///   3-chunk delta's top-3 level with a 500k-chunk index's top-3; ties at
///   each rank rung break by file path rather than relevance, so the smaller
///   source still claims roughly half of every page regardless of relevance.
///
/// So: only call this on lists whose scores mean the same thing. Cross-project
/// code search goes through
/// [`crate::retrieval::code_store::CodeVectorStore::query_overlay`] instead,
/// which lets a rank-fusion backend answer with a single ranking; that trait
/// method's *default implementation* is this function, which is exactly the
/// right default for the score-comparable stores and is overridden by Qdrant.
pub fn merge_hits(a: Vec<Hit>, b: Vec<Hit>, limit: usize) -> Vec<Hit> {
    let mut all: Vec<Hit> = a.into_iter().chain(b).collect();
    sort_hits_by_score(&mut all);
    all.truncate(limit);
    all
}

/// The single retrieval operation that memory anchor-creation performs.
///
/// A test seam, third in the same family as [`crate::agent::Agent::memory_embedder`]
/// and `semantic_memory_store`. It exists because those two were not sufficient:
/// `create_semantic_anchors` embeds through the stubbable embedder seam and *then*
/// searches code chunks through a freshly built `RetrievalClient::from_env`, which
/// no seam covered. A test with both existing stubs installed still reached whatever
/// retrieval stack the developer happened to have running.
///
/// Measured 2026-08-30, before this existed: `tools::memory::tests` ran in 1.16s
/// against a live local embedder and 20.65s against one that accepted connections
/// and never answered — 76 passing either way. The suite's runtime, and its network
/// reach, were a function of the developer's environment rather than of the code.
#[async_trait::async_trait]
pub trait CodeChunkSearch: Send + Sync {
    /// The other repository that holds the index `project_id`, when that is not the project at
    /// `root`. Ask before [`Self::search_code`]: its hits do not say whose files they are.
    fn other_index_owner(
        &self,
        _project_id: &str,
        _root: &std::path::Path,
    ) -> Option<std::path::PathBuf> {
        None
    }

    /// Whether the code index holds any chunks under `project_id`.
    ///
    /// Defaults to `true` so minimal test doubles that stub only [`Self::search_code`] keep
    /// answering directly without triggering a workspace-root fallback.
    async fn has_code_index(&self, _project_id: &str) -> Result<bool> {
        Ok(true)
    }

    /// Whether this backend stores each checkout's index under its own root directory
    /// (`sqlite-vec`), so falling back from a workspace member to the enclosing workspace root
    /// must open a client rooted at the workspace root rather than the member.
    fn is_per_root_store(&self) -> bool {
        false
    }

    async fn search_code(
        &self,
        project_id: &str,
        query: &str,
        opts: SearchOpts,
    ) -> Result<Vec<Hit>>;
}

#[async_trait::async_trait]
impl CodeChunkSearch for RetrievalClient {
    fn other_index_owner(
        &self,
        project_id: &str,
        root: &std::path::Path,
    ) -> Option<std::path::PathBuf> {
        RetrievalClient::other_index_owner(self, project_id, root)
    }

    async fn has_code_index(&self, project_id: &str) -> Result<bool> {
        self.project_has_chunks(&self.config.collection("code_chunks"), project_id)
            .await
    }

    fn is_per_root_store(&self) -> bool {
        self.lite
    }

    async fn search_code(
        &self,
        project_id: &str,
        query: &str,
        opts: SearchOpts,
    ) -> Result<Vec<Hit>> {
        // Disambiguated against the inherent method of the same name, which is
        // what every non-seam caller still reaches. The seam's callers (memory
        // anchors) take hits only, so the page's `hidden_archived` is dropped here.
        RetrievalClient::search_code(self, project_id, query, opts)
            .await
            .map(|page| page.hits)
    }
}

#[cfg(test)]
mod merge_tests {
    use super::*;

    fn hit(id: &str, score: f32) -> Hit {
        Hit {
            chunk_id: id.to_string(),
            file_path: "unused.rs".to_string(),
            start_line: 1,
            end_line: 1,
            content: String::new(),
            score,
            rerank_score: None,
        }
    }

    #[test]
    fn merge_at_limit_equals_the_true_global_top_k() {
        // Each source is queried at `limit`, and the merge is exact: a hit in the
        // global top-k is necessarily in its own source's top-k. So no over-fetch
        // is needed for the merge (the lite store's internal k-widening is
        // separate).
        let a = vec![hit("a1", 0.90), hit("a2", 0.50)];
        let b = vec![hit("b1", 0.70), hit("b2", 0.60)];
        let merged = merge_hits(a, b, 3);
        let ids: Vec<&str> = merged.iter().map(|h| h.chunk_id.as_str()).collect();
        assert_eq!(ids, vec!["a1", "b1", "b2"]);
    }

    #[test]
    fn merge_returns_fewer_than_limit_when_sources_are_short() {
        let merged = merge_hits(vec![hit("a1", 0.9)], vec![], 5);
        assert_eq!(
            merged.len(),
            1,
            "must not pad or panic when sources are short"
        );
    }

    #[test]
    fn merge_breaks_tied_scores_deterministically_regardless_of_input_order() {
        let mk = |id: &str, file: &str, start: i64, end: i64, score: f32| Hit {
            chunk_id: id.to_string(),
            file_path: file.to_string(),
            start_line: start,
            end_line: end,
            content: String::new(),
            score,
            rerank_score: None,
        };
        let a = vec![
            mk("z", "src/b.rs", 1, 5, 0.5),
            mk("m", "src/a.rs", 20, 30, 0.5),
        ];
        let b = vec![
            mk("a", "src/a.rs", 10, 15, 0.5),
            mk("b", "src/a.rs", 10, 20, 0.5),
        ];

        let m1: Vec<String> = merge_hits(a.clone(), b.clone(), 4)
            .into_iter()
            .map(|h| h.chunk_id)
            .collect();
        let m2: Vec<String> = merge_hits(b, a, 4)
            .into_iter()
            .map(|h| h.chunk_id)
            .collect();
        assert_eq!(m1, vec!["a", "b", "m", "z"]);
        assert_eq!(m2, m1);
    }

    #[test]
    fn sort_hits_by_score_is_permutation_invariant_and_nan_safe() {
        let mk = |id: &str, file: &str, start: i64, end: i64, score: f32| Hit {
            chunk_id: id.to_string(),
            file_path: file.to_string(),
            start_line: start,
            end_line: end,
            content: String::new(),
            score,
            rerank_score: None,
        };

        // All 24 permutations of 4 tied-score items must yield the exact same order.
        let items = [
            mk("c1", "src/a.rs", 5, 10, 0.5),
            mk("c2", "src/a.rs", 5, 12, 0.5),
            mk("c3", "src/a.rs", 20, 25, 0.5),
            mk("c4", "src/b.rs", 1, 2, 0.5),
        ];
        let expected = vec!["c1", "c2", "c3", "c4"];
        let mut idx = [0usize, 1, 2, 3];
        // Generate all 4! = 24 permutations via Heap's algorithm.
        fn permute(k: usize, a: &mut [usize], out: &mut Vec<Vec<usize>>) {
            if k == 1 {
                out.push(a.to_vec());
                return;
            }
            permute(k - 1, a, out);
            for i in 0..(k - 1) {
                if k.is_multiple_of(2) {
                    a.swap(i, k - 1);
                } else {
                    a.swap(0, k - 1);
                }
                permute(k - 1, a, out);
            }
        }
        let mut perms = Vec::new();
        permute(4, &mut idx, &mut perms);
        assert_eq!(perms.len(), 24);
        for perm in perms {
            let mut v: Vec<Hit> = perm.into_iter().map(|i| items[i].clone()).collect();
            sort_hits_by_score(&mut v);
            let got: Vec<&str> = v.iter().map(|h| h.chunk_id.as_str()).collect();
            assert_eq!(got, expected);
        }

        // NaN sorts last without panicking; -0.0 and +0.0 tie deterministically.
        let mut with_specials = vec![
            mk("nan-b", "src/b.rs", 1, 2, f32::NAN),
            mk("zero-b", "src/b.rs", 1, 2, 0.0),
            mk("top", "src/z.rs", 1, 2, 0.9),
            mk("nan-a", "src/a.rs", 1, 2, f32::NAN),
            mk("zero-a", "src/a.rs", 1, 2, -0.0),
        ];
        sort_hits_by_score(&mut with_specials);
        let ids: Vec<&str> = with_specials.iter().map(|h| h.chunk_id.as_str()).collect();
        assert_eq!(ids, vec!["top", "zero-a", "zero-b", "nan-a", "nan-b"]);
    }

    #[test]
    fn order_reranked_hits_breaks_tied_cross_encoder_scores_deterministically() {
        let mk = |id: &str, file: &str, start: i64, retrieval_score: f32| Hit {
            chunk_id: id.to_string(),
            file_path: file.to_string(),
            start_line: start,
            end_line: start + 5,
            content: String::new(),
            score: retrieval_score,
            rerank_score: None,
        };
        // Tied cross-encoder scores must preserve retrieval Hit::score order before
        // falling back to (file_path, start_line, end_line, chunk_id):
        // src/z.rs with retrieval 0.9 beats src/a.rs with retrieval 0.1;
        // equal retrieval 0.5 ties break by (file_path, start_line).
        let cands = vec![
            mk("low-a", "src/a.rs", 1, 0.1),
            mk("mid-b", "src/b.rs", 1, 0.5),
            mk("mid-a2", "src/a.rs", 20, 0.5),
            mk("mid-a1", "src/a.rs", 5, 0.5),
            mk("high-z", "src/z.rs", 99, 0.9),
        ];
        let scores = vec![0.8, 0.8, 0.8, 0.8, 0.8];
        let ordered = order_reranked_hits(cands, scores);
        let ids: Vec<&str> = ordered.iter().map(|h| h.chunk_id.as_str()).collect();
        assert_eq!(ids, vec!["high-z", "mid-a1", "mid-a2", "mid-b", "low-a"]);
        assert!(ordered.iter().all(|h| h.rerank_score == Some(0.8)));
    }
}

#[cfg(test)]
mod rerank_gate_tests {
    use super::should_rerank;

    /// The whole truth table, all 16 combinations. Exhaustive rather than representative
    /// because the function is four booleans wide and cheap to call, and because every
    /// plausible mutation of it — dropping a conjunct, flipping a polarity, swapping
    /// `&&` for `||` — changes at least one row. A three-case test lets several through.
    #[test]
    fn should_rerank_requires_all_four_conditions() {
        for caller in [false, true] {
            for operator in [false, true] {
                for lite in [false, true] {
                    for n in [0usize, 5] {
                        let expected = caller && operator && !lite && n > 0;
                        assert_eq!(
                            should_rerank(caller, operator, lite, n),
                            expected,
                            "caller={caller} operator={operator} lite={lite} n={n}"
                        );
                    }
                }
            }
        }
    }

    /// The row that encodes the 2026-08-07 decision, called out separately so a change to
    /// the DEFAULT is a visibly failing test rather than a silent behaviour flip.
    #[test]
    fn caller_cannot_enable_reranking_against_the_operator() {
        assert!(
            !should_rerank(true, false, false, 20),
            "SearchOpts::rerank defaults to true, so if this ever passes the reranker is \
             back on by default and ~569 ms/query is being paid silently"
        );
        assert!(
            should_rerank(true, true, false, 20),
            "and with CODESCOUT_RERANK=1 it must actually run"
        );
    }
}

#[cfg(test)]
pub(crate) mod dim_guard_tests {
    use super::*;
    use crate::retrieval::client::RetrievalClient;
    use crate::retrieval::code_store::CodeVectorStore;
    use crate::retrieval::config::RetrievalConfig;
    use crate::retrieval::drift::ChunkRef;
    use crate::retrieval::embedder::{BatchEmbedder, CodeEmbedder, EmbedOutput, SparseVector};
    use crate::retrieval::payload::CodePayload;
    #[cfg(feature = "remote-embed")]
    use crate::retrieval::reranker::RerankerHttp;
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    /// Reports a fixed stored dim and records whether `query` was ever reached,
    /// so a test can prove `guard_index_dim` short-circuits `search_in` BEFORE
    /// the store runs — not just that some error eventually surfaces.
    ///
    /// `reset` records `reset_project_index`, which is what distinguishes the
    /// forced migration path (guard yields, index discarded) from the guarded one
    /// (error, index untouched). Without it a test could only observe that no
    /// error surfaced, which is also true of a guard that silently did nothing.
    #[derive(Default)]
    struct DimReportingStore {
        dim: Option<u64>,
        queried: AtomicBool,
        reset: AtomicBool,
    }

    #[async_trait]
    impl CodeVectorStore for DimReportingStore {
        async fn ensure_collection(&self, _c: &str, _d: u64) -> Result<()> {
            Ok(())
        }
        async fn chunk_refs(&self, _c: &str, _p: &str) -> Result<Vec<ChunkRef>> {
            Ok(vec![])
        }
        async fn upsert_chunks(
            &self,
            _c: &str,
            _chunks: &[(CodePayload, EmbedOutput)],
        ) -> Result<()> {
            Ok(())
        }
        async fn delete_chunks(&self, _c: &str, _p: &str, _ids: &[String]) -> Result<()> {
            Ok(())
        }
        #[allow(clippy::too_many_arguments)]
        async fn query(
            &self,
            _c: &str,
            _p: &str,
            _dense: &[f32],
            _sparse: &SparseVector,
            _limit: usize,
            _bm25: f32,
            _disable_sparse: bool,
            _kind: ChunkKind,
            _paths: &[String],
            _path: Option<&str>,
        ) -> Result<Vec<Hit>> {
            self.queried.store(true, Ordering::SeqCst);
            Ok(vec![])
        }
        async fn project_index_stats(&self, _c: &str, _p: &str) -> Result<(usize, usize)> {
            Ok((0, 0))
        }
        async fn project_has_chunks(&self, _c: &str, _p: &str) -> Result<bool> {
            Ok(false)
        }
        async fn collection_dim(&self, _c: &str, _p: &str) -> Result<Option<u64>> {
            Ok(self.dim)
        }

        async fn reset_project_index(&self, _c: &str, _p: &str) -> Result<()> {
            self.reset.store(true, Ordering::SeqCst);
            Ok(())
        }

        async fn count_chunks_without_vectors(&self, _c: &str, _p: &str) -> Result<usize> {
            Ok(0)
        }
    }

    /// A `CodeEmbedder` fake standing in for `CodeEmbedderAdapter` (a local
    /// backend that self-describes its dimension) without a real ONNX load.
    /// Every method but `known_dim` is unreachable — these tests only exercise
    /// `guard_index_dim`/`RetrievalClient::effective_model_dim`, which never
    /// call embed.
    struct FixedDimEmbedder(usize);

    #[async_trait]
    impl BatchEmbedder for FixedDimEmbedder {
        async fn embed_batch_dyn(&self, _texts: &[String]) -> Result<Vec<EmbedOutput>> {
            unreachable!("FixedDimEmbedder is only used to answer known_dim()")
        }
    }

    #[async_trait]
    impl CodeEmbedder for FixedDimEmbedder {
        async fn embed_one(&self, _text: &str) -> Result<EmbedOutput> {
            unreachable!("FixedDimEmbedder is only used to answer known_dim()")
        }
        async fn embed_dense_one(&self, _text: &str) -> Result<Vec<f32>> {
            unreachable!("FixedDimEmbedder is only used to answer known_dim()")
        }
        async fn embed_document_one(&self, _text: &str) -> Result<Vec<f32>> {
            unreachable!("FixedDimEmbedder is only used to answer known_dim()")
        }

        fn known_dim(&self) -> Option<usize> {
            Some(self.0)
        }
    }

    /// A `CodeEmbedder` fake standing in for a **remote** backend: one that
    /// cannot self-describe its dimension without a network round trip, so
    /// `known_dim()` is always `None`. That is `EmbedderHttp`'s own answer, and
    /// it is the only property of `EmbedderHttp` the fixtures below ever
    /// depended on — so using this instead lets them run in a build with no
    /// HTTP transport, rather than being `remote-embed`-gated out of it.
    ///
    /// Deliberately NOT `FixedDimEmbedder`, and the difference is load-bearing.
    /// `effective_model_dim` is `known_dim().or(config.model_dim).unwrap_or(fallback)`,
    /// so an embedder answering `Some(_)` **shadows the operator's `model_dim`
    /// pin**: `client_with_store` would stop testing the pin it is handed, and
    /// `effective_model_dim_falls_back_when_nothing_is_known` could never reach
    /// `unwrap_or` at all. That is the "a placeholder chosen for a different
    /// assertion can be unreachable-by-construction for this one" trap recorded
    /// in `resume-embedding-transport-stages-1-3:ET-7`, which is why that entry
    /// gated these tests rather than swapping `FixedDimEmbedder` in.
    struct UnknownDimEmbedder;

    #[async_trait]
    impl BatchEmbedder for UnknownDimEmbedder {
        async fn embed_batch_dyn(&self, _texts: &[String]) -> Result<Vec<EmbedOutput>> {
            unreachable!("UnknownDimEmbedder is only used to answer known_dim()")
        }
    }

    #[async_trait]
    impl CodeEmbedder for UnknownDimEmbedder {
        async fn embed_one(&self, _text: &str) -> Result<EmbedOutput> {
            unreachable!("UnknownDimEmbedder is only used to answer known_dim()")
        }
        async fn embed_dense_one(&self, _text: &str) -> Result<Vec<f32>> {
            unreachable!("UnknownDimEmbedder is only used to answer known_dim()")
        }
        async fn embed_document_one(&self, _text: &str) -> Result<Vec<f32>> {
            unreachable!("UnknownDimEmbedder is only used to answer known_dim()")
        }

        fn known_dim(&self) -> Option<usize> {
            None
        }
    }

    pub(crate) fn client_with_store_and_embedder(
        store: Arc<dyn CodeVectorStore>,
        embedder: Arc<dyn CodeEmbedder>,
        model_dim: Option<usize>,
    ) -> RetrievalClient {
        RetrievalClient {
            code_store: store,
            embedder,
            #[cfg(feature = "remote-embed")]
            reranker: RerankerHttp::new("http://unused.invalid"),
            config: RetrievalConfig {
                qdrant_url: "http://unused.invalid".into(),
                embedder_url: Some("http://unused.invalid".into()),
                sparse_embedder_url: "http://unused.invalid".into(),
                reranker_url: "http://unused.invalid".into(),
                model_dim,
                model: "local:AllMiniLML6V2Q".into(),
                api_key: None,
                dense_model_name_override: None,
                profile: "cpu".into(),
                bm25_boost: 1.0,
                disable_sparse: false,
                rerank: false,
                collection_prefix: String::new(),
                // Inert: this fixture injects `code_store` directly, so nothing
                // ever resolves a path under this.
                sqlite_dir: std::path::PathBuf::from("/unused-in-tests/sqlite"),
                code_sqlite_dir: std::path::PathBuf::from("/unused-in-tests/sqlite"),
            },
            lite: false,
            index_owner_dir: None,
        }
    }

    fn client_with_store(store: Arc<dyn CodeVectorStore>, model_dim: usize) -> RetrievalClient {
        client_with_store_and_embedder(store, Arc::new(UnknownDimEmbedder), Some(model_dim))
    }

    /// Asserts the error is `RecoverableError` (isError: false — sibling
    /// parallel tool calls survive) carrying the reindex remedy, not merely
    /// some error with the right numbers in its `Display`. Review round-2 I2:
    /// `RecoverableError`'s `Display` appends the hint text, so a prior
    /// version of these tests that asserted only on `format!("{err:#}")`
    /// stayed green even if the guard's `RecoverableError::with_hint(...)`
    /// were replaced wholesale with a bare `anyhow::anyhow!(...)` — dropping
    /// the hint AND flipping the MCP contract from `isError: false` to `true`.
    fn assert_dim_guard_error(err: &anyhow::Error) {
        assert!(
            err.downcast_ref::<crate::error::RecoverableError>()
                .is_some(),
            "must be RecoverableError (isError: false) so sibling parallel tool calls \
             survive a dimension mismatch; got: {err:#}"
        );
        let msg = format!("{err:#}");
        assert!(
            msg.contains("Delete the code index"),
            "must carry the reindex remedy, got: {msg}"
        );
    }

    /// Call-site mutation target for `guard_index_dim`'s wiring into
    /// `search_in`. The store reports an existing index at dim 999 against a
    /// configured `model_dim` of 3; absent the
    /// `self.guard_index_dim(collection, project_id).await?;` line at the top
    /// of `search_in`, this call would instead proceed to embed the query and
    /// then query the store. Asserting BOTH the specific error AND that the
    /// store was never queried distinguishes "the guard fired first" from
    /// "something else failed downstream".
    ///
    /// The embedder is inert (`UnknownDimEmbedder`), so that mutation now
    /// surfaces as a named panic rather than as a connect error against
    /// `http://unused.invalid` — the failure this test previously described as
    /// erroring "for an unrelated reason". Same verdict, less ambiguity.
    #[tokio::test]
    async fn search_in_fails_fast_on_a_dim_mismatch_without_querying_the_store() {
        let store = Arc::new(DimReportingStore {
            dim: Some(999),
            ..Default::default()
        });
        let client = client_with_store(store.clone(), 3);
        let err = client
            .search_code("proj", "query text", SearchOpts::new(5))
            .await
            .expect_err("a stored dim of 999 must fail against the configured model_dim of 3");
        assert_dim_guard_error(&err);
        let msg = format!("{err:#}");
        assert!(
            msg.contains("999") && msg.contains('3'),
            "error should name both the stored and configured dims, got: {msg}"
        );
        assert!(
            !store.queried.load(Ordering::SeqCst),
            "guard must short-circuit search_in before the store is ever queried"
        );
    }

    /// Pins `==` as `guard_index_dim`'s comparison, not `>=` or `<=`. My first
    /// draft of the call-site tests above only exercised the
    /// pinned-dim-smaller-than-stored direction (3 vs 999), which an `>=`
    /// mutation of the guard survives undetected (`3 >= 999` is false either
    /// way — the mutation and the original agree by accident). Both
    /// directions must error so a comparison-operator mutation in either
    /// direction is caught.
    #[tokio::test]
    async fn guard_index_dim_errors_in_both_mismatch_directions() {
        let bigger_index = Arc::new(DimReportingStore {
            dim: Some(999),
            ..Default::default()
        });
        let client = client_with_store(bigger_index, 3);
        let err = client
            .guard_index_dim("code_chunks", "proj")
            .await
            .expect_err("configured 3 vs stored 999 must error");
        assert_dim_guard_error(&err);
        assert!(format!("{err:#}").contains("999"));

        let smaller_index = Arc::new(DimReportingStore {
            dim: Some(3),
            ..Default::default()
        });
        let client = client_with_store(smaller_index, 999);
        let err = client
            .guard_index_dim("code_chunks", "proj")
            .await
            .expect_err("configured 999 vs stored 3 must error");
        assert_dim_guard_error(&err);
        assert!(format!("{err:#}").contains('3'));
    }

    /// Review round-2 I1: the guard used to compare against
    /// `self.config.model_dim.unwrap_or(index_dim)` — when `CODESCOUT_MODEL_DIM`
    /// is unset (the common, documented case: "the model is the authority"),
    /// `model_dim` *became* `index_dim` by construction and the comparison
    /// could never fail. That's exactly the plan's headline migration: an
    /// index built at 768 by a remote model, switched to an unpinned local
    /// model that is actually 384-dimensional. Here `model_dim: None` and the
    /// embedder reports 384 via `known_dim()` — the guard must use THAT, not
    /// silently agree with whatever the store says.
    #[tokio::test]
    async fn guard_index_dim_catches_an_unpinned_local_model_switch() {
        let store = Arc::new(DimReportingStore {
            dim: Some(768),
            ..Default::default()
        });
        let embedder: Arc<dyn CodeEmbedder> = Arc::new(FixedDimEmbedder(384));
        let client = client_with_store_and_embedder(store, embedder, /* model_dim */ None);
        let err = client
            .guard_index_dim("code_chunks", "proj")
            .await
            .expect_err(
                "an unpinned local embedder reporting 384 must fail against a 768-d index — \
                 unwrap_or(index_dim) would wrongly treat this as a match",
            );
        assert_dim_guard_error(&err);
        let msg = format!("{err:#}");
        assert!(
            msg.contains("768") && msg.contains("384"),
            "error should name both the stored (768) and the embedder's real (384) dims, got: {msg}"
        );
    }

    /// Review round-2 C2: closes the coverage hole that let a real regression
    /// through. Every existing test of `effective_model_dim` either had the
    /// embedder answer `known_dim()` with `Some(_)`, or had `config.model_dim`
    /// pinned to `Some(_)` — so `.or(self.config.model_dim).unwrap_or(fallback)`
    /// never actually reached its `unwrap_or` arm, and a
    /// `.unwrap_or(fallback) -> .unwrap_or(0)` mutation survived undetected.
    /// This is the case where NEITHER the embedder nor the config pin can
    /// answer — a remote backend (`known_dim()` is always `None`) with no
    /// `CODESCOUT_MODEL_DIM` set — so the caller's `fallback` must be the
    /// value that comes out.
    ///
    /// `UnknownDimEmbedder` rather than a real `EmbedderHttp`: `known_dim() ==
    /// None` is the whole of what this test needs from a remote backend, and
    /// modelling it directly is what lets the test run in a build with no HTTP
    /// transport. See that type's doc for why `FixedDimEmbedder` cannot stand
    /// in here.
    #[tokio::test]
    async fn effective_model_dim_falls_back_when_nothing_is_known() {
        let store = Arc::new(DimReportingStore::default());
        let embedder: Arc<dyn CodeEmbedder> = Arc::new(UnknownDimEmbedder);
        let client = client_with_store_and_embedder(store, embedder, /* model_dim */ None);
        assert_eq!(
            client.effective_model_dim(999),
            999,
            "with neither the embedder nor a config pin able to answer, the caller's \
             fallback must come through unchanged"
        );
    }
}

#[cfg(test)]
mod archived_filter_tests {
    use super::dim_guard_tests::client_with_store_and_embedder;
    use super::*;
    use crate::retrieval::code_store::CodeVectorStore;
    use crate::retrieval::drift::ChunkRef;
    use crate::retrieval::embedder::{BatchEmbedder, CodeEmbedder, EmbedOutput, SparseVector};
    use crate::retrieval::payload::CodePayload;
    use async_trait::async_trait;
    use std::sync::{Arc, Mutex};

    /// A store that answers every query with the first `limit` of a canned,
    /// ordered list and records each requested size. With `endless` set it never
    /// runs dry: it answers with `limit` archived hits whatever the size.
    struct CannedStore {
        hits: Vec<Hit>,
        endless: bool,
        requests: Mutex<Vec<usize>>,
    }

    impl CannedStore {
        fn new(hits: Vec<Hit>) -> Arc<Self> {
            Arc::new(Self {
                hits,
                endless: false,
                requests: Mutex::new(Vec::new()),
            })
        }

        fn endless_archived() -> Arc<Self> {
            Arc::new(Self {
                hits: Vec::new(),
                endless: true,
                requests: Mutex::new(Vec::new()),
            })
        }

        fn answer(&self, kind: ChunkKind, limit: usize) -> Vec<Hit> {
            let asked = {
                let mut r = self.requests.lock().unwrap();
                r.push(limit);
                r.len()
            };
            if self.endless {
                // A loop with no bound never yields, so a timeout cannot stop it:
                // fail the test from inside the store instead.
                assert!(
                    asked <= 1 + ARCHIVED_REFETCH_ROUNDS + 2,
                    "the refetch loop did not stop at the round bound"
                );
                return (0..limit)
                    .map(|i| hit(&format!("endless{i}"), "docs/archive/e.md"))
                    .collect();
            }
            let of_kind = |h: &&Hit| match kind {
                ChunkKind::Any => true,
                ChunkKind::Code => h.file_path.ends_with(".rs"),
                ChunkKind::Documents => h.file_path.ends_with(".md"),
            };
            self.hits
                .iter()
                .filter(of_kind)
                .take(limit)
                .cloned()
                .collect()
        }

        fn requests(&self) -> Vec<usize> {
            self.requests.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl CodeVectorStore for CannedStore {
        async fn ensure_collection(&self, _c: &str, _d: u64) -> Result<()> {
            Ok(())
        }
        async fn chunk_refs(&self, _c: &str, _p: &str) -> Result<Vec<ChunkRef>> {
            Ok(vec![])
        }
        async fn upsert_chunks(
            &self,
            _c: &str,
            _chunks: &[(CodePayload, EmbedOutput)],
        ) -> Result<()> {
            Ok(())
        }
        async fn delete_chunks(&self, _c: &str, _p: &str, _ids: &[String]) -> Result<()> {
            Ok(())
        }
        #[allow(clippy::too_many_arguments)]
        async fn query(
            &self,
            _c: &str,
            _p: &str,
            _dense: &[f32],
            _sparse: &SparseVector,
            limit: usize,
            _bm25: f32,
            _disable_sparse: bool,
            kind: ChunkKind,
            _paths: &[String],
            _path: Option<&str>,
        ) -> Result<Vec<Hit>> {
            Ok(self.answer(kind, limit))
        }
        #[allow(clippy::too_many_arguments)]
        async fn query_overlay(
            &self,
            _c: &str,
            _p: &str,
            _overlay: &str,
            _dense: &[f32],
            _sparse: &SparseVector,
            limit: usize,
            _bm25: f32,
            _disable_sparse: bool,
            kind: ChunkKind,
            _paths: &[String],
            _path: Option<&str>,
        ) -> Result<Vec<Hit>> {
            Ok(self.answer(kind, limit))
        }
        async fn project_index_stats(&self, _c: &str, _p: &str) -> Result<(usize, usize)> {
            Ok((0, 0))
        }
        async fn project_has_chunks(&self, _c: &str, _p: &str) -> Result<bool> {
            Ok(true)
        }
        async fn collection_dim(&self, _c: &str, _p: &str) -> Result<Option<u64>> {
            Ok(None)
        }
        async fn reset_project_index(&self, _c: &str, _p: &str) -> Result<()> {
            Ok(())
        }
        async fn count_chunks_without_vectors(&self, _c: &str, _p: &str) -> Result<usize> {
            Ok(0)
        }
    }

    /// Answers every query with one fixed vector; the canned store ignores it.
    struct ConstEmbedder;

    #[async_trait]
    impl BatchEmbedder for ConstEmbedder {
        async fn embed_batch_dyn(&self, _texts: &[String]) -> Result<Vec<EmbedOutput>> {
            unreachable!("ConstEmbedder answers embed_one only")
        }
    }

    #[async_trait]
    impl CodeEmbedder for ConstEmbedder {
        async fn embed_one(&self, _text: &str) -> Result<EmbedOutput> {
            Ok(EmbedOutput {
                dense: vec![1.0, 0.0, 0.0],
                sparse: SparseVector {
                    indices: Vec::new(),
                    values: Vec::new(),
                },
            })
        }
        async fn embed_dense_one(&self, _text: &str) -> Result<Vec<f32>> {
            unreachable!("ConstEmbedder answers embed_one only")
        }
        async fn embed_document_one(&self, _text: &str) -> Result<Vec<f32>> {
            unreachable!("ConstEmbedder answers embed_one only")
        }
        fn known_dim(&self) -> Option<usize> {
            None
        }
    }

    fn hit(id: &str, file_path: &str) -> Hit {
        Hit {
            chunk_id: id.to_string(),
            file_path: file_path.to_string(),
            start_line: 1,
            end_line: 1,
            content: String::new(),
            score: 1.0,
            rerank_score: None,
        }
    }

    fn client(store: Arc<CannedStore>) -> RetrievalClient {
        client_with_store_and_embedder(store, Arc::new(ConstEmbedder), Some(3))
    }

    fn ids(page: &SearchPage) -> Vec<&str> {
        page.hits.iter().map(|h| h.chunk_id.as_str()).collect()
    }

    fn live_archive_live() -> Vec<Hit> {
        vec![
            hit("a", "src/a.rs"),
            hit("b", "docs/archive/b.md"),
            hit("c", "src/c.rs"),
        ]
    }

    #[tokio::test]
    async fn archived_hits_are_dropped_by_default_and_order_is_kept() {
        let c = client(CannedStore::new(live_archive_live()));
        let page = c.search_code("p", "q", SearchOpts::new(3)).await.unwrap();
        assert_eq!(ids(&page), ["a", "c"]);
        assert_eq!(page.hidden_archived, 1);
    }

    #[tokio::test]
    async fn include_archived_keeps_every_hit() {
        let c = client(CannedStore::new(live_archive_live()));
        let opts = SearchOpts {
            archived: ArchiveMode::Include,
            ..SearchOpts::new(3)
        };
        let page = c.search_code("p", "q", opts).await.unwrap();
        assert_eq!(ids(&page), ["a", "b", "c"]);
        assert_eq!(page.hidden_archived, 0);
    }

    #[tokio::test]
    async fn a_page_made_short_by_the_drop_is_refetched_until_full() {
        let mut hits: Vec<Hit> = (0..6)
            .map(|i| hit(&format!("arch{i}"), "docs/archive/x.md"))
            .collect();
        hits.extend((0..4).map(|i| hit(&format!("live{i}"), "src/x.rs")));
        let store = CannedStore::new(hits);
        let c = client(store.clone());
        // overfetch is 6: the first fetch holds only archived hits.
        let page = c.search_code("p", "q", SearchOpts::new(3)).await.unwrap();
        assert_eq!(ids(&page), ["live0", "live1", "live2"]);
        assert!(!page.more_unseen, "a full page is not short");
        let sizes = store.requests();
        assert!(
            sizes.len() >= 2 && sizes.windows(2).all(|w| w[1] > w[0]),
            "the refetch must ask for more each round, got {sizes:?}"
        );
    }

    #[tokio::test]
    async fn an_exhausted_store_ends_the_refetch_without_error() {
        let store = CannedStore::new(vec![
            hit("x", "docs/archive/x.md"),
            hit("y", "docs/archive/y.md"),
        ]);
        let c = client(store.clone());
        let page = c.search_code("p", "q", SearchOpts::new(5)).await.unwrap();
        assert!(page.hits.is_empty());
        assert_eq!(page.hidden_archived, 2);
        assert!(!page.more_unseen, "an exhausted store has nothing unseen");
        assert_eq!(
            store.requests().len(),
            1,
            "a store that returned fewer rows than asked has nothing more to give"
        );
    }

    #[tokio::test]
    async fn a_store_that_never_runs_dry_of_archived_hits_stops_at_the_round_bound() {
        let store = CannedStore::endless_archived();
        let c = client(store.clone());
        let page = c.search_code("p", "q", SearchOpts::new(3)).await.unwrap();
        assert!(page.hits.is_empty());
        assert!(
            page.more_unseen,
            "the rounds ran out with the store not dry"
        );
        assert_eq!(store.requests().len(), 1 + ARCHIVED_REFETCH_ROUNDS);
    }

    #[tokio::test]
    async fn hidden_archived_counts_only_hits_that_displaced_the_page() {
        // The archived hit ranks below the third live hit: it displaced nothing, so
        // `include_archived=true` would return the same page. Reporting it as hidden
        // would send the agent on a pointless second call.
        let store = CannedStore::new(vec![
            hit("a", "src/a.rs"),
            hit("c", "src/c.rs"),
            hit("e", "src/e.rs"),
            hit("x", "docs/archive/x.md"),
        ]);
        let c = client(store);
        let page = c.search_code("p", "q", SearchOpts::new(3)).await.unwrap();
        assert_eq!(ids(&page), ["a", "c", "e"]);
        assert_eq!(page.hidden_archived, 0);
    }

    #[tokio::test]
    async fn a_fetch_smaller_than_the_limit_is_not_refetched_when_nothing_was_archived() {
        let hits: Vec<Hit> = (0..20)
            .map(|i| hit(&format!("live{i}"), "src/x.rs"))
            .collect();
        let store = CannedStore::new(hits);
        let c = client(store.clone());
        let opts = SearchOpts {
            overfetch: 5,
            ..SearchOpts::new(10)
        };
        let page = c.search_code("p", "q", opts).await.unwrap();
        assert_eq!(page.hits.len(), 5);
        assert_eq!(
            store.requests(),
            [5],
            "no hit was archived, so a refetch cannot change the page"
        );
    }

    fn two_groups(limit: usize) -> SearchOpts {
        SearchOpts {
            chunks: Chunks::CodeAndDocuments,
            ..SearchOpts::new(limit)
        }
    }

    fn spread(limit: usize) -> SearchOpts {
        SearchOpts {
            spread_files: true,
            ..two_groups(limit)
        }
    }

    /// Two chunks of a long file and a test rank above the file that answers.
    fn crowded() -> Vec<Hit> {
        vec![
            hit("long1", "src/long.rs"),
            hit("test", "tests/answer_test.rs"),
            hit("long2", "src/long.rs"),
            hit("answer", "src/answer.rs"),
            hit("doc1", "docs/a.md"),
            hit("doc2", "docs/a.md"),
            hit("doc3", "docs/b.md"),
        ]
    }

    #[tokio::test]
    async fn a_spread_page_shows_each_file_once_and_tests_after_the_code() {
        let c = client(CannedStore::new(crowded()));
        let page = c
            .search_code("p", "where is the answer", spread(7))
            .await
            .unwrap();
        assert_eq!(
            ids(&page),
            ["long1", "doc1", "answer", "doc3", "test", "doc2", "long2"],
            "no hit is dropped"
        );
    }

    /// The places after the page come from the same fetch, so they cost no query and do not move
    /// the page.
    #[tokio::test]
    async fn the_places_after_the_page_come_from_the_same_fetch() {
        let store = CannedStore::new(crowded());
        let c = client(store.clone());
        let page = c
            .search_code("p", "where is the answer", spread(4))
            .await
            .unwrap();
        assert_eq!(ids(&page), ["long1", "doc1", "answer", "doc3"]);
        let further: Vec<&str> = page.further.iter().map(|h| h.chunk_id.as_str()).collect();
        assert_eq!(further, ["test", "doc2", "long2"]);
        assert_eq!(store.requests().len(), 2, "one fetch for each group");
    }

    #[tokio::test]
    async fn a_query_that_names_tests_keeps_their_rank() {
        let c = client(CannedStore::new(crowded()));
        let opts = SearchOpts {
            chunks: Chunks::One(ChunkKind::Code),
            ..spread(3)
        };
        for query in ["the test of the answer", "Tests: answer"] {
            let page = c.search_code("p", query, opts.clone()).await.unwrap();
            assert_eq!(ids(&page), ["long1", "test", "answer"], "{query}");
        }
        // Part of another word is not a request for tests.
        let page = c.search_code("p", "the latest answer", opts).await.unwrap();
        assert_eq!(ids(&page), ["long1", "answer", "test"]);
    }

    #[tokio::test]
    async fn a_caller_that_does_not_ask_gets_the_rank_order() {
        let c = client(CannedStore::new(crowded()));
        let page = c.search_code("p", "q", two_groups(4)).await.unwrap();
        assert_eq!(ids(&page), ["long1", "doc1", "test", "doc2"]);
    }

    /// The list grows with `offset + limit`. What a page showed must not move when it grows.
    #[test]
    fn a_longer_ranking_does_not_change_the_blocks_before_it() {
        let ranked: Vec<Hit> = (0..3 * SPREAD_BLOCK)
            .map(|i| match i % 3 {
                0 => hit(&format!("h{i}"), "src/long.rs"),
                1 => hit(&format!("h{i}"), &format!("tests/t{i}.rs")),
                _ => hit(&format!("h{i}"), &format!("src/c{i}.rs")),
            })
            .collect();
        let order = |n: usize| -> Vec<String> {
            spread_files("q", ranked[..n].to_vec())
                .into_iter()
                .map(|h| h.chunk_id)
                .collect()
        };
        let whole = order(3 * SPREAD_BLOCK);
        for blocks in [1, 2] {
            let n = blocks * SPREAD_BLOCK;
            assert_eq!(order(n), whole[..n], "{blocks} blocks");
        }
        assert_eq!(whole[..3], ["h0", "h2", "h5"]);
    }

    #[test]
    fn test_paths_are_known_by_folder_and_file_name() {
        for p in [
            "tests/a.rs",
            "src/tools/semantic/tests/offset_wiring.rs",
            "src/a/tests.rs",
            "src/a_tests.rs",
            "pkg/a_test.go",
            "scripts/test_a.py",
            "hooks/test-a.sh",
            "web/a.test.ts",
            "web/a.spec.ts",
            "app/src/test/kotlin/A.kt",
            "app/ARouteTest.kt",
        ] {
            assert!(is_test_path(p), "{p}");
        }
        for p in [
            "src/latest.rs",
            "src/attest.rs",
            "src/testing_tools.rs",
            "src/contest/a.rs",
            "Testimonial.kt",
        ] {
            assert!(!is_test_path(p), "{p}");
        }
    }

    fn many(prefix: &str, file: &str, n: usize) -> Vec<Hit> {
        (0..n).map(|i| hit(&format!("{prefix}{i}"), file)).collect()
    }

    #[tokio::test]
    async fn only_the_document_group_is_refetched_past_archived_documents() {
        let hits = [
            many("arch", "docs/archive/x.md", 9),
            many("code", "src/x.rs", 9),
            many("doc", "docs/x.md", 9),
        ]
        .concat();
        let store = CannedStore::new(hits);
        let c = client(store.clone());
        let page = c.search_code("p", "q", two_groups(4)).await.unwrap();
        assert_eq!(ids(&page), ["code0", "doc0", "code1", "doc1"]);
        assert_eq!(page.hidden_archived, 9);
        assert!(!page.more_unseen);
        // Overfetch is 8: one request for code, then 8 and 16 for documents.
        assert_eq!(store.requests(), [8, 8, 16]);
    }

    #[tokio::test]
    async fn archived_documents_behind_the_places_of_documents_are_not_reported() {
        let hits = [
            many("code", "src/x.rs", 9),
            many("doc", "docs/x.md", 2),
            many("arch", "docs/archive/x.md", 9),
        ]
        .concat();
        let store = CannedStore::new(hits);
        let page = client(store.clone())
            .search_code("p", "q", two_groups(4))
            .await
            .unwrap();
        assert_eq!(ids(&page), ["code0", "doc0", "code1", "doc1"]);
        assert_eq!(page.hidden_archived, 0, "documents had two places");
        assert_eq!(store.requests(), [8, 8], "both places were filled");
    }

    #[tokio::test]
    async fn a_failed_rerank_keeps_both_groups() {
        let hits = [many("code", "src/x.rs", 9), many("doc", "docs/x.md", 9)].concat();
        let mut c = client(CannedStore::new(hits));
        c.config.rerank = true;
        #[cfg(feature = "remote-embed")]
        {
            // Port 1 refuses the connection at once.
            c.reranker = crate::retrieval::reranker::RerankerHttp::new("http://127.0.0.1:1");
        }
        let page = c.search_code("p", "q", two_groups(4)).await.unwrap();
        assert!(
            matches!(page.rerank_outcome, RerankOutcome::Failed(_)),
            "{:?}",
            page.rerank_outcome
        );
        assert_eq!(ids(&page), ["code0", "doc0", "code1", "doc1"]);
    }

    /// The cross-encoder prefers every document here: it may order each group, not empty one.
    #[cfg(feature = "remote-embed")]
    #[tokio::test]
    async fn a_rerank_orders_each_group_and_keeps_the_places() {
        let mut server = mockito::Server::new_async().await;
        // The pool alternates: code0, doc0, code1, doc1, code2, doc2, code3, doc3.
        let scores: Vec<_> = (0..8)
            .map(|i| serde_json::json!({ "index": i, "score": i as f32 / 10.0 + (i % 2) as f32 }))
            .collect();
        server
            .mock("POST", "/rerank")
            .with_status(200)
            .with_header("content-type", "application/json")
            .with_body(serde_json::Value::from(scores).to_string())
            .create_async()
            .await;
        let hits = [many("code", "src/x.rs", 9), many("doc", "docs/x.md", 9)].concat();
        let mut c = client(CannedStore::new(hits));
        c.config.rerank = true;
        c.reranker = crate::retrieval::reranker::RerankerHttp::with_protocol(
            server.url(),
            crate::retrieval::reranker::Protocol::Tei,
            None,
        );
        let page = c.search_code("p", "q", two_groups(4)).await.unwrap();
        assert_eq!(ids(&page), ["code3", "doc3", "code2", "doc2"]);
        assert_eq!(page.rerank_outcome, RerankOutcome::Applied);
        assert!(page.hits.iter().all(|h| h.rerank_score.is_some()));
    }

    #[test]
    fn rerank_pool_is_bounded_by_the_overfetch_after_a_refetch() {
        let hits: Vec<Hit> = (0..50).map(|i| hit(&format!("h{i}"), "src/x.rs")).collect();
        let pool = rerank_pool(hits.clone(), 20, 10);
        assert_eq!(pool.len(), 20, "a refetch must not widen the pool");
        assert_eq!(pool[0].chunk_id, "h0", "order is kept");
        // An overfetch below the limit never cuts the page itself.
        assert_eq!(rerank_pool(hits, 4, 10).len(), 10);
    }

    #[tokio::test]
    async fn the_overlay_query_is_filtered_too() {
        let c = client(CannedStore::new(live_archive_live()));
        let page = c
            .search_code_overlay("p", "delta", "q", SearchOpts::new(3))
            .await
            .unwrap();
        assert_eq!(ids(&page), ["a", "c"]);
        assert_eq!(page.hidden_archived, 1);
    }

    #[tokio::test]
    async fn limit_that_includes_the_offset_is_applied_after_the_drop() {
        let mut hits: Vec<Hit> = (0..3)
            .map(|i| hit(&format!("arch{i}"), "docs/archive/x.md"))
            .collect();
        hits.extend((0..7).map(|i| hit(&format!("live{i}"), "src/x.rs")));
        let c = client(CannedStore::new(hits));
        // The tool passes `limit + offset` as the limit; here 5 stands for that sum.
        let page = c.search_code("p", "q", SearchOpts::new(5)).await.unwrap();
        assert_eq!(ids(&page), ["live0", "live1", "live2", "live3", "live4"]);
        assert_eq!(page.rerank_outcome, RerankOutcome::Disabled);
    }

    #[cfg(feature = "remote-embed")]
    #[tokio::test]
    async fn rerank_outcome_distinguishes_disabled_applied_and_failed() {
        use crate::retrieval::reranker::{Protocol, RerankerHttp};

        let hits = vec![
            Hit {
                chunk_id: "b".into(),
                file_path: "src/b.rs".into(),
                start_line: 1,
                end_line: 2,
                content: "fn b() {}".into(),
                score: 0.5,
                rerank_score: None,
            },
            Hit {
                chunk_id: "a".into(),
                file_path: "src/a.rs".into(),
                start_line: 1,
                end_line: 2,
                content: "fn a() {}".into(),
                score: 0.5,
                rerank_score: None,
            },
        ];

        // 1. Disabled (`config.rerank = false`): no reranker call, Disabled outcome.
        let c_disabled = client(CannedStore::new(hits.clone()));
        let page_disabled = c_disabled
            .search_code("p", "q", SearchOpts::new(2))
            .await
            .unwrap();
        assert_eq!(page_disabled.rerank_outcome, RerankOutcome::Disabled);
        assert!(page_disabled.hits.iter().all(|h| h.rerank_score.is_none()));

        // 2. Applied (`config.rerank = true` + HTTP 200 with tied cross-encoder scores):
        //    Applied outcome, rerank_score populated, ties broken deterministically.
        let mut server = mockito::Server::new_async().await;
        server
            .mock("POST", "/rerank")
            .with_status(200)
            .with_body(r#"[{"index":0,"score":0.9},{"index":1,"score":0.9}]"#)
            .create_async()
            .await;
        let mut c_applied = client(CannedStore::new(hits.clone()));
        c_applied.config.rerank = true;
        c_applied.reranker = RerankerHttp::with_protocol(server.url(), Protocol::Tei, None);
        let page_applied = c_applied
            .search_code("p", "q", SearchOpts::new(2))
            .await
            .unwrap();
        assert_eq!(page_applied.rerank_outcome, RerankOutcome::Applied);
        assert_eq!(ids(&page_applied), ["a", "b"]);
        assert!(page_applied
            .hits
            .iter()
            .all(|h| h.rerank_score == Some(0.9)));

        // 3. Failed (`config.rerank = true` + HTTP 500): degrades to fallback order and
        //    reports Failed(reason) carrying the error chain.
        let mut err_server = mockito::Server::new_async().await;
        err_server
            .mock("POST", "/rerank")
            .with_status(500)
            .create_async()
            .await;
        let mut c_failed = client(CannedStore::new(hits));
        c_failed.config.rerank = true;
        c_failed.reranker = RerankerHttp::with_protocol(err_server.url(), Protocol::Tei, None);
        let page_failed = c_failed
            .search_code("p", "q", SearchOpts::new(2))
            .await
            .unwrap();
        match &page_failed.rerank_outcome {
            RerankOutcome::Failed(reason) => {
                assert!(
                    reason.contains("rerank status") && reason.contains("500"),
                    "expected error chain with status, got: {reason}"
                );
            }
            other => panic!("expected Failed outcome, got: {other:?}"),
        }
        assert!(page_failed.hits.iter().all(|h| h.rerank_score.is_none()));
    }

    #[cfg(not(feature = "remote-embed"))]
    #[tokio::test]
    async fn lean_build_with_rerank_enabled_reports_failed_outcome() {
        let mut c = client(CannedStore::new(vec![hit("a", "src/a.rs")]));
        c.config.rerank = true;
        let page = c.search_code("p", "q", SearchOpts::new(1)).await.unwrap();
        assert!(
            matches!(page.rerank_outcome, RerankOutcome::Failed(_)),
            "expected Failed outcome in no-HTTP build, got: {:?}",
            page.rerank_outcome
        );
    }
}
