//! The derived phase of `reindex` (E5a-R2, R7, R8): embed the chunks of the checkout's derived
//! index into the checkout's [`DerivedVectorStore`], and record in the vectors sidecar which input
//! each landed vector was made from.
//!
//! No catalog lock is held across a derived read, a sidecar access or a store call: the progress
//! row lives in the sidecar (E5c-R2).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::build_lock::{
    queue_for_vectors_lock, try_acquire_vectors_lock, VectorsLock, VectorsLockAttempt,
};
use crate::librarian::derived::chunk::embed_input_hash;
use crate::librarian::derived::query::{self, ChunkForEmbed};
use crate::librarian::derived::vectors;
use crate::librarian::derived_vectors::{
    is_dimension_error, DerivedVector, DerivedVectorStore, DerivedVectorsFactory, UPSERT_BATCH,
};
use crate::librarian::embedding::{CachedEmbed, EmbeddingService};
use crate::librarian::reindex_progress::{self, ReindexProgress};

use super::ToolContext;

/// The `scope` of the progress row the derived phase publishes (E5a-R8).
const PROGRESS_SCOPE: &str = "derived";

/// How long an explicit `reindex` waits for another process's vectors lock before failing with a
/// contention error.
const VECTORS_LOCK_WAIT: Duration = Duration::from_millis(500);

const VECTORS_LOCK_CONTENDED_MSG: &str = "another derived vector reindex is already running for \
    this checkout; run librarian(action=\"status\") to observe progress";

/// What the derived phase did. Serialised as the `reindex` output field `derived_embed`.
///
/// `chunks` counts the chunks with text to embed (a blank chunk is skipped); each of them is
/// `embedded`, `from_cache`, `up_to_date`, or named in `errors`; the chunks that an automatic sync
/// left when the embedder stopped answering are counted there on one line.
/// `embedded` counts the vectors the embedder made and `from_cache` those the vector cache
/// supplied, both once they landed in the store. `removed` counts the vectors of chunks that are
/// gone, dropped from the store. `cache` is named only when the vector cache could not be opened
/// (`"unavailable"`): every vector then came from the embedder.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct DerivedEmbedReport {
    pub chunks: usize,
    pub embedded: usize,
    pub from_cache: usize,
    pub up_to_date: usize,
    pub removed: usize,
    pub errors: Vec<String>,
    pub cache: crate::librarian::vector_cache::CacheStatus,
}

impl DerivedEmbedReport {
    /// The report of a phase that could not start (the opt-in could not be read, the derived index
    /// could not be read, the store or the sidecar could not be opened): nothing done, and why.
    pub fn did_not_run(e: &anyhow::Error) -> Self {
        Self {
            errors: vec![format!("the derived embed did not run: {e}")],
            ..Self::default()
        }
    }
}

/// `errors` is capped at [`ERROR_SAMPLE`](super::reindex::ERROR_SAMPLE), and `error_count` beside
/// it is exact, so the list never reads as the whole set.
impl serde::Serialize for DerivedEmbedReport {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let unavailable = self.cache == crate::librarian::vector_cache::CacheStatus::Unavailable;
        let mut st = s.serialize_struct("DerivedEmbedReport", 7 + usize::from(unavailable))?;
        st.serialize_field("chunks", &self.chunks)?;
        st.serialize_field("embedded", &self.embedded)?;
        st.serialize_field("from_cache", &self.from_cache)?;
        st.serialize_field("up_to_date", &self.up_to_date)?;
        st.serialize_field("removed", &self.removed)?;
        st.serialize_field("error_count", &self.errors.len())?;
        st.serialize_field(
            "errors",
            &self
                .errors
                .iter()
                .take(super::reindex::ERROR_SAMPLE)
                .collect::<Vec<_>>(),
        )?;
        if unavailable {
            st.serialize_field("cache", self.cache.as_str())?;
        }
        st.end()
    }
}

/// One chunk to embed: what the store keys it by and the exact input its vector is made from.
struct Item {
    chunk_id: String,
    rel_path: String,
    title: Option<String>,
    text: String,
    input_hash: String,
}

/// The embed inputs of `chunks`, blank ones skipped. The entry titles come from the working-tree
/// file at `root` (E5a-R2), read once per document that has an entry token; the marker stores the
/// input hash, so a read that raced an edit is a hash mismatch and a re-embed at the next run. A
/// file the read door refuses or cannot read gives no titles, and its mid-entry chunks keep the
/// bare-token form of [`compose`](crate::librarian::embed_text::compose).
fn embed_items(
    root: &Path,
    chunks: Vec<ChunkForEmbed>,
    titles: &HashMap<String, Option<String>>,
) -> Vec<Item> {
    let door = crate::librarian::read_door::ReadDoor::new(vec![root.to_path_buf()]);
    let mut entry_titles: HashMap<String, HashMap<String, String>> = HashMap::new();
    for chunk in chunks.iter().filter(|c| c.entry_token.is_some()) {
        if entry_titles.contains_key(&chunk.rel_path) {
            continue;
        }
        let by_token = match door.text(&root.join(&chunk.rel_path)) {
            Ok(text) => {
                // Over the body: the frontmatter holds no entry.
                let body = crate::markdown::frontmatter::parse(&text)
                    .map(|(_, body)| body)
                    .unwrap_or(text.as_str());
                crate::librarian::entry_token::entry_titles_by_token(body)
            }
            Err(e) => {
                tracing::warn!(
                    "derived embed: {} could not be read for its entry titles: {e}",
                    chunk.rel_path
                );
                HashMap::new()
            }
        };
        entry_titles.insert(chunk.rel_path.clone(), by_token);
    }
    chunks
        .into_iter()
        .filter(|c| !c.content.trim().is_empty())
        .map(|c| {
            let entry_title = c
                .entry_token
                .as_deref()
                .and_then(|tok| entry_titles.get(&c.rel_path)?.get(tok))
                .map(String::as_str);
            let text = crate::librarian::embed_text::compose(
                c.entry_token.as_deref(),
                entry_title,
                &c.content,
            );
            let title = titles.get(&c.rel_path).cloned().flatten();
            let input_hash = embed_input_hash(title.as_deref(), &text);
            Item {
                chunk_id: c.chunk_id,
                rel_path: c.rel_path,
                title,
                text,
                input_hash,
            }
        })
        .collect()
}

/// Write the buffered `(item, vector, from_cache)` triples to `store` in one upsert, then, only if
/// it landed, their markers, and fold the outcome into `report`, leaving `unwritten` empty.
///
/// A failed upsert names every chunk of the batch in `errors` and records no marker, so the next
/// run embeds them again (from the cache when the cache holds them). It is not retried item by
/// item: a store that refuses a batch is reported, and the rerun finishes the rest. A marker that
/// cannot be recorded is an error too, and costs only a re-embed next run.
///
/// Returns whether the store refused the batch for its vector size ([`is_dimension_error`]): every
/// later batch would be refused the same way, so the caller stops there.
async fn flush_batch(
    store: &dyn DerivedVectorStore,
    sidecar: &mut Connection,
    store_id: &str,
    model_key: &str,
    unwritten: &mut Vec<(&Item, Vec<f32>, bool)>,
    report: &mut DerivedEmbedReport,
) -> bool {
    if unwritten.is_empty() {
        return false;
    }
    let upserted = {
        let batch: Vec<DerivedVector<'_>> = unwritten
            .iter()
            .map(|(item, vector, _)| DerivedVector {
                chunk_id: &item.chunk_id,
                rel_path: &item.rel_path,
                vector,
            })
            .collect();
        store.upsert(&batch).await
    };
    let mut dimension_refused = false;
    match upserted {
        Ok(()) => {
            for (_, _, from_cache) in unwritten.iter() {
                if *from_cache {
                    report.from_cache += 1;
                } else {
                    report.embedded += 1;
                }
            }
            // Recorded only now that the vectors are in the store, and for this batch only.
            let rows: Vec<(String, String)> = unwritten
                .iter()
                .map(|(item, _, _)| (item.chunk_id.clone(), item.input_hash.clone()))
                .collect();
            if let Err(e) = vectors::record(sidecar, store_id, model_key, &rows) {
                report.errors.push(format!(
                    "derived embed markers not recorded for {} chunk(s): {e}",
                    rows.len()
                ));
            }
        }
        Err(e) => {
            for (item, _, _) in unwritten.iter() {
                report
                    .errors
                    .push(format!("{}: upsert failed: {e}", item.chunk_id));
            }
            dimension_refused = is_dimension_error(&e);
        }
    }
    unwritten.clear();
    dimension_refused
}

/// Make the store hold vectors of the size the embedder makes (R6): compare
/// [`DerivedVectorStore::dimension`] with the embedder's, and on a mismatch forget the store's
/// markers in the sidecar FIRST, then [`recreate`](DerivedVectorStore::recreate) it. A crash
/// between the two leaves vectors without markers, which re-embed: the safe direction.
///
/// The embedder's width is learned by a probe embed when it does not report one yet. Nothing
/// happens when the width stays unknown, when the store holds nothing (`None`), or when they
/// agree. A probe that fails is named in `report.errors` and answered with `Ok(false)`: the
/// embedder did not answer. An explicit reindex goes on then: the upsert decides, and the
/// dimension stop in the loop caps the cost at one batch. An `Err` means the mismatch was found
/// and the store could not be brought to the embedder's size.
async fn recover_dimension(
    store: &dyn DerivedVectorStore,
    sidecar: &mut Connection,
    store_id: &str,
    svc: &EmbeddingService,
    report: &mut DerivedEmbedReport,
) -> anyhow::Result<bool> {
    // A remote embedder knows its width only after its first response: learn it by a probe, as
    // the backfill does, so the check runs in a process that has embedded nothing yet.
    let want = match svc
        .probe_dimensions("codescout derived dimension probe")
        .await
    {
        Ok(0) => return Ok(true),
        Ok(want) => want,
        Err(e) => {
            report.errors.push(format!(
                "the embedder's vector size could not be learned, so the store's was not checked: {e}"
            ));
            return Ok(false);
        }
    };
    let have = match store.dimension().await {
        Ok(have) => have,
        Err(e) => {
            report
                .errors
                .push(format!("the store's vector size could not be read: {e}"));
            return Ok(true);
        }
    };
    let Some(have) = have.filter(|have| *have != want) else {
        return Ok(true);
    };
    let unrecoverable = |step: &str, e: anyhow::Error| {
        anyhow::Error::from(crate::error::RecoverableError::with_hint(
            format!(
                "the derived vector store holds {have}-wide vectors and the embedder makes \
                 {want}-wide ones, and it could not be recreated ({step}: {e})"
            ),
            "Fix the cause and run reindex again; the store is recreated at the embedder's size.",
        ))
    };
    vectors::forget_model(sidecar, store_id).map_err(|e| unrecoverable("forgetting markers", e))?;
    store
        .recreate(want)
        .await
        .map_err(|e| unrecoverable("recreating the store", e))?;
    Ok(true)
}

/// Best-effort write of the derived phase's progress row into the sidecar. Never propagates, as
/// a diagnostic must not fail the run it describes.
fn publish_sidecar_progress(sidecar: &Connection, p: &ReindexProgress) {
    if let Err(e) = reindex_progress::publish(sidecar, p) {
        tracing::warn!("publishing derived progress failed: {e}");
    }
}

/// Outcome of an opportunistic, non-blocking incremental derived-vector sync.
#[derive(Debug, Clone, PartialEq)]
pub enum AutoDerivedSyncOutcome {
    /// The sync acquired the single-flight lock and ran to completion.
    Ran(DerivedEmbedReport),
    /// The checkout has not opted in to the derived index (or is no usable git checkout).
    SkippedNotOptedIn,
    /// No derived vector store (or embedder, via checkout entrypoints) is configured.
    SkippedNotConfigured,
    /// Another sync holds the vectors lock ([`WhenBusy::Skip`]), or one already waits for it and
    /// covers this caller's writes ([`WhenBusy::Queue`]).
    SkippedAlreadyRunning,
    /// The vectors lock could not be taken for a reason other than a holder; a background sync
    /// never runs unlocked.
    SkippedLockUnavailable(String),
}

/// What an incremental sync does while another one holds the vectors lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhenBusy {
    /// Answer [`AutoDerivedSyncOutcome::SkippedAlreadyRunning`] at once: a person waits for the
    /// command.
    Skip,
    /// Wait for the holder, unless another sync waits already: the holder has read the checkout,
    /// so the write that started this sync is not in its run.
    Queue,
}

/// What the embed loop does when the embedder does not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnDeadEmbedder {
    /// Go through every batch and name each chunk that got no vector: an explicit `reindex`. After a
    /// failed probe the rest of that batch is named and not sent.
    TryAll,
    /// Stop at a failed dimension probe, or at a batch with no vector when the embedder does not
    /// answer a probe either: a sync that nobody watches would hold the vectors lock for the retries
    /// and timeouts of every other batch. The chunks keep no marker, so the next sync takes them up.
    /// A batch of texts that the embedder refuses does not stop it, or the chunks after them would
    /// never get a vector.
    Stop,
}

/// Read the derived index fresh on a blocking thread (holding no catalog lock) and compose each
/// chunk's embed input.
async fn read_embed_items(
    project: &CurrentProject,
) -> anyhow::Result<(std::path::PathBuf, Vec<Item>)> {
    super::get_derived::read_fresh(project, |fresh| {
        let chunks = query::chunks_for_embed(&fresh.conn)?;
        let titles: HashMap<String, Option<String>> = query::documents(&fresh.conn)?
            .into_iter()
            .map(|d| (d.rel_path, d.title))
            .collect();
        let items = embed_items(&fresh.root, chunks, &titles);
        Ok((fresh.root, items))
    })
    .await
}

/// Embed `items` into `factory`'s store for `root` while holding `vectors_lock` (when acquired),
/// updating sidecar markers, pruning stale vectors, and publishing/clearing the sidecar progress
/// row. Shared by the explicit [`run`] and the automatic [`run_incremental`].
async fn embed_with_lock(
    factory: &dyn DerivedVectorsFactory,
    root: &Path,
    items: &[Item],
    svc: &EmbeddingService,
    reembed: bool,
    on_dead_embedder: OnDeadEmbedder,
    vectors_lock: Option<VectorsLock>,
) -> anyhow::Result<DerivedEmbedReport> {
    let store = factory.for_checkout(root)?;
    let store_id = store.store_id();
    let model_key = svc.model_key().map_or("", |k| k.as_str()).to_owned();
    let mut sidecar = vectors::open_in(root)?;
    let mut report = DerivedEmbedReport {
        chunks: items.len(),
        ..DerivedEmbedReport::default()
    };
    let embedder_answers =
        recover_dimension(store.as_ref(), &mut sidecar, &store_id, svc, &mut report).await?;
    // Every chunk this store may hold a vector for, under any model: the markers are keyed by
    // `(chunk_id, store_id)`, so a chunk that died under an older model has a marker only here.
    let mut candidates = vectors::marked_ids(&sidecar, &store_id)?;
    // The store's ids, listed once per run, for both halves of the check: the markers whose vector
    // is gone (here) and the vectors whose chunk is gone (after the loop). A vector is stored
    // before its marker, so a marker without a vector means that the store lost it: a checkout
    // moved to another machine, a reset volume. Forgotten, its chunk is embedded again below.
    match store.stored_ids().await {
        Ok(ids) => {
            let stored: HashSet<String> = ids.into_iter().collect();
            let lost: Vec<String> = candidates.difference(&stored).cloned().collect();
            if !lost.is_empty() {
                tracing::warn!(
                    "the derived vector store holds no vector for {} marked chunk(s): forgetting \
                     their markers",
                    lost.len()
                );
                vectors::forget(&mut sidecar, &store_id, &lost)?;
            }
            candidates = stored;
        }
        // First: the last error is the cause that a stopped embed names below.
        Err(e) => report.errors.insert(
            0,
            format!("the store's vector ids were not listed, so its markers were not checked: {e}"),
        ),
    }
    let marked = vectors::markers(&sidecar, &store_id, &model_key)?;

    // `reembed=true` ignores every marker: the escape for a marker that lies.
    let todo: Vec<&Item> = items
        .iter()
        .filter(|item| reembed || marked.get(&item.chunk_id) != Some(&item.input_hash))
        .collect();
    report.up_to_date = items.len() - todo.len();

    // The progress row: dead rows pruned, published before the
    // first embed, throttled in the loop, cleared when the loop and its writes are over.
    let pid = std::process::id();
    let started_ms = reindex_progress::now_ms();
    let total = u32::try_from(items.len()).unwrap_or(u32::MAX);
    let progress_row = |done: u32, at: i64| ReindexProgress {
        pid,
        started_ms,
        heartbeat_ms: at,
        done,
        total,
        scope: PROGRESS_SCOPE.to_string(),
    };
    if let Err(e) = reindex_progress::prune_dead(&sidecar) {
        tracing::warn!("pruning dead derived progress rows failed: {e}");
    }
    let mut done = u32::try_from(report.up_to_date).unwrap_or(u32::MAX);
    let mut last_published_ms = started_ms;
    publish_sidecar_progress(&sidecar, &progress_row(done, started_ms));

    // Nothing from here to the clear below returns early, so the row never outlives the loop.
    let mut unwritten: Vec<(&Item, Vec<f32>, bool)> = Vec::new();
    let mut stopped_on_dimension = false;
    let stop_when_dead = on_dead_embedder == OnDeadEmbedder::Stop;
    let mut embedder_dead = stop_when_dead && !embedder_answers;
    for window in todo.chunks(UPSERT_BATCH) {
        if embedder_dead {
            break;
        }
        let inputs: Vec<(Option<&str>, &str)> = window
            .iter()
            .map(|item| (item.title.as_deref(), item.text.as_str()))
            .collect();
        // `reembed=true` skips the cache read; the fresh vector still refreshes the row.
        let batch_results = svc.embed_artifacts_batch_cached(&inputs, !reembed).await;
        let errors_before = report.errors.len();
        for (item, embedded) in window.iter().zip(batch_results) {
            let CachedEmbed {
                vector, from_cache, ..
            } = embedded;
            match vector {
                Ok(vector) => unwritten.push((*item, vector, from_cache)),
                Err(e) => report
                    .errors
                    .push(format!("{}: embed failed: {e}", item.chunk_id)),
            }
            // Per item processed, failed ones included.
            done = done.saturating_add(1);
        }
        // A vector from the cache says nothing about the embedder.
        let failed = report.errors.len() > errors_before;
        let made_one = unwritten.iter().any(|(_, _, from_cache)| !from_cache);
        embedder_dead = stop_when_dead && failed && !made_one && !svc.answers().await;
        let refused = flush_batch(
            store.as_ref(),
            &mut sidecar,
            &store_id,
            &model_key,
            &mut unwritten,
            &mut report,
        )
        .await;
        // One cache transaction beside each store batch.
        let _ = svc.flush_cache();
        let now = reindex_progress::now_ms();
        if reindex_progress::should_publish(last_published_ms, now) {
            last_published_ms = now;
            publish_sidecar_progress(&sidecar, &progress_row(done, now));
        }
        if refused {
            stopped_on_dimension = true;
            break;
        }
    }
    if stopped_on_dimension {
        // First, so the sample of `errors` the output carries (the first few) holds it.
        report.errors.insert(
            0,
            format!(
                "the store refused a batch for its vector size (the embedder makes {}-wide vectors): \
                 stopped after one batch, so no marker was recorded for the rest; rerun reindex to \
                 recreate the store at the embedder's size",
                svc.embedder.dimensions()
            ),
        );
    }
    let left = todo.len() - (report.embedded + report.from_cache).min(todo.len());
    if embedder_dead && left > 0 {
        // First, for the same reason as above, and with the cause: an embedder that refuses the key
        // or does not know the model ends here too.
        let cause = report.errors.last().cloned().unwrap_or_default();
        report.errors.insert(
            0,
            format!(
                "the embedder gives no vectors: stopped, and {left} chunk(s) wait for the next \
                 sync; the last error: {cause}"
            ),
        );
    }
    let _ = svc.flush_cache();

    // The vectors of every chunk, under any model, that is no longer live: all that the store held
    // when the run began, marked or not (an upsert whose marker write failed), or the marked ones
    // when it could not be listed. This run stores live chunks only. The markers go only once the
    // store has dropped the vectors, so a failed remove is retried next run.
    let live: HashSet<&str> = items.iter().map(|item| item.chunk_id.as_str()).collect();
    let mut stale: Vec<String> = candidates
        .into_iter()
        .filter(|id| !live.contains(id.as_str()))
        .collect();
    stale.sort();
    if !stale.is_empty() {
        match store.remove(&stale).await {
            Ok(()) => {
                report.removed = stale.len();
                if let Err(e) = vectors::forget(&mut sidecar, &store_id, &stale) {
                    report.errors.push(format!(
                        "the markers of {} removed chunk(s) were not forgotten: {e}",
                        stale.len()
                    ));
                }
            }
            Err(e) => report.errors.push(format!(
                "{} stale derived vector(s) not removed: {e}",
                stale.len()
            )),
        }
    }

    if let Err(e) = reindex_progress::clear(&sidecar, pid) {
        tracing::warn!("clearing derived progress row failed: {e}");
    }
    // Read after the loop: the cache file opens at the first lookup, so a failed open shows now.
    report.cache = svc.cache_status();
    drop(vectors_lock);
    Ok(report)
}

/// Embed the derived chunks of `project`'s checkout into its vector store.
///
/// The order is the contract: take the vectors lock, read the derived index fresh (a list read
/// before the lock would drop, as stale, a chunk that the sync before this one embedded), compose
/// each chunk's input, open the store and the sidecar, forget the markers whose vector the store no
/// longer holds, take the markers of this store under `svc`'s model key, embed every chunk whose
/// marker does not hold its input hash (all of them when `reembed`), write per [`UPSERT_BATCH`]
/// (store, then the batch's markers, then the vector cache), drop the vectors and markers of
/// chunks that are gone, and publish a progress row with `scope = "derived"` for the extent of the
/// embed loop.
///
/// An `Err` means the phase could not start (no store, an unreadable derived index, a store or a
/// sidecar that does not open, or a store whose vector size differs from the embedder's and could
/// not be brought to it). Once it has started, an embedder, store or sidecar failure is
/// named in `errors` and the phase goes on.
///
/// A service without a vector cache has no model key; its markers are kept under the empty key.
pub async fn run(
    ctx: &ToolContext,
    project: &CurrentProject,
    svc: &EmbeddingService,
    reembed: bool,
) -> anyhow::Result<DerivedEmbedReport> {
    let factory = ctx
        .derived_vectors
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("no derived vector store is configured"))?;

    // Acquire the single-flight vectors lock before opening `.codescout/derived.db.vectors` or
    // touching the vector store, and hold it until after `reindex_progress::clear`.
    let lock_root = project.git_root.clone();
    let vectors_lock =
        tokio::task::spawn_blocking(move || -> anyhow::Result<Option<VectorsLock>> {
            let lock_root = std::fs::canonicalize(&lock_root).unwrap_or(lock_root);
            let repo = match git2::Repository::open(&lock_root) {
                Ok(repo) => repo,
                Err(e) => {
                    tracing::warn!(
                        "derived vector reindex proceeding without vectors lock: git open failed: {e}"
                    );
                    return Ok(None);
                }
            };
            match try_acquire_vectors_lock(&repo, &lock_root, VECTORS_LOCK_WAIT) {
                VectorsLockAttempt::Acquired(lock) => Ok(Some(lock)),
                VectorsLockAttempt::Contended => Err(super::LibrarianRecoverableError::new(
                    VECTORS_LOCK_CONTENDED_MSG,
                )),
                VectorsLockAttempt::Unavailable(reason) => {
                    tracing::warn!(
                        "derived vector reindex proceeding without vectors lock: {reason}"
                    );
                    Ok(None)
                }
            }
        })
        .await??;

    let (root, items) = read_embed_items(project).await?;
    embed_with_lock(
        factory.as_ref(),
        &root,
        &items,
        svc,
        reembed,
        OnDeadEmbedder::TryAll,
        vectors_lock,
    )
    .await
}

/// Canonicalize `root` before resolving its enclosing git root so relative paths (e.g. `.` from
/// a subdirectory) and symlinks resolve to the canonical checkout root.
fn resolve_git_root(root: &Path) -> Option<std::path::PathBuf> {
    let canonical = std::fs::canonicalize(root).ok()?;
    crate::librarian::current_project::lookup_git_root(&canonical)
}

/// Automatic, single-flight, incremental derived-vector sync for `project`.
///
/// Checks checkout opt-in before touching any `.codescout/derived.db*` or `.lock` file, takes the
/// checkout's [`VectorsLock`] as `when_busy` says (it never runs unlocked), and runs an incremental
/// embed (`reembed = false`, reusing the C3 vector cache and skipping already-marked `up_to_date`
/// chunks) that stops when the embedder does not answer ([`OnDeadEmbedder::Stop`]).
///
/// The checkout is read after the lock is held: [`queue_for_vectors_lock`] rests on that order.
pub async fn run_incremental(
    ctx: &ToolContext,
    project: &CurrentProject,
    svc: &EmbeddingService,
    when_busy: WhenBusy,
) -> anyhow::Result<AutoDerivedSyncOutcome> {
    let opt_root = project.git_root.clone();
    let opted = tokio::task::spawn_blocking(move || {
        let canonical = std::fs::canonicalize(&opt_root).unwrap_or(opt_root);
        crate::librarian::derived::guard::opted_in(&canonical)
    })
    .await?;
    match opted {
        Ok(true) => {}
        Ok(false) => return Ok(AutoDerivedSyncOutcome::SkippedNotOptedIn),
        Err(e) => {
            tracing::warn!(
                root = %project.git_root.display(),
                error = %format!("{e:#}"),
                "automatic derived-vector sync skipped: opt-in check failed"
            );
            return Ok(AutoDerivedSyncOutcome::SkippedNotOptedIn);
        }
    }

    let Some(factory) = ctx.derived_vectors.as_ref() else {
        return Ok(AutoDerivedSyncOutcome::SkippedNotConfigured);
    };

    let lock_root = project.git_root.clone();
    let attempt = tokio::task::spawn_blocking(move || {
        let canonical = match std::fs::canonicalize(&lock_root) {
            Ok(p) => p,
            Err(e) => {
                return VectorsLockAttempt::Unavailable(format!(
                    "checkout root cannot be resolved: {}",
                    e.kind()
                ));
            }
        };
        let repo = match git2::Repository::open(&canonical) {
            Ok(repo) => repo,
            Err(e) => {
                return VectorsLockAttempt::Unavailable(format!("git open failed: {e}"));
            }
        };
        match when_busy {
            WhenBusy::Skip => try_acquire_vectors_lock(&repo, &canonical, Duration::ZERO),
            WhenBusy::Queue => queue_for_vectors_lock(&repo, &canonical),
        }
    })
    .await?;

    let vectors_lock = match attempt {
        VectorsLockAttempt::Acquired(lock) => lock,
        VectorsLockAttempt::Contended => return Ok(AutoDerivedSyncOutcome::SkippedAlreadyRunning),
        VectorsLockAttempt::Unavailable(reason) => {
            tracing::debug!(
                root = %project.git_root.display(),
                reason = %reason,
                "automatic derived-vector sync skipped: vectors lock unavailable"
            );
            return Ok(AutoDerivedSyncOutcome::SkippedLockUnavailable(reason));
        }
    };

    svc.rearm_cache();
    let _flush_on_exit = svc.flush_on_drop();

    let (root, items) = read_embed_items(project).await?;
    let report = embed_with_lock(
        factory.as_ref(),
        &root,
        &items,
        svc,
        false,
        OnDeadEmbedder::Stop,
        Some(vectors_lock),
    )
    .await?;
    Ok(AutoDerivedSyncOutcome::Ran(report))
}

/// Best-effort [`run_incremental`] for the checkout of `root` using an explicit [`LibrarianEnv`](crate::librarian::LibrarianEnv).
///
/// Checks checkout opt-in cheaply before building a [`ToolContext`] so non-opted-in checkouts pay
/// zero embedder or vector-store startup cost. Never fails the caller: startup or runtime errors
/// are logged via `tracing::warn!` and converted to `None`.
pub async fn sync_checkout_with_env(
    root: &Path,
    env: &crate::librarian::LibrarianEnv,
    when_busy: WhenBusy,
) -> Option<AutoDerivedSyncOutcome> {
    let opt_root = root.to_path_buf();
    let opted =
        tokio::task::spawn_blocking(move || -> anyhow::Result<Option<std::path::PathBuf>> {
            let Some(git_root) = resolve_git_root(&opt_root) else {
                return Ok(None);
            };
            if crate::librarian::derived::guard::opted_in(&git_root)? {
                Ok(Some(git_root))
            } else {
                Ok(None)
            }
        })
        .await;
    let git_root = match opted {
        Ok(Ok(Some(git_root))) => git_root,
        Ok(Ok(None)) => return Some(AutoDerivedSyncOutcome::SkippedNotOptedIn),
        Ok(Err(e)) => {
            tracing::warn!(
                root = %root.display(),
                error = %format!("{e:#}"),
                "background derived-vector sync skipped: opt-in check failed"
            );
            return None;
        }
        Err(e) => {
            tracing::warn!(
                root = %root.display(),
                error = %e,
                "background derived-vector sync skipped: opt-in task failed"
            );
            return None;
        }
    };

    if env
        .embed_model
        .as_deref()
        .is_none_or(|m| m.trim().is_empty())
    {
        return Some(AutoDerivedSyncOutcome::SkippedNotConfigured);
    }

    let mut checkout_env = env.clone();
    checkout_env.cwd = Some(git_root);
    let ctx = match crate::cli::open_ctx_with(&checkout_env).await {
        Ok(ctx) => ctx,
        Err(e) => {
            tracing::warn!(
                root = %root.display(),
                error = %format!("{e:#}"),
                "background derived-vector sync skipped: context setup failed"
            );
            return None;
        }
    };
    let Some(project) = ctx.current_project.as_deref() else {
        return Some(AutoDerivedSyncOutcome::SkippedNotOptedIn);
    };
    let Some(svc) = ctx.embedding.as_deref() else {
        return Some(AutoDerivedSyncOutcome::SkippedNotConfigured);
    };
    match run_incremental(&ctx, project, svc, when_busy).await {
        Ok(outcome) => Some(outcome),
        Err(e) => {
            tracing::warn!(
                root = %root.display(),
                error = %format!("{e:#}"),
                "background derived-vector sync failed"
            );
            None
        }
    }
}

/// [`sync_checkout_with_env`] reading [`LibrarianEnv::from_env`](crate::librarian::LibrarianEnv::from_env).
pub async fn sync_checkout_from_env(
    root: &Path,
    when_busy: WhenBusy,
) -> Option<AutoDerivedSyncOutcome> {
    let env = crate::librarian::LibrarianEnv::from_env();
    sync_checkout_with_env(root, &env, when_busy).await
}

/// Resolve the eligible canonical git root for a detached background sync, or `None` when any
/// gate fails (`auto_reindex_enabled`, checkout opt-in, or an already-existing vectors sidecar).
fn eligible_background_sync_root(
    root: &Path,
    auto_reindex_enabled: bool,
) -> Option<std::path::PathBuf> {
    if !auto_reindex_enabled {
        return None;
    }
    let git_root = resolve_git_root(root)?;
    if !matches!(
        crate::librarian::derived::guard::opted_in(&git_root),
        Ok(true)
    ) {
        return None;
    }
    std::fs::symlink_metadata(vectors::vectors_in(&git_root))
        .is_ok_and(|meta| meta.file_type().is_file())
        .then_some(git_root)
}

/// Whether a write in `root` (by the CLI or by the MCP server) should spawn a detached
/// `codescout sync-derived-vectors` worker.
///
/// Mirrors `auto_reindex`'s `index-state.json` gate: the initial cold build is explicit via
/// `codescout index` or `librarian(action="reindex")`, while ongoing writes automatically keep
/// an already-initialized derived vectors sidecar fresh without surprising cold embed storms or
/// spawning background workers in normal test fixtures.
pub fn should_spawn_background_sync(root: &Path, auto_reindex_enabled: bool) -> bool {
    eligible_background_sync_root(root, auto_reindex_enabled).is_some()
}

/// True when `exe` looks like the `codescout` CLI binary rather than a cargo test binary in
/// `target/.../deps/codescout-<hash>`.
fn is_cli_binary(exe: &Path) -> bool {
    let stem_is_codescout = exe
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s == "codescout");
    let in_deps = exe
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .is_some_and(|s| s == "deps");
    stem_is_codescout && !in_deps
}

/// Fire-and-forget spawn of `codescout sync-derived-vectors --project <git_root>` with null
/// stdin/stdout/stderr so callers (including `Command::output()` and shell pipelines) never block
/// waiting on inherited pipes ([`worker_command`]).
///
/// No-ops unless [`should_spawn_background_sync`] holds and `self_exe()` is the `codescout` CLI
/// binary. Spawn errors are logged at `debug` level and never fail the caller. Returns whether a
/// worker started.
pub fn spawn_background_sync(root: &Path) -> bool {
    let enabled = std::env::var_os(crate::agent::auto_reindex::DISABLE_ENV).is_none();
    let Some(git_root) = eligible_background_sync_root(root, enabled) else {
        return false;
    };
    let exe = match crate::util::self_exe::self_exe() {
        Ok(exe) if is_cli_binary(&exe) => exe,
        Ok(exe) => {
            tracing::debug!(
                exe = %exe.display(),
                "skipping detached derived-vector sync: running binary is not the codescout CLI"
            );
            return false;
        }
        Err(e) => {
            tracing::debug!(error = %e, "skipping detached derived-vector sync: self_exe failed");
            return false;
        }
    };
    match worker_command(&exe, &git_root).spawn() {
        Ok(mut child) => {
            // The MCP server lives on after the worker: without a `wait` each worker would stay
            // behind as a zombie. A CLI call exits first, and init reaps its worker.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            true
        }
        Err(e) => {
            tracing::debug!(
                root = %git_root.display(),
                error = %e,
                "failed to spawn detached derived-vector sync"
            );
            false
        }
    }
}

/// The command of a background worker for the checkout at `git_root`: null stdio and [`detach`]. It
/// keeps the caller's working directory: a relative path in the environment (`LIBRARIAN_DB`) means
/// the same file for both.
fn worker_command(exe: &Path, git_root: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("sync-derived-vectors")
        .arg("--project")
        .arg(git_root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    detach(&mut cmd);
    cmd
}

/// Cut what a background worker would inherit from its caller besides stdio: the process group, so
/// a Ctrl-C or a group kill meant for the caller does not end the sync, and every other open file,
/// so an `flock` that the caller's shell holds is not kept until the sync ends.
#[cfg(unix)]
fn detach(cmd: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    cmd.process_group(0);
    crate::platform::close_inherited_fds_on_exec(cmd);
}

#[cfg(not(unix))]
fn detach(_cmd: &mut std::process::Command) {}

/// The derived phase of one umbrella member: the member's name and what [`run`] did there.
/// Serialised flat, so an entry reads as `{"checkout": <name>, "chunks": …, "errors": …}`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct MemberEmbedReport {
    pub checkout: String,
    #[serde(flatten)]
    pub report: DerivedEmbedReport,
}

/// What the derived phase did at scope `umbrella` (E5c-R4): one entry per opted-in member, in
/// member order, and the names of the members that have not opted in (they are not embedded).
/// `errors` is empty except when the members could not be listed at all (an opt-in that git
/// cannot read); it is then the only content, and absent from the output otherwise.
#[derive(Debug, Default, Clone, PartialEq, serde::Serialize)]
pub struct UmbrellaEmbedReport {
    pub members: Vec<MemberEmbedReport>,
    pub not_opted_in: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
}

/// The derived phase over every opted-in member of the session's umbrella, one after another (the
/// embedder is the bottleneck, so there is nothing to win by overlapping them).
///
/// `None` when there is no current project or no member has opted in: the output is then the old
/// phase's alone. A member whose phase cannot start is its entry's `errors`; the others still
/// run. Each member is run as a project of its own, rooted at its git root: a linked-worktree
/// session's own checkout is already the member ([`derived_members`](super::scope::derived_members)).
/// No catalog lock is held here or across a member's run.
pub async fn run_umbrella(
    ctx: &ToolContext,
    svc: &EmbeddingService,
    reembed: bool,
) -> Option<UmbrellaEmbedReport> {
    let current = ctx.current_project.as_deref()?;
    let members = match super::scope::derived_members(ctx, super::scope::Scope::Umbrella) {
        Ok(members) => members,
        Err(e) => {
            return Some(UmbrellaEmbedReport {
                errors: vec![format!("the derived embed did not run: {e}")],
                ..UmbrellaEmbedReport::default()
            })
        }
    };
    if members.checkouts.is_empty() {
        return None;
    }
    let mut out = UmbrellaEmbedReport {
        not_opted_in: members.not_opted_in,
        ..UmbrellaEmbedReport::default()
    };
    for member in members.checkouts {
        let project = CurrentProject {
            abs_path: member.git_root.clone(),
            git_root: member.git_root.clone(),
            main_root: None,
            umbrella: current.umbrella.clone(),
        };
        let report = run(ctx, &project, svc, reembed)
            .await
            .unwrap_or_else(|e| DerivedEmbedReport::did_not_run(&e));
        out.members.push(MemberEmbedReport {
            checkout: crate::librarian::derived::fanout::checkout_name(&member.git_root),
            report,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::derived::chunk::embed_input_hash;
    use crate::librarian::derived::testkit::{committed_checkout, git, linked_worktree, opted_in};
    use crate::librarian::derived::vectors;
    use crate::librarian::derived_vectors::test_support::{
        InMemoryDerivedFactory, InMemoryDerivedStore,
    };
    use crate::librarian::derived_vectors::{DerivedVector, DerivedVectorStore};
    use crate::librarian::embedding::test_support::CountingEmbedder;
    use crate::librarian::tools::testfixture::plain;
    use crate::librarian::tools::TestToolContextBuilder;
    use crate::librarian::vector_cache::VectorCache;
    use crate::librarian::workspace::Root;
    use serde_json::{json, Value};
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    /// The store id of [`InMemoryDerivedStore`].
    const IN_MEMORY: &str = "in-memory";

    const NOTES: &str = "---\ntitle: Notes\n---\n\n# Notes\n\nalpha paragraph\n\n\
                         ## Second section\n\nbeta paragraph\n";

    /// A document with `entries` short entries and one long last entry. LOAD-BEARING: the long
    /// entry is above the chunk budget, so its continuation chunk opens without a heading and
    /// takes the prefix arm of `compose`, the one arm that reads the working-tree entry titles.
    fn ledger(entries: usize) -> String {
        let mut s = String::from("---\ntitle: Ledger\n---\n\n# Ledger\n\n");
        for n in 1..=entries {
            s.push_str(&format!(
                "## F-{n} — entry number {n}\n\nbody of entry {n}\n\n"
            ));
        }
        s.push_str(&format!(
            "## F-{} — the long entry\n\n{}",
            entries + 1,
            "aaaa bbbb cccc dddd eeee\n".repeat(120)
        ));
        s
    }

    fn service(
        emb: &Arc<CountingEmbedder>,
        cache: &Arc<VectorCache>,
        model: &str,
    ) -> EmbeddingService {
        EmbeddingService::new(emb.clone()).with_vector_cache(model, cache.clone())
    }

    /// A context that reads `project`'s derived index, with an embedder and, when given, the
    /// derived store: every embed the counting embedder sees is the derived phase's.
    fn ctx_for(
        project: crate::librarian::current_project::CurrentProject,
        svc: EmbeddingService,
        store: Option<Arc<dyn DerivedVectorStore>>,
    ) -> ToolContext {
        let mut b = TestToolContextBuilder::new()
            .with_root(Root {
                name: "r".into(),
                path: project.git_root.clone(),
            })
            .with_current_project(Arc::new(project))
            .with_embedding(Arc::new(svc));
        if let Some(store) = store {
            b = b.with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(store)));
        }
        b.build()
    }

    struct Fx {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        emb: Arc<CountingEmbedder>,
        cache: Arc<VectorCache>,
        store: Arc<InMemoryDerivedStore>,
        ctx: ToolContext,
    }

    fn fx_with(store: InMemoryDerivedStore, entries: usize) -> Fx {
        let ledger = ledger(entries);
        let (tmp, root) = opted_in(&[("docs/notes.md", NOTES), ("docs/ledger.md", &ledger)]);
        let emb = CountingEmbedder::new(4);
        let cache = Arc::new(VectorCache::in_memory());
        let store = Arc::new(store);
        let ctx = ctx_for(
            plain(&root),
            service(&emb, &cache, "test-model"),
            Some(store.clone()),
        );
        Fx {
            _tmp: tmp,
            root,
            emb,
            cache,
            store,
            ctx,
        }
    }

    fn fx() -> Fx {
        fx_with(InMemoryDerivedStore::new(), 2)
    }

    impl Fx {
        /// `reindex` at `args`, and its `derived_embed` field.
        async fn derived(&self, args: Value) -> Value {
            let v = super::super::reindex::call(&self.ctx, args).await.unwrap();
            v.get("derived_embed")
                .cloned()
                .unwrap_or_else(|| panic!("no derived_embed field: {v}"))
        }

        fn model_key(&self) -> String {
            self.ctx
                .embedding
                .as_ref()
                .unwrap()
                .model_key()
                .unwrap()
                .as_str()
                .to_owned()
        }

        /// The chunk ids of the derived index that have content to embed: the oracle, read with
        /// SQL straight from `derived.db`, not through the phase's own reader.
        fn live(&self) -> BTreeSet<String> {
            live_of(&self.root)
        }

        fn markers(&self, store_id: &str, model_key: &str) -> BTreeMap<String, String> {
            markers_of(&self.root, store_id, model_key)
        }

        fn stored(&self) -> BTreeSet<String> {
            self.store.chunk_ids().into_iter().collect()
        }

        /// The same checkout, embedder and store with an empty vector cache, so that a chunk that is
        /// embedded again is an embed call.
        fn forget_cache(&mut self) {
            self.cache = Arc::new(VectorCache::in_memory());
            self.ctx = ctx_for(
                plain(&self.root),
                service(&self.emb, &self.cache, "test-model"),
                Some(self.store.clone()),
            );
        }
    }

    fn live_of(root: &Path) -> BTreeSet<String> {
        let fresh = crate::librarian::derived::reader::open_fresh(root).unwrap();
        let mut stmt = fresh
            .conn
            .prepare("SELECT chunk_id, content FROM chunk")
            .unwrap();
        let rows: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        rows.into_iter()
            .filter(|(_, content)| !content.trim().is_empty())
            .map(|(id, _)| id)
            .collect()
    }

    fn markers_of(root: &Path, store_id: &str, model_key: &str) -> BTreeMap<String, String> {
        let conn = vectors::open_in(root).unwrap();
        vectors::markers(&conn, store_id, model_key)
            .unwrap()
            .into_iter()
            .collect()
    }

    fn n(v: &Value, key: &str) -> usize {
        v[key]
            .as_u64()
            .unwrap_or_else(|| panic!("`{key}` is not a count: {v}")) as usize
    }

    fn errors(v: &Value) -> Vec<String> {
        v["errors"]
            .as_array()
            .unwrap_or_else(|| panic!("no errors array: {v}"))
            .iter()
            .map(|e| e.as_str().unwrap().to_owned())
            .collect()
    }

    fn project_args() -> Value {
        json!({"scope": "project"})
    }

    #[tokio::test]
    async fn the_first_run_embeds_every_chunk_and_records_markers() {
        let fx = fx();
        let d = fx.derived(project_args()).await;
        let live = fx.live();
        assert!(
            live.len() >= 5,
            "the fixture must hold several chunks: {live:?}"
        );
        assert_eq!(n(&d, "chunks"), live.len(), "{d}");
        assert_eq!(n(&d, "embedded"), live.len(), "{d}");
        assert_eq!(n(&d, "from_cache"), 0, "{d}");
        assert_eq!(n(&d, "up_to_date"), 0, "{d}");
        assert_eq!(n(&d, "removed"), 0, "{d}");
        assert!(errors(&d).is_empty(), "{d}");
        assert_eq!(fx.emb.calls(), live.len());
        assert_eq!(fx.stored(), live, "every chunk has a vector in the store");
        let markers = fx.markers(IN_MEMORY, &fx.model_key());
        assert_eq!(
            markers.keys().cloned().collect::<BTreeSet<_>>(),
            live,
            "every landed vector has its marker"
        );
        // R2: the continuation of the long entry carries the title its heading has in the
        // working-tree file, not a bare token.
        assert!(
            fx.emb
                .seen()
                .iter()
                .any(|t| t.contains("\n\nF-3 — the long entry\n\naaaa")),
            "a mid-entry chunk embeds with its entry's title: {:?}",
            fx.emb.seen()
        );
    }

    /// A blank chunk (the empty section before a body's first heading) is never an embed input,
    /// and the chunks after it still land: the embedder bails a whole batch on one empty input.
    // mutation: stop skipping the blank chunk in `embed_items`.
    #[tokio::test]
    async fn a_blank_chunk_is_never_sent_to_the_embedder_and_the_rest_still_land() {
        let fx = fx();
        let d = fx.derived(project_args()).await;
        let fresh = crate::librarian::derived::reader::open_fresh(&fx.root).unwrap();
        let contents: Vec<String> = fresh
            .conn
            .prepare("SELECT content FROM chunk")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let blank = contents.iter().filter(|c| c.trim().is_empty()).count();
        assert!(
            blank >= 1,
            "the fixture must hold a blank chunk, or this test proves nothing: {contents:?}"
        );
        assert!(
            fx.emb.seen().iter().all(|t| !t.trim().is_empty()),
            "a blank text reached the embedder: {:?}",
            fx.emb.seen()
        );
        assert_eq!(n(&d, "embedded"), contents.len() - blank, "{d}");
        assert_eq!(fx.stored(), fx.live());
    }

    #[tokio::test]
    async fn a_second_run_embeds_nothing() {
        let fx = fx();
        fx.derived(project_args()).await;
        let calls = fx.emb.calls();
        let batches = fx.store.upsert_batches().len();

        let d = fx.derived(project_args()).await;
        let live = fx.live();
        assert_eq!(n(&d, "up_to_date"), live.len(), "{d}");
        assert_eq!(n(&d, "chunks"), live.len(), "{d}");
        assert_eq!(n(&d, "embedded"), 0, "{d}");
        assert_eq!(n(&d, "from_cache"), 0, "{d}");
        assert_eq!(fx.emb.calls(), calls, "the embedder is not called again");
        assert_eq!(
            fx.store.upsert_batches().len(),
            batches,
            "nothing is written to the store again"
        );
    }

    #[tokio::test]
    async fn a_chunk_the_cache_holds_is_not_sent_to_the_embedder() {
        let fx = fx();
        // The input of the first chunk of `docs/notes.md`: no entry token, so its embedded text is
        // its content, under the document's title.
        let (title, content): (Option<String>, String) = {
            let fresh = crate::librarian::derived::reader::open_fresh(&fx.root).unwrap();
            let mut stmt = fresh
                .conn
                .prepare(
                    "SELECT d.title, c.content FROM chunk c JOIN document d \
                     ON d.rel_path = c.rel_path WHERE c.rel_path = 'docs/notes.md' \
                     AND c.entry_token IS NULL ORDER BY c.chunk_ix",
                )
                .unwrap();
            let rows: Vec<(Option<String>, String)> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            rows.into_iter()
                .find(|(_, content)| !content.trim().is_empty())
                .expect("precondition: notes.md has a chunk with content")
        };
        let key = fx
            .ctx
            .embedding
            .as_ref()
            .unwrap()
            .model_key()
            .unwrap()
            .clone();
        let hash = embed_input_hash(title.as_deref(), &content);
        assert!(fx.cache.stage(&key, &hash, &[0.0, 1.0, 0.0, 0.0]));
        assert_eq!(fx.cache.flush().stored, 1);

        let d = fx.derived(project_args()).await;
        let live = fx.live();
        assert_eq!(n(&d, "from_cache"), 1, "{d}");
        assert_eq!(n(&d, "embedded"), live.len() - 1, "{d}");
        assert_eq!(
            fx.emb.calls(),
            live.len() - 1,
            "the cached chunk never reaches the embedder"
        );
        assert_eq!(fx.stored(), live);
        assert_eq!(
            fx.markers(IN_MEMORY, &fx.model_key()).len(),
            live.len(),
            "a vector the cache supplied is marked too"
        );
    }

    #[tokio::test]
    async fn an_edited_document_re_embeds_only_its_changed_chunks_and_removes_the_stale_ones() {
        let fx = fx();
        fx.derived(project_args()).await;
        let before = fx.stored();

        let edited = NOTES.replace("beta paragraph", "gamma paragraph, rewritten");
        std::fs::write(fx.root.join("docs/notes.md"), edited).unwrap();
        git(
            &fx.root,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "--quiet",
                "-am",
                "edit",
            ],
        );

        let d = fx.derived(project_args()).await;
        let after = fx.live();
        let stale: BTreeSet<String> = before.difference(&after).cloned().collect();
        let fresh: BTreeSet<String> = after.difference(&before).cloned().collect();
        assert!(
            !stale.is_empty(),
            "precondition: the edit changed a chunk id"
        );
        assert!(n(&d, "removed") >= 1, "{d}");
        assert_eq!(n(&d, "removed"), stale.len(), "{d}");
        assert_eq!(
            n(&d, "embedded"),
            fresh.len(),
            "only the changed chunks: {d}"
        );
        assert_eq!(n(&d, "up_to_date"), after.len() - fresh.len(), "{d}");
        assert_eq!(fx.stored(), after, "the store no longer holds the old ids");
        assert!(
            fx.markers(IN_MEMORY, &fx.model_key())
                .keys()
                .all(|id| after.contains(id)),
            "no marker outlives its chunk"
        );
    }

    // mutation: build the stale set from the markers alone, or drop the store's own ids from it.
    #[tokio::test]
    async fn a_vector_with_no_marker_and_no_live_chunk_is_removed() {
        let fx = fx();
        fx.derived(project_args()).await;
        let live = fx.live();
        // An upsert that landed while its marker write failed: a vector the sidecar does not name.
        fx.store
            .upsert(&[DerivedVector {
                chunk_id: "orphan-chunk",
                rel_path: "docs/gone.md",
                vector: &[0.0, 1.0, 0.0, 0.0],
            }])
            .await
            .unwrap();
        assert!(fx.stored().contains("orphan-chunk"), "precondition");
        assert!(
            !fx.markers(IN_MEMORY, &fx.model_key())
                .contains_key("orphan-chunk"),
            "precondition: no marker"
        );

        let d = fx.derived(project_args()).await;

        assert_eq!(n(&d, "removed"), 1, "{d}");
        assert_eq!(
            fx.stored(),
            live,
            "the orphan is gone, every live chunk kept"
        );
    }

    /// The store lost every vector (a checkout moved to another machine, a reset volume) while the
    /// sidecar kept its markers: a plain reindex embeds every chunk again.
    // mutation: drop the `vectors::forget` of the lost markers, or run it after `markers` is read.
    #[tokio::test]
    async fn an_emptied_store_is_filled_again_without_reembed() {
        let mut fx = fx();
        fx.derived(project_args()).await;
        let live = fx.live();
        fx.store.remove(&fx.store.chunk_ids()).await.unwrap();
        assert!(fx.stored().is_empty(), "precondition: no vector");
        assert_eq!(
            fx.markers(IN_MEMORY, &fx.model_key()).len(),
            live.len(),
            "precondition: every marker"
        );
        fx.forget_cache();

        let d = fx.derived(project_args()).await;

        assert_eq!(n(&d, "embedded"), live.len(), "{d}");
        assert_eq!(n(&d, "up_to_date"), 0, "{d}");
        assert_eq!(n(&d, "error_count"), 0, "{d}");
        assert_eq!(fx.stored(), live, "every chunk has its vector again");
    }

    /// The store holds the vectors of a few chunks (the writes after the move) and the sidecar the
    /// markers of all: a reindex embeds the missing ones only, and the vectors that are there are
    /// neither made nor written again. One vector with no marker and no live chunk hides a loss of
    /// one from a comparison of the two counts, so the ids decide.
    // mutation: forget every marker of the store; compare the counts and trust equal ones.
    #[tokio::test]
    async fn a_store_that_lost_some_vectors_gets_only_those_again() {
        let mut fx = fx();
        fx.derived(project_args()).await;
        let live = fx.live();
        assert!(live.len() >= 5, "precondition: several chunks");
        let ids: Vec<String> = live.iter().cloned().collect();
        for kept in [2, live.len() - 1] {
            let lost: BTreeSet<String> = ids[kept..].iter().cloned().collect();
            fx.store.remove(&ids[kept..]).await.unwrap();
            fx.store
                .upsert(&[DerivedVector {
                    chunk_id: "orphan-chunk",
                    rel_path: "docs/gone.md",
                    vector: &[0.0, 1.0, 0.0, 0.0],
                }])
                .await
                .unwrap();
            let batches = fx.store.upsert_batches().len();
            fx.forget_cache();

            let d = fx.derived(project_args()).await;

            assert_eq!(n(&d, "up_to_date"), kept, "{d}");
            assert_eq!(n(&d, "embedded"), lost.len(), "{d}");
            assert_eq!(n(&d, "removed"), 1, "the orphan only: {d}");
            let written: BTreeSet<String> = fx.store.upsert_batches()[batches..]
                .iter()
                .flatten()
                .cloned()
                .collect();
            assert_eq!(written, lost, "only the lost chunks are written");
            assert_eq!(fx.stored(), live);
            assert_eq!(
                fx.markers(IN_MEMORY, &fx.model_key())
                    .into_keys()
                    .collect::<BTreeSet<_>>(),
                live
            );
        }
    }

    /// One listing of the store serves both checks of a run: the markers with no vector and the
    /// vectors with no chunk.
    // mutation: list the store again for the stale vectors.
    #[tokio::test]
    async fn a_run_lists_the_store_once() {
        let fx = fx();
        fx.derived(project_args()).await;
        assert_eq!(fx.store.listings(), 1, "the first run");
        fx.derived(project_args()).await;
        assert_eq!(fx.store.listings(), 2, "a run with nothing to do");
    }

    /// A store that cannot list its ids says nothing about its vectors: the markers stand, nothing
    /// is embedded again, and the report names the failure.
    // mutation: read a failed listing as an empty store.
    #[tokio::test]
    async fn a_failed_listing_keeps_the_markers_and_is_named() {
        let fx = fx();
        fx.derived(project_args()).await;
        let markers = fx.markers(IN_MEMORY, &fx.model_key());
        fx.store.fail_listings();

        let d = fx.derived(project_args()).await;

        assert_eq!(n(&d, "up_to_date"), markers.len(), "{d}");
        assert_eq!(n(&d, "embedded"), 0, "{d}");
        assert_eq!(n(&d, "error_count"), 1, "{d}");
        assert!(errors(&d)[0].contains("were not listed"), "{d}");
        assert_eq!(fx.markers(IN_MEMORY, &fx.model_key()), markers);
    }

    #[tokio::test]
    async fn reembed_re_embeds_every_chunk_without_reading_the_cache() {
        let fx = fx();
        fx.derived(project_args()).await;
        let live = fx.live();
        assert!(
            fx.cache.len() >= live.len(),
            "precondition: the cache holds every chunk"
        );

        let d = fx
            .derived(json!({"scope": "project", "reembed": true}))
            .await;
        assert_eq!(n(&d, "embedded"), live.len(), "{d}");
        assert_eq!(n(&d, "from_cache"), 0, "{d}");
        assert_eq!(n(&d, "up_to_date"), 0, "{d}");
        assert_eq!(fx.emb.calls(), 2 * live.len());
    }

    /// The same checkout under a store it has never filled (a store id no marker names) and the
    /// same cache and embedder: the context, the store and what the reindex says.
    async fn rebuilt_run(fx: &Fx) -> (ToolContext, Arc<Named>, Value) {
        let store = Arc::new(Named {
            id: "derived_chunks_rebuilt",
            inner: InMemoryDerivedStore::new(),
        });
        let ctx = ctx_for(
            plain(&fx.root),
            service(&fx.emb, &fx.cache, "test-model"),
            Some(store.clone()),
        );
        let v = super::super::reindex::call(&ctx, project_args())
            .await
            .unwrap();
        (ctx, store, v["derived_embed"].clone())
    }

    /// A rebuilt store reuses the cache: the vectors of a store that was lost or replaced come from
    /// the cache the first run filled, so the embedder is not asked again and every chunk lands
    /// in the new store.
    ///
    /// Mutation: pass `false` as `read_cache` to `embed_artifact_cached`: every chunk is embedded
    /// again and `from_cache` is 0.
    #[tokio::test]
    async fn a_rebuilt_store_reuses_the_cache() {
        let fx = fx();
        let first = fx.derived(project_args()).await;
        let live = fx.live();
        assert!(live.len() >= 5, "fixture: several chunks");
        assert_eq!(n(&first, "embedded"), live.len(), "{first}");
        assert!(
            first.get("cache").is_none(),
            "a working cache is not named: {first}"
        );
        let calls = fx.emb.calls();

        let (_ctx, store, d) = rebuilt_run(&fx).await;

        assert_eq!(n(&d, "from_cache"), live.len(), "{d}");
        assert_eq!(n(&d, "embedded"), 0, "{d}");
        assert_eq!(n(&d, "error_count"), 0, "{d}");
        assert_eq!(fx.emb.calls(), calls, "a rebuild made an embed call: {d}");
        assert_eq!(
            store.inner.chunk_ids().into_iter().collect::<BTreeSet<_>>(),
            live,
            "every chunk lands in the rebuilt store"
        );
    }

    /// A vector that came from the cache is marked like any landed vector, so the next run finds
    /// every chunk up to date: it reads no cache, calls no embedder and writes no batch.
    ///
    /// Mutation: skip the marker of a `from_cache` item in `flush_batch`: the next run embeds
    /// (or reads the cache for) every chunk again and `up_to_date` is 0.
    #[tokio::test]
    async fn a_chunk_that_came_from_the_cache_is_up_to_date_on_the_next_run() {
        let fx = fx();
        fx.derived(project_args()).await;
        let live = fx.live();
        let (ctx, store, d) = rebuilt_run(&fx).await;
        assert_eq!(n(&d, "from_cache"), live.len(), "{d}");
        let calls = fx.emb.calls();
        let batches = store.inner.upsert_batches().len();

        let v = super::super::reindex::call(&ctx, project_args())
            .await
            .unwrap();
        let d = &v["derived_embed"];

        assert_eq!(n(d, "up_to_date"), live.len(), "{d}");
        assert_eq!(n(d, "embedded"), 0, "{d}");
        assert_eq!(n(d, "from_cache"), 0, "{d}");
        assert_eq!(fx.emb.calls(), calls, "{d}");
        assert_eq!(store.inner.upsert_batches().len(), batches, "no new batch");
    }

    /// The checkout of `fx`, its ledger embedded through a cache whose file is not a database.
    fn fx_over_a_cache_file(
        file: &Path,
    ) -> (
        tempfile::TempDir,
        PathBuf,
        Arc<VectorCache>,
        ToolContext,
        Arc<CountingEmbedder>,
    ) {
        let ledger = ledger(2);
        let (tmp, root) = opted_in(&[("docs/notes.md", NOTES), ("docs/ledger.md", &ledger)]);
        let emb = CountingEmbedder::new(4);
        let cache = Arc::new(VectorCache::open(file));
        let ctx = ctx_for(
            plain(&root),
            service(&emb, &cache, "test-model"),
            Some(Arc::new(InMemoryDerivedStore::new())),
        );
        (tmp, root, cache, ctx, emb)
    }

    /// A cache file that is not a database must not fail the reindex: every vector comes from the
    /// embedder, nothing else changes, the service reports the cache as unavailable (the server
    /// log carries the cause), and the file is left as it was.
    ///
    /// The status is read after the run: the open fails lazily, at the first lookup.
    #[tokio::test]
    async fn a_cache_that_cannot_open_never_fails_the_reindex_and_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir
            .path()
            .join(crate::librarian::vector_cache::VECTOR_CACHE_FILE);
        let garbage: Vec<u8> = (0..200u32).map(|i| (i * 7 + 3) as u8).collect();
        std::fs::write(&file, &garbage).unwrap();
        let (_tmp, root, _cache, ctx, emb) = fx_over_a_cache_file(&file);
        let live = live_of(&root);

        let v = super::super::reindex::call(&ctx, project_args())
            .await
            .expect("an unusable cache never fails the reindex");
        let d = &v["derived_embed"];

        assert_eq!(n(d, "embedded"), live.len(), "{d}");
        assert_eq!(n(d, "from_cache"), 0, "{d}");
        assert_eq!(n(d, "error_count"), 0, "{d}");
        assert_eq!(emb.calls(), live.len());
        assert_eq!(
            ctx.embedding.as_ref().unwrap().cache_status(),
            crate::librarian::vector_cache::CacheStatus::Unavailable
        );
        assert_eq!(d["cache"], "unavailable", "the caller is told: {d}");
        assert_eq!(
            std::fs::read(&file).unwrap(),
            garbage,
            "a corrupt cache file is left untouched"
        );
    }

    /// The server keeps one cache for its life, so a failed open must not stick: the next reindex
    /// tries again. Here the bad file is gone, so the retry opens a new one and fills it.
    #[tokio::test]
    async fn a_cache_that_failed_to_open_is_retried_by_the_next_reindex() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir
            .path()
            .join(crate::librarian::vector_cache::VECTOR_CACHE_FILE);
        std::fs::write(&file, vec![0x5a_u8; 200]).unwrap();
        let (_tmp, root, cache, ctx, _emb) = fx_over_a_cache_file(&file);
        let live = live_of(&root);
        super::super::reindex::call(&ctx, project_args())
            .await
            .unwrap();
        assert_eq!(
            ctx.embedding.as_ref().unwrap().cache_status(),
            crate::librarian::vector_cache::CacheStatus::Unavailable
        );

        std::fs::remove_file(&file).unwrap();
        super::super::reindex::call(&ctx, json!({"scope": "project", "reembed": true}))
            .await
            .unwrap();

        assert_eq!(
            ctx.embedding.as_ref().unwrap().cache_status(),
            crate::librarian::vector_cache::CacheStatus::On
        );
        assert_eq!(cache.len(), live.len(), "the retry filled the new file");
    }

    #[tokio::test]
    async fn a_failing_batch_leaves_no_marker_for_its_chunks() {
        // More chunks than one store batch, so the second upsert has chunks of its own.
        let fx = fx_with(InMemoryDerivedStore::failing_on_upsert(2), 70);
        let d = fx.derived(project_args()).await;
        let live = fx.live();
        let batch = crate::librarian::derived_vectors::UPSERT_BATCH;
        assert!(
            live.len() > batch,
            "precondition: two batches, got {}",
            live.len()
        );

        let batches = fx.store.upsert_batches();
        assert_eq!(batches[0].len(), batch);
        let first: BTreeSet<String> = batches[0].iter().cloned().collect();
        let markers = fx.markers(IN_MEMORY, &fx.model_key());
        assert_eq!(
            markers.keys().cloned().collect::<BTreeSet<_>>(),
            first,
            "markers only for the batch that landed"
        );
        assert!(!errors(&d).is_empty(), "the failed batch is reported: {d}");
        assert_eq!(
            n(&d, "error_count"),
            batches[1].len(),
            "one error per chunk of the failed batch: {d}"
        );
        assert_eq!(n(&d, "embedded"), batch, "{d}");

        // The rerun finishes the rest.
        let d = fx.derived(project_args()).await;
        assert!(errors(&d).is_empty(), "{d}");
        assert_eq!(n(&d, "up_to_date"), batch, "{d}");
        assert_eq!(
            n(&d, "embedded") + n(&d, "from_cache"),
            live.len() - batch,
            "{d}"
        );
        assert_eq!(fx.stored(), live);
        assert_eq!(
            fx.markers(IN_MEMORY, &fx.model_key())
                .keys()
                .cloned()
                .collect::<BTreeSet<_>>(),
            live
        );
    }

    #[tokio::test]
    async fn a_new_model_key_counts_nothing_as_up_to_date() {
        let fx = fx();
        fx.derived(project_args()).await;
        let live = fx.live();

        let other = service(&fx.emb, &fx.cache, "other-model");
        let project = fx.ctx.current_project.as_deref().unwrap();
        let r = run(&fx.ctx, project, &other, false).await.unwrap();
        assert_eq!(r.up_to_date, 0, "{r:?}");
        assert_eq!(
            r.embedded,
            live.len(),
            "the cache is keyed by model too: {r:?}"
        );
        let other_key = other.model_key().unwrap().as_str().to_owned();
        assert_eq!(
            fx.markers(IN_MEMORY, &other_key)
                .keys()
                .cloned()
                .collect::<BTreeSet<_>>(),
            live
        );
    }

    /// Every marker of `store_id`, whatever its model, read with SQL straight from the sidecar.
    fn all_markers_of(root: &Path, store_id: &str) -> BTreeSet<String> {
        let conn = vectors::open_in(root).unwrap();
        let mut stmt = conn
            .prepare("SELECT chunk_id FROM marker WHERE store_id = ?1")
            .unwrap();
        let ids: BTreeSet<String> = stmt
            .query_map([store_id], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        ids
    }

    fn commit_all(root: &Path, message: &str) {
        git(root, &["add", "-A"]);
        git(
            root,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "--quiet",
                "-m",
                message,
            ],
        );
    }

    /// A chunk that died while its vector was made under an older model is still removed: the stale
    /// set is every marker of the store, whatever its model, not only the current model's.
    #[tokio::test]
    async fn a_chunk_gone_under_an_old_model_loses_its_vector_under_the_new_one() {
        let fx = fx();
        fx.derived(project_args()).await;
        let before = fx.live();

        std::fs::remove_file(fx.root.join("docs/notes.md")).unwrap();
        commit_all(&fx.root, "drop notes");

        // Same dimension (4), another model key.
        let other = service(&fx.emb, &fx.cache, "other-model");
        let project = fx.ctx.current_project.as_deref().unwrap();
        let r = run(&fx.ctx, project, &other, false).await.unwrap();
        let after = fx.live();
        let gone: BTreeSet<String> = before.difference(&after).cloned().collect();
        assert!(
            !gone.is_empty(),
            "precondition: the deleted document had chunks"
        );
        assert_eq!(r.removed, gone.len(), "{r:?}");
        assert!(r.errors.is_empty(), "{r:?}");
        assert_eq!(fx.stored(), after, "the store holds only live chunks");
        assert_eq!(
            all_markers_of(&fx.root, IN_MEMORY),
            after,
            "the sidecar marks only live chunks, under any model"
        );
    }

    /// The hash half of "up to date": an input that changes a chunk's `input_hash` but not its id (the
    /// document title, which every chunk's input carries) re-embeds every chunk of that document, with
    /// nothing removed.
    #[tokio::test]
    async fn a_renamed_document_title_re_embeds_its_chunks_under_the_same_ids() {
        let fx = fx();
        fx.derived(project_args()).await;
        let model = fx.model_key();
        let before = fx.markers(IN_MEMORY, &model);

        let path = fx.root.join("docs/ledger.md");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(
            &path,
            text.replace("title: Ledger\n", "title: Ledger Renamed\n"),
        )
        .unwrap();
        commit_all(&fx.root, "rename the title");

        let d = fx.derived(project_args()).await;
        let after = fx.markers(IN_MEMORY, &model);
        assert_eq!(
            before.keys().collect::<Vec<_>>(),
            after.keys().collect::<Vec<_>>(),
            "precondition: the title is not part of any chunk id"
        );
        let changed = before
            .iter()
            .filter(|(id, hash)| after.get(*id) != Some(*hash))
            .count();
        assert!(
            changed >= 3,
            "every ledger chunk's input changed: {changed}"
        );
        assert_eq!(n(&d, "embedded"), changed, "{d}");
        assert_eq!(n(&d, "removed"), 0, "{d}");
        assert_eq!(n(&d, "up_to_date"), before.len() - changed, "{d}");
    }

    /// The hash half again, through an entry title: renaming the `F-3` heading changes the heading
    /// chunk's bytes (a new id) and the continuation chunk's input only (same id, new hash, read from
    /// the working-tree file).
    #[tokio::test]
    async fn a_renamed_entry_heading_re_embeds_its_continuation_under_the_same_id() {
        let fx = fx();
        fx.derived(project_args()).await;
        let model = fx.model_key();
        let before = fx.markers(IN_MEMORY, &model);

        let path = fx.root.join("docs/ledger.md");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(
            &path,
            text.replace("## F-3 — the long entry", "## F-3 — the renamed entry"),
        )
        .unwrap();
        commit_all(&fx.root, "rename the heading");

        let d = fx.derived(project_args()).await;
        let after = fx.markers(IN_MEMORY, &model);
        let new_ids = after.keys().filter(|id| !before.contains_key(*id)).count();
        let gone = before.keys().filter(|id| !after.contains_key(*id)).count();
        let same_id_new_hash = before
            .iter()
            .filter(|(id, hash)| after.get(*id).is_some_and(|h| h != *hash))
            .count();
        assert!(
            same_id_new_hash >= 1,
            "precondition: the continuation keeps its id and changes its input"
        );
        assert_eq!(n(&d, "embedded"), new_ids + same_id_new_hash, "{d}");
        assert_eq!(n(&d, "removed"), gone, "{d}");
        assert!(
            fx.emb
                .seen()
                .iter()
                .any(|t| t.contains("\n\nF-3 — the renamed entry\n\naaaa")),
            "the continuation embeds with the new title"
        );
    }

    /// Refuses any text that holds `marker` until `accept` is set; embeds the rest as unit vectors.
    struct Rejecting {
        marker: &'static str,
        accept: std::sync::atomic::AtomicBool,
    }

    #[async_trait::async_trait]
    impl codescout_embed::Embedder for Rejecting {
        fn dimensions(&self) -> usize {
            4
        }
        async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
            let accept = self.accept.load(std::sync::atomic::Ordering::SeqCst);
            if !accept && texts.iter().any(|t| t.contains(self.marker)) {
                anyhow::bail!("fixture embedder rejected the input");
            }
            Ok(texts.iter().map(|_| vec![1.0, 0.0, 0.0, 0.0]).collect())
        }
    }

    #[tokio::test]
    async fn a_chunk_the_embedder_refuses_gets_no_marker_and_a_rerun_lands_it() {
        let ledger = ledger(2);
        let (_tmp, root) = opted_in(&[("docs/notes.md", NOTES), ("docs/ledger.md", &ledger)]);
        let emb = Arc::new(Rejecting {
            marker: "beta paragraph",
            accept: std::sync::atomic::AtomicBool::new(false),
        });
        let cache = Arc::new(VectorCache::in_memory());
        let store = Arc::new(InMemoryDerivedStore::new());
        let svc = EmbeddingService::new(emb.clone()).with_vector_cache("test-model", cache.clone());
        let model = svc.model_key().unwrap().as_str().to_owned();
        let ctx = ctx_for(plain(&root), svc, Some(store.clone()));
        let live = live_of(&root);
        let refused: String = {
            let fresh = crate::librarian::derived::reader::open_fresh(&root).unwrap();
            fresh
                .conn
                .query_row(
                    "SELECT chunk_id FROM chunk WHERE content LIKE '%beta paragraph%'",
                    [],
                    |r| r.get(0),
                )
                .unwrap()
        };

        let v = super::super::reindex::call(&ctx, project_args())
            .await
            .unwrap();
        let d = &v["derived_embed"];
        assert_eq!(n(d, "embedded"), live.len() - 1, "{d}");
        assert_eq!(n(d, "error_count"), 1, "{d}");
        let errs = errors(d);
        assert!(
            errs[0].starts_with(&format!("{refused}: embed failed")),
            "{errs:?}"
        );
        let markers = markers_of(&root, IN_MEMORY, &model);
        assert!(
            !markers.contains_key(&refused),
            "no marker for the refused chunk"
        );
        assert_eq!(markers.len(), live.len() - 1);
        assert!(!store.chunk_ids().contains(&refused));

        emb.accept.store(true, std::sync::atomic::Ordering::SeqCst);
        let v = super::super::reindex::call(&ctx, project_args())
            .await
            .unwrap();
        let d = &v["derived_embed"];
        assert!(errors(d).is_empty(), "{d}");
        assert_eq!(n(d, "embedded"), 1, "{d}");
        assert_eq!(n(d, "up_to_date"), live.len() - 1, "{d}");
        assert_eq!(
            markers_of(&root, IN_MEMORY, &model)
                .keys()
                .cloned()
                .collect::<BTreeSet<_>>(),
            live
        );
    }

    /// A checkout whose repository git cannot open (its config does not parse): `derived_checkout`
    /// refuses, and the reindex still returns the rest of its answer, with the cause in
    /// `derived_embed.errors`.
    #[tokio::test]
    async fn a_checkout_git_cannot_open_keeps_the_rest_of_the_answer_and_names_the_cause() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        committed_checkout(&root, &[("docs/notes.md", NOTES)]);
        std::fs::write(
            root.join(".git/config"),
            "[core\n\trepositoryformatversion = x\n",
        )
        .unwrap();
        let emb = CountingEmbedder::new(4);
        let cache = Arc::new(VectorCache::in_memory());
        let store = Arc::new(InMemoryDerivedStore::new());
        let wired = ctx_for(
            plain(&root),
            service(&emb, &cache, "test-model"),
            Some(store.clone()),
        );
        assert!(
            crate::librarian::tools::derived_checkout(&wired).is_err(),
            "precondition: the opt-in cannot be read"
        );
        let base = ctx_for(plain(&root), service(&emb, &cache, "test-model"), None);
        let base_out = super::super::reindex::call(&base, project_args())
            .await
            .unwrap();
        let mut wired_out = super::super::reindex::call(&wired, project_args())
            .await
            .expect("a refused opt-in must not fail the reindex");
        let d = wired_out
            .as_object_mut()
            .unwrap()
            .remove("derived_embed")
            .expect("the cause is reported in derived_embed");
        let errs = errors(&d);
        assert_eq!(errs.len(), 1, "{d}");
        assert!(errs[0].contains("git cannot open the repository"), "{d}");
        assert_eq!(n(&d, "chunks"), 0, "{d}");
        assert_eq!(
            serde_json::to_string(&wired_out).unwrap(),
            serde_json::to_string(&base_out).unwrap(),
            "the rest of the answer is intact"
        );
        assert!(store.upsert_batches().is_empty());
    }

    /// An [`InMemoryDerivedStore`] under another store id: the store of one checkout.
    struct Named {
        id: &'static str,
        inner: InMemoryDerivedStore,
    }

    #[async_trait::async_trait]
    impl DerivedVectorStore for Named {
        fn store_id(&self) -> String {
            self.id.to_string()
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
        fn metric(&self) -> crate::librarian::derived_vectors::DistanceMetric {
            self.inner.metric()
        }
    }

    #[tokio::test]
    async fn a_seeded_worktree_embeds_into_its_own_store() {
        let ledger = ledger(2);
        let (_tmp, main, wt, wt_project) =
            linked_worktree(&[("docs/notes.md", NOTES), ("docs/ledger.md", &ledger)]);
        let emb = CountingEmbedder::new(4);
        let cache = Arc::new(VectorCache::in_memory());

        let main_store = Arc::new(Named {
            id: "derived_chunks_main",
            inner: InMemoryDerivedStore::new(),
        });
        let main_ctx = ctx_for(
            plain(&main),
            service(&emb, &cache, "test-model"),
            Some(main_store.clone()),
        );
        super::super::reindex::call(&main_ctx, project_args())
            .await
            .unwrap();
        let model = main_ctx
            .embedding
            .as_ref()
            .unwrap()
            .model_key()
            .unwrap()
            .as_str()
            .to_owned();

        // The worktree's sidecar is a copy of the main checkout's.
        std::fs::create_dir_all(wt.join(".codescout")).unwrap();
        std::fs::copy(vectors::vectors_in(&main), vectors::vectors_in(&wt)).unwrap();
        let wt_live = live_of(&wt);
        let copied = markers_of(&wt, "derived_chunks_main", &model);
        assert!(
            wt_live.iter().all(|id| copied.contains_key(id)),
            "precondition: the copied sidecar marks every chunk of the worktree, under the main \
             checkout's store"
        );

        let wt_store = Arc::new(Named {
            id: "derived_chunks_wt",
            inner: InMemoryDerivedStore::new(),
        });
        let wt_ctx = ctx_for(
            wt_project,
            service(&emb, &cache, "test-model"),
            Some(wt_store.clone()),
        );
        let v = super::super::reindex::call(&wt_ctx, project_args())
            .await
            .unwrap();
        let d = &v["derived_embed"];
        assert_eq!(n(d, "up_to_date"), 0, "{d}");
        assert_eq!(n(d, "embedded") + n(d, "from_cache"), wt_live.len(), "{d}");
        assert_eq!(
            wt_store
                .inner
                .chunk_ids()
                .into_iter()
                .collect::<BTreeSet<_>>(),
            wt_live,
            "every chunk lands in the worktree's own store"
        );
    }

    #[tokio::test]
    async fn a_checkout_that_has_not_opted_in_has_no_derived_embed_field() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        // No ignore line: the repository has not opted in.
        committed_checkout(&root, &[("docs/notes.md", NOTES)]);
        let emb = CountingEmbedder::new(4);
        let cache = Arc::new(VectorCache::in_memory());
        let store = Arc::new(InMemoryDerivedStore::new());

        let wired = ctx_for(
            plain(&root),
            service(&emb, &cache, "test-model"),
            Some(store.clone()),
        );
        let base = ctx_for(plain(&root), service(&emb, &cache, "test-model"), None);
        // E7e-1: refused before anything is written, with or without a derived store, and neither the
        // embedder nor the store is touched.
        for ctx in [&wired, &base] {
            let err = super::super::reindex::call(ctx, project_args())
                .await
                .expect_err("a checkout that has not opted in is refused");
            assert!(
                err.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
                    .is_some_and(|e| e.message.contains("has not opted in")),
                "{err:#}"
            );
        }
        assert!(store.upsert_batches().is_empty());
        assert_eq!(emb.calls(), 0);

        // Opted in, the base fields stay the base's: the phase only adds its own.
        let fx = fx();
        let base = ctx_for(
            plain(&fx.root),
            service(&fx.emb, &fx.cache, "test-model"),
            None,
        );
        let base_out = super::super::reindex::call(&base, project_args())
            .await
            .unwrap();
        assert!(base_out.get("derived_embed").is_none(), "{base_out}");
        let mut derived_out = super::super::reindex::call(&fx.ctx, project_args())
            .await
            .unwrap();
        assert!(
            derived_out
                .as_object_mut()
                .unwrap()
                .remove("derived_embed")
                .is_some(),
            "{derived_out}"
        );
        assert_eq!(
            serde_json::to_string(&derived_out).unwrap(),
            serde_json::to_string(&base_out).unwrap()
        );
    }

    /// Wraps the store and, at each upsert, reads `status` (with the checkout's sidecar, as a
    /// derived-reading session sees it).
    struct Observing {
        inner: InMemoryDerivedStore,
        root: PathBuf,
        seen: parking_lot::Mutex<Vec<Value>>,
    }

    #[async_trait::async_trait]
    impl DerivedVectorStore for Observing {
        fn store_id(&self) -> String {
            self.inner.store_id()
        }
        fn max_knn_k(&self) -> usize {
            self.inner.max_knn_k()
        }
        async fn upsert(&self, items: &[DerivedVector<'_>]) -> anyhow::Result<()> {
            let reader = TestToolContextBuilder::new()
                .with_current_project(Arc::new(plain(&self.root)))
                .build();
            let status = super::super::status::call(&reader, json!({}))
                .await
                .unwrap();
            self.seen.lock().push(status);
            self.inner.upsert(items).await
        }
        async fn remove(&self, chunk_ids: &[String]) -> anyhow::Result<()> {
            self.inner.remove(chunk_ids).await
        }
        async fn knn(&self, query: &[f32], k: usize) -> anyhow::Result<Vec<(String, f32)>> {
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
        fn metric(&self) -> crate::librarian::derived_vectors::DistanceMetric {
            self.inner.metric()
        }
    }

    /// While the derived phase writes, `status` shows it from the checkout's sidecar, and the row
    /// is cleared when the phase ends.
    #[tokio::test]
    async fn the_derived_phase_publishes_its_progress_into_the_sidecar() {
        let ledger = ledger(2);
        let (_tmp, root) = opted_in(&[("docs/notes.md", NOTES), ("docs/ledger.md", &ledger)]);
        let store = Arc::new(Observing {
            inner: InMemoryDerivedStore::new(),
            root: root.clone(),
            seen: parking_lot::Mutex::new(Vec::new()),
        });
        let emb = CountingEmbedder::new(4);
        let cache = Arc::new(VectorCache::in_memory());
        let ctx = ctx_for(
            plain(&root),
            service(&emb, &cache, "test-model"),
            Some(store.clone()),
        );

        let v = super::super::reindex::call(&ctx, project_args())
            .await
            .unwrap();
        let chunks = n(&v["derived_embed"], "chunks");

        let seen = store.seen.lock().clone();
        assert!(!seen.is_empty(), "precondition: the store was written");
        let rows: Vec<&Value> = seen
            .iter()
            .flat_map(|s| s["running"].as_array().unwrap().iter())
            .collect();
        assert!(
            rows.iter().any(|r| r["scope"] == "derived"
                && r["pid"] == std::process::id()
                && n(r, "total") == chunks),
            "status shows the derived phase while it writes: {seen:?}"
        );

        let reader = TestToolContextBuilder::new()
            .with_current_project(Arc::new(plain(&root)))
            .build();
        let after = super::super::status::call(&reader, json!({}))
            .await
            .unwrap();
        assert!(
            after["running"].as_array().unwrap().is_empty(),
            "the sidecar row is cleared when the phase ends: {after}"
        );
    }

    /// A phase over a checkout of `entries` ledger entries, embedding at `dim`, into `store`.
    struct DimFx {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        ctx: ToolContext,
    }

    fn dim_fx(store: Arc<dyn DerivedVectorStore>, dim: usize, entries: usize) -> DimFx {
        dim_fx_emb(store, CountingEmbedder::new(dim), entries)
    }

    fn dim_fx_emb(
        store: Arc<dyn DerivedVectorStore>,
        emb: Arc<CountingEmbedder>,
        entries: usize,
    ) -> DimFx {
        let ledger = ledger(entries);
        let (tmp, root) = opted_in(&[("docs/notes.md", NOTES), ("docs/ledger.md", &ledger)]);
        let cache = Arc::new(VectorCache::in_memory());
        let ctx = ctx_for(
            plain(&root),
            service(&emb, &cache, "test-model"),
            Some(store),
        );
        DimFx {
            _tmp: tmp,
            root,
            ctx,
        }
    }

    impl DimFx {
        async fn run(&self) -> Value {
            let v = super::super::reindex::call(&self.ctx, project_args())
                .await
                .unwrap();
            v.get("derived_embed")
                .cloned()
                .unwrap_or_else(|| panic!("no derived_embed field: {v}"))
        }

        fn model_key(&self) -> String {
            self.ctx
                .embedding
                .as_ref()
                .unwrap()
                .model_key()
                .unwrap()
                .as_str()
                .to_owned()
        }

        /// Markers under the store id, as a store left by an older, narrower model holds them.
        fn seed_markers(&self, store_id: &str, ids: &[&str]) {
            let mut conn = vectors::open_in(&self.root).unwrap();
            let rows: Vec<(String, String)> = ids
                .iter()
                .map(|id| (id.to_string(), "stale-hash".to_string()))
                .collect();
            vectors::record(&mut conn, store_id, &self.model_key(), &rows).unwrap();
        }
    }

    /// An [`InMemoryDerivedStore`] that counts, inside `recreate`, the markers its sidecar still
    /// holds: the order forget-then-recreate, observed from the store's side.
    struct Probing {
        inner: InMemoryDerivedStore,
        root: std::sync::OnceLock<PathBuf>,
        markers_seen_in_recreate: parking_lot::Mutex<Vec<usize>>,
    }

    #[async_trait::async_trait]
    impl DerivedVectorStore for Probing {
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
            self.inner.knn(query, k).await
        }
        async fn stored_ids(&self) -> anyhow::Result<Vec<String>> {
            self.inner.stored_ids().await
        }
        async fn dimension(&self) -> anyhow::Result<Option<usize>> {
            self.inner.dimension().await
        }
        async fn recreate(&self, dim: usize) -> anyhow::Result<()> {
            let held = all_markers_of(self.root.get().unwrap(), &self.inner.store_id()).len();
            self.markers_seen_in_recreate.lock().push(held);
            self.inner.recreate(dim).await
        }
        fn metric(&self) -> crate::librarian::derived_vectors::DistanceMetric {
            self.inner.metric()
        }
    }

    // mutation: recreate before forgetting the markers, skip the recreate, or recreate at the
    // store's own size.
    #[tokio::test]
    async fn a_dimension_change_forgets_the_markers_then_recreates_and_lands_every_chunk() {
        let store = Arc::new(Probing {
            inner: InMemoryDerivedStore::new().with_dimension(4),
            root: std::sync::OnceLock::new(),
            markers_seen_in_recreate: parking_lot::Mutex::new(Vec::new()),
        });
        let fx = dim_fx(store.clone(), 8, 2);
        // The store watches the sidecar of the checkout the phase runs over.
        store.root.set(fx.root.clone()).unwrap();
        fx.seed_markers(IN_MEMORY, &["old-1", "old-2"]);
        assert_eq!(all_markers_of(&fx.root, IN_MEMORY).len(), 2, "precondition");

        let d = fx.run().await;

        assert_eq!(
            store.inner.recreated(),
            vec![8],
            "recreated once, at the embedder's size: {d}"
        );
        assert_eq!(
            *store.markers_seen_in_recreate.lock(),
            vec![0],
            "the markers were forgotten before the store was recreated"
        );
        assert!(errors(&d).is_empty(), "{d}");
        assert!(n(&d, "chunks") > 0, "{d}");
        assert_eq!(
            n(&d, "embedded"),
            n(&d, "chunks"),
            "every chunk landed: {d}"
        );
        assert_eq!(
            all_markers_of(&fx.root, IN_MEMORY),
            live_of(&fx.root),
            "a marker for each live chunk, none for the old ones"
        );
    }

    /// A store whose probe cannot tell its size and that refuses every upsert for it.
    struct Refusing {
        upserts: std::sync::atomic::AtomicUsize,
    }

    #[async_trait::async_trait]
    impl DerivedVectorStore for Refusing {
        fn store_id(&self) -> String {
            IN_MEMORY.to_string()
        }
        fn max_knn_k(&self) -> usize {
            usize::MAX
        }
        async fn upsert(&self, _items: &[DerivedVector<'_>]) -> anyhow::Result<()> {
            self.upserts
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            anyhow::bail!("Wrong input: Vector dimension error: expected dim: 4, got 8")
        }
        async fn remove(&self, _chunk_ids: &[String]) -> anyhow::Result<()> {
            Ok(())
        }
        async fn knn(&self, _query: &[f32], _k: usize) -> anyhow::Result<Vec<(String, f32)>> {
            Ok(Vec::new())
        }
        async fn stored_ids(&self) -> anyhow::Result<Vec<String>> {
            Ok(Vec::new())
        }
        async fn dimension(&self) -> anyhow::Result<Option<usize>> {
            Ok(None)
        }
        async fn recreate(&self, _dim: usize) -> anyhow::Result<()> {
            Ok(())
        }
        fn metric(&self) -> crate::librarian::derived_vectors::DistanceMetric {
            crate::librarian::derived_vectors::DistanceMetric::Cosine
        }
    }

    // mutation: keep flushing after a dimension error, or drop the dimension from the report.
    #[tokio::test]
    async fn a_dimension_error_the_probe_missed_stops_the_loop_after_one_batch() {
        let store = Arc::new(Refusing {
            upserts: std::sync::atomic::AtomicUsize::new(0),
        });
        // More chunks than two batches: a loop that went on would upsert again.
        let fx = dim_fx(store.clone(), 8, 140);
        let d = fx.run().await;
        assert!(
            live_of(&fx.root).len() > 2 * UPSERT_BATCH,
            "precondition: more than two batches"
        );
        assert_eq!(
            store.upserts.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "{d}"
        );
        let errs = errors(&d);
        assert!(
            errs.iter().any(|e| e.contains("stopped after one batch")),
            "the summary line says the loop stopped: {d}"
        );
        assert!(
            errs.iter().any(|e| e.to_lowercase().contains("dimension")),
            "the errors name the dimension: {d}"
        );
        assert!(
            all_markers_of(&fx.root, IN_MEMORY).is_empty(),
            "no marker for a batch that did not land"
        );
        assert_eq!(n(&d, "embedded"), 0, "{d}");
    }

    // mutation: skip the probe when the embedder's width is 0 (a remote embedder before its
    // first embed), or probe with a string the embedder is not asked to embed.
    #[tokio::test]
    async fn a_remote_embedder_that_learns_its_width_late_still_gets_the_store_recreated() {
        let store = Arc::new(InMemoryDerivedStore::new().with_dimension(4));
        let emb = CountingEmbedder::learning(8);
        assert_eq!(
            codescout_embed::Embedder::dimensions(&*emb),
            0,
            "precondition: the width is not known yet"
        );
        let fx = dim_fx_emb(store.clone(), emb, 2);
        let d = fx.run().await;
        assert_eq!(store.recreated(), vec![8], "{d}");
        assert!(errors(&d).is_empty(), "{d}");
        assert_eq!(n(&d, "embedded"), n(&d, "chunks"), "{d}");
    }

    // mutation: recreate whenever the store reports a size.
    #[tokio::test]
    async fn a_matching_dimension_does_not_recreate() {
        let store = Arc::new(InMemoryDerivedStore::new().with_dimension(8));
        let fx = dim_fx(store.clone(), 8, 2);
        let d = fx.run().await;
        assert!(store.recreated().is_empty(), "{d}");
        assert!(errors(&d).is_empty(), "{d}");
        assert_eq!(n(&d, "embedded"), n(&d, "chunks"), "{d}");
    }

    /// The probe vector is compatibility information: the cache holds the chunks and not the probe.
    // mutation: make `probe_dimensions` embed through `embed_artifact_cached`.
    #[tokio::test]
    async fn the_dimension_probe_is_not_cached() {
        let store = Arc::new(InMemoryDerivedStore::new().with_dimension(4));
        let emb = CountingEmbedder::learning(8);
        let ledger = ledger(2);
        let (_tmp, root) = opted_in(&[("docs/notes.md", NOTES), ("docs/ledger.md", &ledger)]);
        let cache = Arc::new(VectorCache::in_memory());
        let ctx = ctx_for(
            plain(&root),
            service(&emb, &cache, "test-model"),
            Some(store),
        );
        let v = super::super::reindex::call(&ctx, project_args())
            .await
            .unwrap();
        let d = &v["derived_embed"];
        let probes = emb
            .seen()
            .iter()
            .filter(|t| t.contains("derived dimension probe"))
            .count();
        assert_eq!(probes, 1, "the run probed once: {:?}", emb.seen());
        assert_eq!(cache.len(), n(d, "chunks"), "{d}");
    }

    /// A directory that became a link out of the repository gives the embedder none of the outside
    /// files' text: the working-tree layer reads through the door and drops the refused documents,
    /// so the phase has no chunk of them to embed (0 chunks). `embed_items` reads no file itself;
    /// that the door is the layer's only reader is pinned by the source guard in `read_door.rs`.
    // mutation: read the working-tree files in the layer (`derived::worktree::read_present`) with
    // `std::fs::read` instead of through the door.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_embedder_is_given_no_text_of_a_file_outside_the_repository() {
        const OUTSIDE: &str = "OUTSIDE-TITLE-7d1";
        let fx = fx();
        // The outside copy of the ledger names its long entry `OUTSIDE`: a read of it past the
        // door would put that title on the continuation chunk's embed text.
        let outside = fx.root.parent().unwrap().join("outside-docs");
        std::fs::create_dir_all(&outside).unwrap();
        let ledger = ledger(2).replace("the long entry", OUTSIDE);
        std::fs::write(outside.join("ledger.md"), ledger).unwrap();
        std::fs::remove_dir_all(fx.root.join("docs")).unwrap();
        std::os::unix::fs::symlink(&outside, fx.root.join("docs")).unwrap();

        let d = fx.derived(project_args()).await;
        assert_eq!(n(&d, "chunks"), 0, "{d}");
        assert!(
            fx.emb.seen().iter().all(|t| !t.contains(OUTSIDE)),
            "text of the outside file reached the embedder: {:?}",
            fx.emb.seen()
        );
    }

    #[tokio::test]
    async fn run_refuses_when_vectors_lock_is_held_and_releases_it_after_completion() {
        let fx = fx();
        let repo = git2::Repository::open(&fx.root).unwrap();
        let held = match try_acquire_vectors_lock(&repo, &fx.root, Duration::ZERO) {
            VectorsLockAttempt::Acquired(lock) => lock,
            other => panic!("free vectors lock should be acquired, got {other:?}"),
        };

        let project = plain(&fx.root);
        let svc = fx.ctx.embedding.as_ref().unwrap();
        let err = run(&fx.ctx, &project, svc, false)
            .await
            .expect_err("contended vectors lock must refuse reindex_derived::run");
        assert_eq!(err.to_string(), VECTORS_LOCK_CONTENDED_MSG);
        assert!(
            fx.store.upsert_batches().is_empty(),
            "contended run must not touch the vector store"
        );
        assert!(
            !crate::librarian::derived::vectors::vectors_in(&fx.root).exists(),
            "contended run must not open or create .codescout/derived.db.vectors"
        );

        drop(held);

        let report = run(&fx.ctx, &project, svc, false)
            .await
            .expect("after lock is released, reindex_derived::run succeeds");
        assert_eq!(report.embedded, report.chunks);
        assert!(report.chunks > 0);
        assert!(
            matches!(
                try_acquire_vectors_lock(&repo, &fx.root, Duration::ZERO),
                VectorsLockAttempt::Acquired(_)
            ),
            "vectors lock must be released when reindex_derived::run finishes"
        );
    }

    #[tokio::test]
    async fn run_batches_short_chunks_into_fewer_embedder_calls() {
        let fx = fx_with(InMemoryDerivedStore::new(), 10);
        let d = fx.derived(project_args()).await;
        let chunks = n(&d, "chunks");
        assert!(
            chunks >= 10,
            "precondition: at least 10 chunks, got {chunks}"
        );
        assert_eq!(n(&d, "embedded"), chunks, "{d}");
        assert!(
            fx.emb.embed_calls() < chunks,
            "short chunks must be batched: embed_calls={} chunks={chunks}",
            fx.emb.embed_calls()
        );
    }

    // mutation: skip the opt-in check in `run_incremental`, or create `.codescout/` before checking.
    #[tokio::test]
    async fn run_incremental_skips_not_opted_in_without_creating_files() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
        committed_checkout(&root, &[("docs/notes.md", NOTES)]);
        let emb = CountingEmbedder::new(4);
        let cache = Arc::new(VectorCache::in_memory());
        let store = Arc::new(InMemoryDerivedStore::new());
        let project = plain(&root);
        let svc = service(&emb, &cache, "test-model");
        let ctx = ctx_for(project.clone(), svc, Some(store.clone()));

        let outcome = run_incremental(
            &ctx,
            &project,
            ctx.embedding.as_ref().unwrap(),
            WhenBusy::Skip,
        )
        .await
        .unwrap();
        assert_eq!(outcome, AutoDerivedSyncOutcome::SkippedNotOptedIn);
        assert!(
            !root.join(".codescout").exists(),
            "non-opted-in checkout must not have .codescout/ or lock/db files created"
        );
        assert!(store.upsert_batches().is_empty());
        assert_eq!(emb.calls(), 0);
    }

    // mutation: return an error instead of `SkippedNotConfigured` when `ctx.derived_vectors` is None.
    #[tokio::test]
    async fn run_incremental_skips_when_store_is_not_configured() {
        let (_tmp, root) = opted_in(&[("docs/notes.md", NOTES)]);
        let emb = CountingEmbedder::new(4);
        let cache = Arc::new(VectorCache::in_memory());
        let project = plain(&root);
        let svc = service(&emb, &cache, "test-model");
        let ctx = ctx_for(project.clone(), svc, None);

        let outcome = run_incremental(
            &ctx,
            &project,
            ctx.embedding.as_ref().unwrap(),
            WhenBusy::Skip,
        )
        .await
        .unwrap();
        assert_eq!(outcome, AutoDerivedSyncOutcome::SkippedNotConfigured);
        assert!(
            !root.join(".codescout").exists(),
            "unconfigured store must not create lock or db files"
        );
    }

    // mutation: wait on a contended vectors lock in `run_incremental` or return an error instead of
    // `SkippedAlreadyRunning`.
    #[tokio::test]
    async fn run_incremental_skips_immediately_when_vectors_lock_is_held() {
        let fx = fx();
        let repo = git2::Repository::open(&fx.root).unwrap();
        let held = match try_acquire_vectors_lock(&repo, &fx.root, Duration::ZERO) {
            VectorsLockAttempt::Acquired(lock) => lock,
            other => panic!("free vectors lock should be acquired, got {other:?}"),
        };

        let project = plain(&fx.root);
        let svc = fx.ctx.embedding.as_ref().unwrap();
        let started = std::time::Instant::now();
        let outcome = run_incremental(&fx.ctx, &project, svc, WhenBusy::Skip)
            .await
            .unwrap();
        assert_eq!(outcome, AutoDerivedSyncOutcome::SkippedAlreadyRunning);
        assert!(
            started.elapsed() < Duration::from_millis(200),
            "run_incremental must not wait on a held lock: {:?}",
            started.elapsed()
        );
        assert!(fx.store.upsert_batches().is_empty());
        assert!(
            !vectors::vectors_in(&fx.root).exists(),
            "contended run_incremental must not create the vectors sidecar"
        );
        drop(held);
    }

    // mutation: read the checkout before the lock in `run_incremental`, skip instead of waiting in
    // `queue_for_vectors_lock`, or let a second sync wait too.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_write_during_a_running_sync_is_in_the_run_of_the_one_that_waits() {
        let fx = Arc::new(fx());
        let project = plain(&fx.root);
        let repo = git2::Repository::open(&fx.root).unwrap();
        let running = match try_acquire_vectors_lock(&repo, &fx.root, Duration::ZERO) {
            VectorsLockAttempt::Acquired(lock) => lock,
            other => panic!("free vectors lock should be acquired, got {other:?}"),
        };

        let waiter = {
            let (fx, project) = (fx.clone(), project.clone());
            tokio::spawn(async move {
                let svc = fx.ctx.embedding.as_ref().unwrap();
                run_incremental(&fx.ctx, &project, svc, WhenBusy::Queue)
                    .await
                    .unwrap()
            })
        };
        // The waiter has its place once the queue file is locked. It opens the file first, and a
        // look at the lock in between would take its place: so wait for the file, then a moment.
        let queue = fx
            .root
            .join(crate::librarian::derived::guard::VECTORS_QUEUE_LOCK_NAME);
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while !queue.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "the second sync never waited"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;

        // A write while one sync runs and one waits: its own sync has nothing to do.
        std::fs::write(
            fx.root.join("docs/late.md"),
            "---\nkind: spec\nstatus: active\ntitle: Late\n---\n\nWritten while a sync ran.\n",
        )
        .unwrap();
        let svc = fx.ctx.embedding.as_ref().unwrap();
        let third = tokio::time::timeout(
            Duration::from_secs(20),
            run_incremental(&fx.ctx, &project, svc, WhenBusy::Queue),
        )
        .await
        .expect("a third sync does not wait too")
        .unwrap();
        assert_eq!(third, AutoDerivedSyncOutcome::SkippedAlreadyRunning);
        assert!(fx.store.upsert_batches().is_empty(), "nothing ran yet");

        drop(running);
        let outcome = tokio::time::timeout(Duration::from_secs(20), waiter)
            .await
            .expect("the waiter runs when the holder lets go")
            .unwrap();
        assert!(
            matches!(&outcome, AutoDerivedSyncOutcome::Ran(r) if r.errors.is_empty()),
            "{outcome:?}"
        );
        assert!(
            fx.emb
                .seen()
                .iter()
                .any(|t| t.contains("Written while a sync ran")),
            "the late write is embedded: {:?}",
            fx.emb.seen()
        );
    }

    // mutation: run without the lock when it is unavailable.
    #[tokio::test]
    async fn run_incremental_never_runs_without_the_lock() {
        let fx = fx();
        std::fs::create_dir_all(
            fx.root
                .join(crate::librarian::derived::guard::VECTORS_LOCK_NAME),
        )
        .unwrap();
        let project = plain(&fx.root);
        let svc = fx.ctx.embedding.as_ref().unwrap();
        for when_busy in [WhenBusy::Skip, WhenBusy::Queue] {
            let outcome = run_incremental(&fx.ctx, &project, svc, when_busy)
                .await
                .unwrap();
            assert!(
                matches!(&outcome, AutoDerivedSyncOutcome::SkippedLockUnavailable(why)
                    if why.contains("is a directory")),
                "{when_busy:?}: {outcome:?}"
            );
        }
        assert_eq!(fx.emb.embed_calls(), 0);
    }

    // mutation: go on after a batch with no vector, or after a failed probe.
    #[tokio::test]
    async fn an_automatic_sync_stops_when_the_embedder_is_down_and_the_next_one_finishes() {
        for (emb, learns_late) in [
            (CountingEmbedder::new(8), false),
            (CountingEmbedder::learning(8), true),
        ] {
            let store = Arc::new(InMemoryDerivedStore::new());
            let fx = dim_fx_emb(store.clone(), emb.clone(), 3 * UPSERT_BATCH);
            let project = plain(&fx.root);
            let svc = fx.ctx.embedding.as_ref().unwrap();
            emb.set_failing(true);

            let down = match run_incremental(&fx.ctx, &project, svc, WhenBusy::Skip)
                .await
                .unwrap()
            {
                AutoDerivedSyncOutcome::Ran(r) => r,
                other => panic!("expected Ran, got {other:?}"),
            };
            assert!(
                down.chunks > 3 * UPSERT_BATCH,
                "precondition: {}",
                down.chunks
            );
            // The dimension probe; or the first group, the probe after it and that of the batch.
            let most = if learns_late { 1 } else { 3 };
            assert!(
                emb.embed_calls() <= most,
                "{} calls to an embedder that is down",
                emb.embed_calls()
            );
            assert!(
                down.errors[0]
                    .contains(&format!("{} chunk(s) wait for the next sync", down.chunks)),
                "{:?}",
                down.errors[0]
            );
            assert!(
                down.errors[0].contains("is set to fail"),
                "names the cause: {:?}",
                down.errors[0]
            );
            assert!(all_markers_of(&fx.root, IN_MEMORY).is_empty());

            emb.set_failing(false);
            let up = match run_incremental(&fx.ctx, &project, svc, WhenBusy::Skip)
                .await
                .unwrap()
            {
                AutoDerivedSyncOutcome::Ran(r) => r,
                other => panic!("expected Ran, got {other:?}"),
            };
            assert_eq!(up.embedded, up.chunks, "{up:?}");
            assert!(up.errors.is_empty(), "{up:?}");
        }
    }

    /// A store that cannot list its ids and an embedder that is down: the line that says the sync
    /// stopped gives the embedder's error as the cause, not the store's.
    // mutation: `push` the error of the listing in place of the insert at 0.
    #[tokio::test]
    async fn a_failed_listing_is_not_taken_for_the_cause_of_a_stopped_embed() {
        let emb = CountingEmbedder::learning(8);
        let store = Arc::new(InMemoryDerivedStore::new());
        store.fail_listings();
        let fx = dim_fx_emb(store, emb.clone(), 3);
        emb.set_failing(true);

        let svc = fx.ctx.embedding.as_ref().unwrap();
        let outcome = run_incremental(&fx.ctx, &plain(&fx.root), svc, WhenBusy::Skip).await;

        let AutoDerivedSyncOutcome::Ran(r) = outcome.unwrap() else {
            panic!("the sync did not run")
        };
        assert!(r.errors[0].contains("is set to fail"), "{:?}", r.errors);
        assert!(
            r.errors.iter().any(|e| e.contains("were not listed")),
            "the listing is named too: {:?}",
            r.errors
        );
    }

    // mutation: take a vector from the cache for a sign that the embedder answers.
    #[tokio::test]
    async fn a_cached_vector_does_not_hide_that_the_embedder_is_down() {
        let emb = CountingEmbedder::new(8);
        let fx = dim_fx_emb(Arc::new(InMemoryDerivedStore::new()), emb.clone(), 2);
        let project = plain(&fx.root);
        let svc = fx.ctx.embedding.as_ref().unwrap();
        run_incremental(&fx.ctx, &project, svc, WhenBusy::Skip)
            .await
            .unwrap();
        // The vectors of the first entries are in the cache only, and more than two batches are new.
        std::fs::remove_file(vectors::vectors_in(&fx.root)).unwrap();
        std::fs::write(fx.root.join("docs/ledger.md"), ledger(3 * UPSERT_BATCH)).unwrap();
        emb.set_failing(true);
        let before = emb.embed_calls();

        let report = match run_incremental(&fx.ctx, &project, svc, WhenBusy::Skip)
            .await
            .unwrap()
        {
            AutoDerivedSyncOutcome::Ran(r) => r,
            other => panic!("expected Ran, got {other:?}"),
        };

        assert!(report.from_cache > 0, "precondition: {report:?}");
        assert_eq!(
            emb.embed_calls() - before,
            3,
            "the first group, the probe after it and that of the batch"
        );
    }

    // mutation: stop at a batch with no vector and ask the embedder nothing.
    #[tokio::test]
    async fn chunks_the_embedder_refuses_do_not_keep_the_later_ones_from_their_vectors() {
        // `docs/ledger.md` sorts before `docs/notes.md`, and its entries fill more than a batch.
        let emb = CountingEmbedder::new(8);
        let fx = dim_fx_emb(
            Arc::new(InMemoryDerivedStore::new()),
            emb.clone(),
            2 * UPSERT_BATCH,
        );
        emb.refuse("body of entry");
        let project = plain(&fx.root);
        let svc = fx.ctx.embedding.as_ref().unwrap();

        let report = match run_incremental(&fx.ctx, &project, svc, WhenBusy::Skip)
            .await
            .unwrap()
        {
            AutoDerivedSyncOutcome::Ran(r) => r,
            other => panic!("expected Ran, got {other:?}"),
        };

        assert!(
            emb.seen().iter().any(|t| t.contains("beta paragraph")),
            "the document after the refused ones is embedded"
        );
        assert!(
            report.errors.len() > UPSERT_BATCH,
            "precondition: a whole batch is refused: {}",
            report.errors.len()
        );
        assert!(
            report
                .errors
                .iter()
                .all(|e| e.contains("refuses this text")),
            "the embedder answers, so nothing says that it does not: {:?}",
            report.errors[0]
        );
    }

    // mutation: read the checkout before the lock in `run`.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_explicit_reindex_reads_the_checkout_after_it_has_the_lock() {
        // It waits only `VECTORS_LOCK_WAIT`, so a loaded machine can make it give up: try again.
        for _ in 0..10 {
            let fx = Arc::new(fx());
            let project = plain(&fx.root);
            let repo = git2::Repository::open(&fx.root).unwrap();
            let held = match try_acquire_vectors_lock(&repo, &fx.root, Duration::ZERO) {
                VectorsLockAttempt::Acquired(lock) => lock,
                other => panic!("free vectors lock should be acquired, got {other:?}"),
            };
            let explicit = {
                let (fx, project) = (fx.clone(), project.clone());
                tokio::spawn(async move {
                    let svc = fx.ctx.embedding.as_ref().unwrap();
                    run(&fx.ctx, &project, svc, false).await
                })
            };
            tokio::time::sleep(Duration::from_millis(250)).await;
            std::fs::write(
                fx.root.join("docs/late.md"),
                "---\nkind: spec\nstatus: active\ntitle: Late\n---\n\nWritten while it waited.\n",
            )
            .unwrap();
            drop(held);
            if explicit.await.unwrap().is_err() {
                continue;
            }
            assert!(
                fx.emb
                    .seen()
                    .iter()
                    .any(|t| t.contains("Written while it waited")),
                "the list was read before the lock"
            );
            return;
        }
        panic!("the explicit reindex never got the lock");
    }

    // mutation: stop an explicit reindex at the first batch with no vector.
    #[tokio::test]
    async fn an_explicit_reindex_tries_every_chunk_when_the_embedder_fails() {
        let emb = CountingEmbedder::new(8);
        let fx = dim_fx_emb(
            Arc::new(InMemoryDerivedStore::new()),
            emb.clone(),
            2 * UPSERT_BATCH,
        );
        emb.set_failing(true);
        let d = fx.run().await;
        assert_eq!(n(&d, "error_count"), n(&d, "chunks"), "{d}");
    }

    /// What the worker process sees, told by a script that `sh` finds in its working directory
    /// under the worker's first argument.
    // mutation: drop `detach`, `process_group`, the close-on-exec marks, or one of the null stdio
    // streams in `worker_command`.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_worker_inherits_no_file_and_no_group_of_its_caller() {
        use std::os::fd::AsRawFd;
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let lock = std::fs::File::create(root.join("caller.lock")).unwrap();
        // A copy that an exec keeps, as a shell's `exec 9>lock` makes one.
        // SAFETY: `fcntl` on an open descriptor; the copy is closed below.
        let inherited = unsafe { libc::fcntl(lock.as_raw_fd(), libc::F_DUPFD, 200) };
        assert!(inherited >= 200);
        let script = r#"
            file=closed; [ -e /proc/$$/fd/INHERITED ] && file=kept
            streams=$(for n in 0 1 2; do readlink /proc/$$/fd/$n; done | tr '\n' ' ')
            group=$(cut -d' ' -f5 /proc/$$/stat)
            printf 'file=%s\nstreams=%s\npid=%s group=%s\n' \
                "$file" "$streams" $$ "$group" > "$2/seen"
        "#
        .replace("INHERITED", &inherited.to_string());
        std::fs::write(root.join("sync-derived-vectors"), script).unwrap();

        let mut worker = worker_command(Path::new("/bin/sh"), &root);
        assert_eq!(worker.get_current_dir(), None, "the caller's folder");
        let status = worker.current_dir(&root).status().unwrap();
        // SAFETY: closes the copy made above.
        unsafe { libc::close(inherited) };
        assert!(status.success(), "{status:?}");
        let seen = std::fs::read_to_string(root.join("seen")).unwrap();
        assert!(seen.contains("file=closed"), "{seen}");
        assert!(seen.contains("/dev/null /dev/null /dev/null"), "{seen}");
        let last = seen.lines().last().unwrap();
        let (pid, group) = last
            .strip_prefix("pid=")
            .and_then(|l| l.split_once(" group="))
            .unwrap();
        assert_eq!(pid, group, "the worker leads its own process group: {seen}");
    }

    // mutation: pass `reembed = true` in `run_incremental`, or bypass markers / vector cache.
    #[tokio::test]
    async fn run_incremental_embeds_incrementally_and_reuses_cache() {
        let fx = fx();
        let project = plain(&fx.root);
        let svc = fx.ctx.embedding.as_ref().unwrap();

        let first = match run_incremental(&fx.ctx, &project, svc, WhenBusy::Skip)
            .await
            .unwrap()
        {
            AutoDerivedSyncOutcome::Ran(r) => r,
            other => panic!("expected Ran on idle opted-in checkout, got {other:?}"),
        };
        assert!(first.chunks > 0);
        assert_eq!(first.embedded, first.chunks);
        assert_eq!(first.up_to_date, 0);
        assert_eq!(first.from_cache, 0);
        let calls_after_first = fx.emb.calls();

        // Second run with unchanged files skips every chunk as up-to-date.
        let second = match run_incremental(&fx.ctx, &project, svc, WhenBusy::Skip)
            .await
            .unwrap()
        {
            AutoDerivedSyncOutcome::Ran(r) => r,
            other => panic!("expected Ran on second idle pass, got {other:?}"),
        };
        assert_eq!(second.chunks, first.chunks);
        assert_eq!(second.up_to_date, first.chunks);
        assert_eq!(second.embedded, 0);
        assert_eq!(second.from_cache, 0);
        assert_eq!(
            fx.emb.calls(),
            calls_after_first,
            "up-to-date chunks must not invoke the embedder"
        );

        // Forget sidecar markers while keeping the C3 vector cache: third run reuses cache.
        {
            let mut sidecar = vectors::open_in(&fx.root).unwrap();
            vectors::forget_model(&mut sidecar, IN_MEMORY).unwrap();
        }
        let third = match run_incremental(&fx.ctx, &project, svc, WhenBusy::Skip)
            .await
            .unwrap()
        {
            AutoDerivedSyncOutcome::Ran(r) => r,
            other => panic!("expected Ran on cache-replay pass, got {other:?}"),
        };
        assert_eq!(third.chunks, first.chunks);
        assert_eq!(third.from_cache, first.chunks);
        assert_eq!(third.embedded, 0);
        assert_eq!(
            fx.emb.calls(),
            calls_after_first,
            "reembed=false must reuse cached vectors without calling the embedder"
        );
    }

    // mutation: drop any of the three gates (`auto_reindex_enabled`, `opted_in`, existing sidecar)
    // in `should_spawn_background_sync`, or treat cargo test binaries under `deps/` as CLI binaries.
    #[test]
    fn should_spawn_background_sync_gates_on_enabled_opt_in_and_sidecar() {
        let tmp = tempfile::tempdir().unwrap();
        let plain_root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
        committed_checkout(&plain_root, &[("docs/notes.md", NOTES)]);
        std::fs::create_dir_all(plain_root.join(".codescout")).unwrap();
        std::fs::write(vectors::vectors_in(&plain_root), b"stub").unwrap();
        assert!(
            !should_spawn_background_sync(&plain_root, true),
            "non-opted-in checkout must never spawn"
        );

        let (_tmp2, opted_root) = opted_in(&[("docs/notes.md", NOTES)]);
        assert!(
            !should_spawn_background_sync(&opted_root, true),
            "opted-in checkout without an existing vectors sidecar must not spawn"
        );

        std::fs::create_dir_all(opted_root.join(".codescout")).unwrap();
        std::fs::write(vectors::vectors_in(&opted_root), b"stub").unwrap();
        assert!(
            !should_spawn_background_sync(&opted_root, false),
            "disabled auto-reindex must not spawn"
        );
        assert!(
            should_spawn_background_sync(&opted_root, true),
            "enabled + opted-in + existing sidecar must allow spawn"
        );
        assert!(
            should_spawn_background_sync(&opted_root.join("docs"), true),
            "subdirectory inside an eligible checkout must also allow spawn"
        );

        #[cfg(unix)]
        {
            let link_tmp = tempfile::tempdir().unwrap();
            let link = link_tmp.path().join("docs-link");
            std::os::unix::fs::symlink(opted_root.join("docs"), &link).unwrap();
            assert_eq!(
                eligible_background_sync_root(&link, true),
                Some(opted_root.clone()),
                "symlinked subdirectory must resolve to the canonical git root"
            );
        }

        assert!(is_cli_binary(Path::new("/usr/local/bin/codescout")));
        assert!(is_cli_binary(Path::new("/repo/target/debug/codescout")));
        assert!(is_cli_binary(Path::new("/repo/target/release/codescout")));
        assert!(
            !is_cli_binary(Path::new(
                "/repo/target/debug/deps/codescout-0123456789abcdef"
            )),
            "cargo unit-test binary in deps/ must not be treated as CLI"
        );
        assert!(
            !is_cli_binary(Path::new("/repo/target/debug/deps/codescout")),
            "binary inside deps/ must not be treated as CLI"
        );
    }

    // mutation: build a ToolContext before checking opt-in or embed_model in `sync_checkout_with_env`.
    #[tokio::test]
    async fn sync_checkout_with_env_skips_early_without_building_context() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
        committed_checkout(&root, &[("docs/notes.md", NOTES)]);
        let missing_ws = tmp.path().join("does-not-exist/workspace.toml");
        let env = crate::librarian::LibrarianEnv {
            workspace: Some(missing_ws.clone()),
            ..Default::default()
        };

        // Non-opted-in checkout skips before `open_ctx_with` (so missing workspace is never read).
        let outcome = sync_checkout_with_env(&root, &env, WhenBusy::Skip).await;
        assert_eq!(outcome, Some(AutoDerivedSyncOutcome::SkippedNotOptedIn));
        assert!(!root.join(".codescout").exists());

        // Opted-in checkout without an embed model skips with `SkippedNotConfigured` before
        // `open_ctx_with` (so missing workspace is never read and no `.codescout/` files are made).
        let (_tmp2, opted_root) = opted_in(&[("docs/notes.md", NOTES)]);
        for model in [None, Some("   ".to_string())] {
            let unconfigured = crate::librarian::LibrarianEnv {
                workspace: Some(missing_ws.clone()),
                embed_model: model,
                ..Default::default()
            };
            let outcome = sync_checkout_with_env(&opted_root, &unconfigured, WhenBusy::Skip).await;
            assert_eq!(outcome, Some(AutoDerivedSyncOutcome::SkippedNotConfigured));
            assert!(!opted_root.join(".codescout").exists());
        }
    }
}
