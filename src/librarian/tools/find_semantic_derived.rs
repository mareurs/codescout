//! The page of a semantic `doc(find)` over the checkout's derived index (E5a-R6).
//!
//! At scope `project` and `repo`, a `find` with `semantic` whose context reads the checkout's
//! derived index ([`super::derived_checkout`]) and has a derived vector store and an embedding
//! service is answered here: the KNN of the checkout's own store, hydrated from its index, filtered
//! by the derived structured page's evaluation, and named as the derived structured page names its
//! items. At scopes `umbrella` and `all`, each opted-in member's store answers and the pages
//! merge ([`semantic_page_scoped`], E5c-R1, R5); the members that have not opted in are named
//! (`mark_skipped_members`) and not asked. A context without a derived vector store or an
//! embedding service is refused by `find`. A checkout whose store holds vectors for some of its
//! chunks or none answers with what it has; `find` puts the store's coverage beside the page.

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::Result;

use super::doc_ref::old_ids;
use super::find::PageItem;
use super::find_derived::{
    key_holders, match_checkout, page_item, subdirectory_prefix, Augmented, FanoutNotes,
};
use super::get_derived::read_fresh;
use super::scope::{Members, Scope};
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::chunk::{ChunkHit, K_CAP};
use crate::librarian::derived::fanout::{checkout_name, failure_text, fanout_budget};
use crate::librarian::derived::query::{self, AugmentationShape, DocumentRow};
use crate::librarian::derived::reader::Fresh;
use crate::librarian::derived::vectors;
use crate::librarian::derived_vectors::{
    is_dimension_error, is_store_unreachable, DerivedVectorStore, DistanceMetric,
};
use crate::librarian::filter::{self, FilterNode};

/// One page of a semantic `find` over the derived index, with what the KNN behind it did and how
/// much of the checkout its store covers.
pub(super) struct DerivedSemanticPage {
    /// The page, closest first: each item a matched document with its distance and the chunk that
    /// matched, at most `max_per_doc` items per document.
    pub items: Vec<PageItem>,
    /// How many times the KNN was widened to fill the page (`semantic_starved`).
    pub widenings: u32,
    /// The page is short: the store, or the KNN's budget, ran out (`semantic_exhausted`).
    pub exhausted: bool,
    /// The KNN reached its budget with a short page; farther candidates may exist. `context` reads
    /// it, and `find` passes it to `exhausted_hint`
    /// 2026-11-22-doc-find-with-semantic-tells-the-caller-that-a-short-page-is).
    pub candidates_capped: bool,
    /// Chunks of matched documents dropped by `max_per_doc` (`cap_suppressed`).
    pub cap_suppressed: usize,
    /// Candidates whose chunk id has no `chunk` row (a stale vector): never shown (`unresolved`).
    pub unresolved: usize,
    /// The chunks with text to embed that have a marker of this store under the service's model,
    /// less `lost_vectors`: a store that lost vectors does not say whose, so each counts against
    /// the coverage.
    pub embedded: usize,
    /// The chunks of the checkout with text to embed: what a derived `reindex` embeds.
    pub chunks: usize,
    /// How many more markers the store has than vectors: a vector is stored before its marker, so
    /// the store lost at least this many (a checkout moved to another machine, a reset volume).
    pub lost_vectors: usize,
    /// The distance the page's items carry. On a page of members with different metrics (see
    /// `mixed_metrics`) the metric of the first answering member, which no distance of the page
    /// compares with the others'.
    pub metric: DistanceMetric,
    /// The page merges members whose stores answer different metrics: it is ordered by rank within
    /// each member, interleaved, never by distance (E5c-R1).
    pub mixed_metrics: bool,
    /// How many documents of the checkouts read are augmented, whatever the scope and the filter.
    pub augmented_total: usize,
    /// The committed sidecar shapes of each checkout read, keyed by checkout `git_root` and then
    /// document `rel_path`, read in the same index snapshot as `items`.
    pub shapes: HashMap<PathBuf, HashMap<String, AugmentationShape>>,
}

/// One snapshot of the index read together with a pass's `chunks_by_ids`: the documents, their
/// sidecar shapes, and the coverage counts.
struct IndexSnapshot {
    documents: Vec<DocumentRow>,
    shapes: HashMap<String, AugmentationShape>,
    /// The live chunks with a marker of the store under the model, before the store is asked.
    marked_live: usize,
    /// Every marker of the store, of dead chunks and other models too.
    marked: u64,
    chunks: usize,
}

/// A semantic page of `project`'s checkout in `scope` ([`Scope::Project`] or [`Scope::Repo`],
/// E5a-R6): [`semantic_page_under`] the project's subdirectory at `project`, the whole checkout at
/// `repo`. Scopes `umbrella` and `all` read several checkouts: [`semantic_page_scoped`].
#[allow(clippy::too_many_arguments)]
pub(super) async fn semantic_page(
    ctx: &ToolContext,
    project: &CurrentProject,
    scope: Scope,
    query: &[f32],
    filter: Option<&FilterNode>,
    augmented: Option<bool>,
    max_per_doc: usize,
    limit: usize,
    offset: usize,
) -> Result<DerivedSemanticPage> {
    let prefixes = match scope {
        Scope::Project => vec![subdirectory_prefix(project)?.unwrap_or_default()],
        Scope::Repo => vec![String::new()],
        Scope::Umbrella | Scope::All => {
            anyhow::bail!(
                "internal: the derived semantic page reads one checkout, at scope project or repo"
            )
        }
    };
    semantic_page_under(
        ctx,
        project,
        scope,
        &prefixes,
        query,
        filter,
        augmented,
        max_per_doc,
        limit,
        offset,
    )
    .await
}

/// The checkout's configured vector backend cannot be reached: its store could not be resolved or
/// connected at [`DerivedVectorsFactory::for_checkout`] (a build without the server stack that
/// selects Qdrant), or the store it made marked a failed query `StoreUnreachable` (a Qdrant that
/// is down: its store connects lazily, so the failure comes at `knn`). A fault of a local store (a
/// sidecar that is not a database) is not this error. A call that can answer without vectors
/// degrades on this error; a semantic `find` refuses with the recoverable backend refusal.
///
/// [`DerivedVectorsFactory::for_checkout`]: crate::librarian::derived_vectors::DerivedVectorsFactory::for_checkout
#[derive(Debug)]
pub(super) struct VectorBackendUnavailable {
    /// Why the backend could not be reached.
    pub cause: String,
}

impl std::fmt::Display for VectorBackendUnavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.cause)
    }
}

impl std::error::Error for VectorBackendUnavailable {}

/// How much of one member checkout a scoped semantic page covers: the chunks of its derived index
/// with text to embed (`chunks`) and those of them with a marker of its store under the embedding
/// service's model key (`embedded`). Only a member that answered has one.
pub(super) struct MemberCoverage {
    /// The member's name ([`checkout_name`]), never a path.
    pub checkout: String,
    pub embedded: usize,
    pub chunks: usize,
}

/// A semantic page over the member checkouts of `members` (scope `umbrella`, which `all` aliases),
/// every one of which has opted in (E5c-R1, R5).
///
/// Each member answers [`semantic_page_under`] its prefixes for `limit + offset` items at offset 0,
/// all concurrently against one deadline ([`fanout_budget`] of the project's tool timeout). A
/// member that errs, a dimension refusal included, is named in [`FanoutNotes::failed`], and one not
/// done at the deadline in [`FanoutNotes::pending`]; both are left out of the page and of the
/// coverage. Only when every member errs does the call return an error: the first member's whose
/// cause is not an unreachable backend, else the first member's.
///
/// The answering members' items merge by distance, ascending (ties: the member's name, then
/// `rel_path`) when their stores report one metric. Stores of different metrics answer distances
/// that do not compare, so the page then interleaves the members' items by rank, first of each
/// member in member order, then second, and says it (`mixed_metrics`). `offset` and `limit` cut
/// that order. Each item names its member by `repo`; `foreign` marks every member but the
/// session's own checkout. The page's counts (coverage, `cap_suppressed`, `unresolved`) are the
/// sums over the answering members.
///
/// No catalog lock is held across any read or store call ([`semantic_page_under`]).
#[allow(clippy::too_many_arguments)]
pub(super) async fn semantic_page_scoped(
    ctx: &ToolContext,
    members: &Members,
    query: &[f32],
    filter: Option<&FilterNode>,
    augmented: Option<bool>,
    max_per_doc: usize,
    limit: usize,
    offset: usize,
) -> Result<(DerivedSemanticPage, FanoutNotes, Vec<MemberCoverage>)> {
    if let Some(f) = filter {
        filter::check_allowed(f, &["key"])?;
    }
    let current = ctx.current_project.as_deref();
    let deadline = tokio::time::Instant::now() + fanout_budget(ctx.tool_timeout_secs);
    let want = limit + offset;
    let runs = members.checkouts.iter().map(|member| async move {
        let own = current.filter(|cp| cp.git_root == member.git_root);
        let project = match own {
            Some(cp) => cp.clone(),
            None => CurrentProject {
                abs_path: member.git_root.clone(),
                git_root: member.git_root.clone(),
                main_root: None,
                umbrella: None,
            },
        };
        let outcome = tokio::time::timeout_at(
            deadline,
            semantic_page_under(
                ctx,
                &project,
                Scope::Umbrella,
                &member.prefixes,
                query,
                filter,
                augmented,
                max_per_doc,
                want,
                0,
            ),
        )
        .await;
        (own.is_some(), outcome)
    });
    let outcomes = futures::future::join_all(runs).await;

    let mut notes = FanoutNotes {
        pending: Vec::new(),
        failed: Vec::new(),
        members: members.checkouts.len(),
    };
    let mut first_error: Option<anyhow::Error> = None;
    let mut first_unreachable: Option<anyhow::Error> = None;
    let mut answered: Vec<(String, DerivedSemanticPage)> = Vec::new();
    for (member, (own, outcome)) in members.checkouts.iter().zip(outcomes) {
        let name = checkout_name(&member.git_root);
        match outcome {
            Err(_elapsed) => notes.pending.push(name),
            Ok(Err(e)) => {
                notes
                    .failed
                    .push((name, failure_text(&e, &member.git_root)));
                if e.is::<VectorBackendUnavailable>() {
                    first_unreachable.get_or_insert(e);
                } else {
                    first_error.get_or_insert(e);
                }
            }
            Ok(Ok(mut page)) => {
                for item in &mut page.items {
                    item.derived.repo = Some(name.clone());
                    item.derived.foreign = !own;
                }
                answered.push((name, page));
            }
        }
    }
    if answered.is_empty() && notes.failed.len() == members.checkouts.len() {
        if let Some(e) = first_error.or(first_unreachable) {
            return Err(e);
        }
    }

    let metric = answered
        .first()
        .map_or(DistanceMetric::L2, |(_, page)| page.metric);
    let mixed_metrics = answered.iter().any(|(_, page)| page.metric != metric);
    let coverage: Vec<MemberCoverage> = answered
        .iter()
        .map(|(name, page)| MemberCoverage {
            checkout: name.clone(),
            embedded: page.embedded,
            chunks: page.chunks,
        })
        .collect();
    let widenings = answered.iter().map(|(_, p)| p.widenings).max().unwrap_or(0);
    let candidates_capped_any = answered.iter().any(|(_, p)| p.candidates_capped);
    let cap_suppressed = answered.iter().map(|(_, p)| p.cap_suppressed).sum();
    let unresolved = answered.iter().map(|(_, p)| p.unresolved).sum();
    let embedded = coverage.iter().map(|c| c.embedded).sum();
    let chunks = coverage.iter().map(|c| c.chunks).sum();
    let lost_vectors = answered.iter().map(|(_, p)| p.lost_vectors).sum();
    let augmented_total = answered.iter().map(|(_, p)| p.augmented_total).sum();

    let names: Vec<String> = answered.iter().map(|(name, _)| name.clone()).collect();
    let mut per_member: Vec<Vec<PageItem>> = Vec::with_capacity(answered.len());
    let mut shapes: HashMap<PathBuf, HashMap<String, AugmentationShape>> = HashMap::new();
    for (_, page) in answered {
        shapes.extend(page.shapes);
        per_member.push(page.items);
    }
    let merged: Vec<PageItem> = if mixed_metrics {
        interleave_by_rank(per_member)
    } else {
        merge_by_distance(&names, per_member)
    };
    // Each member was asked for `limit + offset` items: a merged order shorter than that holds
    // every item every member has.
    let exhausted = merged.len() < want;
    let items = merged.into_iter().skip(offset).take(limit).collect();
    Ok((
        DerivedSemanticPage {
            items,
            widenings,
            exhausted,
            candidates_capped: exhausted && candidates_capped_any,
            cap_suppressed,
            unresolved,
            embedded,
            chunks,
            lost_vectors,
            metric,
            mixed_metrics,
            augmented_total,
            shapes,
        },
        notes,
        coverage,
    ))
}

/// The members' items in one order by distance, ascending; ties by the member's name, then
/// `rel_path`. Each member's items are already in its own distance order. `names[i]` names the
/// member of `per_member[i]`.
fn merge_by_distance(names: &[String], per_member: Vec<Vec<PageItem>>) -> Vec<PageItem> {
    let mut all: Vec<(usize, PageItem)> = per_member
        .into_iter()
        .enumerate()
        .flat_map(|(at, items)| items.into_iter().map(move |item| (at, item)))
        .collect();
    let rel_path = |item: &PageItem| item.derived.rel_path.clone();
    all.sort_by(|(at_a, a), (at_b, b)| {
        let (da, db) = (
            a.distance.unwrap_or(f32::MAX),
            b.distance.unwrap_or(f32::MAX),
        );
        da.total_cmp(&db)
            .then_with(|| names[*at_a].cmp(&names[*at_b]))
            .then_with(|| rel_path(a).cmp(&rel_path(b)))
    });
    all.into_iter().map(|(_, item)| item).collect()
}

/// The members' items by rank: the first of each member in member order, then the second of each,
/// and so on. Used when their distances do not compare.
fn interleave_by_rank(per_member: Vec<Vec<PageItem>>) -> Vec<PageItem> {
    let mut queues: Vec<std::collections::VecDeque<PageItem>> =
        per_member.into_iter().map(Into::into).collect();
    let mut out = Vec::new();
    loop {
        let before = out.len();
        for queue in &mut queues {
            out.extend(queue.pop_front());
        }
        if out.len() == before {
            return out;
        }
    }
}

/// A semantic page of `project`'s checkout, restricted to the documents under `prefixes` (E5a-R6):
/// the KNN of the checkout's [`DerivedVectorStore`] for `query`, hydrated from its derived
/// index and filtered as the structured derived page filters ([`match_checkout`] over `filter`,
/// `find`'s `base`, refused as [`filter::check_allowed`] refuses it with `key` accepted, and over
/// `augmented`, against the checkout's sidecars). `""` among
/// `prefixes` takes the whole checkout; a member of an umbrella gives its [`Member::prefixes`].
/// `scope` only words a refusal ([`dimension_refusal`]). The items name no `repo` and are the
/// session's own: [`semantic_page_scoped`] names them for a member.
///
/// [`Member::prefixes`]: super::scope::Member::prefixes
///
/// The loop: `k` starts at `max((limit + offset) · 5 · max_per_doc, 200)`,
/// clamped by the store's `max_knn_k`, and doubles per widening up to [`K_CAP`] (or the store's
/// clamp) until the page holds `limit + offset` hits, the store returns fewer than `k`, `k` is at
/// the clamp, or the filter matches no document of the scope (then the first pass ends it, with the
/// page exhausted). A store that returns no candidate at all ends it at once.
/// KNN order is the ranking. A candidate whose chunk id has no `chunk` row is counted in
/// `unresolved` and never shown; a chunk of a document the filter or the scope leaves out is
/// skipped; of the rest each document keeps its `max_per_doc` closest chunks and the others are
/// counted in `cap_suppressed`. The filter is applied before the cap, so `cap_suppressed` counts
/// chunks of matching documents only.
///
/// The coverage is counted over the whole checkout, which one `reindex` embeds: `chunks` the chunks
/// with text to embed, `embedded` those of them with a marker of this store under the embedding
/// service's model key (a service without a vector cache keys its markers by the empty key, as the
/// derived `reindex` does). When the store holds fewer vectors than it has markers, `lost_vectors`
/// is the difference and `embedded` is lower by it ([`lost_vectors`] has the limit). The coverage read opens the sidecar only when it exists; with the
/// sqlite-vec store the KNN has opened, and so created, it before.
///
/// The store is the factory's for the checkout's canonical root, the root the derived `reindex`
/// writes it under. Every index read, sidecar read and store call runs with no catalog lock held,
/// and no SQLite read transaction is held across `store.knn(...).await`: each pass reads its
/// `chunks_by_ids` together with the index's documents, shapes and coverage in one [`read_fresh`]
/// snapshot, so a widened pass never mixes chunks from a refreshed index with documents from an
/// earlier pass.
///
/// [`DerivedVectorStore`]: crate::librarian::derived_vectors::DerivedVectorStore
#[allow(clippy::too_many_arguments)]
pub(super) async fn semantic_page_under(
    ctx: &ToolContext,
    project: &CurrentProject,
    scope: Scope,
    prefixes: &[String],
    query: &[f32],
    filter: Option<&FilterNode>,
    augmented: Option<bool>,
    max_per_doc: usize,
    limit: usize,
    offset: usize,
) -> Result<DerivedSemanticPage> {
    if let Some(f) = filter {
        filter::check_allowed(f, &["key"])?;
    }
    let factory = ctx
        .derived_vectors
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("internal: no derived vector store is configured"))?;
    let model_key = ctx
        .embedding
        .as_ref()
        .and_then(|svc| svc.model_key())
        .map_or(String::new(), |k| k.as_str().to_owned());
    let root = std::fs::canonicalize(&project.git_root)
        .map_err(|_| anyhow::anyhow!("the checkout root cannot be resolved"))?;
    let store = factory.for_checkout(&root).map_err(|e| {
        anyhow::Error::new(VectorBackendUnavailable {
            cause: format!("{e:#}"),
        })
    })?;
    let store_id = store.store_id();
    let metric = store.metric();

    let target = limit + offset;
    let mut k = (target * 5 * max_per_doc.max(1)).max(200);
    let k_cap = K_CAP.min(store.max_knn_k());
    k = k.min(store.max_knn_k());
    let mut widenings = 0u32;
    let old = old_ids(project);

    loop {
        let candidates = store
            .knn(query, k)
            .await
            .map_err(|e| dimension_refusal(e, scope, &store_id))?;
        let ids: Vec<String> = candidates.iter().map(|(id, _)| id.clone()).collect();
        let (store_id, model_key) = (store_id.clone(), model_key.clone());
        let (snapshot, chunks) = read_fresh(project, move |fresh| {
            let chunks = query::chunks_by_ids(&fresh.conn, &ids)?;
            let snapshot = read_snapshot(&fresh, &store_id, &model_key)?;
            Ok((snapshot, chunks))
        })
        .await?;
        let holders = key_holders(&snapshot.documents);
        let found = match_checkout(
            snapshot.documents,
            &project.git_root,
            &old,
            |rel_path| {
                prefixes
                    .iter()
                    .any(|prefix| rel_path.starts_with(prefix.as_str()))
            },
            filter,
            None,
            Augmented {
                want: augmented,
                shapes: &snapshot.shapes,
            },
        )?;
        let by_path: HashMap<String, (DocumentRow, String)> = found
            .matched
            .into_iter()
            .map(|(document, id)| (document.rel_path.clone(), (document, id)))
            .collect();
        let (marked, marked_live) = (snapshot.marked, snapshot.marked_live);
        let total_chunks = snapshot.chunks;
        let shapes = snapshot.shapes;
        let augmented_total = shapes.len();

        // An empty store says nothing about the corpus, as the old path's empty KNN does not: the
        // coverage beside the page says why it is empty.
        if candidates.is_empty() {
            let lost_vectors = lost_vectors(store.as_ref(), marked, scope).await?;
            return Ok(DerivedSemanticPage {
                items: Vec::new(),
                widenings,
                exhausted: false,
                candidates_capped: false,
                cap_suppressed: 0,
                unresolved: 0,
                embedded: marked_live.saturating_sub(lost_vectors),
                chunks: total_chunks,
                lost_vectors,
                metric,
                mixed_metrics: false,
                augmented_total,
                shapes: HashMap::from([(project.git_root.clone(), shapes)]),
            });
        }

        let mut by_id: HashMap<String, (String, ChunkHit)> = chunks
            .into_iter()
            .map(|(rel_path, hit)| (hit.chunk_id.clone(), (rel_path, hit)))
            .collect();
        let mut per_doc: HashMap<String, usize> = HashMap::new();
        let mut hits: Vec<(String, ChunkHit, f32)> = Vec::new();
        let mut cap_suppressed = 0usize;
        let mut unresolved = 0usize;
        for (chunk_id, distance) in &candidates {
            let Some((rel_path, hit)) = by_id.remove(chunk_id) else {
                unresolved += 1;
                continue;
            };
            if !by_path.contains_key(&rel_path) {
                continue;
            }
            let n = per_doc.entry(rel_path.clone()).or_insert(0);
            if *n >= max_per_doc {
                cap_suppressed += 1;
                continue;
            }
            *n += 1;
            hits.push((rel_path, hit, *distance));
        }

        let enough = hits.len() >= target;
        let store_exhausted = candidates.len() < k;
        let capped = k >= k_cap;
        // The filter was evaluated over every document of this snapshot: when it matched none, no
        // wider KNN can fill the page.
        let none_match = by_path.is_empty();
        if enough || store_exhausted || capped || none_match {
            let lost_vectors = lost_vectors(store.as_ref(), marked, scope).await?;
            let items = hits
                .into_iter()
                .skip(offset)
                .take(limit)
                .map(|(rel_path, hit, distance)| {
                    let (document, id) = by_path[&rel_path].clone();
                    let shape = shapes.get(&rel_path);
                    // The session's own checkout: never foreign (E4c2-R3 (c)).
                    let mut item = page_item(
                        &project.git_root,
                        document,
                        id,
                        None,
                        &holders,
                        false,
                        shape,
                    );
                    item.distance = Some(distance);
                    item.chunk = Some(hit);
                    item
                })
                .collect();
            return Ok(DerivedSemanticPage {
                items,
                widenings,
                exhausted: !enough,
                candidates_capped: !enough && capped && !store_exhausted && !none_match,
                cap_suppressed,
                unresolved,
                embedded: marked_live.saturating_sub(lost_vectors),
                chunks: total_chunks,
                lost_vectors,
                metric,
                mixed_metrics: false,
                augmented_total,
                shapes: HashMap::from([(project.git_root.clone(), shapes)]),
            });
        }
        k = (k * 2).min(k_cap);
        widenings += 1;
    }
}

/// How many vectors `store` lost, at least: its `marked` markers less the vectors it holds. The
/// caller reads the markers BEFORE this count: a sync that runs beside the read stores a vector
/// before its marker, so its embeds never look like a loss. One that drops stale vectors, or
/// recreates the store, between the two reads does, for that one read.
///
/// LIMIT: the two totals are compared, not the ids, which a read does not list. A vector with no
/// marker hides one lost vector, so a store that lost as many as it has unmarked ones (an older
/// store of the same checkout) reads as whole until the next sync, which compares the ids.
async fn lost_vectors(store: &dyn DerivedVectorStore, marked: u64, scope: Scope) -> Result<usize> {
    let held = store
        .count()
        .await
        .map_err(|e| dimension_refusal(e, scope, &store.store_id()))?;
    Ok(usize::try_from(marked.saturating_sub(held)).unwrap_or(usize::MAX))
}

/// The documents of the index, their sidecar shapes, and what the sidecar marks as embedded in the
/// store `store_id` (under `model_key`, and in all).
fn read_snapshot(fresh: &Fresh, store_id: &str, model_key: &str) -> Result<IndexSnapshot> {
    let documents = query::documents(&fresh.conn)?;
    let shapes = query::augmentation_shapes(&fresh.conn)?;
    let live = query::embeddable_chunk_ids(&fresh.conn)?;
    // `read_snapshot` itself never creates the sidecar: one that does not exist holds no marker.
    // It may exist by now all the same: with the sqlite-vec store the KNN before this read opened
    // it through `open_in`, which creates the file, sets WAL and takes an IMMEDIATE transaction. A
    // link at its path exists, and `open_in` refuses it.
    let (markers, marked) = if vectors::vectors_in(&fresh.root).symlink_metadata().is_ok() {
        let conn = vectors::open_in(&fresh.root)?;
        (
            vectors::markers(&conn, store_id, model_key)?,
            vectors::marked_count(&conn, store_id)?,
        )
    } else {
        (HashMap::new(), 0)
    };
    let marked_live = live
        .iter()
        .filter(|id| markers.contains_key(id.as_str()))
        .count();
    Ok(IndexSnapshot {
        documents,
        shapes,
        marked_live,
        marked,
        chunks: live.len(),
    })
}

/// sqlite-vec's own wording when a query vector's width differs from its table's. It comes from
/// the C library, so `a_store_of_another_dimension_is_a_recoverable_refusal_naming_reindex`
/// produces the real error and fails if a library upgrade rewords it.
const SQLITE_VEC_DIM_MISMATCH: &str = "Dimension mismatch for query vector";

/// `e`, a refusal of the store `store_id` to answer a query of another dimension than its vectors
/// (the embedding model changed since the checkout was embedded), as a recoverable refusal that
/// names the scope and the remedy, so it does not abort the caller's sibling calls. An error the
/// store marked `StoreUnreachable` (its server did not answer) becomes
/// [`VectorBackendUnavailable`]; any other error passes unchanged, a local fault of a store
/// included.
///
/// The remedy differs by backend. sqlite-vec: a plain derived `reindex` probes the embedding
/// dimension, forgets the checkout's markers and recreates the store at that dimension, whether or
/// not a vector cache is configured, then re-embeds every chunk under the current model. Qdrant (its "Vector dimension error: expected dim" wording): a derived `reindex`
/// recreates the collection at the current dimension and re-embeds every chunk. The remedy names
/// scope `umbrella` for a refusal at scope `umbrella` or `all`, `project` otherwise.
fn dimension_refusal(e: anyhow::Error, scope: Scope, store_id: &str) -> anyhow::Error {
    let text = format!("{e:#}");
    let (scope, remedy_scope) = match scope {
        Scope::Project => ("project", "project"),
        Scope::Repo => ("repo", "project"),
        Scope::Umbrella => ("umbrella", "umbrella"),
        Scope::All => ("all", "umbrella"),
    };
    let message = format!(
        "this semantic search (scope `{scope}`) cannot be answered: the vectors in this \
         checkout's derived vector store have another dimension than the embedding model now in \
         use produces"
    );
    if text.contains(SQLITE_VEC_DIM_MISMATCH) {
        LibrarianRecoverableError::with_hint(
            message,
            format!(
                "run librarian(action=\"reindex\", scope=\"{remedy_scope}\"): it probes the \
                 embedding dimension, forgets the markers, recreates the store at that dimension and \
                 re-embeds every chunk under the current model. Then retry."
            ),
        )
    } else if is_dimension_error(&e) {
        LibrarianRecoverableError::with_hint(
            message,
            format!(
                "run librarian(action=\"reindex\", scope=\"{remedy_scope}\"): it recreates the \
                 collection `{store_id}` at the current model's dimension and re-embeds every \
                 chunk. Then retry."
            ),
        )
    } else if is_store_unreachable(&e) {
        // The store marked the error: its server did not answer (the Qdrant derived store connects
        // lazily, so a Qdrant that is down fails here and not at `for_checkout`).
        anyhow::Error::new(VectorBackendUnavailable { cause: text })
    } else {
        e
    }
}

#[cfg(test)]
mod tests {
    //! `doc(find, semantic=…)` at scope `project` and `repo` over an opted-in checkout with a derived
    //! vector store: the KNN of the checkout's store, hydrated from its derived index, filtered as
    //! the derived structured page filters, named by `key` and `rel_path`, and with the coverage of
    //! the store beside the page. Every test builds a temp project that is its own opted-in git
    //! repository and stages vectors straight into an [`InMemoryDerivedStore`], so the distances are
    //! the test's own.

    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use serde_json::{json, Value};

    use crate::librarian::current_project::CurrentProject;
    use crate::librarian::derived::fanout::fanout_budget;
    use crate::librarian::derived::fanout::held::{wait_if_held, Held};
    use crate::librarian::derived::reader::open_fresh;
    use crate::librarian::derived::testkit::{committed_checkout, opted_in};
    use crate::librarian::derived::vectors;
    use crate::librarian::derived_vectors::test_support::{
        InMemoryDerivedFactory, InMemoryDerivedStore,
    };
    use crate::librarian::derived_vectors::{
        DerivedVector, DerivedVectorStore, DerivedVectorsFactory, DistanceMetric,
    };
    use crate::librarian::embedding::EmbeddingService;
    use crate::librarian::tools::find_derived::find_derived_tests::{
        base_of, in_umbrella, md, member,
    };
    use crate::librarian::tools::testfixture::plain;
    use crate::librarian::tools::{TestToolContextBuilder, ToolContext};
    use crate::librarian::workspace::{Root, Umbrella};

    /// The dimension of [`AxisEmbedder`].
    const DIM: usize = 768;

    /// The store id of [`InMemoryDerivedStore`], which keys its markers in the sidecar.
    const IN_MEMORY: &str = "in-memory";

    /// The model key of a service without a vector cache: its markers are kept under the empty key.
    const NO_MODEL: &str = "";

    /// Puts a text that mentions "alpha" on axis 0 and every other text on axis 1, so the query
    /// "alpha" is the unit vector of axis 0 and [`near`] places a chunk at a chosen distance.
    struct AxisEmbedder;

    #[async_trait::async_trait]
    impl codescout_embed::Embedder for AxisEmbedder {
        fn dimensions(&self) -> usize {
            DIM
        }
        async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<codescout_embed::Embedding>> {
            Ok(texts
                .iter()
                .map(|t| {
                    let mut v = vec![0.0f32; DIM];
                    v[if t.contains("alpha") { 0 } else { 1 }] = 1.0;
                    v
                })
                .collect())
        }
    }

    /// A vector at L2 distance `d` (0 to 1) from the query "alpha".
    fn near(d: f32) -> Vec<f32> {
        let mut v = vec![0.0f32; DIM];
        v[0] = 1.0 - d;
        v
    }

    /// A vector far from the query "alpha" (distance √2).
    fn far() -> Vec<f32> {
        let mut v = vec![0.0f32; DIM];
        v[1] = 1.0;
        v
    }

    /// A ledger of kind `plan` with a preamble and the entries `W-1` and `W-2`, each its own chunk.
    const LEDGER: &str = "---\nkind: plan\nstatus: active\ntitle: Ledger A\n---\n# Ledger A\n\n\
                          intro\n\n## W-1 — first\n\nalpha one\n\n## W-2 — second\n\nalpha two\n";

    /// One `chunk` row of the derived index, read with SQL straight from `derived.db`: the oracle.
    #[derive(Debug, Clone)]
    struct ChunkRow {
        id: String,
        rel_path: String,
        start_line: i64,
        end_line: i64,
        entry_token: Option<String>,
        content: String,
    }

    fn chunks_of(root: &Path) -> Vec<ChunkRow> {
        let fresh = open_fresh(root).unwrap();
        let mut stmt = fresh
            .conn
            .prepare(
                "SELECT chunk_id, rel_path, start_line, end_line, entry_token, content FROM chunk \
                 ORDER BY rel_path, chunk_ix",
            )
            .unwrap();
        let rows = stmt
            .query_map([], |r| {
                Ok(ChunkRow {
                    id: r.get(0)?,
                    rel_path: r.get(1)?,
                    start_line: r.get(2)?,
                    end_line: r.get(3)?,
                    entry_token: r.get(4)?,
                    content: r.get(5)?,
                })
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        rows
    }

    /// The chunks of `rel`, in document order.
    fn chunks_in(root: &Path, rel: &str) -> Vec<ChunkRow> {
        chunks_of(root)
            .into_iter()
            .filter(|c| c.rel_path == rel)
            .collect()
    }

    /// How many chunks of the index have text to embed: what `reindex` embeds.
    fn embeddable(root: &Path) -> usize {
        chunks_of(root)
            .iter()
            .filter(|c| !c.content.trim().is_empty())
            .count()
    }

    /// A context that reads `project`'s derived index, with the axis embedder and, when given, the
    /// derived store. Without one, a semantic call is refused for the missing backend.
    fn derived_ctx(
        project: CurrentProject,
        store: Option<Arc<InMemoryDerivedStore>>,
    ) -> ToolContext {
        derived_ctx_with(project, store.map(|s| s as Arc<dyn DerivedVectorStore>))
    }

    /// [`derived_ctx`] with any derived store.
    fn derived_ctx_with(
        project: CurrentProject,
        store: Option<Arc<dyn DerivedVectorStore>>,
    ) -> ToolContext {
        let mut b = TestToolContextBuilder::new()
            .with_root(Root {
                name: "r".into(),
                path: project.git_root.clone(),
            })
            .with_current_project(Arc::new(project))
            .with_embedding(Arc::new(EmbeddingService::new(Arc::new(AxisEmbedder))));
        if let Some(store) = store {
            b = b.with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(store)));
        }
        b.build()
    }

    struct Fx {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        store: Arc<InMemoryDerivedStore>,
        ctx: ToolContext,
    }

    fn fx(files: &[(&str, &str)]) -> Fx {
        let (tmp, root) = opted_in(files);
        let store = Arc::new(InMemoryDerivedStore::new());
        let ctx = derived_ctx(plain(&root), Some(store.clone()));
        Fx {
            _tmp: tmp,
            root,
            store,
            ctx,
        }
    }

    impl Fx {
        /// Put `vectors` (chunk, vector) into the store and, when `marked`, record their markers in
        /// the sidecar under this store and the service's model key, as a derived `reindex` does.
        async fn stage(&self, vectors: &[(&ChunkRow, Vec<f32>)], marked: bool) {
            let items: Vec<DerivedVector<'_>> = vectors
                .iter()
                .map(|(c, v)| DerivedVector {
                    chunk_id: &c.id,
                    rel_path: &c.rel_path,
                    vector: v,
                })
                .collect();
            self.store.upsert(&items).await.unwrap();
            if marked {
                let rows: Vec<(String, String)> = vectors
                    .iter()
                    .map(|(c, _)| (c.id.clone(), "hash".to_string()))
                    .collect();
                let mut conn = vectors::open_in(&self.root).unwrap();
                vectors::record(&mut conn, IN_MEMORY, NO_MODEL, &rows).unwrap();
            }
        }
    }

    /// `doc(find, semantic="alpha")` with `extra` merged into the arguments.
    async fn semantic(ctx: &ToolContext, extra: Value) -> Value {
        let mut args = json!({"semantic": "alpha"});
        for (k, v) in extra.as_object().unwrap() {
            args[k] = v.clone();
        }
        super::super::find::call(ctx, args.clone())
            .await
            .unwrap_or_else(|e| panic!("find {args}: {e:#}"))
    }

    fn items(v: &Value) -> &Vec<Value> {
        v["items"]
            .as_array()
            .unwrap_or_else(|| panic!("no items: {v}"))
    }

    fn rel_paths(v: &Value) -> Vec<String> {
        items(v)
            .iter()
            .map(|i| {
                i["rel_path"]
                    .as_str()
                    .unwrap_or_else(|| panic!("an item without rel_path: {i}"))
                    .to_string()
            })
            .collect()
    }

    fn distance(i: &Value) -> f64 {
        i["distance"]
            .as_f64()
            .unwrap_or_else(|| panic!("an item without distance: {i}"))
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    /// The nearest document leads the page, with the chunk that matched: its entry, its lines, its
    /// text, its distance at 3 dp, and a `retrieve` call that names the document by its key.
    // mutation: rank by the derived page's recency order instead of KNN order; drop the matched
    // chunk (`chunk: None`); render `retrieve` from `id` alone (an empty `id=""` on a keyed item).
    #[tokio::test]
    async fn the_nearest_document_comes_first_with_its_matched_chunk() {
        let b = md("spec", "active", "B", "");
        let fx = fx(&[("docs/a.md", LEDGER), ("docs/b.md", &b)]);
        let a = chunks_in(&fx.root, "docs/a.md");
        let bc = chunks_in(&fx.root, "docs/b.md");
        assert!(
            a.len() >= 3,
            "precondition: preamble and two entries: {a:?}"
        );
        let w2 = a
            .iter()
            .find(|c| c.entry_token.as_deref() == Some("W-2"))
            .expect("precondition: a chunk of entry W-2")
            .clone();
        let mut staged: Vec<(&ChunkRow, Vec<f32>)> = a
            .iter()
            .map(|c| (c, if c.id == w2.id { near(0.1) } else { far() }))
            .collect();
        staged.push((&bc[0], near(0.3)));
        fx.stage(&staged, true).await;

        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        let first = &items(&v)[0];
        assert_eq!(first["rel_path"], "docs/a.md", "{v}");
        assert!(close(distance(first), 0.1), "{v}");
        let m = &first["matched"];
        assert_eq!(m["entry_token"], "W-2", "the entry that matched: {v}");
        assert_eq!(
            (m["start_line"].as_i64(), m["end_line"].as_i64()),
            (Some(w2.start_line), Some(w2.end_line)),
            "the matched chunk's lines: {v}"
        );
        assert_eq!(m["snippet"], json!(w2.content), "the chunk's own text: {v}");
        let key = first["key"]
            .as_str()
            .unwrap_or_else(|| panic!("a keyed document: {first}"));
        assert_eq!(
            m["retrieve"],
            json!(format!(
                "doc(action=\"get\", id=\"{key}\", heading=\"W-2\")"
            )),
            "{v}"
        );
        let second = &items(&v)[1];
        assert_eq!(second["rel_path"], "docs/b.md", "{v}");
        assert!(close(distance(second), 0.3), "{v}");
        let total = embeddable(&fx.root);
        assert_eq!(
            v["semantic_coverage"],
            json!({"embedded": total, "chunks": total}),
            "{v}"
        );
        assert!(
            v["hints"].get("semantic_coverage_hint").is_none(),
            "a fully embedded checkout says nothing: {v}"
        );
    }

    /// At most two chunks of one document reach the page (the cap of the old semantic path), each
    /// with its own distance; the third is counted in `cap_suppressed`, and the next document fills
    /// its place.
    // mutation: cap at 1; no cap; count the suppressed chunk nowhere.
    #[tokio::test]
    async fn two_chunks_of_one_document_count_once_per_cap() {
        let b = md("spec", "active", "B", "");
        let fx = fx(&[("docs/a.md", LEDGER), ("docs/b.md", &b)]);
        let a = chunks_in(&fx.root, "docs/a.md");
        let bc = chunks_in(&fx.root, "docs/b.md");
        assert_eq!(a.len(), 3, "precondition: three chunks in docs/a.md: {a:?}");
        assert_eq!(bc.len(), 1, "precondition: one chunk in docs/b.md: {bc:?}");
        let staged = vec![
            (&a[0], near(0.1)),
            (&a[1], near(0.15)),
            (&a[2], near(0.2)),
            (&bc[0], near(0.5)),
        ];
        fx.stage(&staged, true).await;

        let v = semantic(&fx.ctx, json!({"scope": "project", "limit": 10})).await;
        assert_eq!(
            rel_paths(&v),
            ["docs/a.md", "docs/a.md", "docs/b.md"],
            "{v}"
        );
        let d: Vec<f64> = items(&v).iter().map(distance).collect();
        assert!(
            close(d[0], 0.1) && close(d[1], 0.15) && close(d[2], 0.5),
            "{d:?}: {v}"
        );
        assert_eq!(v["hints"]["cap_suppressed"], 1, "{v}");
    }
    /// A derived page that came back short because the KNN reached its budget does not claim to be
    /// every match: `find` passes the derived page's `candidates_capped` to `exhausted_hint` as it
    /// does the old page's (bug 2026-11-22-doc-find-with-semantic-tells-the-caller-that-a-short-page-is).
    // mutation: pass `false` for the derived page's `capped` in `find::call`.
    #[tokio::test]
    async fn a_derived_page_short_at_the_knn_budget_does_not_claim_to_be_complete() {
        let a = md("plan", "active", "A", "");
        let b = md("spec", "active", "B", "");
        let (tmp, root) = opted_in(&[("docs/a.md", &a), ("docs/b.md", &b)]);
        // The KNN can ask for one candidate only: the page is short because of the budget.
        let store = Arc::new(InMemoryDerivedStore::new().with_max_knn_k(1));
        let ctx = derived_ctx(plain(&root), Some(store.clone()));
        let fx = Fx {
            _tmp: tmp,
            root,
            store,
            ctx,
        };
        let ac = chunks_in(&fx.root, "docs/a.md");
        let bc = chunks_in(&fx.root, "docs/b.md");
        fx.stage(&[(&ac[0], near(0.1)), (&bc[0], near(0.2))], true)
            .await;

        let v = semantic(&fx.ctx, json!({"scope": "project", "limit": 10})).await;
        assert_eq!(rel_paths(&v), ["docs/a.md"], "{v}");
        assert_eq!(v["hints"]["semantic_candidates_capped"], json!(true), "{v}");
        let text = v["hints"]["semantic_exhausted_hint"]
            .as_str()
            .unwrap_or_else(|| panic!("no semantic_exhausted_hint: {v}"));
        assert!(text.contains("farther matches may exist"), "{text}");
        assert!(!text.contains("every matching"), "{text}");
    }

    /// A filter on `kind` that excludes the nearest chunks widens the KNN until the page is full,
    /// and says it widened.
    // mutation: no widening (one KNN pass); `k` not doubled; the filter not applied.
    #[tokio::test]
    async fn a_filter_on_kind_widens_until_the_page_is_full() {
        let mut spec = String::from("---\nkind: spec\nstatus: active\ntitle: S\n---\n# S\n\n");
        for n in 1..=250 {
            spec.push_str(&format!("## S-{n} — section {n}\n\nalpha {n}\n\n"));
        }
        let p = md("plan", "active", "P", "");
        let fx = fx(&[("docs/s.md", &spec), ("docs/p.md", &p)]);
        let s = chunks_in(&fx.root, "docs/s.md");
        let pc = chunks_in(&fx.root, "docs/p.md");
        assert!(
            s.len() > 200,
            "precondition: more spec chunks than the first KNN asks for: {}",
            s.len()
        );
        let mut staged: Vec<(&ChunkRow, Vec<f32>)> = s
            .iter()
            .enumerate()
            .map(|(i, c)| (c, near(0.1 + i as f32 * 0.001)))
            .collect();
        staged.push((&pc[0], near(0.6)));
        fx.stage(&staged, true).await;

        let v = semantic(
            &fx.ctx,
            json!({"scope": "project", "kind": "plan", "limit": 1}),
        )
        .await;
        assert_eq!(rel_paths(&v), ["docs/p.md"], "{v}");
        assert!(close(distance(&items(&v)[0]), 0.6), "{v}");
        assert_eq!(v["hints"]["semantic_starved"], 1, "{v}");
        assert!(v["hints"].get("semantic_exhausted").is_none(), "{v}");
        assert_eq!(fx.store.knn_ks(), [200, 400], "one widening, k doubled");
    }

    /// A vector whose chunk is no longer in the index (its document was edited) never surfaces; it
    /// is counted in `unresolved`, and the coverage counts the live chunks only.
    // mutation: skip a stale vector without counting it; count markers that are not live chunks;
    // render the hint `No reindex clears this` on the derived path.
    #[tokio::test]
    async fn a_vector_whose_chunk_is_gone_is_counted_unresolved_and_not_shown() {
        let a = md("plan", "active", "A", "");
        let b = md("spec", "active", "B", "");
        let fx = fx(&[("docs/a.md", &a), ("docs/b.md", &b)]);
        let ac = chunks_in(&fx.root, "docs/a.md");
        let old_b = chunks_in(&fx.root, "docs/b.md");
        assert_eq!(
            (ac.len(), old_b.len()),
            (1, 1),
            "precondition: one chunk each"
        );
        fx.stage(&[(&ac[0], near(0.3)), (&old_b[0], near(0.05))], true)
            .await;
        // The edit gives docs/b.md a new chunk; its old chunk id is gone from the index.
        std::fs::write(
            fx.root.join("docs/b.md"),
            b.replace("body", "rewritten body"),
        )
        .unwrap();
        let new_b = chunks_in(&fx.root, "docs/b.md");
        assert_ne!(
            new_b[0].id, old_b[0].id,
            "precondition: the chunk id changed"
        );

        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert_eq!(rel_paths(&v), ["docs/a.md"], "{v}");
        assert_eq!(v["hints"]["unresolved"], 1, "{v}");
        let hint = v["hints"]["unresolved_hint"].as_str().unwrap_or_default();
        assert!(
            hint.contains("reindex") && !hint.contains("No reindex clears this"),
            "a derived reindex removes the vectors of gone chunks, and the hint says so: {hint}"
        );
        let total = embeddable(&fx.root);
        assert_eq!(
            v["semantic_coverage"],
            json!({"embedded": total - 1, "chunks": total}),
            "the edited document's new chunk has no vector: {v}"
        );
    }

    /// A checkout with a derived index and no vectors answers from the derived path: an empty page,
    /// the coverage of its store, and a hint that names `reindex` and both counts. It never falls
    /// back to the old semantic path, which this context would refuse for its missing backend.
    // mutation: fall back to the old path when the store is empty; omit the coverage on an empty
    // page; fire the hint with the wrong counts.
    #[tokio::test]
    async fn a_checkout_with_no_vectors_returns_an_empty_page_with_coverage_and_the_reindex_hint() {
        let b = md("spec", "active", "B", "");
        let fx = fx(&[("docs/a.md", LEDGER), ("docs/b.md", &b)]);
        let total = embeddable(&fx.root);
        assert!(total >= 4, "precondition: several chunks: {total}");

        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert_eq!(v["count"], 0, "{v}");
        assert!(items(&v).is_empty(), "{v}");
        assert_eq!(
            v["semantic_coverage"],
            json!({"embedded": 0, "chunks": total}),
            "{v}"
        );
        let hint = v["hints"]["semantic_coverage_hint"]
            .as_str()
            .unwrap_or_else(|| panic!("no coverage hint: {v}"));
        assert!(hint.contains("reindex"), "{hint}");
        assert!(
            hint.contains(&format!("0 of the {total} chunks")),
            "both counts: {hint}"
        );
        // After a model change of the same dimension the store still ranks the earlier model's
        // vectors: the hint must not say the chunks cannot appear.
        assert!(
            !hint.contains("cannot appear") && hint.contains("earlier embedding model"),
            "says what is true of a chunk without a current vector: {hint}"
        );
        assert!(
            v["hints"].get("semantic_exhausted").is_none(),
            "an empty store is not an exhausted corpus: {v}"
        );
        assert!(
            !fx.store.knn_ks().is_empty(),
            "the checkout's store was asked"
        );
    }

    /// Items name a document by `key` and `rel_path`, never `abs_path` or a 16-hex `id` (K3), at
    /// scope `project` and at scope `repo`; `retrieve` uses the key, and a keyless item has none.
    // mutation: keep `abs_path` on derived semantic items; give a keyless item a `retrieve`; route
    // scope `repo` to the old path.
    #[tokio::test]
    async fn items_name_key_and_rel_path_and_no_abs_path() {
        let bad = "# Bad\n\n## W-9 — nine\n\nalpha nine\n";
        let fx = fx(&[("docs/plan.md", LEDGER), ("docs/Bad_Name.md", bad)]);
        let all = chunks_of(&fx.root);
        let staged: Vec<(&ChunkRow, Vec<f32>)> = all.iter().map(|c| (c, near(0.2))).collect();
        fx.stage(&staged, true).await;

        for scope in ["project", "repo"] {
            let v = semantic(&fx.ctx, json!({"scope": scope, "limit": 10})).await;
            let listed = rel_paths(&v);
            assert!(
                listed.contains(&"docs/plan.md".to_owned())
                    && listed.contains(&"docs/Bad_Name.md".to_owned()),
                "{scope}: {v}"
            );
            for i in items(&v) {
                let rel = i["rel_path"].as_str().unwrap();
                assert!(i.get("abs_path").is_none(), "{scope}: no abs_path: {i}");
                assert!(i.as_object().unwrap().contains_key("key"), "{scope}: {i}");
                let token = i["matched"]["entry_token"].as_str();
                if rel == "docs/Bad_Name.md" {
                    assert!(i.get("id").is_none(), "{scope}: no 16-hex id (K3): {i}");
                    assert_eq!(i["key"], Value::Null, "{scope}: {i}");
                    assert!(
                        i["matched"].get("retrieve").is_none(),
                        "{scope}: no input names a keyless document: {i}"
                    );
                } else {
                    assert_eq!(rel, "docs/plan.md");
                    assert!(i.get("id").is_none(), "{scope}: a unique key drops id: {i}");
                    assert_eq!(i["key"], "plan", "{scope}: {i}");
                    if let Some(tok) = token {
                        assert_eq!(
                            i["matched"]["retrieve"],
                            json!(format!(
                                "doc(action=\"get\", id=\"plan\", heading=\"{tok}\")"
                            )),
                            "{scope}: {i}"
                        );
                    }
                }
            }
        }
    }

    /// At scope `project` a project that is a subdirectory of its git root keeps the documents under
    /// that subdirectory only, though a document outside it holds the nearest chunk; at scope `repo`
    /// every document of the checkout is in scope, nearest first.
    // mutation: `Scope::Project => None` (no subdirectory prefix at scope `project`).
    #[tokio::test]
    async fn scope_project_keeps_the_projects_subdirectory_and_scope_repo_the_whole_checkout() {
        let a = md("plan", "active", "A", "");
        let n = md("spec", "active", "N", "");
        let (tmp, root) = opted_in(&[("docs/a.md", &a), ("notes/n.md", &n)]);
        let store = Arc::new(InMemoryDerivedStore::new());
        let project = CurrentProject {
            abs_path: root.join("docs"),
            git_root: root.clone(),
            main_root: None,
            umbrella: None,
        };
        let ctx = derived_ctx(project, Some(store.clone()));
        let fx = Fx {
            _tmp: tmp,
            root,
            store,
            ctx,
        };
        let ac = chunks_in(&fx.root, "docs/a.md");
        let nc = chunks_in(&fx.root, "notes/n.md");
        fx.stage(&[(&ac[0], near(0.4)), (&nc[0], near(0.1))], true)
            .await;

        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert_eq!(rel_paths(&v), ["docs/a.md"], "{v}");
        let v = semantic(&fx.ctx, json!({"scope": "repo"})).await;
        assert_eq!(rel_paths(&v), ["notes/n.md", "docs/a.md"], "{v}");
    }

    /// A store whose vectors have another dimension than the query (the embedding model changed) is
    /// a recoverable refusal that names the scope and the reindex that re-embeds under the current
    /// model, not a raw store error that would abort sibling calls. sqlite-vec's own refusal is the
    /// one produced here.
    // mutation: pass the store's error through unmapped.
    #[tokio::test]
    async fn a_store_of_another_dimension_is_a_recoverable_refusal_naming_reindex() {
        let a = md("plan", "active", "A", "");
        let (_tmp, root) = opted_in(&[("docs/a.md", &a)]);
        let sqlite = Arc::new(crate::librarian::derived_vectors::SqliteVecDerivedStore::new(&root));
        let c = chunks_of(&root);
        sqlite
            .upsert(&[DerivedVector {
                chunk_id: &c[0].id,
                rel_path: &c[0].rel_path,
                vector: &[1.0, 0.0, 0.0, 0.0],
            }])
            .await
            .unwrap();
        let ctx = derived_ctx_with(plain(&root), Some(sqlite));

        let err = super::super::find::call(&ctx, json!({"semantic": "alpha", "scope": "project"}))
            .await
            .expect_err("a query of another dimension cannot be answered");
        let refusal = err
            .downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("not a recoverable refusal: {err:#}"));
        let text = format!(
            "{} {}",
            refusal.message,
            refusal.hint.clone().unwrap_or_default()
        );
        assert!(text.contains("scope `project`"), "names the scope: {text}");
        // A plain reindex recreates the store; `reembed=true` is not part of the remedy.
        assert!(
            text.contains("run librarian(action=\"reindex\", scope=\"project\"):")
                && text.contains("recreates the store at that dimension")
                && !text.contains("reembed=true"),
            "names the plain reindex as the whole remedy: {text}"
        );
    }

    /// A sqlite-vec sidecar that is not a database is a local fault, not a backend that cannot be
    /// reached: a semantic find answers that error as it is, not the backend refusal whose remedy
    /// names the backend already in use.
    // mutation: map every store error that is not a dimension error to the unreachable backend.
    #[tokio::test]
    async fn a_sidecar_that_is_not_a_database_is_its_own_error_and_not_the_backend_refusal() {
        let a = md("plan", "active", "A", "");
        let (_tmp, root) = opted_in(&[("docs/a.md", &a)]);
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(
            crate::librarian::derived::vectors::vectors_in(&root),
            b"this is not a sqlite database, whatever else it may be, so it must be refused",
        )
        .unwrap();
        let sqlite = Arc::new(crate::librarian::derived_vectors::SqliteVecDerivedStore::new(&root));
        let ctx = derived_ctx_with(plain(&root), Some(sqlite));

        let err = super::super::find::call(&ctx, json!({"semantic": "alpha", "scope": "project"}))
            .await
            .expect_err("the sidecar cannot be opened");

        let text = format!("{err:#}");
        assert!(text.contains("not a database"), "{text}");
        assert!(
            !text.contains("backend unavailable") && !text.contains("cannot be reached"),
            "{text}"
        );
    }

    /// A store error that is not a dimension error and not marked as an unreachable server passes
    /// unchanged; one marked by the store (`StoreUnreachable`) becomes
    /// [`VectorBackendUnavailable`] with the error text as its cause, so a call that can answer
    /// without vectors degrades on it.
    // mutation: pass a marked error through unchanged; map every store error to the unreachable
    // backend; map every store error to the dimension refusal.
    #[test]
    fn a_dimension_error_is_a_refusal_naming_the_collection_and_an_unreachable_store_is_marked() {
        use crate::librarian::derived_vectors::StoreUnreachable;
        use crate::librarian::tools::LibrarianRecoverableError;
        let e =
            anyhow::anyhow!("search_points: Vector dimension error: expected dim: 768, got 384");
        let e = super::dimension_refusal(e, super::Scope::Repo, "derived_chunks_x_1");
        let r = e
            .downcast_ref::<LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("not a recoverable refusal: {e:#}"));
        assert!(r.message.contains("scope `repo`"), "{}", r.message);
        let hint = r.hint.clone().unwrap_or_default();
        assert!(
            hint.contains("derived_chunks_x_1") && hint.contains("reindex"),
            "{hint}"
        );
        let other = super::dimension_refusal(
            anyhow::anyhow!("the vectors sidecar is not a database"),
            super::Scope::Project,
            "s",
        );
        assert_eq!(
            format!("{other:#}"),
            "the vectors sidecar is not a database"
        );
        assert!(
            other
                .downcast_ref::<super::VectorBackendUnavailable>()
                .is_none()
                && other.downcast_ref::<LibrarianRecoverableError>().is_none(),
            "{other:#}"
        );
        let down = super::dimension_refusal(
            anyhow::anyhow!("transport error").context(StoreUnreachable),
            super::Scope::Project,
            "s",
        );
        let unavailable = down
            .downcast_ref::<super::VectorBackendUnavailable>()
            .unwrap_or_else(|| panic!("not the unreachable backend: {down:#}"));
        assert!(
            unavailable.cause.contains("transport error"),
            "{}",
            unavailable.cause
        );
    }

    /// A store of the test's making: an [`InMemoryDerivedStore`] that reports `metric`, may sleep
    /// before it answers and may refuse every query.
    struct Double {
        inner: InMemoryDerivedStore,
        metric: DistanceMetric,
        /// The query yields for this long on tokio's clock.
        delay: Option<std::time::Duration>,
        /// The query occupies a blocking-pool thread, as the production sqlite store's does, until
        /// the test releases this root if a [`Held`] holds it. The polling task is not blocked.
        blocks_on: Option<PathBuf>,
        /// The query waits here for the queries of the other members before it does anything.
        meets: Option<Arc<tokio::sync::Barrier>>,
        fail: Option<&'static str>,
    }

    impl Double {
        fn with(
            metric: DistanceMetric,
            delay: Option<std::time::Duration>,
            fail: Option<&'static str>,
        ) -> Arc<Self> {
            Arc::new(Self {
                inner: InMemoryDerivedStore::new(),
                metric,
                delay,
                blocks_on: None,
                meets: None,
                fail,
            })
        }
        /// The store of the member at `root`, whose query occupies a blocking-pool thread.
        fn blocking(root: &Path, meets: Option<&Arc<tokio::sync::Barrier>>) -> Arc<Self> {
            Arc::new(Self {
                inner: InMemoryDerivedStore::new(),
                metric: DistanceMetric::L2,
                delay: None,
                blocks_on: Some(root.to_path_buf()),
                meets: meets.cloned(),
                fail: None,
            })
        }
        fn l2() -> Arc<Self> {
            Self::with(DistanceMetric::L2, None, None)
        }
        fn cosine() -> Arc<Self> {
            Self::with(DistanceMetric::Cosine, None, None)
        }
        fn slow(delay: std::time::Duration) -> Arc<Self> {
            Self::with(DistanceMetric::L2, Some(delay), None)
        }
        fn failing(message: &'static str) -> Arc<Self> {
            Self::with(DistanceMetric::L2, None, Some(message))
        }
    }

    #[async_trait::async_trait]
    impl DerivedVectorStore for Double {
        fn store_id(&self) -> String {
            self.inner.store_id()
        }
        fn max_knn_k(&self) -> usize {
            self.inner.max_knn_k()
        }
        async fn upsert(&self, items: &[DerivedVector<'_>]) -> anyhow::Result<()> {
            self.inner.upsert(items).await
        }
        async fn remove(&self, chunk_ids: &[String]) -> anyhow::Result<()> {
            self.inner.remove(chunk_ids).await
        }
        async fn knn(&self, query: &[f32], k: usize) -> anyhow::Result<Vec<(String, f32)>> {
            if let Some(meets) = &self.meets {
                // Bounded on tokio's clock, which a test that uses this pauses: it then ends at
                // once when the other queries never come, also where the call has no deadline.
                tokio::time::timeout(std::time::Duration::from_secs(3600), meets.wait())
                    .await
                    .expect("the queries of the other members never came");
            }
            if let Some(delay) = self.delay {
                tokio::time::sleep(delay).await;
            }
            if let Some(root) = self.blocks_on.clone() {
                tokio::task::spawn_blocking(move || wait_if_held(&root))
                    .await
                    .unwrap();
            }
            if let Some(message) = self.fail {
                anyhow::bail!("{message}");
            }
            self.inner.knn(query, k).await
        }
        async fn stored_ids(&self) -> anyhow::Result<Vec<String>> {
            self.inner.stored_ids().await
        }
        async fn dimension(&self) -> anyhow::Result<Option<usize>> {
            self.inner.dimension().await
        }
        async fn recreate(&self, dim: usize) -> anyhow::Result<()> {
            self.inner.recreate(dim).await
        }
        fn metric(&self) -> DistanceMetric {
            self.metric
        }
    }

    /// A factory that gives each member checkout its own store.
    struct PerRoot(Vec<(PathBuf, Arc<dyn DerivedVectorStore>)>);

    impl DerivedVectorsFactory for PerRoot {
        fn for_checkout(&self, root: &Path) -> anyhow::Result<Arc<dyn DerivedVectorStore>> {
            self.0
                .iter()
                .find(|(r, _)| r == root)
                .map(|(_, store)| Arc::clone(store))
                .ok_or_else(|| anyhow::anyhow!("the test holds no store for a checkout"))
        }
    }

    /// Opted-in members `dirs` (each named by its directory) of one umbrella, each with the
    /// documents `docs/<dir>1.md` to `docs/<dir><docs>.md`.
    fn umbrella(dirs: &[&str], docs: usize) -> (tempfile::TempDir, Vec<PathBuf>) {
        let tmp = tempfile::tempdir().unwrap();
        let base = base_of(&tmp);
        let roots = dirs
            .iter()
            .map(|dir| {
                let files: Vec<(String, String)> = (1..=docs)
                    .map(|n| (format!("docs/{dir}{n}.md"), md("plan", "active", "A", "")))
                    .collect();
                let files: Vec<(&str, &str)> = files
                    .iter()
                    .map(|(p, t)| (p.as_str(), t.as_str()))
                    .collect();
                member(&base, dir, dir, &files)
            })
            .collect();
        (tmp, roots)
    }

    /// Put the chunks of `rel` into `store` at distance `d` from the query, and mark them embedded.
    async fn stage_at(store: &Arc<Double>, root: &Path, rel: &str, d: f32) {
        let v = near(d);
        let chunks = chunks_in(root, rel);
        let items: Vec<DerivedVector<'_>> = chunks
            .iter()
            .map(|c| DerivedVector {
                chunk_id: &c.id,
                rel_path: &c.rel_path,
                vector: &v,
            })
            .collect();
        store.upsert(&items).await.unwrap();
        let rows: Vec<(String, String)> = chunks
            .iter()
            .map(|c| (c.id.clone(), "hash".to_string()))
            .collect();
        let mut conn = vectors::open_in(root).unwrap();
        vectors::record(&mut conn, IN_MEMORY, NO_MODEL, &rows).unwrap();
    }

    /// A context of the umbrella `u` over `roots`, the session in the first. `stores`, when given,
    /// are the members' derived stores in member order.
    fn umbrella_ctx_over(
        roots: &[PathBuf],
        stores: Option<Vec<Arc<dyn DerivedVectorStore>>>,
        tool_timeout_secs: Option<u64>,
    ) -> ToolContext {
        let mut b = TestToolContextBuilder::new()
            .with_umbrellas(vec![Umbrella {
                name: "u".into(),
                members: roots.to_vec(),
            }])
            .with_current_project(Arc::new(in_umbrella(&roots[0])))
            .with_embedding(Arc::new(EmbeddingService::new(Arc::new(AxisEmbedder))));
        for (n, root) in roots.iter().enumerate() {
            b = b.with_root(Root {
                name: format!("m{n}"),
                path: root.clone(),
            });
        }
        if let Some(stores) = stores {
            let pairs = roots.iter().cloned().zip(stores).collect();
            b = b.with_derived_vectors(Arc::new(PerRoot(pairs)));
        }
        if let Some(secs) = tool_timeout_secs {
            b = b.with_tool_timeout_secs(secs);
        }
        b.build()
    }

    fn as_stores(doubles: &[&Arc<Double>]) -> Vec<Arc<dyn DerivedVectorStore>> {
        doubles
            .iter()
            .map(|d| Arc::clone(d) as Arc<dyn DerivedVectorStore>)
            .collect()
    }

    fn repos(v: &Value) -> Vec<String> {
        items(v)
            .iter()
            .map(|i| i["repo"].as_str().unwrap_or("-").to_string())
            .collect()
    }

    /// E5c R1: at scope `umbrella` (and `all`, its alias) a semantic `find` reads every member's
    /// store: the items of both members, ordered by distance, each naming its member by `repo`,
    /// with the coverage summed and listed per member.
    // mutation: route every scope to the old path; read the session's own store only; order by
    // member instead of distance; sum the coverage over one member only.
    #[tokio::test]
    async fn umbrella_scope_semantic_reads_every_members_store() {
        let (_tmp, roots) = umbrella(&["alpha", "beta"], 1);
        let (a, b) = (Double::l2(), Double::l2());
        stage_at(&a, &roots[0], "docs/alpha1.md", 0.2).await;
        stage_at(&b, &roots[1], "docs/beta1.md", 0.1).await;
        let ctx = umbrella_ctx_over(&roots, Some(as_stores(&[&a, &b])), None);
        let (ea, eb) = (embeddable(&roots[0]), embeddable(&roots[1]));

        for scope in ["umbrella", "all"] {
            let v = semantic(&ctx, json!({"scope": scope})).await;
            assert_eq!(
                rel_paths(&v),
                ["docs/beta1.md", "docs/alpha1.md"],
                "{scope}: {v}"
            );
            assert_eq!(repos(&v), ["beta", "alpha"], "{scope}: {v}");
            let d: Vec<f64> = items(&v).iter().map(distance).collect();
            assert!(close(d[0], 0.1) && close(d[1], 0.2), "{scope}: {d:?}");
            assert_eq!(
                v["semantic_coverage"],
                json!({"embedded": ea + eb, "chunks": ea + eb}),
                "{scope}: {v}"
            );
            assert_eq!(
                v["semantic_coverage_members"],
                json!([
                    {"checkout": "alpha", "embedded": ea, "chunks": ea},
                    {"checkout": "beta", "embedded": eb, "chunks": eb},
                ]),
                "{scope}: {v}"
            );
            assert!(v.get("partial").is_none(), "{scope}: {v}");
            assert!(
                items(&v).iter().all(|i| i.get("abs_path").is_none()),
                "{scope}: items name documents by key and rel_path"
            );
        }
    }

    /// A semantic umbrella find gives a `retrieve` hint only for a hit a call in the session's
    /// checkout reaches by its key: a hit in member `beta` keyed `plan`, while the session's own
    /// repository `alpha` also holds `plan`, gets none (`doc(get, id="plan")` would read alpha's);
    /// alpha's own `plan` gets one.
    // mutation: give the hint by the bare key whatever `foreign`.
    #[tokio::test]
    async fn an_umbrella_hit_of_another_repository_gets_no_retrieve_hint() {
        let tmp = tempfile::tempdir().unwrap();
        let base = base_of(&tmp);
        let text = |word: &str| {
            md(
                "plan",
                "active",
                "A",
                &format!("## W-1 — one\n\n{word} one\n"),
            )
        };
        let (ta, tb) = (text("alpha"), text("beta"));
        let roots = vec![
            member(&base, "alpha", "alpha", &[("docs/plan.md", ta.as_str())]),
            member(&base, "beta", "beta", &[("docs/plan.md", tb.as_str())]),
        ];
        let (a, b) = (Double::l2(), Double::l2());
        stage_at(&a, &roots[0], "docs/plan.md", 0.2).await;
        stage_at(&b, &roots[1], "docs/plan.md", 0.1).await;
        let ctx = umbrella_ctx_over(&roots, Some(as_stores(&[&a, &b])), None);

        let v = semantic(&ctx, json!({"scope": "umbrella"})).await;
        let by_repo = |repo: &str| {
            items(&v)
                .iter()
                .find(|i| i["repo"] == repo && i["matched"]["entry_token"] == "W-1")
                .unwrap_or_else(|| panic!("an entry hit of {repo}: {v}"))
                .clone()
        };
        let beta = by_repo("beta");
        assert_eq!(beta["key"], "plan", "{beta}");
        assert!(
            beta["matched"].get("retrieve").is_none(),
            "another repository's `plan` is not the session's: {beta}"
        );
        let alpha = by_repo("alpha");
        assert_eq!(
            alpha["matched"]["retrieve"],
            json!("doc(action=\"get\", id=\"plan\", heading=\"W-1\")"),
            "{alpha}"
        );
    }

    /// E7e-1 R5: a member that has not opted in is skipped by a semantic umbrella call, named in
    /// `hints.not_opted_in`; the opted-in members' stores answer, the skipped member's is not asked,
    /// and the page is not `partial`.
    // mutation: ask the skipped member's store; drop `not_opted_in`; mark the page `partial`.
    #[tokio::test]
    async fn an_umbrella_semantic_find_skips_a_member_that_has_not_opted_in_and_names_it() {
        use crate::librarian::tools::find_derived::find_derived_tests::member_not_opted_in;
        let tmp = tempfile::tempdir().unwrap();
        let base = base_of(&tmp);
        let a = md("plan", "active", "A", "");
        let alpha = member(&base, "alpha", "alpha", &[("docs/a.md", &a)]);
        let beta = member_not_opted_in(&base, "beta", "beta");
        let roots = vec![alpha.clone(), beta];
        let (sa, sb) = (Double::l2(), Double::l2());
        stage_at(&sa, &alpha, "docs/a.md", 0.1).await;

        let ctx = umbrella_ctx_over(&roots, Some(as_stores(&[&sa, &sb])), None);
        let v = semantic(&ctx, json!({"scope": "umbrella"})).await;
        assert_eq!(rel_paths(&v), ["docs/a.md"], "{v}");
        assert_eq!(repos(&v), ["alpha"], "{v}");
        assert_eq!(v["hints"]["not_opted_in"], json!(["beta"]), "{v}");
        assert!(v["hints"].get("scope_store").is_none(), "{v}");
        assert!(v.get("partial").is_none(), "{v}");
        let hint = v["hints"]["not_opted_in_hint"].as_str().unwrap_or_else(|| {
            panic!("a git member that has not opted in carries the remedy: {v}")
        });
        assert!(
            hint.contains("`beta`")
                && hint.contains(crate::librarian::derived::guard::IGNORE_LINE)
                && !hint.contains("git init")
                && !hint.contains('\n'),
            "one line naming the member and the line to commit: {hint}"
        );
        assert!(!sa.inner.knn_ks().is_empty(), "the opted-in store is asked");
        assert!(
            sb.inner.knn_ks().is_empty(),
            "the skipped store is not asked"
        );
    }

    /// E7e-1 R5: a semantic umbrella call of members none of which has opted in is refused, and no
    /// store is asked.
    // mutation: answer with an empty page when no member has opted in.
    #[tokio::test]
    async fn an_umbrella_semantic_find_of_unopted_members_refuses() {
        use crate::librarian::tools::find_derived::find_derived_tests::member_not_opted_in;
        let tmp = tempfile::tempdir().unwrap();
        let base = base_of(&tmp);
        let roots = vec![
            member_not_opted_in(&base, "alpha", "alpha"),
            member_not_opted_in(&base, "beta", "beta"),
        ];
        let (sa, sb) = (Double::l2(), Double::l2());
        let ctx = umbrella_ctx_over(&roots, Some(as_stores(&[&sa, &sb])), None);

        let err = super::super::find::call(&ctx, json!({"semantic": "alpha", "scope": "umbrella"}))
            .await
            .expect_err("an umbrella of members that have not opted in is refused");
        let msg = err
            .downcast::<crate::librarian::tools::LibrarianRecoverableError>()
            .expect("recoverable")
            .message;
        assert!(
            msg.contains("`umbrella` scope")
                && msg.contains("`alpha`, `beta`")
                && msg.contains(crate::librarian::derived::guard::IGNORE_LINE),
            "{msg}"
        );
        assert!(sa.inner.knn_ks().is_empty() && sb.inner.knn_ks().is_empty());
    }

    /// Review Focus 1: a member whose store holds another model's dimension is named in the
    /// fan-out's `checkouts_failed` with a message naming `reindex`; the others answer.
    // mutation: fail the page on a member's refusal; leave the member unnamed.
    #[tokio::test]
    async fn a_member_with_a_stale_dimension_is_named_and_the_others_answer() {
        let (_tmp, roots) = umbrella(&["alpha", "beta"], 1);
        let stale =
            Arc::new(crate::librarian::derived_vectors::SqliteVecDerivedStore::new(&roots[0]));
        let c = chunks_of(&roots[0]);
        stale
            .upsert(&[DerivedVector {
                chunk_id: &c[0].id,
                rel_path: &c[0].rel_path,
                vector: &[1.0, 0.0, 0.0, 0.0],
            }])
            .await
            .unwrap();
        let b = Double::l2();
        stage_at(&b, &roots[1], "docs/beta1.md", 0.1).await;
        let ctx = umbrella_ctx_over(
            &roots,
            Some(vec![stale as Arc<dyn DerivedVectorStore>, b]),
            None,
        );

        let v = semantic(&ctx, json!({"scope": "umbrella"})).await;
        assert_eq!(rel_paths(&v), ["docs/beta1.md"], "{v}");
        assert_eq!(v["partial"], json!(true), "{v}");
        let failed = v["hints"]["checkouts_failed"].as_array().unwrap();
        assert_eq!(failed.len(), 1, "{v}");
        assert_eq!(failed[0]["repo"], json!("alpha"), "{v}");
        let message = failed[0]["message"].as_str().unwrap();
        assert!(message.contains("reindex"), "names the remedy: {message}");
        assert!(
            !message.contains(roots[0].to_str().unwrap()),
            "names no path: {message}"
        );
        let eb = embeddable(&roots[1]);
        assert_eq!(
            v["semantic_coverage"],
            json!({"embedded": eb, "chunks": eb}),
            "the failed member is left out of the coverage: {v}"
        );
    }

    /// Review Focus 4 (R1): members whose stores report different metrics are interleaved by rank,
    /// never merged by distance, and the page says so; members of one metric merge by distance.
    // mutation: merge by distance whatever the metrics; interleave without the hint; flag a
    // single-metric umbrella as mixed.
    #[tokio::test]
    async fn members_with_different_metrics_are_interleaved_and_say_so() {
        let (_tmp, roots) = umbrella(&["alpha", "beta"], 2);
        for (a, mixed) in [(Double::cosine(), true), (Double::l2(), false)] {
            let b = Double::l2();
            stage_at(&a, &roots[0], "docs/alpha1.md", 0.1).await;
            stage_at(&a, &roots[0], "docs/alpha2.md", 0.2).await;
            stage_at(&b, &roots[1], "docs/beta1.md", 0.3).await;
            stage_at(&b, &roots[1], "docs/beta2.md", 0.4).await;
            let ctx = umbrella_ctx_over(&roots, Some(as_stores(&[&a, &b])), None);
            let v = semantic(&ctx, json!({"scope": "umbrella"})).await;
            if mixed {
                assert_eq!(
                    rel_paths(&v),
                    [
                        "docs/alpha1.md",
                        "docs/beta1.md",
                        "docs/alpha2.md",
                        "docs/beta2.md"
                    ],
                    "interleaved by rank: {v}"
                );
                assert!(v["hints"]["semantic_mixed_metrics_hint"].is_string(), "{v}");
            } else {
                assert_eq!(
                    rel_paths(&v),
                    [
                        "docs/alpha1.md",
                        "docs/alpha2.md",
                        "docs/beta1.md",
                        "docs/beta2.md"
                    ],
                    "merged by distance: {v}"
                );
                assert!(
                    v["hints"].get("semantic_mixed_metrics_hint").is_none(),
                    "{v}"
                );
            }
        }
    }

    /// R1: `offset` and `limit` cut the merged order, not each member's.
    // mutation: apply `offset` to each member's page; cut before merging.
    #[tokio::test]
    async fn offset_and_limit_cut_the_merged_order() {
        let (_tmp, roots) = umbrella(&["alpha", "beta", "gamma"], 1);
        let (a, b, g) = (Double::l2(), Double::l2(), Double::l2());
        stage_at(&a, &roots[0], "docs/alpha1.md", 0.2).await;
        stage_at(&b, &roots[1], "docs/beta1.md", 0.1).await;
        stage_at(&g, &roots[2], "docs/gamma1.md", 0.3).await;
        let ctx = umbrella_ctx_over(&roots, Some(as_stores(&[&a, &b, &g])), None);

        let v = semantic(&ctx, json!({"scope": "umbrella", "limit": 2, "offset": 1})).await;
        assert_eq!(rel_paths(&v), ["docs/alpha1.md", "docs/gamma1.md"], "{v}");
    }

    /// R5: a member not done at the deadline is `checkouts_pending` and left out; the others answer.
    /// The clock is paused, and tokio moves it to the next timer only when no task and no blocking
    /// thread has work: the fast member is done before the deadline comes.
    // mutation: wait for every member; drop the deadline.
    #[tokio::test(start_paused = true)]
    async fn a_member_past_the_deadline_is_pending_and_left_out() {
        let (_tmp, roots) = umbrella(&["alpha", "beta"], 1);
        let (a, b) = (
            Double::slow(std::time::Duration::from_secs(20)),
            Double::l2(),
        );
        stage_at(&a, &roots[0], "docs/alpha1.md", 0.2).await;
        stage_at(&b, &roots[1], "docs/beta1.md", 0.1).await;
        // A tool timeout of 4 s: the fan-out waits 2 s.
        let ctx = umbrella_ctx_over(&roots, Some(as_stores(&[&a, &b])), Some(4));

        let started = tokio::time::Instant::now();
        let v = semantic(&ctx, json!({"scope": "umbrella"})).await;
        assert!(
            started.elapsed() < std::time::Duration::from_secs(3),
            "one deadline bounds the fan-out"
        );
        assert_eq!(rel_paths(&v), ["docs/beta1.md"], "{v}");
        assert_eq!(v["partial"], json!(true), "{v}");
        assert_eq!(v["hints"]["checkouts_pending"], json!(["alpha"]), "{v}");
        let eb = embeddable(&roots[1]);
        assert_eq!(
            v["semantic_coverage"],
            json!({"embedded": eb, "chunks": eb}),
            "{v}"
        );
    }

    /// R5: members whose queries occupy a thread each are asked concurrently: each query waits for
    /// the other one, and both then hold their threads until both have begun. The doubles block a
    /// blocking-pool thread (as the sqlite-vec store's query does); a store that blocked the polling
    /// task itself would serialise the fan-out, which
    /// `knn_waits_for_the_connection_off_the_async_worker` rules out for the real store. Members
    /// asked one after another do not wait at the same time: nothing has work then, so the paused
    /// clock goes to the deadline of the first, and the call answers before the threads are held.
    // mutation: await the members one after another.
    #[test]
    fn members_whose_queries_block_a_thread_are_asked_concurrently() {
        let (_tmp, roots) = umbrella(&["alpha", "beta"], 1);
        let mut held = Held::new(&roots);
        let meets = Arc::new(tokio::sync::Barrier::new(2));
        let a = Double::blocking(&roots[0], Some(&meets));
        let b = Double::blocking(&roots[1], Some(&meets));
        held.block_on(async {
            stage_at(&a, &roots[0], "docs/alpha1.md", 0.2).await;
            stage_at(&b, &roots[1], "docs/beta1.md", 0.1).await;
        });
        let ctx = umbrella_ctx_over(&roots, Some(as_stores(&[&a, &b])), Some(30));

        let v = held.answer_after_all_begin(semantic(&ctx, json!({"scope": "umbrella"})));
        assert_eq!(rel_paths(&v), ["docs/beta1.md", "docs/alpha1.md"], "{v}");
    }

    /// R5: a member whose query occupies a thread past the deadline is pending and left out while
    /// the other answers, and the call returns at the deadline, not when that thread is free.
    // mutation: wait for every member's thread; drop the deadline.
    #[test]
    fn a_member_blocking_a_thread_past_the_deadline_is_pending_and_the_other_answers() {
        let (_tmp, roots) = umbrella(&["alpha", "beta"], 1);
        let mut held = Held::new(&roots[..1]);
        let a = Double::blocking(&roots[0], None);
        let b = Double::blocking(&roots[1], None);
        held.block_on(async {
            stage_at(&a, &roots[0], "docs/alpha1.md", 0.2).await;
            stage_at(&b, &roots[1], "docs/beta1.md", 0.1).await;
        });
        // A tool timeout of 2 s: the fan-out waits 1 s.
        let ctx = umbrella_ctx_over(&roots, Some(as_stores(&[&a, &b])), Some(2));

        let v = held.answer_at_deadline(
            fanout_budget(2),
            semantic(&ctx, json!({"scope": "umbrella"})),
        );
        assert_eq!(rel_paths(&v), ["docs/beta1.md"], "{v}");
        assert_eq!(v["hints"]["checkouts_pending"], json!(["alpha"]), "{v}");
    }

    /// R5: only when every member fails does the call fail, with the first member's error.
    // mutation: return the last member's error; answer an empty page.
    #[tokio::test]
    async fn every_member_failing_returns_the_first_error() {
        let (_tmp, roots) = umbrella(&["alpha", "beta"], 1);
        let (a, b) = (
            Double::failing("alpha store down"),
            Double::failing("beta store down"),
        );
        let ctx = umbrella_ctx_over(&roots, Some(as_stores(&[&a, &b])), None);

        let err = super::super::find::call(&ctx, json!({"semantic": "alpha", "scope": "umbrella"}))
            .await
            .expect_err("every member failed");
        let text = format!("{err:#}");
        assert!(text.contains("alpha store down"), "{text}");
        assert!(!text.contains("beta store down"), "{text}");
    }

    /// With members that fail for different causes, the error of a member that is not merely
    /// unreachable is the one returned, whatever the member order: the backend refusal would hide it.
    // mutation: return the first member's error whatever its cause.
    #[tokio::test]
    async fn a_member_failing_for_its_own_cause_is_returned_before_an_unreachable_one() {
        use crate::librarian::derived_vectors::test_support::InMemoryDerivedStore;
        let (_tmp, roots) = umbrella(&["alpha", "beta"], 1);
        let down: Arc<dyn DerivedVectorStore> =
            Arc::new(InMemoryDerivedStore::failing_knn("server down"));
        let broken: Arc<dyn DerivedVectorStore> = Double::failing("beta index broken");
        let ctx = umbrella_ctx_over(&roots, Some(vec![down, broken]), None);

        let err = super::super::find::call(&ctx, json!({"semantic": "alpha", "scope": "umbrella"}))
            .await
            .expect_err("every member failed");

        let text = format!("{err:#}");
        assert!(text.contains("beta index broken"), "{text}");
        assert!(!text.contains("cannot be reached"), "{text}");
    }

    /// A context that does not meet the opt-in or has no derived vector store is refused: an
    /// opted-in checkout without a derived store is refused for the missing backend (the text a
    /// configured but unreachable vector backend leaves), and a derived store over a checkout that
    /// has not opted in is refused with the line to commit, the store never asked (E7e-1, R2).
    // mutation: route on `derived_checkout` alone (ignore a missing store); route on the store alone
    // (ignore the opt-in).
    #[tokio::test]
    async fn not_opted_in_is_refused_and_a_missing_store_is_refused_for_the_backend() {
        let a = md("plan", "active", "A", "");
        // An opted-in checkout, but the context has no derived vector store.
        let (_t1, opted) = opted_in(&[("docs/a.md", &a)]);
        let ctx = derived_ctx(plain(&opted), None);
        let err = super::super::find::call(&ctx, json!({"semantic": "alpha", "scope": "project"}))
            .await
            .expect_err("a missing derived store is refused");
        let msg = err
            .downcast::<crate::librarian::tools::LibrarianRecoverableError>()
            .expect("recoverable")
            .message;
        assert!(
            msg.contains("artifact semantic search backend unavailable"),
            "{msg}"
        );

        // A derived store, but the checkout has not opted in (no committed ignore line).
        let t2 = tempfile::tempdir().unwrap();
        let plain_root = std::fs::canonicalize(t2.path()).unwrap().join("checkout");
        committed_checkout(
            &plain_root,
            &[(".gitignore", "target/\n"), ("docs/a.md", &a)],
        );
        let store = Arc::new(InMemoryDerivedStore::new());
        let ctx = derived_ctx(plain(&plain_root), Some(store.clone()));
        let err = super::super::find::call(&ctx, json!({"semantic": "alpha", "scope": "project"}))
            .await
            .expect_err("a checkout that has not opted in is refused");
        let msg = err
            .downcast::<crate::librarian::tools::LibrarianRecoverableError>()
            .expect("recoverable")
            .message;
        assert!(
            msg.contains(crate::librarian::derived::guard::IGNORE_LINE),
            "{msg}"
        );
        assert!(
            store.knn_ks().is_empty(),
            "the derived store is never asked"
        );
    }
    /// A store that holds no vector while the markers say chunks are embedded (the store was
    /// emptied: a Qdrant volume wiped, a checkout moved to another machine) covers 0 chunks, says so
    /// beside the empty page, names the scope and the counts, and names the plain reindex, which
    /// repairs it. A store that holds the vectors gives no such hint, and neither does a checkout
    /// with no markers (the coverage hint speaks there).
    // mutation: drop the hint; fire it on every empty page; take the coverage from the markers.
    #[tokio::test]
    async fn an_emptied_store_with_surviving_markers_covers_nothing_and_names_the_reindex() {
        let b = md("spec", "active", "B", "");
        let fx = fx(&[("docs/a.md", LEDGER), ("docs/b.md", &b)]);
        let total = embeddable(&fx.root);
        let live: Vec<(String, String)> = chunks_of(&fx.root)
            .iter()
            .filter(|c| !c.content.trim().is_empty())
            .map(|c| (c.id.clone(), "hash".to_string()))
            .collect();
        assert_eq!(live.len(), total, "precondition");

        // No markers, no vectors: the coverage hint speaks, this one does not.
        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert!(v["hints"].get("semantic_store_empty_hint").is_none(), "{v}");

        // Every chunk marked, the store empty.
        let mut conn = vectors::open_in(&fx.root).unwrap();
        vectors::record(&mut conn, IN_MEMORY, NO_MODEL, &live).unwrap();
        drop(conn);
        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert!(items(&v).is_empty(), "{v}");
        assert_eq!(
            v["semantic_coverage"],
            json!({"embedded": 0, "chunks": total}),
            "{v}"
        );
        let hint = v["hints"]["semantic_store_empty_hint"]
            .as_str()
            .unwrap_or_else(|| panic!("no store-empty hint: {v}"));
        assert!(hint.contains("scope `project`"), "names the scope: {hint}");
        assert!(
            hint.contains(&format!("lost at least {total} vector(s)"))
                && hint.contains(&format!("only 0 of the {total} chunks")),
            "the counts: {hint}"
        );
        assert!(
            hint.contains("librarian(action=\"reindex\", scope=\"project\")"),
            "names the plain reindex: {hint}"
        );
        assert!(
            v["hints"].get("semantic_coverage_hint").is_none(),
            "one hint for one repair: {v}"
        );

        // The same markers with the vectors in the store: no hint.
        let chunks = chunks_of(&fx.root);
        let staged: Vec<(&ChunkRow, Vec<f32>)> = chunks
            .iter()
            .filter(|c| !c.content.trim().is_empty())
            .map(|c| (c, near(0.2)))
            .collect();
        fx.stage(&staged, true).await;
        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert!(!items(&v).is_empty(), "{v}");
        assert!(v["hints"].get("semantic_store_empty_hint").is_none(), "{v}");
    }

    /// The store of a checkout that moved to another machine and then took one write: every chunk is
    /// marked, one has a vector. The page has that one item, the coverage counts one chunk and not
    /// all, and the hint names the loss and its repair. The store is asked for a count, never for a
    /// listing.
    // mutation: take the coverage from the markers; fire the hint only when the KNN is empty; give
    // `lost_vectors` 0 on a page that has items.
    #[tokio::test]
    async fn a_store_that_lost_most_vectors_does_not_claim_full_coverage() {
        let b = md("spec", "active", "B", "");
        let fx = fx(&[("docs/a.md", LEDGER), ("docs/b.md", &b)]);
        let total = embeddable(&fx.root);
        assert!(total >= 3, "precondition: several chunks: {total}");
        let chunks = chunks_of(&fx.root);
        let staged: Vec<(&ChunkRow, Vec<f32>)> = chunks
            .iter()
            .filter(|c| !c.content.trim().is_empty())
            .map(|c| (c, near(0.2)))
            .collect();
        fx.stage(&staged, true).await;
        let lost: Vec<String> = staged[1..].iter().map(|(c, _)| c.id.clone()).collect();
        fx.store.remove(&lost).await.unwrap();

        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;

        assert_eq!(items(&v).len(), 1, "{v}");
        assert_eq!(
            v["semantic_coverage"],
            json!({"embedded": 1, "chunks": total}),
            "{v}"
        );
        let hint = v["hints"]["semantic_store_empty_hint"]
            .as_str()
            .unwrap_or_else(|| panic!("no hint of the loss: {v}"));
        assert!(
            hint.contains(&format!("lost at least {} vector(s)", total - 1))
                && hint.contains(&format!("only 1 of the {total} chunks")),
            "{hint}"
        );
        assert_eq!(fx.store.listings(), 0, "a read never lists the store");
    }

    /// The markers of dead chunks and of another model count as markers that the store must back,
    /// and a vector with no marker (an upsert whose marker write failed) is no loss.
    // mutation: count the markers of the current model only; answer a loss when the counts differ
    // in either direction.
    #[tokio::test]
    async fn the_loss_is_counted_over_every_marker_and_an_unmarked_vector_is_none() {
        let fx = fx(&[("docs/a.md", LEDGER)]);
        let total = embeddable(&fx.root);
        let chunks = chunks_of(&fx.root);
        let staged: Vec<(&ChunkRow, Vec<f32>)> = chunks
            .iter()
            .filter(|c| !c.content.trim().is_empty())
            .map(|c| (c, near(0.2)))
            .collect();
        fx.stage(&staged, true).await;
        fx.store
            .upsert(&[DerivedVector {
                chunk_id: "unmarked",
                rel_path: "docs/gone.md",
                vector: &far(),
            }])
            .await
            .unwrap();
        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert_eq!(v["semantic_coverage"]["embedded"], total, "{v}");
        assert!(v["hints"].get("semantic_store_empty_hint").is_none(), "{v}");

        // Three dead markers of an older model have no vector. The unmarked vector hides one of
        // them (the LIMIT of `lost_vectors`), so the page says "at least 2".
        let dead = ["d1", "d2", "d3"].map(|id| (id.to_string(), "hash".to_string()));
        let mut conn = vectors::open_in(&fx.root).unwrap();
        vectors::record(&mut conn, IN_MEMORY, "older-model", &dead).unwrap();
        drop(conn);
        let v = semantic(&fx.ctx, json!({"scope": "project"})).await;
        assert_eq!(v["semantic_coverage"]["embedded"], total - 2, "{v}");
        let hint = v["hints"]["semantic_store_empty_hint"].as_str().unwrap();
        assert!(hint.contains("lost at least 2 vector(s)"), "{hint}");
    }

    /// At scope `umbrella` the loss of one member shows in that member's coverage, in the sum and
    /// in the hint, which names the umbrella reindex; the other member keeps its coverage.
    // mutation: take `lost_vectors` of the merged page from one member, or as 0.
    #[tokio::test]
    async fn an_umbrella_page_names_the_loss_of_one_member() {
        let (_tmp, roots) = umbrella(&["alpha", "beta"], 1);
        let (a, b) = (Double::l2(), Double::l2());
        stage_at(&a, &roots[0], "docs/alpha1.md", 0.2).await;
        stage_at(&b, &roots[1], "docs/beta1.md", 0.1).await;
        let lost = b.inner.chunk_ids();
        b.remove(&lost).await.unwrap();
        let ctx = umbrella_ctx_over(&roots, Some(as_stores(&[&a, &b])), None);
        let (ea, eb) = (embeddable(&roots[0]), embeddable(&roots[1]));

        let v = semantic(&ctx, json!({"scope": "umbrella"})).await;

        assert_eq!(
            v["semantic_coverage_members"],
            json!([
                {"checkout": "alpha", "embedded": ea, "chunks": ea},
                {"checkout": "beta", "embedded": 0, "chunks": eb},
            ]),
            "{v}"
        );
        assert_eq!(
            v["semantic_coverage"],
            json!({"embedded": ea, "chunks": ea + eb}),
            "{v}"
        );
        let hint = v["hints"]["semantic_store_empty_hint"]
            .as_str()
            .unwrap_or_else(|| panic!("no hint of the loss: {v}"));
        assert!(
            hint.contains(&format!("lost at least {} vector(s)", lost.len()))
                && hint.contains("scope=\"umbrella\")"),
            "{hint}"
        );
    }

    /// A filter that matches no document of the checkout answers at once: an empty page after one
    /// KNN, with the coverage beside it and the page called exhausted (no matching document
    /// exists), not a KNN widened toward its cap with an index read per round.
    // mutation: remove the early return on an empty match (the KNN widens: two calls here).
    #[tokio::test]
    async fn a_filter_that_matches_no_document_answers_after_one_knn() {
        let mut spec = String::from("---\nkind: spec\nstatus: active\ntitle: S\n---\n# S\n\n");
        for n in 1..=250 {
            spec.push_str(&format!("## S-{n} — section {n}\n\nalpha {n}\n\n"));
        }
        let fx = fx(&[("docs/s.md", &spec)]);
        let s = chunks_in(&fx.root, "docs/s.md");
        assert!(
            s.len() > 200,
            "precondition: more chunks than the first KNN asks for: {}",
            s.len()
        );
        let staged: Vec<(&ChunkRow, Vec<f32>)> = s
            .iter()
            .enumerate()
            .map(|(i, c)| (c, near(0.1 + i as f32 * 0.001)))
            .collect();
        fx.stage(&staged, true).await;

        let v = semantic(
            &fx.ctx,
            json!({"scope": "project", "kind": "adr", "limit": 1}),
        )
        .await;
        assert!(items(&v).is_empty(), "{v}");
        assert_eq!(fx.store.knn_ks(), [200], "one KNN, no widening");
        assert!(v["semantic_coverage"].is_object(), "{v}");
        assert_eq!(v["hints"]["semantic_exhausted"], true, "{v}");
        assert!(v["hints"].get("semantic_starved").is_none(), "{v}");
    }

    /// A checkout whose repository git cannot open (its config does not parse) refuses a semantic
    /// `find` with the refusal of `derived_checkout` itself, which names no path and not the line to
    /// commit: the opt-in cannot be read, so the call is neither derived nor answered
    /// (E7e-1, R4).
    // mutation: read the `derived_checkout` error as the old path again, as the semantic path did.
    #[tokio::test]
    async fn a_checkout_git_cannot_open_refuses_a_semantic_find() {
        let a = md("plan", "active", "A", "");
        let (_t, root) = opted_in(&[("docs/a.md", &a)]);
        std::fs::write(
            root.join(".git/config"),
            "[core\n\trepositoryformatversion = x\n",
        )
        .unwrap();
        let store = Arc::new(InMemoryDerivedStore::new());
        let ctx = derived_ctx(plain(&root), Some(store.clone()));
        let opt_in_refusal = crate::librarian::tools::derived_checkout(&ctx)
            .expect_err("precondition: the opt-in cannot be read")
            .downcast::<crate::librarian::tools::LibrarianRecoverableError>()
            .expect("recoverable")
            .message;

        let err = super::super::find::call(&ctx, json!({"semantic": "alpha", "scope": "project"}))
            .await
            .expect_err("a semantic find on a checkout git cannot read is refused");

        let msg = err
            .downcast::<crate::librarian::tools::LibrarianRecoverableError>()
            .expect("recoverable")
            .message;
        assert_eq!(msg, opt_in_refusal);
        assert!(
            !msg.contains(root.to_str().unwrap()),
            "names no path: {msg}"
        );
        assert!(
            store.knn_ks().is_empty(),
            "the derived store is never asked"
        );
    }

    /// Two chunks of ONE document in one page each carry their own `matched` span and `distance`:
    /// a second hit for the same document must not overwrite the first's span while the items keep
    /// both. Every chunk sits on the query's axis, so the cap, not the distance, decides how many
    /// survive.
    // mutation: key the matched chunk by document (the second hit overwrites the first); cap at 1.
    #[tokio::test]
    async fn two_chunks_of_one_artifact_keep_their_own_matched_span() {
        let fx = fx(&[("docs/ledger.md", LEDGER)]);
        let c = chunks_in(&fx.root, "docs/ledger.md");
        assert!(
            c.len() >= 3,
            "precondition: preamble and two entries: {c:?}"
        );
        let staged: Vec<(&ChunkRow, Vec<f32>)> = c.iter().map(|c| (c, near(0.1))).collect();
        fx.stage(&staged, true).await;

        let v = semantic(&fx.ctx, json!({"scope": "project", "limit": 5})).await;

        let page = items(&v);
        assert_eq!(
            page.len(),
            2,
            "one document contributes `max_per_artifact` = 2 hits: {v}"
        );
        assert_eq!(page[0]["rel_path"], page[1]["rel_path"], "{v}");
        let (a, b) = (&page[0]["matched"], &page[1]["matched"]);
        assert!(
            !a.is_null() && !b.is_null(),
            "both hits carry their span: {v}"
        );
        assert_ne!(
            a["start_line"], b["start_line"],
            "two chunks of one document rendered the same span: {v}"
        );
        assert_ne!(
            a["entry_token"], b["entry_token"],
            "each hit names the entry it landed in: {v}"
        );
    }

    /// A hit on a fragment says which part of how many it is, and hands back a handle that is not a
    /// line: the entry's token.
    // mutation: drop `part`/`of`; address `retrieve` by line.
    #[tokio::test]
    async fn a_hit_on_a_fragment_says_which_part_and_offers_a_token_handle() {
        let filler = "alpha login flow session token exchange and refresh handling\n".repeat(80);
        let doc = format!(
            "---\nkind: plan\nstatus: active\ntitle: Gate Ledger\n---\n# Gate Ledger\n\nintro\n\n\
             ## W-1 — x\n\nalpha\n\n## W-2 — y\n\n{filler}"
        );
        let fx = fx(&[("docs/ledger.md", &doc)]);
        let c = chunks_in(&fx.root, "docs/ledger.md");
        let w2_parts = c
            .iter()
            .filter(|c| c.entry_token.as_deref() == Some("W-2"))
            .count();
        assert!(
            w2_parts > 1,
            "precondition: W-2 splits into parts: {w2_parts}"
        );
        let staged: Vec<(&ChunkRow, Vec<f32>)> = c.iter().map(|c| (c, near(0.1))).collect();
        fx.stage(&staged, true).await;

        let v = semantic(&fx.ctx, json!({"scope": "project", "limit": 5})).await;

        let w2 = items(&v)
            .iter()
            .find(|i| i["matched"]["entry_token"] == "W-2")
            .unwrap_or_else(|| panic!("a hit in W-2: {v}"));
        let m = &w2["matched"];
        assert_eq!(m["of"].as_u64(), Some(w2_parts as u64), "{v}");
        assert!(
            m["part"]
                .as_u64()
                .is_some_and(|p| p >= 1 && p <= w2_parts as u64),
            "part is a 1-based index within `of`: {m}"
        );
        let retrieve = m["retrieve"].as_str().expect("a recovery action");
        assert!(retrieve.contains("heading=\"W-2\""), "{retrieve}");
    }

    /// A page whose documents each contributed one chunk suppresses nothing, so the field is
    /// absent: a hint on every query would be ignored.
    // mutation: report `cap_suppressed: 0`.
    #[tokio::test]
    async fn a_page_with_nothing_suppressed_says_nothing() {
        let b = md("spec", "active", "B", "");
        let fx = fx(&[("docs/a.md", LEDGER), ("docs/b.md", &b)]);
        let a = chunks_in(&fx.root, "docs/a.md");
        let bc = chunks_in(&fx.root, "docs/b.md");
        fx.stage(&[(&a[0], near(0.1)), (&bc[0], near(0.2))], true)
            .await;

        let v = semantic(&fx.ctx, json!({"scope": "project", "limit": 10})).await;

        assert_eq!(items(&v).len(), 2, "{v}");
        assert!(v["hints"].get("cap_suppressed").is_none(), "{v}");
    }

    /// A snippet cut at the bound says it was cut, and an uncut one does not: an unmarked cut is a
    /// capped result presented as complete.
    // mutation: drop the truncation marker; mark every snippet.
    #[tokio::test]
    async fn a_cut_snippet_says_it_was_cut_and_an_uncut_one_does_not() {
        let long = format!(
            "---\nkind: plan\nstatus: active\ntitle: Long\n---\n## W-9 — t\n\n{}\n",
            "padding ".repeat(200)
        );
        let short =
            "---\nkind: plan\nstatus: active\ntitle: Short\n---\n## W-8 — t\n\nshort body\n";
        let fx = fx(&[("docs/long.md", &long), ("docs/short.md", short)]);
        let lc = chunks_in(&fx.root, "docs/long.md");
        let sc = chunks_in(&fx.root, "docs/short.md");
        assert_eq!((lc.len(), sc.len()), (1, 1), "one chunk each");
        assert!(
            lc[0].content.chars().count() > 480,
            "the fixture exceeds the bound"
        );
        fx.stage(&[(&lc[0], near(0.1)), (&sc[0], near(0.2))], true)
            .await;

        let v = semantic(&fx.ctx, json!({"scope": "project", "limit": 10})).await;

        let snip = |rel: &str| -> String {
            items(&v)
                .iter()
                .find(|i| i["rel_path"] == rel)
                .unwrap_or_else(|| panic!("{rel} missing from {v}"))["matched"]["snippet"]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert!(snip("docs/long.md").contains("snippet truncated"), "{v}");
        assert!(!snip("docs/short.md").contains("snippet truncated"), "{v}");
    }

    /// A widening pass reads documents, sidecar shapes, coverage and chunks from the same index
    /// snapshot: when the checkout and derived index advance between pass 1 and pass 2 of the
    /// widening loop, pass 2 sees a newly added matching document and updated metadata alongside
    /// the pass-2 chunks instead of dropping or skewing them against pass 1's documents.
    // mutation: read `documents`/`shapes`/coverage on pass 1 only (`first_read`), reusing them on
    // pass 2 while reading `chunks_by_ids` on every pass.
    #[tokio::test]
    async fn a_widened_pass_reads_documents_chunks_and_coverage_from_one_snapshot() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct RefreshOnSecondKnn {
            inner: InMemoryDerivedStore,
            root: PathBuf,
            calls: AtomicUsize,
        }

        #[async_trait::async_trait]
        impl DerivedVectorStore for RefreshOnSecondKnn {
            fn store_id(&self) -> String {
                self.inner.store_id()
            }
            fn max_knn_k(&self) -> usize {
                self.inner.max_knn_k()
            }
            async fn upsert(&self, items: &[DerivedVector<'_>]) -> anyhow::Result<()> {
                self.inner.upsert(items).await
            }
            async fn remove(&self, chunk_ids: &[String]) -> anyhow::Result<()> {
                self.inner.remove(chunk_ids).await
            }
            async fn knn(&self, query: &[f32], k: usize) -> anyhow::Result<Vec<(String, f32)>> {
                let call = self.calls.fetch_add(1, Ordering::SeqCst);
                if call == 1 {
                    // Advance the checkout between pass 1 and pass 2: add a new matching document
                    // and rewrite the existing matching document's title and body.
                    std::fs::write(
                        self.root.join("docs/added.md"),
                        "---\nkind: plan\nstatus: active\ntitle: Plan Added During Widening\n---\n\
                         # Plan Added\n\n## N-1 — added\n\nalpha added\n",
                    )
                    .unwrap();
                    std::fs::write(
                        self.root.join("docs/p.md"),
                        "---\nkind: plan\nstatus: active\ntitle: Plan Updated During Widening\n---\n\
                         # Plan Updated\n\n## P-1 — updated\n\nalpha updated\n",
                    )
                    .unwrap();
                    // Refresh derived.db so its chunk ids are known and stage their vectors into
                    // the store at ranks beyond the 250 spec chunks (reachable on pass 2, k=400).
                    let added_chunks = chunks_in(&self.root, "docs/added.md");
                    let updated_p_chunks = chunks_in(&self.root, "docs/p.md");
                    let added_entry = added_chunks
                        .iter()
                        .find(|c| c.entry_token.as_deref() == Some("N-1"))
                        .expect("added entry chunk");
                    let updated_entry = updated_p_chunks
                        .iter()
                        .find(|c| c.entry_token.as_deref() == Some("P-1"))
                        .expect("updated entry chunk");
                    let v_added = near(0.5);
                    let v_updated = near(0.6);
                    self.inner
                        .upsert(&[
                            DerivedVector {
                                chunk_id: &added_entry.id,
                                rel_path: &added_entry.rel_path,
                                vector: &v_added,
                            },
                            DerivedVector {
                                chunk_id: &updated_entry.id,
                                rel_path: &updated_entry.rel_path,
                                vector: &v_updated,
                            },
                        ])
                        .await
                        .unwrap();
                    let mut conn = vectors::open_in(&self.root).unwrap();
                    vectors::record(
                        &mut conn,
                        IN_MEMORY,
                        NO_MODEL,
                        &[
                            (added_entry.id.clone(), "hash".to_string()),
                            (updated_entry.id.clone(), "hash".to_string()),
                        ],
                    )
                    .unwrap();
                }
                self.inner.knn(query, k).await
            }
            async fn stored_ids(&self) -> anyhow::Result<Vec<String>> {
                self.inner.stored_ids().await
            }
            async fn dimension(&self) -> anyhow::Result<Option<usize>> {
                self.inner.dimension().await
            }
            async fn recreate(&self, dim: usize) -> anyhow::Result<()> {
                self.inner.recreate(dim).await
            }
            fn metric(&self) -> DistanceMetric {
                self.inner.metric()
            }
        }

        let mut spec = String::from("---\nkind: spec\nstatus: active\ntitle: S\n---\n# S\n\n");
        for n in 1..=250 {
            spec.push_str(&format!("## S-{n} — section {n}\n\nalpha {n}\n\n"));
        }
        let initial_p = "---\nkind: plan\nstatus: active\ntitle: Plan Initial\n---\n\
                         # Plan Initial\n\n## P-1 — initial\n\nalpha initial\n";
        let (_tmp, root) = opted_in(&[("docs/s.md", &spec), ("docs/p.md", initial_p)]);
        let s = chunks_in(&root, "docs/s.md");
        assert!(
            s.len() > 200,
            "precondition: more spec chunks than the first KNN asks for: {}",
            s.len()
        );
        let store = Arc::new(RefreshOnSecondKnn {
            inner: InMemoryDerivedStore::new(),
            root: root.clone(),
            calls: AtomicUsize::new(0),
        });
        let vecs: Vec<Vec<f32>> = (0..s.len()).map(|i| near(0.1 + i as f32 * 0.001)).collect();
        let items_to_stage: Vec<DerivedVector<'_>> = s
            .iter()
            .zip(&vecs)
            .map(|(c, v)| DerivedVector {
                chunk_id: &c.id,
                rel_path: &c.rel_path,
                vector: v,
            })
            .collect();
        store.upsert(&items_to_stage).await.unwrap();
        let marker_rows: Vec<(String, String)> = s
            .iter()
            .map(|c| (c.id.clone(), "hash".to_string()))
            .collect();
        {
            let mut conn = vectors::open_in(&root).unwrap();
            vectors::record(&mut conn, IN_MEMORY, NO_MODEL, &marker_rows).unwrap();
        }
        let ctx = derived_ctx_with(plain(&root), Some(store.clone()));

        let v = semantic(
            &ctx,
            json!({"scope": "project", "kind": "plan", "limit": 2}),
        )
        .await;

        assert_eq!(v["hints"]["semantic_starved"], 1, "widened once: {v}");
        assert_eq!(store.calls.load(Ordering::SeqCst), 2, "two KNN passes");
        assert_eq!(
            rel_paths(&v),
            ["docs/added.md", "docs/p.md"],
            "pass 2 must include the newly added document alongside the updated one: {v}"
        );
        let page = items(&v);
        assert_eq!(page[0]["title"], "Plan Added During Widening", "{v}");
        assert_eq!(page[0]["matched"]["entry_token"], "N-1", "{v}");
        assert_eq!(
            page[1]["title"], "Plan Updated During Widening",
            "document metadata must match the pass-2 snapshot, not pass 1's stale title: {v}"
        );
        assert!(
            page[1]["matched"]["snippet"]
                .as_str()
                .unwrap_or_default()
                .contains("alpha updated"),
            "{v}"
        );
        assert_eq!(
            v["semantic_coverage"]["chunks"],
            json!(embeddable(&root)),
            "coverage must come from pass 2's snapshot: {v}"
        );
    }
}
