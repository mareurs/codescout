//! SemanticSearch tool — vector + BM25 hybrid search.

use super::super::format::overflow_head;
use super::super::{
    parse_bool_param, response_fits, Tool, ToolContext, COMPACT_SUMMARY_HARD_MAX_BYTES,
};
use crate::retrieval::archived::{is_document_path, ArchiveMode};
use crate::retrieval::code_store::ChunkKind;
use crate::retrieval::search::Chunks;
use serde_json::{json, Value};

/// Map a `RetrievalClient::from_env` error into what `SemanticSearch::call`
/// returns to its caller.
///
/// A `RecoverableError` (e.g. `build_embedder`'s `guard_sparse` conflict — a
/// local backend with the hybrid sparse leg still enabled) already carries
/// its own accurate message and hint; passed through unchanged here, rather
/// than relabelled below, is what keeps a config conflict from being
/// reported as a down service. Anything else (a genuine connect/build
/// failure) gets the "retrieval stack offline" framing, tailored to the
/// active backend — the lite stack has no local daemon to start; its
/// failure mode is an unreachable remote embedding endpoint, not a down
/// Qdrant/sparse/reranker service.
pub(crate) fn map_from_env_error(
    e: anyhow::Error,
    backend: crate::retrieval::code_store::VectorBackend,
) -> anyhow::Error {
    if e.downcast_ref::<crate::error::RecoverableError>().is_some() {
        return e;
    }
    let hint = backend.offline_hint();
    crate::error::RecoverableError::with_hint(format!("retrieval stack offline: {e}"), hint).into()
}

/// Map a qdrant/search error string to an actionable recovery hint.
///
/// Patterns are checked in order of specificity: collection-missing first
/// (most common after first-time setup), then dim-mismatch (model/index
/// drift), then TEI errors (dense embedding service unhealthy), then
/// embedder-connect (client-side: dense/sparse endpoint unreachable via
/// `EmbedderHttp`), then the resolver-path embedder bucket (client-side:
/// `ollama:`/`openai:`/etc. via `RemoteEmbedder`, reached with no
/// `embedder_url` configured), then transport (stack went away), then a
/// generic fallback.
///
/// `backend` picks the remedy text for the arms that name a restart script or a
/// container: the Qdrant stack is started with `./scripts/retrieval-stack.sh`, the lite
/// stack has nothing to start and names its embedding endpoint settings instead. The
/// collection-missing and Qdrant dimension arms are Qdrant-only: the lite store has no
/// collection to miss, and a lite index at another width gets its own rebuild hint.
///
/// The embedder-connect bucket must precede transport: a client-side connect
/// failure's message carries reqwest's "Connection refused", which would
/// otherwise be misrouted to the qdrant-oriented transport hint.
/// The resolver-path bucket exists for the same reason: `RemoteEmbedder`'s
/// failure shapes ("embedding server unavailable after N attempts", "HTTP
/// {status} from embedding server", `crates/codescout-embed/src/remote.rs`)
/// match neither the TEI bucket's "tei status" wording nor the
/// `EmbedderHttp`-specific bucket's "embed connect failed"/"openai send"/
/// "embed sparse" wording, and would otherwise fall all the way to the
/// generic qdrant-oriented fallback — the identical misrouting class.
pub(crate) fn classify_search_error(
    err_str: &str,
    project_id: &str,
    backend: crate::retrieval::code_store::VectorBackend,
) -> String {
    // The lite stack has no daemon, no containers and no script: its only remote part is the
    // embedding endpoint. Arms that would send the operator to `retrieval-stack.sh` name that
    // endpoint's settings instead.
    const LITE_ENDPOINT: &str = "CODESCOUT_EMBEDDER_URL and EMBED_API_KEY";
    // sqlite-vec's own wording when a query vector's width differs from the index's. It comes
    // from the C library, so `a_lite_query_at_another_width_is_told_to_rebuild` produces the
    // real error and fails if a library upgrade rewords it.
    const LITE_DIM_MISMATCH: &str = "Dimension mismatch for query vector";
    let lite = matches!(
        backend,
        crate::retrieval::code_store::VectorBackend::SqliteVec
    );

    // These two arms come FIRST, ahead of the collection bucket, for two reasons.
    //
    // (1) `dense openai status` matched NO bucket before this. The embedder arm below
    //     carries "openai send" but not "openai status", so every dense-embedder HTTP
    //     failure fell through to the generic fallback and sent operators to qdrant
    //     logs — the exact misrouting class this function's doc comment exists to
    //     prevent. (This comment used to add "the sparse path was fine: 'embed
    //     sparse status' contains 'embed sparse', which the embedder arm already
    //     matches". That was true of ONE of the two sparse producers and false of
    //     the other: `EmbedderHttp::embed` says `embed sparse …`, but
    //     `embed_one_batch` said `embed_batch sparse …`, which contains no `embed
    //     sparse` at all. Both now render SPARSE_MARKER, and the claim is enforced
    //     by a constant instead of asserted by a comment.)
    //
    // (2) That message now carries the embedder's RESPONSE BODY, which is arbitrary
    //     remote text. A body containing "not found" or "Collection" would hijack the
    //     collection bucket. Specificity first, per this function's own contract.
    //
    // (3) `STATUS_FAILED_MARKER` joins them for reason (2) exactly, and it was LIVE,
    //     not prospective. `RemoteEmbedder` reported a non-2xx as "HTTP {status} from
    //     embedding server: {body}", which matches only the `embedding server` arm far
    //     below the collection bucket — so an embedder 404 whose body read `model
    //     'coderank' not found` was already being reported as a missing Qdrant
    //     collection on the `ollama:`/`openai:` resolver path. The fix for root's own
    //     producer had never been extended to the crate's.
    //     docs/issues/archive/2026-08-30-crate-status-errors-hijack-the-qdrant-collection-bucket.md
    //
    //     Matching the imported constant rather than a literal is what survives T6:
    //     once the dense leg delegates to the crate, `dense openai status` has no
    //     producer left and this arm would otherwise go quietly dead.
    if err_str.contains("larger than the max context size")
        || err_str.contains("exceed_context_size")
        || err_str.contains("input is too large")
        || err_str.contains("physical batch size")
    {
        // FOUR patterns, because llama.cpp has (at least) TWO distinct payload-size
        // refusals and they differ in status, type AND remedy. Measured against the
        // running CodeRankEmbed server on 2026-08-26 by binary search on input size:
        //
        //   8000 chars  -> HTTP 200
        //   8250 chars  -> HTTP 500 {"message":"input is too large to process.
        //                  increase the physical batch size","type":"server_error"}
        //
        // The n_batch refusal above is what this stack actually emits. The n_ctx
        // refusal — HTTP 400, `exceed_context_size_error`, "input (N tokens) is larger
        // than the max context size (M tokens)" — is what a slot-constrained
        // configuration emits (`--ctx-size N --parallel P` gives N/P per slot) and is
        // the one the originating bug report documented.
        //
        // Matching only the reported wording is the mistake this comment exists to
        // prevent: the first version of this arm did exactly that, so it would not
        // have fired on the very stack it was written for. Green tests, dead branch.
        "The text could not be embedded because it exceeds a size limit on the \
         embedding server. This is a PAYLOAD SIZE problem, not an outage — the server \
         is up and retrying the same input will fail again. Shortening the input \
         always works. Raising a server limit sometimes does: `--ubatch-size` / \
         `--batch-size` lifts the physical-batch ceiling, but `--ctx-size` CANNOT lift \
         the per-request ceiling past the model's own n_ctx_train (2048 for \
         CodeRankEmbed), so no server configuration makes an over-long single input \
         embeddable. If you are seeing this while indexing, the affected chunks are \
         listed as `skipped` in the index status and the index is INCOMPLETE until \
         they embed."
            .to_string()
    } else if err_str.contains("dense openai status")
        || err_str.contains("sparse openai status")
        || err_str.contains(codescout_embed::STATUS_FAILED_MARKER)
        // The sparse leg joins them because it now carries the server's body too.
        // Until 2026-08-30 it used `error_for_status()`, which discards the body —
        // so it had nothing to hijack with, and nothing useful to say either. The
        // arm and the body-restoring fix have to land together: either alone is a
        // regression.
        || err_str.contains(crate::retrieval::embedder::SPARSE_STATUS_MARKER)
    {
        let verdict = if lite {
            "The embedder returned an error status."
        } else {
            "The embedder returned an error status. This is an embedder problem, \
             NOT a Qdrant issue (don't check qdrant logs)."
        };
        let next = if lite {
            format!("Then verify {LITE_ENDPOINT}.")
        } else {
            "Then `./scripts/retrieval-stack.sh ps`.".to_string()
        };
        format!(
            "{verdict} The embedder's own response \
             body is included in the error above — read it first; it usually names the \
             cause exactly. {next}"
        )
    } else if !lite
        && (err_str.contains("doesn't exist")
            || err_str.contains("not found")
            || err_str.contains("Collection"))
    {
        // Qdrant only: the lite store has no collection to miss. Its `query` answers an
        // unindexed project with no hits and no error, so these words in a lite error come
        // from some other cause and must not be reported as a missing collection.
        format!(
            "Qdrant collection is missing for project `{project_id}`. \
             Populate it with `codescout index`."
        )
    } else if lite && err_str.contains(LITE_DIM_MISMATCH) {
        "The index was built at a different embedding dimension than the configured \
         model produces. Rebuild it with `codescout index --force`."
            .to_string()
    } else if !lite && (err_str.contains("Vector dimension") || err_str.contains("expected dim")) {
        "Embedding dim mismatch between index and configured model. \
         Drop the collection and re-index: \
         `curl -X DELETE $CODESCOUT_QDRANT_URL/../collections/code_chunks` \
         then `codescout index`"
            .to_string()
    } else if err_str.contains("dense tei")
        || err_str.contains("sparse tei")
        || err_str.contains("tei status")
    {
        if lite {
            format!(
                "The embedding endpoint is unhealthy. Verify {LITE_ENDPOINT}, then retry. \
                 Workaround: fall back to `grep` / `symbols` for this query meanwhile."
            )
        } else {
            "Embedding service (TEI) is unhealthy. Most common cause: dense \
             or sparse TEI container OOM'd or returned non-200. \
             Check: `docker logs codescout-tei-dense` and \
             `docker logs codescout-tei-sparse`. \
             Restart: `./scripts/retrieval-stack.sh up`. \
             If persistent, inspect container memory limits + model file. \
             Workaround: fall back to `grep` / `symbols` for this query while TEI recovers."
                .to_string()
        }
    // The marker comes from the crate that PRODUCES it, not from a literal here.
    // Once the dense leg moves to `codescout_embed::RemoteEmbedder` the producer is
    // across a crate boundary, where nothing would make a drifted literal and its
    // test fail together (`resume-embedding-transport-stages-1-3:ET-5`). Importing
    // the constant makes that impossible: change the wording and this follows in
    // the same compile.
    } else if err_str.contains(codescout_embed::CONNECT_FAILED_MARKER)
        || err_str.contains("openai send")
        || err_str.contains(crate::retrieval::embedder::SPARSE_MARKER)
    {
        // Client-side: the query could not be embedded because the embedder
        // endpoint is unreachable/erroring. Distinct from a Qdrant fault —
        // must NOT send the operator to qdrant logs (the 2026-07-13 bug).
        if lite {
            format!(
                "Query could not be embedded — the embedder is unreachable or returned \
                 an error. Verify {LITE_ENDPOINT}."
            )
        } else {
            "Query could not be embedded — the dense/sparse embedder is unreachable \
             or returned an error. This is an embedder problem, NOT a Qdrant issue \
             (don't check qdrant logs). Verify CODESCOUT_EMBEDDER_URL / \
             CODESCOUT_SPARSE_EMBEDDER_URL point at the running embedder, then \
             `./scripts/retrieval-stack.sh ps`."
                .to_string()
        }
    } else if err_str.contains("embedding server") {
        // The no-url resolver path (`ollama:`/`openai:`, wired in
        // src/retrieval/client.rs::build_embedder) constructs a
        // `RemoteEmbedder` whose failures carry this wording, not
        // "embed connect failed" — same client-side class as the bucket
        // above, distinct wording, so it needs its own match.
        "The configured embedding model's server is unreachable or returned an \
         error. This is an embedder problem, NOT a Qdrant issue (don't check \
         qdrant logs). Verify [embeddings].model (or CODESCOUT_EMBEDDER_MODEL) \
         names a reachable server — e.g. `ollama list` / `OLLAMA_HOST` for an \
         `ollama:` model, or your OpenAI-compatible endpoint's status for \
         `openai:`."
            .to_string()
    } else if err_str.contains("Connection refused")
        || err_str.contains("transport error")
        || err_str.contains("tonic")
    {
        if lite {
            format!("The embedding endpoint went offline mid-query. Verify {LITE_ENDPOINT}, then retry.")
        } else {
            "Stack went offline mid-query. \
             Restart with `./scripts/retrieval-stack.sh up` and retry."
                .to_string()
        }
    } else if lite {
        format!(
            "Query failed. The lite stack has no daemon or container to check: the error \
             above names the cause. If it names the embedder, verify {LITE_ENDPOINT}."
        )
    } else {
        "Stack reachable but query failed. \
         Check `./scripts/retrieval-stack.sh ps` and qdrant logs \
         (`docker logs codescout-qdrant`)."
            .to_string()
    }
}

/// Classification of a linked worktree's index state, used by `SemanticSearch::call`'s
/// worktree branch to decide whether to query main+delta or return the
/// not-yet-indexed hint. See `classify_worktree_index_state` for the decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorktreeIndexState {
    /// No sidecar, or an empty dirty set with an empty delta: the worktree sync
    /// has simply never run. `symbols`/`grep`/`references` are still correct;
    /// only the vector index is missing.
    NotIndexed,
    /// A non-empty dirty set: the normal, healthy in-progress state. Main
    /// excludes exactly these paths; the delta supplies them.
    Healthy,
    /// HUMAN RULING: an empty dirty set but a non-empty delta. Impossible in a
    /// healthy state -- a delta only exists because something was dirty. Arises
    /// when a plain `sync_project` rewrites the sidecar with `dirty_paths: []`
    /// after a worktree sync had recorded a real set (`write_index_state`
    /// delegates to `write_index_state_with_dirty(root, &[])`). Must NOT be read
    /// as "nothing is dirty": that would query main with `exclude_paths` empty
    /// and let it silently serve every stale chunk.
    Suspect,
}

/// Pure decision at the core of the worktree branch -- see [`WorktreeIndexState`]
/// for what each variant means and why. Kept free of any store/filesystem access
/// so all meaningful combinations are testable without a live index.
/// `delta_has_chunks` only matters when `dirty_paths_empty`.
pub(crate) fn classify_worktree_index_state(
    sidecar_present: bool,
    dirty_paths_empty: bool,
    delta_has_chunks: bool,
) -> WorktreeIndexState {
    if !sidecar_present {
        return WorktreeIndexState::NotIndexed;
    }
    if !dirty_paths_empty {
        return WorktreeIndexState::Healthy;
    }
    if delta_has_chunks {
        WorktreeIndexState::Suspect
    } else {
        WorktreeIndexState::NotIndexed
    }
}

/// Why a linked worktree with no delta index got no results from main's index.
/// Each cause has its own remedy, so the hint names which one fired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoIndexCause {
    /// Main's index holds no chunks: building it here would not help, main must be built.
    MainEmpty,
    /// Main has chunks, but the paths changed since its indexed commit are unknown or
    /// above `MAX_APPROX_EXCLUDED`.
    ChangedUnknown,
}

/// Hint returned when a linked worktree has no usable index yet
/// (`WorktreeIndexState::NotIndexed`). Names the resolved delta project id and
/// both exits available while the vector index catches up: `codescout index`
/// to fix it, or the filesystem-backed tools that are already correct here.
pub(crate) fn worktree_no_index_hint(delta_id: &str, cause: NoIndexCause) -> String {
    let (why, fix) = match cause {
        NoIndexCause::MainEmpty => (
            "the main checkout's index holds no chunks",
            "Run codescout index in the main checkout; this worktree then searches through it",
        ),
        NoIndexCause::ChangedUnknown => (
            "the files changed since main's index was built cannot be listed, or too many changed",
            "Run codescout index here to index them — it only embeds what differs",
        ),
    };
    format!(
        "No semantic results for worktree project `{delta_id}`: it has no delta index, and the \
         main checkout's index cannot stand in ({why}). {fix}. `symbols`, `grep` and \
         `references` are computed from the filesystem and are already correct in this worktree."
    )
}

/// `Some(hint)` when the delta is not usable yet, `None` once it is. Split from
/// [`worktree_no_index_hint`] so both directions are testable without a live
/// store: a hint that fires unconditionally would pass a test that only checks
/// the positive direction while telling the caller nothing.
pub(crate) fn worktree_hint_for(
    delta_present: bool,
    delta_id: &str,
    cause: NoIndexCause,
) -> Option<String> {
    if delta_present {
        None
    } else {
        Some(worktree_no_index_hint(delta_id, cause))
    }
}

/// Main-only query for a linked worktree that has no delta index: main's index with the
/// worktree's changed files excluded (see `retrieval::worktree_changes`).
pub(crate) struct ApproximateMainPlan {
    /// Paths main must not serve: the worktree or main changed them.
    pub exclude: Vec<String>,
    /// Caveat for the response. Always present: main's index is built from main's working
    /// tree, so the answer is never exact.
    pub note: String,
}

/// `Some(plan)` when main can answer for this worktree, `None` when the caller must return the
/// no-index hint instead: the changed set is unknown, or main holds no chunks.
pub(crate) fn approximate_main_plan(
    changed: Option<Vec<String>>,
    main_has_chunks: bool,
) -> Option<ApproximateMainPlan> {
    let exclude = changed.filter(|_| main_has_chunks)?;
    let note = worktree_approximate_note(exclude.len());
    Some(ApproximateMainPlan { exclude, note })
}

/// Response caveat naming how many changed files the query could not search.
pub(crate) fn worktree_approximate_note(excluded: usize) -> String {
    format!(
        "This worktree has no delta index, so results come from the main checkout's index. \
         {excluded} file(s) changed here or in main are not searched, and line numbers may \
         differ from this tree: the result is approximate. Run codescout index here to \
         search them."
    )
}

/// Copies the plan's note onto the response as `approximate_note`.
pub(crate) fn apply_approximate_note(out: &mut Value, plan: &ApproximateMainPlan) {
    out["approximate_note"] = serde_json::json!(plan.note);
}

/// Report the selected archive filter and any shortfall from the bounded search.
pub(crate) fn apply_archived_note(
    out: &mut Value,
    archived: ArchiveMode,
    hidden: usize,
    more_unseen: bool,
) {
    out["archived"] = json!(archived);
    if hidden > 0 {
        out["hidden_archived"] = json!(hidden);
        out["include_archived_hint"] = json!("pass archived=\"include\" to include them");
    }
    if more_unseen {
        out["truncated"] = json!(true);
        let hint = if archived == ArchiveMode::Only {
            "Live chunks filled the search window. Narrow the query or raise `limit` to reach more archived results."
        } else {
            "archived chunks filled the search window, so live results may be missing. Narrow the query or raise `limit`."
        };
        out["truncated_hint"] = json!(hint);
    }
}

/// The query options for the main-only search: the caller's options plus the plan's exclusions.
pub(crate) fn approximate_main_opts(
    base: &crate::retrieval::search::SearchOpts,
    plan: &ApproximateMainPlan,
) -> crate::retrieval::search::SearchOpts {
    crate::retrieval::search::SearchOpts {
        exclude_paths: plan.exclude.clone(),
        ..base.clone()
    }
}

/// State-condition note for `WorktreeIndexState::Suspect` (see the human ruling on
/// that variant above). Surfaced in the response payload, never as a
/// `RecoverableError` -- this is evidence about the index's own bookkeeping, not
/// something the caller did wrong.
pub(crate) fn worktree_suspect_note(delta_id: &str) -> String {
    format!(
        "Worktree dirty-path tracking looks inconsistent for `{delta_id}`: the delta index has \
         chunks but no dirty paths are recorded, which should never happen in a healthy state (a \
         delta only exists because something was dirty). Main was queried with no path exclusions \
         below and may be serving stale chunks for files this worktree has changed. Re-run \
         codescout index here to repair the dirty-path record."
    )
}

/// The warning for a delta with no chunks although the sidecar records dirty paths: main leaves
/// those files out and the delta cannot supply them. `None` when no recorded path is a file with
/// content here, because a worktree that only deleted files has an empty delta too. A file that
/// the sync skips (ignored here, or with no text) also counts, so the note says "may".
pub(crate) fn worktree_empty_delta_note(
    delta_id: &str,
    worktree_root: &std::path::Path,
    dirty_paths: &[String],
) -> Option<String> {
    dirty_paths
        .iter()
        .any(|path| {
            std::fs::metadata(worktree_root.join(path))
                .is_ok_and(|file| file.is_file() && file.len() > 0)
        })
        .then(|| {
            format!(
                "The index of this checkout (`{delta_id}`) holds no chunks, so files that \
                 differ from main may be missing from these results. Run codescout index here."
            )
        })
}

/// `true` when `main_last_indexed_at` parses to a later instant than
/// `worktree_last_indexed_at`. `false` on any parse failure or absence --
/// silence rather than a false claim of freshness, matching the plan's rule that
/// undetectable drift is reported as silence, not reassurance.
pub(crate) fn main_reindexed_after_worktree(
    main_last_indexed_at: &str,
    worktree_last_indexed_at: &str,
) -> bool {
    let parse = |s: &str| chrono::DateTime::parse_from_rfc3339(s).ok();
    match (parse(main_last_indexed_at), parse(worktree_last_indexed_at)) {
        (Some(m), Some(w)) => m > w,
        _ => false,
    }
}

/// Note attached when [`main_reindexed_after_worktree`] fires. Also mentions --
/// cheaply, since this string is already being constructed -- the residual
/// double-serve window a partially-failed sync can still leave.
///
/// That window is NOT the one this note used to describe. I3 moved
/// `sync_worktree`'s sidecar write to *before* the delta upserts and made it a
/// hard error, so a failed sync can no longer leave a non-empty but incomplete
/// `dirty_paths` -- the recorded set is now always the complete one computed for
/// that run, or the sync refuses to proceed at all. What remains is the
/// opposite ordering: a path that went dirty -> clean since the last sync is
/// absent from the new sidecar (so main serves it, correctly), while its old
/// delta chunks survive until the prune, which an early return between the
/// upserts and that prune skips. Both copies then answer.
///
/// Still not checked here, for the same reason as before: detecting it needs the
/// delta's full chunk list, too expensive to scroll on a read path. It is named
/// rather than checked -- and it now requires the user to have reverted a file
/// to main's exact bytes, which is strictly rarer than the edit case I3 closed.
pub(crate) fn worktree_main_ahead_note() -> &'static str {
    "Note: the main checkout was re-indexed after this worktree's delta was built, so results \
     for unchanged files may reflect main's newer content. Re-run codescout index here \
     to refresh. (A sync that failed part-way can also leave stale delta chunks for a file you \
     have since reverted to match main: main serves it and the delta's leftover copy does too, \
     so the same path can appear twice.)"
}

/// `(main_exclude_paths, delta_exclude_paths)` for the two-source worktree query.
/// Main must exclude the worktree's dirty paths -- it would otherwise serve stale
/// content for files the worktree changed; the delta must exclude nothing -- it
/// holds exactly those dirty files and nothing else. Extracted so the wiring is
/// mutation-verifiable without a live store: swapping the two would starve the
/// delta query of the very paths `sync_worktree` upserted, while main keeps
/// serving what it should have excluded.
pub(crate) fn worktree_query_exclusions(dirty_paths: &[String]) -> (Vec<String>, Vec<String>) {
    (dirty_paths.to_vec(), Vec::new())
}

/// State-condition note for `main_project_id` having no indexed chunks at
/// all (pinned requirement 6's "main never indexed" arm). Surfaced in the
/// response payload, never as a `RecoverableError` -- the query still ran
/// and the delta's results (if any) are real; this only explains why main
/// contributed nothing.
pub(crate) fn worktree_main_never_indexed_note(main_id: &str) -> String {
    format!(
        "Main project `{main_id}` has no indexed chunks yet. Results below come only \
         from this worktree's delta -- main's own code is not represented. Run \
         codescout index in the main checkout to populate it."
    )
}

/// Every decision the worktree branch needs once it has already committed to
/// proceeding (`classification != NotIndexed`): which paths each of the two
/// queries excludes, and which state-condition notes (if any) the response
/// carries. Fields, not statements -- a caller wires each straight into the
/// two `SearchOpts` and the response `Value` with nothing left to swap by
/// accident; see `worktree_search_opts` and `apply_worktree_plan_notes`.
///
/// Deliberately takes no store/client reference -- `delta_has_chunks` (via
/// `classification`, already decided) and `main_has_chunks` are supplied by
/// the caller, which is the only thing that talks to the store. The one
/// filesystem read this function itself performs (`read_index_state` on
/// `main_repo`, for the drift note) is not a store call, so every branch is
/// fixturable with a plain `tempfile::tempdir()` and no live index -- see
/// `worktree_query_plan_tests`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WorktreeQueryPlan {
    pub main_id: String,
    pub delta_id: String,
    pub main_exclude: Vec<String>,
    pub delta_exclude: Vec<String>,
    /// Is main worth querying at all?
    ///
    /// `false` when main holds no indexed chunks: the query could then only
    /// ever return an empty page, and it would ship the entire
    /// `main_exclude` list to the store to find that out. On the state this
    /// design models most often -- main never indexed, so `sync_worktree`
    /// marks *every* file dirty -- that list is the whole repository. A
    /// field rather than an `if` at the call site so the skip is pinned by
    /// `worktree_query_plan`'s own tests.
    pub query_main: bool,
    pub warning: Option<String>,
    pub main_never_indexed_note: Option<String>,
    pub drift_note: Option<String>,
}

pub(crate) fn worktree_query_plan(
    main_repo: &std::path::Path,
    main_id: &str,
    delta_id: &str,
    classification: WorktreeIndexState,
    dirty_paths: &[String],
    worktree_last_indexed_at: &str,
    main_has_chunks: bool,
) -> WorktreeQueryPlan {
    let (main_exclude, delta_exclude) = worktree_query_exclusions(dirty_paths);

    let warning =
        (classification == WorktreeIndexState::Suspect).then(|| worktree_suspect_note(delta_id));

    let main_never_indexed_note =
        (!main_has_chunks).then(|| worktree_main_never_indexed_note(main_id));

    let drift_note = crate::retrieval::index_state::read_index_state(main_repo)
        .filter(|main_state| {
            main_reindexed_after_worktree(&main_state.last_indexed_at, worktree_last_indexed_at)
        })
        .map(|_| worktree_main_ahead_note().to_string());

    WorktreeQueryPlan {
        main_id: main_id.to_string(),
        delta_id: delta_id.to_string(),
        main_exclude,
        delta_exclude,
        query_main: main_has_chunks,
        warning,
        main_never_indexed_note,
        drift_note,
    }
}

/// The two `SearchOpts` the worktree branch queries with, built from a
/// shared base plus the plan's exclusions. This is the exact assignment
/// requirement 2's hazard lives in -- "does main get the dirty list, or does
/// the delta" -- turned into a value a test can assert on, rather than a
/// pair of statements only an integration test could observe.
pub(crate) fn worktree_search_opts(
    base: &crate::retrieval::search::SearchOpts,
    plan: &WorktreeQueryPlan,
) -> (
    crate::retrieval::search::SearchOpts,
    crate::retrieval::search::SearchOpts,
) {
    let mut main_opts = base.clone();
    main_opts.exclude_paths = plan.main_exclude.clone();
    let mut delta_opts = base.clone();
    delta_opts.exclude_paths = plan.delta_exclude.clone();
    (main_opts, delta_opts)
}

/// Copies whichever of the plan's notes are present onto the response
/// `Value`. The other half of the same "value, not statements" treatment as
/// `worktree_search_opts`: deleting the human-ruled `Suspect` warning, or
/// the drift note, now breaks this function's own test rather than only
/// being observable end-to-end.
pub(crate) fn apply_worktree_plan_notes(out: &mut Value, plan: &WorktreeQueryPlan) {
    if let Some(warning) = &plan.warning {
        out["worktree_state_warning"] = serde_json::json!(warning);
    }
    if let Some(note) = &plan.main_never_indexed_note {
        out["main_never_indexed_note"] = serde_json::json!(note);
    }
    if let Some(note) = &plan.drift_note {
        out["drift_note"] = serde_json::json!(note);
    }
}

pub struct SemanticSearch;

#[async_trait::async_trait]
impl Tool for SemanticSearch {
    fn name(&self) -> &str {
        "search_by_description"
    }

    /// Read, never advertised: `include_archived` (a bool spelling of `archived="include"`, in
    /// `resolve_archive_mode`), `mode` (`"full"` means `include_docs`, in `execute`), and the
    /// historical `include_memories` flag, which `prepare` handles with its own guidance.
    fn accepted_undeclared_params(&self) -> &'static [&'static str] {
        &["include_archived", "mode", "include_memories"]
    }

    /// `openWorld` stays at its `true` default: `RequiresEmbeddings`, and the embedder
    /// factory resolves `openai:` / a bare `url` to an arbitrary host.
    fn annotations(&self) -> Option<rmcp::model::ToolAnnotations> {
        crate::tools::annot::read_only_open()
    }

    fn description(&self) -> &str {
        "Find code, docs, and trackers by description or code snippet. \
             Returns ranked chunks with file path and line range, code before documents."
    }

    fn relevant_guide_topic(&self, _result: &Value) -> Option<&str> {
        Some("progressive-disclosure")
    }

    fn long_docs(&self) -> Option<&str> {
        Some(
                    "## When to use\n\
                 \n\
                 Use `search_by_description` when you are unsure where to look.\n\
                 Examples: \"retry logic for timed-out commands\", \"tracker for flaky worktree tests\".\n\
                 For known symbol names, prefer `symbols` (faster, exact).\n\
                 Search semantic memories with `memory(action=\"read\", query=...)`.\n\
                 \n\
                 ## Prerequisites\n\
                 \n\
                 The project index must be built: run `codescout index` first.\n\
                 Check status with `codescout index --status`.\n\
                 \n\
                 ## Key parameters\n\
                 \n\
                 - `query`: natural language or a code snippet.\n\
                 - `limit`: number of results (default 10). Raise to 20-30 for broad concepts.\n\
                 - `scope`: `\"project\"` (default), `\"libraries\"`, `\"all\"`, or `\"lib:<name>\"`.\n\
                 - `archived`: `exclude` (default), `only`, or `include` for Markdown under `archive/`.\n\
                   `only` searches archived Markdown. With `include_docs=true`, `include` searches live and archived documents.\n\
                   `include_archived=true` is an alias for `include` when `archived` is omitted.\n\
                 - `project_id`: filter to a specific workspace sub-project. One with no index of its\n\
                   own is searched in the index of the workspace root (`scope_note` says so), as is a\n\
                   session focused on it that passes no id. Result `file_path`s are\n\
                   relative to the root `read_file` resolves against, not the sub-project, so they feed\n\
                   `read_file` unchanged: workspace-root-relative from the workspace root, `../<member>/...`\n\
                   from a sibling member, and member-relative when the call is pinned to the member itself\n\
                   with `workspace=<member root>` or the session is focused on it.\n\
                 - `include_docs`: include indexed Markdown, including docs and trackers (default true).\n\
                   Code and documents are then ranked apart: code takes half of `limit` and any odd\n\
                   place, documents the rest. A kind with too few hits leaves its places to the other.\n\
                 \n\
                 ## Output\n\
                 \n\
                 `results` is one list, code first, then documents, each by relevance. A second chunk of\n\
                 a file comes after the first chunk of each file, and a test file after the code, unless\n\
                 the query names tests.\n\
                 Each result has `file_path`, `start_line`, `end_line`, and `content`. `source` is\n\
                 present only when it is not `\"project\"`. `score` is present only\n\
                 when it measures relevance (a cross-encoder, `CODESCOUT_RERANK=1`, or a dense-only\n\
                 stack); when there is none — or when `CODESCOUT_RERANK=1` failed and fell back —\n\
                 `score_note` says why. Use `symbols` or\n\
                 `read_file(start_line=N, end_line=M)` for more context\n\
                 around the chunk.\n\
                 `more_files` names the files that rank next, code first, with no text. It is left out\n\
                 when it would push the answer into a buffer.\n\
                 \n\
                 ## Worktree response fields (linked git worktree only)\n\
                 \n\
                 Called from inside a linked git worktree with no explicit `project_id`, the query\n\
                 ranks main's index and a per-worktree delta as one list, and the response may\n\
                 carry:\n\
                 \n\
                 - `drift_note`: main was reindexed after this worktree's own delta was built, so\n\
                   unchanged-file results may reflect main's newer content. Re-run\n\
                   `codescout index` here.\n\
                 - `worktree_state_warning`: the delta has chunks but no recorded dirty paths, an\n\
                   inconsistent state — main was queried with no path exclusions and may serve\n\
                   stale chunks. Or changed files are recorded but the delta has no chunks, so\n\
                   those files may be missing. Re-run `codescout index` here to repair both.\n\
                 - `main_never_indexed_note`: main has no indexed chunks at all, so every result\n\
                   below comes only from this worktree's own delta. Run `codescout index`\n\
                   in the main checkout.\n\
                 - `approximate_note`: the worktree has no delta index, so the results come from\n\
                   main's index with the files changed in the worktree or in main left out. The note\n\
                   names how many. Run `codescout index` here to search them.\n\
                 \n\
                 Each is an informational string, present only when its condition applies. None is\n\
                 an error — the query still ran.\n\
                 \n\
                 ## Tips\n\
                 \n\
                 - Short, specific queries beat long prose.\n\
                 - Each group is ranked by relevance; re-query with a different angle if the top\n\
                   hits miss.",
                )
    }
    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["query"],
            "properties": {
                "query": { "type": "string", "description": "Natural language or code snippet to search for" },
                "path": { "type": "string", "description": "Search only this file or directory, relative to the selected index root (e.g. src/)." },
                "limit": { "type": "integer", "default": 10, "description": "Max results to return (default 10)." },
                "offset": { "type": "integer", "description": "Skip N results; offset+limit<=500" },
                "archived": { "type": "string", "enum": ["exclude", "only", "include"], "default": "exclude", "description": "Markdown under archive/: leave out, search only it, or include it." },
                "project_id": { "type": "string", "description": "Filter to a workspace project ID." },
                "include_docs": { "type": "boolean", "default": true, "description": "Include indexed Markdown, including docs and trackers, listed after the code." }
            }
        })
    }
    async fn call(&self, input: Value, ctx: &ToolContext) -> anyhow::Result<Value> {
        let prepared = prepare(&input, ctx).await?;
        let client = crate::retrieval::client::RetrievalClient::from_env(prepared.root.as_deref())
            .await
            .map_err(|e| map_from_env_error(e, prepared.backend))?;
        execute(&input, ctx, &client, prepared).await
    }

    fn format_compact(&self, result: &Value) -> Option<String> {
        Some(format_semantic_search(result))
    }

    fn availability(&self, _caps: &crate::tools::ToolCapabilities) -> crate::tools::Availability {
        crate::tools::Availability::RequiresEmbeddings
    }
}

/// Everything `SemanticSearch::call` resolves before it builds the retrieval client.
pub(super) struct Prepared {
    query: String,
    limit: usize,
    limit_note: Option<String>,
    offset: usize,
    archived: ArchiveMode,
    path: Option<String>,
    library_id: Option<String>,
    project_id: String,
    root: Option<std::path::PathBuf>,
    backend: crate::retrieval::code_store::VectorBackend,
}

fn resolve_path(input: &Value) -> anyhow::Result<Option<String>> {
    let Some(value) = input.get("path") else {
        return Ok(None);
    };
    let invalid = || {
        crate::error::RecoverableError::with_hint(
            "Invalid path filter",
            "Set path to a file or directory relative to the search index root, for example \"src/\".",
        )
    };
    let path = value.as_str().ok_or_else(invalid)?.replace('\\', "/");
    let parts: Vec<&str> = path
        .split('/')
        .filter(|part| !matches!(*part, "" | "."))
        .collect();
    if path.trim().is_empty()
        || path.starts_with('/')
        || path.contains('\0')
        || parts.contains(&"..")
        || parts.first().is_some_and(
            |part| matches!(part.as_bytes(), [drive, b':', ..] if drive.is_ascii_alphabetic()),
        )
    {
        return Err(invalid().into());
    }
    Ok((!parts.is_empty()).then(|| parts.join("/")))
}

fn apply_empty_path_hint(out: &mut Value, path: Option<&str>, offset: usize) {
    let Some(path) = path else {
        return;
    };
    if offset == 0 && out.get("hint").is_none() && out["total"] == 0 {
        out["hint"] = json!(format!(
            "No indexed chunks matched path {path:?} with the current filters."
        ));
    }
}

fn resolve_archive_mode(input: &Value) -> anyhow::Result<ArchiveMode> {
    match input.get("archived") {
        Some(value) => serde_json::from_value(value.clone()).map_err(|_| {
            crate::error::RecoverableError::with_hint(
                "Invalid archived filter",
                "Set archived to \"exclude\", \"only\", or \"include\".",
            )
            .into()
        }),
        None if parse_bool_param(&input["include_archived"]) => Ok(ArchiveMode::Include),
        None => Ok(ArchiveMode::Exclude),
    }
}

/// Parse and resolve the request. Reads no embedder or store, so a test can call it
/// and hand `execute` a client of its own.
pub(super) async fn prepare(input: &Value, ctx: &ToolContext) -> anyhow::Result<Prepared> {
    let query = crate::tools::require_str_param(input, "query")?;
    if query.trim().is_empty() {
        return Err(crate::error::RecoverableError::with_hint(
                "'query' must be a non-empty string",
                "Provide a natural-language phrase or code snippet describing what to search for (e.g. query=\"how does the embedding cache evict entries\").",
            )
            .into());
    }
    super::detail_level::refuse_detail_level(input)?;
    let (limit, limit_note) = super::limit::resolve_limit(input)?;
    let offset = super::offset::resolve_offset(input, limit)?;
    let archived = resolve_archive_mode(input)?;
    let path = resolve_path(input)?;

    // Give older callers the supported memory query before opening the retrieval client.
    if parse_bool_param(&input["include_memories"]) {
        return Err(crate::error::RecoverableError::with_hint(
            "include_memories is unavailable for search_by_description",
            "Use `memory(action=\"read\", query=...)` for semantic memory search.",
        )
        .into());
    }
    // Strict parse: an unrecognized `scope` (e.g. a typo, or "umbrella" from
    // doc/librarian's different scope axis) is a caller error, not a silent
    // fold into project-scope search. `Scope::Libraries`/`Scope::All` parse
    // fine but are otherwise UNUSED below — this backend only ever searches
    // one project id (Phase 7 note above) — so passing them does not yet
    // broaden the search. `Scope::Library` is searched: see `library_id`.
    let scope_raw = input.get("scope").and_then(|v| v.as_str());
    let scope = crate::library::scope::Scope::parse(scope_raw).map_err(|raw| {
        crate::error::RecoverableError::with_hint(
            format!("unrecognized scope '{raw}'"),
            crate::library::scope::SCOPE_ACCEPTED_HINT,
        )
    })?;
    // A library's index is stored under the project id `lib:<name>` in the same `code_chunks`
    // collection as code, so a library search is the ordinary search aimed at that id. The registry is checked first: an unregistered or unindexed library would
    // otherwise come back as an empty page that looks like "no match".
    let library_id = match &scope {
        crate::library::scope::Scope::Library(name) => {
            let indexed = ctx
                .agent
                .with_project_at(ctx.workspace_override.as_deref(), |p| {
                    Ok(p.library_registry.lookup(name).map(|e| e.indexed))
                })
                .await
                .map_err(|_| {
                    crate::error::RecoverableError::with_hint(
                        "No active project. Use workspace(action='activate') first.",
                        "Call workspace(action='activate', path=\"/path/to/project\") to set the active project.",
                    )
                })?;
            match indexed {
                None => {
                    return Err(crate::error::RecoverableError::with_hint(
                        format!("library '{name}' is not registered"),
                        "Use `workspace(action='libraries')` to see registered libraries, or \
                         `workspace(action='register_library', ...)` to add one.",
                    )
                    .into());
                }
                Some(false) => return Err(unindexed_library_refusal(ctx, name).await.into()),
                Some(true) => Some(format!("lib:{name}")),
            }
        }
        _ => None,
    };

    if let Some(p) = ctx.progress.as_ref() {
        p.report_text("loading embedding model").await;
    }
    let project_id = if let Some(id) = &library_id {
        id.clone()
    } else if let Some(pid) = input.get("project_id").and_then(|v| v.as_str()) {
        pid.to_string()
    } else {
        ctx.agent
                .with_project_at(ctx.workspace_override.as_deref(), |p| {
                    Ok(p.config.project.name.clone())
                })
                .await
                .map_err(|_| {
                    crate::error::RecoverableError::with_hint(
                        "No active project. Use workspace(action='activate') first.",
                        "Call workspace(action='activate', path=\"/path/to/project\") to set the active project.",
                    )
                })?
    };
    let root = ctx
        .agent
        .project_root_for(ctx.workspace_override.as_deref())
        .await;
    let backend = crate::retrieval::code_store::VectorBackend::resolve();
    Ok(Prepared {
        query: query.to_string(),
        limit,
        limit_note,
        offset,
        archived,
        path,
        library_id,
        project_id,
        root,
        backend,
    })
}

/// Run the search with the given client and shape the response.
///
/// A member with no index of its own is searched as the workspace root is by default, linked
/// worktree included, narrowed to the member's directory.
pub(super) async fn execute(
    input: &Value,
    ctx: &ToolContext,
    client: &crate::retrieval::client::RetrievalClient,
    mut prepared: Prepared,
) -> anyhow::Result<Value> {
    let Some(scope) = root_index_scope(input, ctx, client, &prepared).await else {
        if let Some(hint) = other_repository_hint(input, ctx, client, &prepared).await {
            let mut out = search_response(&[], &[], prepared.limit);
            out["hint"] = json!(hint);
            if let Some(note) = &prepared.limit_note {
                out["limit_note"] = json!(note);
            }
            return Ok(out);
        }
        let mut out = search_index(input, ctx, client, prepared).await?;
        finish_more_files(&mut out);
        return Ok(out);
    };
    let focused_root = prepared.root.replace(scope.workspace_root.clone());
    prepared.project_id = scope.root_id;
    prepared.path = scope.path;
    let mut as_the_root = input.clone();
    if let Some(fields) = as_the_root.as_object_mut() {
        fields.remove("project_id");
    }
    let mut out = search_index(&as_the_root, ctx, client, prepared).await?;

    let focused_root = focused_root.map(|root| canonical(&root));
    let rows = out.as_object_mut().into_iter().flat_map(|o| {
        o.iter_mut()
            .filter(|(key, _)| matches!(key.as_str(), "results" | "more_files"))
            .filter_map(|(_, rows)| rows.as_array_mut())
            .flatten()
    });
    for result in rows {
        let Some(file) = result["file_path"].as_str() else {
            continue;
        };
        let file = scope.workspace_root.join(file);
        if let Some(path) = focused_root
            .as_deref()
            .and_then(|root| relative_path_between(root, &file))
        {
            result["file_path"] = json!(crate::util::fs::to_forward_slash(&path));
        }
    }
    out["scope_note"] = json!(format!(
        "`{}` has no index of its own: searched the index of the workspace root under `{}/`.",
        scope.member, scope.member_dir
    ));
    finish_more_files(&mut out);
    Ok(out)
}

fn canonical(path: &std::path::Path) -> std::path::PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The root of the workspace this call works in: the pinned one, else the session's.
async fn workspace_root(ctx: &ToolContext) -> Option<std::path::PathBuf> {
    Some(canonical(&match ctx.workspace_override.as_deref() {
        Some(pin) => pin.to_path_buf(),
        None => ctx.agent.default_workspace_root().await?,
    }))
}

/// The directory of the project of this workspace that `project_id` names, by the name in the
/// root's `project.toml`, by its listed id, or by the id that a workspace above gives the root.
/// `None` for an id from elsewhere: the caller asks for that index, whoever owns it.
async fn project_dir(
    ctx: &ToolContext,
    workspace_root: &std::path::Path,
    project_id: &str,
) -> Option<std::path::PathBuf> {
    if crate::config::project::ProjectConfig::load_or_default(workspace_root)
        .is_ok_and(|config| config.project.name == project_id)
    {
        return Some(workspace_root.to_path_buf());
    }
    let listed = ctx
        .agent
        .discovered_projects_at(ctx.workspace_override.as_deref())
        .await;
    if let Some(project) = listed.into_iter().find(|p| p.id == project_id) {
        return Some(canonical(&workspace_root.join(project.relative_root)));
    }
    let id_above = crate::agent::workspace_member_id(workspace_root).await;
    (id_above.as_deref() == Some(project_id)).then(|| workspace_root.to_path_buf())
}

/// What to add to the note of a member with two names when another checkout holds the id its
/// workspace gives it: `codescout index` in the member, which the note names, is refused then.
fn id_held_elsewhere(
    client: &crate::retrieval::client::RetrievalClient,
    two: &crate::workspace::TwoNames,
) -> Option<String> {
    let owner = client.other_index_owner(&two.id, &two.root)?;
    Some(format!(
        " The index `{}` belongs to another checkout, {}, so run `codescout index` in the workspace \
         root and not in the member.",
        two.id,
        owner.display()
    ))
}

/// Why this project's search has nothing to read, when the index under its name is another
/// checkout's: whose it is, and how this project gets one. A workspace member is never told to choose
/// a new name: for one that has two, the note names the edit that leaves the one its workspace uses.
/// docs/boxes/knowledge/adr/2026-12-30-a-workspace-member-keeps-the-name-in-its-own-project-toml.md
async fn other_repository_hint(
    input: &Value,
    ctx: &ToolContext,
    client: &crate::retrieval::client::RetrievalClient,
    prepared: &Prepared,
) -> Option<String> {
    if prepared.library_id.is_some() {
        return None;
    }
    let workspace_root = workspace_root(ctx).await?;
    // `holder` is the directory whose index has the key `key`.
    let (key, dir, holder) = if has_explicit_project_id(input) {
        let dir = project_dir(ctx, &workspace_root, &prepared.project_id).await?;
        (prepared.project_id.clone(), dir.clone(), dir)
    } else {
        let dir = canonical(prepared.root.as_deref()?);
        // As in `search_index`: a linked worktree reads the index of its main checkout, and a
        // submodule that of its superproject.
        match crate::prompts::detect_worktree_info(&dir).and_then(|info| info.main_repo) {
            Some(main) => {
                let key = crate::retrieval::sync::worktree_ids(&main, &dir).0;
                (key, dir, main)
            }
            None => (prepared.project_id.clone(), dir.clone(), dir),
        }
    };
    let owner = client.other_index_owner(&key, &holder)?;
    let whose = crate::retrieval::index_owner::owned_elsewhere(&key, &owner);
    // What the workspace calls this project, when a workspace lists it.
    let member_id = if dir == workspace_root {
        crate::agent::workspace_member_id(&dir).await
    } else {
        ctx.agent
            .discovered_projects_at(ctx.workspace_override.as_deref())
            .await
            .into_iter()
            .find(|p| canonical(&workspace_root.join(&p.relative_root)) == dir)
            .map(|p| p.id)
    };
    let two_names = member_id
        .as_deref()
        .and_then(|id| crate::workspace::TwoNames::of(&dir, id));
    if let Some(two) = two_names.as_ref().filter(|two| two.name == key) {
        let mut hint = format!("{whose} Nothing was searched, because {}", two.note());
        let collection = client.config.collection("code_chunks");
        if let Some(held) = id_held_elsewhere(client, two) {
            hint.push_str(&held);
        } else if client
            .project_has_chunks(&collection, &two.id)
            .await
            .unwrap_or(false)
        {
            hint.push_str(&format!(
                " The index `{0}` holds chunks: pass `{0}` as project_id to search it now.",
                two.id
            ));
        }
        return Some(hint);
    }
    let remedy = if let Some(remedy) = client.index_owner_dir.as_deref().and_then(|owners| {
        crate::retrieval::index_owner::other_checkout_remedy(owners, &key, &holder, &owner)
    }) {
        remedy
    } else if dir != workspace_root {
        format!(
            "Run codescout index in the workspace root {}: that index covers this project.",
            workspace_root.display()
        )
    } else if member_id.is_some() {
        "Run codescout index in the root of the workspace above, and search there: that index \
         covers this project."
            .to_string()
    } else {
        format!(
            "Give this project its own name: set `name` under [project] in \
             {}/.codescout/project.toml, then run codescout index.",
            crate::retrieval::index_owner::identity_of(&holder).display()
        )
    };
    let also = two_names
        .filter(|two| two.id == key)
        .map(|two| format!(" Also, {}", two.note()))
        .unwrap_or_default();
    Some(format!("{whose} Nothing was searched. {remedy}{also}"))
}

/// Where a workspace member is searched when it has no index of its own: in the index of the
/// workspace root, which `codescout index` builds over the files of every member.
pub(crate) struct RootIndexScope {
    pub(crate) member: String,
    /// `.` for the root project listed under an id of its own.
    pub(crate) member_dir: String,
    pub(crate) workspace_root: std::path::PathBuf,
    pub(crate) root_id: String,
    /// The member's directory joined with the caller's `path`; `None` for the whole root.
    pub(crate) path: Option<String>,
    /// On a per-root store (`sqlite-vec`) when `member_root != workspace_root` and
    /// `resolve_root_client` is enabled, the client opened against `workspace_root` so the caller
    /// queries `<workspace_root>/.codescout/embeddings` rather than the member's empty store.
    pub(crate) root_client: Option<std::sync::Arc<dyn crate::retrieval::search::CodeChunkSearch>>,
}

/// Inputs to [`root_index_scope_for`]: the project a code-index read targets, whether named
/// explicitly by `project_id` or implied by the session's focus.
pub(crate) struct MemberScopeQuery<'a> {
    /// Workspace pin for this call (already resolved once by `call_pin` or
    /// `ctx.workspace_override`).
    pub(crate) pin: Option<&'a std::path::Path>,
    /// `Some(id)` when the call explicitly passed `project_id`; `None` when targeting focus.
    pub(crate) explicit_project_id: Option<&'a str>,
    /// The index key that a direct search would query for this project.
    pub(crate) project_id: &'a str,
    /// Directory of the focused project (when `explicit_project_id` is `None`) or of the target
    /// project.
    pub(crate) target_dir: &'a std::path::Path,
    /// Optional sub-path relative to the member (for `search_by_description`).
    pub(crate) path: Option<&'a str>,
    /// `true` for `search_by_description` (where `search_index` runs main+delta overlay and
    /// produces the worktree's own missing-index hint); `false` for `find_semantic_anchors`
    /// (which calls `search_code` directly on `root_id`, so `root_id` must actually hold chunks).
    pub(crate) allow_unindexed_worktree_root: bool,
    /// `true` for `find_semantic_anchors` (where `checkout_keys_and_dir` already derived a
    /// linked-worktree member's main checkout key, so it stays on its own index even when named
    /// explicitly by `project_id`); `false` for `search_by_description` (preserving explicit
    /// `project_id` fallback to the enclosing workspace root's index).
    pub(crate) keep_member_worktree_on_own_index: bool,
    /// `true` for `find_semantic_anchors`, so a per-root store (`sqlite-vec`) checks and queries
    /// the workspace root's own `.codescout/embeddings` directory instead of the member's.
    pub(crate) resolve_root_client: bool,
}

/// The scope of a code-index read that names a member of this workspace by `project_id`, or names
/// none while the session is focused on one, when the member holds no chunks and the root's index
/// can answer. `Ok(None)` keeps the search as the caller asked for it: an id that names no
/// member, a member with its own index, a workspace with no index, or another repository's index.
/// Errors from `has_code_index` or opening the workspace root's client are propagated so callers
/// can surface store failures instead of masking them. Chunks of another repository under the
/// same name are never treated as an index here.
pub(crate) async fn root_index_scope_for(
    ctx: &ToolContext,
    client: &dyn crate::retrieval::search::CodeChunkSearch,
    query: MemberScopeQuery<'_>,
) -> anyhow::Result<Option<RootIndexScope>> {
    let Some(workspace_root) = (match query.pin {
        Some(pin) => Some(canonical(pin)),
        None => workspace_root(ctx).await,
    }) else {
        return Ok(None);
    };
    let target_dir = canonical(query.target_dir);
    // A focused root or a focused linked worktree is searched through its own checkout, member or
    // not.
    if query.explicit_project_id.is_none()
        && (target_dir == workspace_root
            || crate::util::path_security::worktree_main_root(&target_dir).is_some())
    {
        return Ok(None);
    }
    let Some(member) = ctx
        .agent
        .discovered_projects_at(query.pin)
        .await
        .into_iter()
        .find(|p| match query.explicit_project_id {
            Some(id) => p.id == id,
            None => canonical(&workspace_root.join(&p.relative_root)) == target_dir,
        })
    else {
        return Ok(None);
    };
    let member_root = canonical(&workspace_root.join(&member.relative_root));
    // A member that IS itself a linked worktree of another repository keeps its own main
    // checkout's index when the caller already derived that key (`find_semantic_anchors`).
    if query.keep_member_worktree_on_own_index
        && member_root != workspace_root
        && crate::util::path_security::worktree_main_root(&member_root).is_some()
    {
        return Ok(None);
    }
    let member_dir = crate::util::fs::to_forward_slash(&member.relative_root);
    let dir_parts = member_dir
        .split('/')
        .filter(|part| !matches!(*part, "" | "."));
    let is_root = dir_parts.clone().next().is_none();
    // `search_by_description` (`allow_unindexed_worktree_root == true`) matches `project_sync`
    // and `search_index` by using `detect_worktree_info` (which includes git submodules whose
    // index lives under `<super>@modules%2F<sub>`), preserving existing submodule member search behavior.
    // `find_semantic_anchors` (`allow_unindexed_worktree_root == false`) queries `root_id`
    // directly with no delta overlay, so it uses strict `worktree_main_root` (which rejects git
    // submodules) and never adopts a superproject's index identity.
    let main_repo = if query.allow_unindexed_worktree_root {
        crate::prompts::detect_worktree_info(&workspace_root).and_then(|info| info.main_repo)
    } else {
        crate::util::path_security::worktree_main_root(&workspace_root)
    };
    let root_id = match &main_repo {
        Some(main) => crate::retrieval::sync::worktree_ids(main, &workspace_root).0,
        None => match crate::config::project::ProjectConfig::load_or_default(&workspace_root) {
            Ok(config) => config.project.name,
            Err(_) => return Ok(None),
        },
    };
    // A member whose id is the configured name of the root has no key of its own: the chunks
    // under it are the root's.
    if root_id == query.project_id {
        if is_root {
            return Ok(None);
        }
    } else if client
        .other_index_owner(query.project_id, &member_root)
        .is_none()
        && client.has_code_index(query.project_id).await?
    {
        return Ok(None);
    }
    // On a per-root store (`sqlite-vec`), the workspace root's index lives under
    // `<workspace_root>/.codescout/embeddings`, not `<member_root>/.codescout/embeddings`.
    let owned_root_client =
        if query.resolve_root_client && client.is_per_root_store() && member_root != workspace_root
        {
            Some(ctx.agent.code_search(Some(&workspace_root)).await?)
        } else {
            None
        };
    let root_client: &dyn crate::retrieval::search::CodeChunkSearch =
        owned_root_client.as_deref().unwrap_or(client);
    let owner_dir = main_repo.as_deref().unwrap_or(&workspace_root);
    if root_client.other_index_owner(&root_id, owner_dir).is_some() {
        return Ok(None);
    }
    // In `search_by_description`, the index of a linked worktree is main's plus a delta, under
    // keys the default search derives; that search also says what is missing. In
    // `find_semantic_anchors`, `search_code` queries `root_id` directly, so `root_id` must have
    // chunks.
    let is_worktree = main_repo.is_some();
    if !(is_worktree && query.allow_unindexed_worktree_root)
        && !root_client.has_code_index(&root_id).await?
    {
        return Ok(None);
    }
    let parts: Vec<&str> = dir_parts
        .chain(query.path.unwrap_or_default().split('/'))
        .filter(|part| !part.is_empty())
        .collect();
    let path = (!parts.is_empty()).then(|| parts.join("/"));
    Ok(Some(RootIndexScope {
        member: member.id,
        member_dir: if is_root { ".".into() } else { member_dir },
        workspace_root,
        root_id,
        path,
        root_client: owned_root_client,
    }))
}

/// The scope of a search that names a member of this workspace by `project_id`, or names none
/// while the session is focused on one, when the member holds no chunks and the root's index can
/// answer. `None` keeps the search as the caller asked for it: a library, an id that names no
/// member, a member with its own index, a workspace with no index, a lookup that failed. Chunks of
/// another repository under the same name are no index here.
async fn root_index_scope(
    input: &Value,
    ctx: &ToolContext,
    client: &crate::retrieval::client::RetrievalClient,
    prepared: &Prepared,
) -> Option<RootIndexScope> {
    if prepared.library_id.is_some() {
        return None;
    }
    let target_dir = prepared.root.as_deref()?;
    let explicit_project_id =
        has_explicit_project_id(input).then_some(prepared.project_id.as_str());
    root_index_scope_for(
        ctx,
        client,
        MemberScopeQuery {
            pin: ctx.workspace_override.as_deref(),
            explicit_project_id,
            project_id: &prepared.project_id,
            target_dir,
            path: prepared.path.as_deref(),
            allow_unindexed_worktree_root: true,
            keep_member_worktree_on_own_index: false,
            resolve_root_client: false,
        },
    )
    .await
    .ok()
    .flatten()
}

/// Search one index (a linked worktree reads main's and its own delta as one).
async fn search_index(
    input: &Value,
    ctx: &ToolContext,
    client: &crate::retrieval::client::RetrievalClient,
    prepared: Prepared,
) -> anyhow::Result<Value> {
    let Prepared {
        query,
        limit,
        limit_note,
        offset,
        archived,
        path,
        library_id,
        project_id,
        root,
        backend,
    } = prepared;
    let query = query.as_str();
    let include_docs = input["include_docs"]
        .as_bool()
        .or_else(|| input["mode"].as_str().map(|mode| mode == "full"))
        .unwrap_or(true);
    let opts = crate::retrieval::search::SearchOpts {
        limit: limit + offset,
        overfetch: ((limit + offset) * 2).max(crate::retrieval::search::SPREAD_BLOCK),
        rerank: true,
        chunks: match (archived, include_docs) {
            // Archived chunks are documents, whatever `include_docs` says.
            (ArchiveMode::Only, _) => Chunks::One(ChunkKind::Documents),
            (_, true) => Chunks::CodeAndDocuments,
            (_, false) => Chunks::One(ChunkKind::Code),
        },
        exclude_paths: Vec::new(),
        path: path.clone(),
        archived,
        spread_files: true,
    };
    if let Some(p) = ctx.progress.as_ref() {
        p.report_text("searching").await;
    }

    // A linked worktree's own project id never gets a `sync_project` collection
    // -- `codescout index` routes a worktree root to `sync_worktree`
    // instead (Task 6), which populates `<main>@<worktree-name>` (git's own
    // worktree name, not the checkout directory's basename -- see
    // `retrieval::sync::worktree_key`) and records the worktree's dirty paths
    // in its own `.codescout/index-state.json`. So when `root` is a worktree,
    // rank main (with the dirty paths excluded) and that delta project as ONE
    // list -- never the worktree's own `project_id`, which has nothing indexed
    // under it at all. The union happens at the store, not here; see the call
    // to `search_code_overlay` below.
    //
    // Skipped entirely when the caller passed an explicit `project_id`: that
    // names a specific collection to search, and redirecting it to main+delta
    // would silently ignore the caller's choice. A library search is skipped for
    // the same reason: `lib:<name>` is a project id of its own, not a worktree's.
    let explicit_project_id = has_explicit_project_id(input);
    if !explicit_project_id && library_id.is_none() {
        let worktree_main_repo = root
            .as_deref()
            .and_then(crate::prompts::detect_worktree_info)
            .and_then(|info| info.main_repo);
        if let Some(main_repo) = worktree_main_repo {
            let worktree_root = root
                .clone()
                .expect("main_repo only resolves from a Some(root)");
            // Single shared derivation -- see `worktree_ids`'s doc comment.
            // Task 6's producer side goes through the exact same function.
            let (main_project_id, delta_id) =
                crate::retrieval::sync::worktree_ids(&main_repo, &worktree_root);
            let collection = client.config.collection("code_chunks");

            let state = crate::retrieval::index_state::read_index_state(&worktree_root);
            let dirty_paths_empty = state
                .as_ref()
                .map(|s| s.dirty_paths.is_empty())
                .unwrap_or(true);
            let delta_has_chunks = if state.is_some() {
                client
                    .project_has_chunks(&collection, &delta_id)
                    .await
                    .map_err(|e| {
                        let hint = classify_search_error(&e.to_string(), &delta_id, backend);
                        crate::error::RecoverableError::with_hint(
                            super::search_error::stack_search_failed(&e),
                            hint,
                        )
                    })?
            } else {
                false
            };
            let classification =
                classify_worktree_index_state(state.is_some(), dirty_paths_empty, delta_has_chunks);

            // A worktree with no delta index: main's index answers, minus the files the
            // worktree changed. Read-only; any gap (no chunks in main, unknown or oversized
            // changed set) falls through to the no-index hint below.
            let mut no_index_cause = NoIndexCause::ChangedUnknown;
            if classification == WorktreeIndexState::NotIndexed {
                let main_has_chunks = client
                    .project_has_chunks(&collection, &main_project_id)
                    .await
                    .map_err(|e| {
                        let hint = classify_search_error(&e.to_string(), &main_project_id, backend);
                        crate::error::RecoverableError::with_hint(
                            super::search_error::stack_search_failed(&e),
                            hint,
                        )
                    })?;
                if !main_has_chunks {
                    no_index_cause = NoIndexCause::MainEmpty;
                }
                let changed = if main_has_chunks {
                    // git2's diff and the untracked scan are synchronous file I/O, so they run
                    // off the async workers. A failed join reads as an unknown changed set.
                    let (main_for_scan, worktree_for_scan) =
                        (main_repo.clone(), worktree_root.clone());
                    tokio::task::spawn_blocking(move || {
                        crate::retrieval::worktree_changes::approximate_changed_paths(
                            &main_for_scan,
                            &worktree_for_scan,
                        )
                    })
                    .await
                    .ok()
                    .flatten()
                } else {
                    None
                };
                if let Some(plan) = approximate_main_plan(changed, main_has_chunks) {
                    let main_opts = approximate_main_opts(&opts, &plan);
                    let page = client
                        .search_code(&main_project_id, query, main_opts)
                        .await
                        .map_err(|e| {
                            let hint =
                                classify_search_error(&e.to_string(), &main_project_id, backend);
                            crate::error::RecoverableError::with_hint(
                                super::search_error::stack_search_failed(&e),
                                hint,
                            )
                        })?;
                    let hidden_archived = page.hidden_archived;
                    let more_unseen = page.more_unseen;
                    let rerank_outcome = page.rerank_outcome;
                    let mut hits = page.hits;
                    super::offset::turn_to_page(&mut hits, offset);
                    let mut out = search_response(&hits, &page.further, limit);
                    super::score::stamp_scores(
                        &mut out,
                        &hits,
                        crate::retrieval::client::RetrievalClient::dense_only(
                            &client.config,
                            client.lite,
                        ),
                        &rerank_outcome,
                    );
                    if let Some(note) = &limit_note {
                        out["limit_note"] = serde_json::json!(note);
                    }
                    apply_approximate_note(&mut out, &plan);
                    apply_archived_note(&mut out, archived, hidden_archived, more_unseen);
                    apply_empty_path_hint(&mut out, path.as_deref(), offset);
                    if let Some(note) = index_skip_note(root.as_deref()) {
                        out["index_degraded_note"] = serde_json::json!(note);
                    }
                    return Ok(out);
                }
            }

            if let Some(hint) = worktree_hint_for(
                classification != WorktreeIndexState::NotIndexed,
                &delta_id,
                no_index_cause,
            ) {
                let mut out = search_response(&[], &[], limit);
                apply_archived_note(&mut out, archived, 0, false);
                out["hint"] = serde_json::json!(hint);
                if let Some(note) = &limit_note {
                    out["limit_note"] = serde_json::json!(note);
                }
                return Ok(out);
            }

            let state =
                state.expect("classification other than NotIndexed implies a parsed sidecar");

            // Requirement 6's "main never indexed" arm: one additional
            // remote call, only in this already-worktree-specific branch
            // that is about to query main anyway -- never unconditional on
            // every search.
            let main_has_chunks = client
                .project_has_chunks(&collection, &main_project_id)
                .await
                .map_err(|e| {
                    let hint = classify_search_error(&e.to_string(), &main_project_id, backend);
                    crate::error::RecoverableError::with_hint(
                        super::search_error::stack_search_failed(&e),
                        hint,
                    )
                })?;

            let mut plan = worktree_query_plan(
                &main_repo,
                &main_project_id,
                &delta_id,
                classification,
                &state.dirty_paths,
                &state.last_indexed_at,
                main_has_chunks,
            );
            if !delta_has_chunks {
                plan.warning =
                    worktree_empty_delta_note(&delta_id, &worktree_root, &state.dirty_paths);
            }
            let (main_opts, delta_opts) = worktree_search_opts(&opts, &plan);

            // ONE ranking over main + delta, not two lists merged by score.
            // Scores are only comparable across queries on some backends,
            // and the default one (Qdrant, hybrid RRF) is not among them --
            // `CodeVectorStore::query_overlay` carries the full argument.
            // The tool layer must not learn which backend is underneath, so
            // the union is expressed at the store and this stays one call.
            //
            // `plan.query_main` is false exactly when main holds no indexed
            // chunks; the query would then return an empty page after
            // shipping the whole exclusion list to find that out, so the
            // delta is queried alone. `plan.main_never_indexed_note` still
            // explains the empty contribution in the response payload.
            let page = if plan.query_main {
                client
                    .search_code_overlay(&main_project_id, &delta_id, query, main_opts)
                    .await
                    .map_err(|e| {
                        let hint = classify_search_error(&e.to_string(), &main_project_id, backend);
                        crate::error::RecoverableError::with_hint(
                            super::search_error::stack_search_failed(&e),
                            hint,
                        )
                    })?
            } else {
                client
                    .search_code(&delta_id, query, delta_opts)
                    .await
                    .map_err(|e| {
                        let hint = classify_search_error(&e.to_string(), &delta_id, backend);
                        crate::error::RecoverableError::with_hint(
                            super::search_error::stack_search_failed(&e),
                            hint,
                        )
                    })?
            };
            let hidden_archived = page.hidden_archived;
            let more_unseen = page.more_unseen;
            let rerank_outcome = page.rerank_outcome;
            let mut hits = page.hits;

            super::offset::turn_to_page(&mut hits, offset);
            let mut out = search_response(&hits, &page.further, limit);
            super::score::stamp_scores(
                &mut out,
                &hits,
                crate::retrieval::client::RetrievalClient::dense_only(&client.config, client.lite),
                &rerank_outcome,
            );
            if let Some(note) = &limit_note {
                out["limit_note"] = serde_json::json!(note);
            }
            apply_worktree_plan_notes(&mut out, &plan);
            apply_archived_note(&mut out, archived, hidden_archived, more_unseen);
            apply_empty_path_hint(&mut out, path.as_deref(), offset);
            if let Some(note) = index_skip_note(root.as_deref()) {
                out["index_degraded_note"] = serde_json::json!(note);
            }
            return Ok(out);
        }
    }

    let mut page = client
        .search_code(&project_id, query, opts)
        .await
        .map_err(|e| {
            let hint = classify_search_error(&e.to_string(), &project_id, backend);
            crate::error::RecoverableError::with_hint(
                super::search_error::stack_search_failed(&e),
                hint,
            )
        })?;
    super::offset::turn_to_page(&mut page.hits, offset);
    let mut out = rooted_search_response(
        ctx,
        input,
        library_id.is_some(),
        &project_id,
        root.as_deref(),
        &mut page,
        limit,
    )
    .await;
    super::score::stamp_scores(
        &mut out,
        &page.hits,
        crate::retrieval::client::RetrievalClient::dense_only(&client.config, client.lite),
        &page.rerank_outcome,
    );
    if page.hits.is_empty() && library_id.is_none() {
        // Fail-soft: a failed lookup leaves the empty page as it was, never an error.
        let collection = client.config.collection("code_chunks");
        if let Ok(searched_has_chunks) = client.project_has_chunks(&collection, &project_id).await {
            let mut holding: Vec<String> = Vec::new();
            let mut two_names = None;
            if !searched_has_chunks {
                let mut candidates: Vec<String> = ctx
                    .agent
                    .discovered_projects_at(ctx.workspace_override.as_deref())
                    .await
                    .into_iter()
                    .map(|p| p.id)
                    .collect();
                if let Ok(active) = ctx
                    .agent
                    .with_project_at(ctx.workspace_override.as_deref(), |p| {
                        Ok(p.config.project.name.clone())
                    })
                    .await
                {
                    // `codescout index` stores the focused project under its workspace id.
                    let id = match root.as_deref().filter(|_| active == project_id) {
                        Some(root) => crate::agent::workspace_member_id(root).await,
                        None => None,
                    };
                    if let (Some(root), Some(id)) = (root.as_deref(), id) {
                        two_names = crate::workspace::TwoNames::of(root, &id)
                            .filter(|two| two.name == project_id);
                        candidates.push(id);
                    }
                    candidates.push(active);
                }
                candidates.sort();
                candidates.dedup();
                let workspace_root = workspace_root(ctx).await;
                for id in candidates {
                    let dir = match &workspace_root {
                        Some(root) => project_dir(ctx, root, &id).await,
                        None => None,
                    };
                    let others = dir.and_then(|dir| client.other_index_owner(&id, &dir));
                    if id != project_id
                        && others.is_none()
                        && client
                            .project_has_chunks(&collection, &id)
                            .await
                            .unwrap_or(false)
                    {
                        holding.push(id);
                    }
                }
            }
            if let Some(mut hint) = empty_result_scope_hint(
                &project_id,
                searched_has_chunks,
                &holding,
                two_names.as_ref(),
            ) {
                if let Some(held) = two_names
                    .as_ref()
                    .and_then(|two| id_held_elsewhere(client, two))
                {
                    hint.push_str(&held);
                }
                out["hint"] = serde_json::json!(hint);
            }
        }
    }
    // Both return paths stamp it, not just this one: the worktree branch above
    // returns its own response and would otherwise be the single search shape
    // that never reports an incomplete index.
    if let Some(note) = index_skip_note(root.as_deref()) {
        out["index_degraded_note"] = serde_json::json!(note);
    }
    if let Some(note) = &limit_note {
        out["limit_note"] = serde_json::json!(note);
    }
    apply_archived_note(&mut out, archived, page.hidden_archived, page.more_unseen);
    apply_empty_path_hint(&mut out, path.as_deref(), offset);
    Ok(out)
}

pub(crate) fn format_search_result_item(
    file_path: &str,
    start_line: usize,
    end_line: usize,
    source: &str,
    content: String,
) -> Value {
    // Field order: identity → location → metadata → content (bulk payload last)
    let mut map = serde_json::Map::new();
    map.insert("file_path".into(), json!(file_path));
    map.insert("start_line".into(), json!(start_line));
    map.insert("end_line".into(), json!(end_line));
    if source != "project" {
        map.insert("source".into(), json!(source));
    }
    map.insert("content".into(), json!(content));
    Value::Object(map)
}

/// The most files that `more_files` names.
// cap-class: NOT_A_CAP — a pointer to the next places of the ranking, not a result; `truncated` says that the page is cut, and `offset` reads on
const MORE_FILES: usize = 10;

/// The files of the places after the page that the page does not show, code first.
fn more_files(
    hits: &[crate::retrieval::search::Hit],
    further: &[crate::retrieval::search::Hit],
) -> Vec<Value> {
    let mut seen: std::collections::HashSet<&str> =
        hits.iter().map(|h| h.file_path.as_str()).collect();
    let mut files: Vec<_> = further
        .iter()
        .filter(|h| seen.insert(&h.file_path))
        .take(MORE_FILES)
        .collect();
    files.sort_by_key(|h| is_document_path(&h.file_path));
    files
        .iter()
        .map(|h| {
            json!({ "file_path": h.file_path, "start_line": h.start_line, "end_line": h.end_line })
        })
        .collect()
}

/// Write `more_files` as `path:start-end`, and leave it out when the answer would then pass the
/// inline limit: past it, the agent gets a summary in place of the text of the results.
///
/// The last step of a search: the answer must hold its other fields, and its paths must be final.
fn finish_more_files(out: &mut Value) {
    let Some(files) = out["more_files"].as_array() else {
        return;
    };
    let files: Vec<String> = files.iter().map(location).collect();
    out["more_files"] = json!(files);
    if !response_fits(out) {
        if let Some(fields) = out.as_object_mut() {
            fields.remove("more_files");
        }
    }
}

/// `path:start-end` of a result, `path:line` for one line.
fn location(result: &Value) -> String {
    let file = result["file_path"].as_str().unwrap_or("?");
    let start = result["start_line"].as_u64().unwrap_or(0);
    let end = result["end_line"].as_u64().unwrap_or(0);
    if start > 0 && end > 0 && start != end {
        format!("{file}:{start}-{end}")
    } else if start > 0 {
        format!("{file}:{start}")
    } else {
        file.to_string()
    }
}

/// Shape the final `{results, total, truncated, truncated_hint?, more_files?}` envelope
/// from the hits of one page, in page order. Used by both the worktree branch (on the
/// merged hits) and the plain path (on `search_code`'s hits directly) so a
/// field added to one response shape can't land in only one -- the exact bug
/// class that hit `format_semantic_search` one function over.
fn search_response(
    hits: &[crate::retrieval::search::Hit],
    further: &[crate::retrieval::search::Hit],
    limit: usize,
) -> Value {
    let result_items: Vec<Value> = hits
        .iter()
        .map(|h| {
            format_search_result_item(
                &h.file_path,
                h.start_line as usize,
                h.end_line as usize,
                "stack",
                h.content.clone(),
            )
        })
        .collect();
    let count = result_items.len();
    // KNN over a large index: a full page almost always means more relevant
    // chunks exist. Signal it rather than let `total` read as complete.
    let truncated = count >= limit;
    let mut out =
        serde_json::json!({ "results": result_items, "total": count, "truncated": truncated });
    if truncated {
        out["truncated_hint"] = serde_json::json!(
            "results capped at `limit`; raise `limit` or pass `offset` for more (ranked by relevance, so later pages matter less)"
        );
    }
    let more = more_files(hits, further);
    if !more.is_empty() {
        out["more_files"] = json!(more);
    }
    out
}
/// Re-root hits that the store keeps relative to a workspace member's own root.
///
/// A member is indexed under its own project id with paths relative to the member directory, so
/// `src/ser.rs` from member `crates/nu-json` is a path no other tool resolves against the
/// workspace root. `relative_root` is the member directory relative to the root the following
/// `read_file` resolves against; `"."` (or empty) is that root itself and changes nothing.
/// docs/issues/archive/2026-11-05-member-semantic-result-paths-miss-workspace-root.md
pub(crate) fn lift_member_paths(hits: &mut [crate::retrieval::search::Hit], relative_root: &str) {
    let normalised = relative_root.replace('\\', "/");
    let prefix = normalised
        .split('/')
        .filter(|seg| !seg.is_empty() && *seg != ".")
        .collect::<Vec<_>>()
        .join("/");
    if prefix.is_empty() {
        return;
    }
    for hit in hits {
        hit.file_path = format!("{prefix}/{}", hit.file_path);
    }
}

/// Whether the caller named a collection with `project_id`. An explicit id names a specific
/// collection to search, so the worktree overlay does not apply and a member's hits are re-rooted.
fn has_explicit_project_id(input: &Value) -> bool {
    input.get("project_id").and_then(|v| v.as_str()).is_some()
}

/// The page `SemanticSearch::call` returns for the hits of one collection: re-rooted for the
/// caller, then shaped by `search_response`.
///
/// A member's chunks are stored relative to the member directory; every other tool resolves a path
/// against the focused root, so an explicit member id gets its hits re-rooted. Only an explicit id:
/// the default id is the focused project's own name, whose paths already resolve there. Not for a
/// library: its chunks are stored relative to the library directory, which is not a workspace
/// member.
///
/// A function of its own so that a test reaches this decision with hits it supplies:
/// `SemanticSearch::call` builds its retrieval client from the environment and has no seam for one.
/// docs/issues/archive/2026-11-08-semantic-search-sibling-member-project-id-returns-member-relative-paths-and-the-call-site-is-untested.md
pub(crate) async fn rooted_search_response(
    ctx: &ToolContext,
    input: &Value,
    is_library: bool,
    project_id: &str,
    root: Option<&std::path::Path>,
    page: &mut crate::retrieval::search::SearchPage,
    limit: usize,
) -> Value {
    if has_explicit_project_id(input) && !is_library {
        for hits in [&mut page.hits, &mut page.further] {
            lift_explicit_member_hits(ctx, project_id, root, hits).await;
        }
    }
    search_response(&page.hits, &page.further, limit)
}

/// Re-root the hits of an explicit `project_id` that names a workspace member, so their
/// `file_path`s resolve against the root `read_file` uses (`focused_root`).
///
/// The member's directory comes from the workspace's discovered projects
/// (`DiscoveredProject::relative_root`, relative to the workspace root). The prefix is that
/// directory relative to `focused_root`, not the raw `relative_root`: when the session already
/// stands in the member (pinned `workspace=<member>`, or `activate_within_workspace`), the
/// store's paths are already relative to the root `read_file` resolves against, and prefixing
/// again would double the member directory. A member outside `focused_root` (a sibling) gets a
/// prefix that climbs out of it, `../beta`; `read_file` opens such a path, but the write tools
/// refuse it as outside the project root. A root project and an id that names no member are left
/// untouched.
pub(crate) async fn lift_explicit_member_hits(
    ctx: &ToolContext,
    project_id: &str,
    focused_root: Option<&std::path::Path>,
    hits: &mut [crate::retrieval::search::Hit],
) {
    let Some(focused_root) = focused_root else {
        return;
    };
    let Some(member) = ctx
        .agent
        .discovered_projects_at(ctx.workspace_override.as_deref())
        .await
        .into_iter()
        .find(|p| p.id == project_id && p.relative_root != std::path::Path::new("."))
    else {
        return;
    };
    let workspace_root = match ctx.workspace_override.as_deref() {
        Some(pin) => Some(pin.to_path_buf()),
        None => ctx.agent.default_workspace_root().await,
    };
    let Some(workspace_root) = workspace_root else {
        return;
    };
    let canon = |p: std::path::PathBuf| std::fs::canonicalize(&p).unwrap_or(p);
    let member_root = canon(workspace_root.join(&member.relative_root));
    let focused_root = canon(focused_root.to_path_buf());
    if let Some(rel) = relative_path_between(&focused_root, &member_root) {
        lift_member_paths(hits, &crate::util::fs::to_forward_slash(&rel));
    }
}

/// The path that leads from the directory `from` to `to`, both absolute: `..` for each component of
/// `from` below their common ancestor, then the rest of `to`. Empty when they are the same
/// directory. `None` when they share no root (two Windows drives), where no relative path exists.
pub(crate) fn relative_path_between(
    from: &std::path::Path,
    to: &std::path::Path,
) -> Option<std::path::PathBuf> {
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = to.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    if common == 0 {
        return None;
    }
    let mut rel = std::path::PathBuf::new();
    for _ in common..from.len() {
        rel.push("..");
    }
    for component in &to[common..] {
        rel.push(component.as_os_str());
    }
    Some(rel)
}

/// The durable code-index skip marker, rendered as a one-line note, or `None`
/// when the last sync was clean.
///
/// `codescout index --status` has surfaced `last_sync_skipped` since
/// `docs/issues/archive/2026-08-26-index-status-claims-complete-without-checking-coverage.md`.
/// `semantic_search`, the tool that actually CONSUMES this index, did not surface it, so the
/// one health signal that existed sat where nobody
/// reads it: a caller learned their index was incomplete only if they thought to
/// run a status command, which is exactly what you do not think to do when the
/// search returned plausible-looking results.
///
/// Returns a STRING, deliberately, so it drops into `format_semantic_search`'s
/// `state_lines` list and inherits its head placement. The sample stays in
/// `codescout index --status`, the surface built to carry it.
///
/// Presence means a problem; absent when clean, never `count: 0`. Same
/// convention as `index(status)`'s `last_sync_skipped` and `model_mismatch`.
///
/// BUG docs/issues/archive/2026-08-26-catalog-reindex-fails-closed-on-embedding-error.md
fn index_skip_note(root: Option<&std::path::Path>) -> Option<String> {
    let st = crate::retrieval::index_state::read_index_state(root?)?;
    if st.last_sync_skipped_count == 0 {
        return None;
    }
    Some(format!(
        "the last index sync SKIPPED {} file(s), so these results are computed over an \
         incomplete index — an absent match here does not mean the code lacks it. \
         `codescout index --status` lists them; `codescout index` retries.",
        st.last_sync_skipped_count
    ))
}

/// The note for a search that came back empty because the `project_id` it searched holds no
/// chunks, or `None` when the project does hold chunks (then the empty page is a real "no
/// match" and needs no scope note).
///
/// A store key is the project's workspace id, and a search by any other name returns an empty
/// page that reads like "nothing matches". The note names the id that was searched and the
/// projects of this workspace that do hold chunks, so a mistyped or outdated id is visible.
/// docs/issues/archive/2026-10-29-semantic-search-project-id-takes-the-directory-name-not-the-declared-member-id.md
///
/// `two_names` is given when `searched` is the project's own name and its workspace has another id
/// for it. `codescout index` stores it under that id, so its note takes the place of the advice to
/// run the command.
pub(crate) fn empty_result_scope_hint(
    searched: &str,
    searched_has_chunks: bool,
    holding_chunks: &[String],
    two_names: Option<&crate::workspace::TwoNames>,
) -> Option<String> {
    if searched_has_chunks {
        return None;
    }
    let named: Vec<String> = holding_chunks.iter().map(|id| format!("`{id}`")).collect();
    let named = named.join(", ");
    let empty = format!("No chunks are indexed under project id `{searched}`");
    Some(match (named.is_empty(), two_names) {
        (true, None) => format!(
            "{empty}, and no project of this workspace holds any, so nothing could match. \
             Run codescout index."
        ),
        (true, Some(two)) => format!("{empty}, so nothing could match: {}", two.note()),
        (false, None) => format!(
            "{empty}, so nothing could match. Projects of this workspace that hold chunks: \
             {named}. Pass one of them as project_id, or run codescout index for `{searched}`."
        ),
        (false, Some(two)) => format!(
            "{empty}, so nothing could match. Projects of this workspace that hold chunks: \
             {named}. Pass one of them as project_id. Also, {}",
            two.note()
        ),
    })
}

pub(crate) fn format_semantic_search(val: &Value) -> String {
    let results = match val["results"].as_array() {
        Some(arr) => arr,
        None => return String::new(),
    };
    let total = val["total"].as_u64().unwrap_or(results.len() as u64);

    // State-condition fields (worktree not-indexed hint, drift/suspect/main-
    // never-indexed notes, the pre-existing truncated_hint) are built FIRST
    // and placed ahead of everything else, for two reasons:
    //
    // 1. They must reach the `results: []` case too. The worktree
    //    "NotIndexed" response is the ONE place `hint` is ever set, and it
    //    always has zero results -- built after the early return below (as a
    //    prior version of this function did), it can never be reached: the
    //    exact "0 results, no hint" shape this whole task exists to
    //    eliminate, reproduced one layer up.
    // 2. `truncate_compact` (src/tools/core/types.rs) cuts everything AFTER
    //    its budget from the string's TAIL, keeping only the prefix -- and
    //    `call_content`'s overflow path uses this function's OUTPUT,
    //    verbatim, as the only summary the caller ever sees. Placed ahead of
    //    the result rows, these fields survive that cut regardless of how
    //    many/how large the rows are; placed after them, a summary that
    //    merely exceeds the hard cap silently drops every one of them along
    //    with the rows -- see `format_semantic_search_keeps_state_fields_above_the_truncation_cap`.
    let mut state_lines = String::new();
    if let Some(mode) = val["archived"].as_str().filter(|mode| *mode != "exclude") {
        state_lines.push_str(&format!("\n\n  Archive filter is `{mode}`."));
    }
    for (field, label) in [
        ("hint", "Hint"),
        ("worktree_state_warning", "Warning"),
        ("index_degraded_note", "Warning"),
        ("main_never_indexed_note", "Note"),
        ("drift_note", "Note"),
        ("approximate_note", "Note"),
        ("include_archived_hint", "Note"),
        ("limit_note", "Note"),
        ("scope_note", "Note"),
        ("score_note", "Note"),
        ("truncated_hint", "Note"),
    ] {
        if let Some(text) = val[field].as_str() {
            state_lines.push('\n');
            state_lines.push_str(&format!("\n  {label}: {text}"));
        }
    }

    if results.is_empty() {
        let mut out = "0 results".to_string();
        out.push_str(&state_lines);
        return out;
    }

    let result_word = if total == 1 { "result" } else { "results" };
    let mut out = format!("{total} {result_word}\n");
    // The overflow note joins the state fields at the head for the same reason they are
    // here: `truncate_compact` keeps only the prefix. Until 2026-08-16 this function
    // protected `hint`/`drift_note`/`truncated_hint` from that cut while still appending
    // `format_overflow` after the rows — so the reference implementation for head
    // placement was itself only half-protected.
    out.push_str(&overflow_head(val));
    out.push_str(&state_lines);

    // Build rows: (location, preview)
    let rows: Vec<(String, String)> = results
        .iter()
        .map(|r| {
            let location = location(r);

            // Content preview: first line, truncated to ~50 chars
            let content = r["content"].as_str().unwrap_or("");
            let first_line = content.lines().next().unwrap_or("").trim();
            let preview = if first_line.chars().count() > 50 {
                let mut end = 47.min(first_line.len());
                while !first_line.is_char_boundary(end) {
                    end -= 1;
                }
                format!("{}...", &first_line[..end])
            } else {
                first_line.to_string()
            };

            let preview = match r["score"].as_f64() {
                Some(score) => format!("{score:.2}  {preview}"),
                None => preview,
            };

            (location, preview)
        })
        .collect();

    let max_loc_len = rows.iter().map(|(l, _)| l.len()).max().unwrap_or(0);

    // Code comes before documents (`turn_to_page`). A page of one kind needs no heading.
    let is_document = |r: &Value| r["file_path"].as_str().is_some_and(is_document_path);
    let first_document = results.iter().position(is_document).filter(|at| *at > 0);

    let lines: Vec<String> = rows
        .iter()
        .map(|(location, preview)| match preview.as_str() {
            "" => format!("\n  {location}"),
            _ => format!("\n  {location:max_loc_len$}  {preview}"),
        })
        .collect();
    match first_document {
        None => out.extend(lines),
        Some(at) => push_two_groups(&mut out, &lines[..at], &lines[at..]),
    }

    // Git sync info (informational only — does not affect result quality)
    if val["git_sync"]["status"].as_str() == Some("behind") {
        out.push('\n');
        if let Some(n) = val["git_sync"]["behind_commits"].as_u64() {
            out.push_str(&format!(
                "\n  {n} commits not yet indexed (results still valid — run codescout index to include new code)"
            ));
        }
    }

    out
}

#[cfg(test)]
mod classify_search_error_tests {
    use super::classify_search_error;
    use crate::retrieval::code_store::VectorBackend;

    #[test]
    fn missing_collection_routes_to_index_build_hint() {
        let err = "hybrid_query: Collection `code_chunks` doesn't exist!";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(hint.contains("codescout index"), "hint: {hint}");
        assert!(hint.contains("codescout"), "hint must name project: {hint}");
    }

    #[test]
    fn dim_mismatch_routes_to_drop_and_reindex_hint() {
        let err = "upsert_points: Vector dimension error: expected dim: 512, got 768";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(hint.contains("dim mismatch"), "hint: {hint}");
        assert!(
            hint.contains("DELETE"),
            "hint must give drop command: {hint}"
        );
        assert!(
            hint.contains("codescout index"),
            "hint must follow with reindex: {hint}"
        );
    }

    #[test]
    fn transport_error_routes_to_restart_hint() {
        let err = "tonic::transport::Error: Connection refused (os error 111)";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(hint.contains("offline"), "hint: {hint}");
        assert!(
            hint.contains("retrieval-stack.sh up"),
            "hint must restart: {hint}"
        );
    }

    #[test]
    fn unknown_error_routes_to_diagnostic_hint() {
        let err = "some weird unrelated failure";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(hint.contains("ps"), "fallback must check stack: {hint}");
        assert!(
            hint.contains("docker logs"),
            "fallback must point at logs: {hint}"
        );
    }

    #[test]
    fn collection_missing_takes_priority_over_transport() {
        // If both signals present, collection-missing wins (more actionable).
        let err = "Collection `code_chunks` not found via tonic transport";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(
            hint.contains("codescout index"),
            "specificity ordering: {hint}"
        );
    }

    #[test]
    fn tei_status_routes_to_embedding_service_hint() {
        // I-7: 45 of 53 'dense tei status' errors in the 2026-05-27 usage
        // analysis fell into the generic bucket because TEI didn't have its
        // own classification. New TEI bucket gives a concrete recovery path.
        let err = "stack search failed: dense tei status: HTTP 503";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(
            hint.contains("TEI") || hint.contains("tei"),
            "hint must name TEI explicitly: {hint}"
        );
        assert!(
            hint.contains("docker logs"),
            "hint must point at container logs: {hint}"
        );
        assert!(
            hint.contains("retrieval-stack.sh up"),
            "hint must give restart command: {hint}"
        );
    }

    #[test]
    fn tei_bucket_takes_priority_over_generic_fallback() {
        // A bare TEI error string that doesn't also match collection/dim/
        // transport should resolve to the new TEI hint, not the generic one.
        let err = "search_code: dense tei status (HTTP 504, upstream timeout)";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(
            !hint.contains("Stack reachable but query failed"),
            "must not hit generic fallback: {hint}"
        );
    }

    #[test]
    fn dense_connect_failure_routes_to_embedder_hint_not_qdrant() {
        // Regression: a client-side connect failure (wrong CODESCOUT_EMBEDDER_URL
        // or embedder down) used to fall through to the generic "check qdrant
        // logs" fallback, sending operators to debug a healthy stack.
        let err = "stack search failed: dense embed connect failed: \
                   http://127.0.0.1:8081/v1/embeddings — the dense embedder is unreachable";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(
            hint.contains("CODESCOUT_EMBEDDER_URL"),
            "hint must point at the embedder URL env var: {hint}"
        );
        // The regression marker is the generic fallback's qdrant directive; our
        // hint may *mention* qdrant (to steer away from it), so match the precise
        // fallback text rather than the bare substring "qdrant logs".
        assert!(
            !hint.contains("docker logs codescout-qdrant")
                && !hint.contains("Stack reachable but query failed"),
            "must NOT route a client-side connect failure to the qdrant-logs fallback: {hint}"
        );
    }

    /// ET-5: routes the crate's **real** error, not a hand-written imitation.
    ///
    /// The test above uses a literal, which is right for pinning operator-facing
    /// wording and structurally cannot catch what this one exists for — the
    /// producer moving into `codescout-embed` and drifting away from what this
    /// classifier matches. Rendering the actual `EmbedError::Connect` is what
    /// couples the two sides: change the crate's `Display` and this fails here,
    /// in the consumer, which is precisely what "nothing makes the two tests fail
    /// together" described.
    ///
    /// Measured 2026-08-30, before `EmbedError` existed: a connect failure from
    /// `RemoteEmbedder` rendered as `error sending request for url (...)` and
    /// matched NO bucket in this function, falling through to the generic
    /// Qdrant-oriented fallback. That was live on the `ollama:`/`openai:`
    /// resolver path, not merely a risk the swap would have introduced.
    #[test]
    fn the_crates_own_connect_error_routes_where_roots_does() {
        let produced = codescout_embed::EmbedError::Connect {
            url: "http://127.0.0.1:48081/v1/embeddings".into(),
            detail: "connection refused".into(),
        }
        .to_string();

        let from_crate = classify_search_error(
            &format!("stack search failed: {produced}"),
            "codescout",
            VectorBackend::Qdrant,
        );
        let from_root = classify_search_error(
            "stack search failed: dense embed connect failed: \
             http://127.0.0.1:48081/v1/embeddings — the dense embedder is unreachable",
            "codescout",
            VectorBackend::Qdrant,
        );

        assert_eq!(
            from_crate, from_root,
            "root's producer and the crate's must land in the SAME bucket, or the \
             swap silently changes which hint an operator sees.\nproduced: {produced}"
        );
        assert!(
            from_crate.contains("CODESCOUT_EMBEDDER_URL"),
            "and that bucket must be the embedder hint. hint: {from_crate}"
        );
    }

    /// The sibling of the test above, for the other half of the failure space.
    ///
    /// Root's `dense openai status` and the crate's `EmbedError::Status` describe the
    /// same event — the server was reached and answered unusably — so they must reach
    /// the same operator. After T6 the crate's producer is the *only* one, and this is
    /// what will notice if the arm stops matching it.
    #[test]
    fn the_crates_own_status_error_routes_where_roots_does() {
        let produced = codescout_embed::EmbedError::Status {
            url: "http://127.0.0.1:48081/v1/embeddings".into(),
            // Deliberately bland. A body of "input is too large" would be routed by
            // the payload-size arm above — correctly, since that is more specific —
            // and this test would then be comparing two buckets neither producer
            // reached. The fixture has to avoid every earlier arm to test this one.
            status: 500,
            body: "internal server error".into(),
        }
        .to_string();

        let from_crate = classify_search_error(
            &format!("stack search failed: {produced}"),
            "codescout",
            VectorBackend::Qdrant,
        );
        let from_root = classify_search_error(
            "stack search failed: dense openai status 500: something went wrong",
            "codescout",
            VectorBackend::Qdrant,
        );

        assert_eq!(
            from_crate, from_root,
            "root's producer and the crate's must land in the SAME bucket, or the swap \
             silently changes which hint an operator sees.\nproduced: {produced}"
        );
    }

    /// The regression that motivated typing this at all: a status body is untrusted
    /// text, and it must not be able to impersonate another arm.
    ///
    /// `model 'coderank' not found` is the ordinary shape of an embedder 404. Before
    /// `STATUS_FAILED_MARKER`, its `not found` reached the collection arm — which
    /// precedes the `embedding server` arm — and the operator was told to re-index a
    /// Qdrant collection that was perfectly healthy. Live on the `ollama:`/`openai:`
    /// resolver path, not a hazard the swap would have introduced.
    ///
    /// Asserting the *negative* is the point. A test that only checked the right hint
    /// appears would pass on an arm ordered after the collection bucket, because both
    /// hints mention the embedder.
    #[test]
    fn a_status_body_saying_not_found_is_not_reported_as_a_missing_collection() {
        let produced = codescout_embed::EmbedError::Status {
            url: "http://127.0.0.1:48081/v1/embeddings".into(),
            status: 404,
            body: "model 'coderank' not found".into(),
        }
        .to_string();

        let hint = classify_search_error(
            &format!("stack search failed: {produced}"),
            "codescout",
            VectorBackend::Qdrant,
        );

        assert!(
            !hint.contains("collection is missing"),
            "an embedder 404 must not be reported as a missing Qdrant collection — the \
             body is the server's text, not a statement about the store.\nhint: {hint}"
        );
        assert!(
            !hint.contains("sync_project"),
            "and it must not tell the operator to re-index a healthy store.\nhint: {hint}"
        );
        assert!(
            hint.contains("embedder"),
            "it must reach the embedder bucket.\nhint: {hint}"
        );
    }

    /// The sparse leg's twin of the test above, and it became necessary the moment
    /// the sparse path started carrying the server's body.
    ///
    /// Until 2026-08-30 that path used `error_for_status()`, so it had no body to be
    /// hijacked by — and nothing useful to tell an operator either. Restoring the
    /// body without hoisting this arm above the collection bucket would have traded
    /// one defect for the other, which is why both landed together.
    #[test]
    fn a_sparse_status_body_saying_not_found_is_not_reported_as_a_missing_collection() {
        let err = format!(
            "stack search failed: {} 404: model 'splade' not found",
            crate::retrieval::embedder::SPARSE_STATUS_MARKER
        );

        let hint = classify_search_error(&err, "codescout", VectorBackend::Qdrant);

        assert!(
            !hint.contains("collection is missing"),
            "a sparse 404 must not be reported as a missing Qdrant collection — the \
             body is the server's text, not a statement about the store.\nhint: {hint}"
        );
        assert!(
            !hint.contains("sync_project"),
            "and it must not tell the operator to re-index a healthy store.\nhint: {hint}"
        );
        assert!(
            hint.contains("embedder"),
            "it must reach the embedder bucket.\nhint: {hint}"
        );
    }

    /// End-to-end: the **real** batch producer's error, through the **real**
    /// classifier.
    ///
    /// This is the test that would have caught the original defect, and the reason
    /// it drives `EmbedderHttp` rather than formatting a string. Every other test in
    /// this module builds its input from a literal or from `SPARSE_MARKER`, and
    /// therefore cannot notice a producer that has stopped rendering the marker —
    /// which is exactly what had happened. `embed_one_batch` said `embed_batch
    /// sparse …`, which shares no substring with the `embed sparse` matched here
    /// (`embed` is followed by `_`, not a space), while this function's own comment
    /// asserted that it did. Both sides were individually covered; nothing joined
    /// them, so nothing failed.
    ///
    /// Mutating the producer's wording back turns this red and moves nothing else.
    #[cfg(feature = "remote-embed")]
    #[tokio::test]
    async fn the_batch_sparse_producers_real_error_reaches_an_embedder_bucket() {
        let mut dense_server = mockito::Server::new_async().await;
        let mut sparse_server = mockito::Server::new_async().await;
        dense_server
            .mock("POST", "/v1/embeddings")
            .with_status(200)
            .with_body(r#"{"data":[{"embedding":[0.1,0.2,0.3],"index":0}]}"#)
            .create_async()
            .await;
        // 400 is non-retryable, so this terminates on the first attempt rather than
        // walking the eight-step backoff ladder.
        sparse_server
            .mock("POST", "/embed_sparse")
            .with_status(400)
            .with_body("bad input")
            .create_async()
            .await;

        let e = crate::retrieval::embedder::EmbedderHttp::with_config(
            dense_server.url(),
            sparse_server.url(),
            3,
            "m",
            "",
        );
        // `embed_batch` rather than the private per-sub-batch unit: it is the entry
        // point production actually calls, so this exercises the chunking driver and
        // the `/info` probe (which the mock refuses, falling back to 8) on the way.
        let err = e
            .embed_batch(&["x".to_string()])
            .await
            .expect_err("a 400 from the sparse server cannot produce an embedding")
            .to_string();

        let hint = classify_search_error(&err, "codescout", VectorBackend::Qdrant);

        assert!(
            hint.contains("embedder"),
            "the batch sparse producer's real error must reach an embedder bucket, \
             not the generic fallback that sends operators to `docker logs \
             codescout-qdrant` for an embedder fault.\nerr:  {err}\nhint: {hint}"
        );
        // Match the fallback's OWN opening words, not "qdrant logs" — the correct
        // hint contains that phrase too, in "don't check qdrant logs". A negative
        // assertion has to name something only the wrong answer says.
        assert!(
            !hint.starts_with("Stack reachable but query failed"),
            "and specifically not the generic fallback.\nerr:  {err}\nhint: {hint}"
        );
    }

    #[test]
    fn openai_send_does_not_hit_generic_qdrant_fallback() {
        let err = "stack search failed: dense openai send";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(
            !hint.contains("Stack reachable but query failed"),
            "a dense send failure must route to the embedder bucket, not the generic fallback: {hint}"
        );
    }

    /// The sibling gap the test above did not cover, and it was live.
    ///
    /// The embedder bucket matched "openai send" but not "openai **status**", so every
    /// dense-embedder HTTP failure — the 400 a payload-size refusal produces, among
    /// others — fell all the way to the generic fallback and told the operator to read
    /// qdrant logs for an embedder fault. Exactly the misrouting class the 2026-07-13
    /// bug and this module's other tests exist to prevent, one word away from the
    /// case that was covered.
    #[test]
    fn openai_status_does_not_hit_generic_qdrant_fallback() {
        let err = "stack search failed: dense openai status 500: upstream unavailable";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(
            !hint.contains("Stack reachable but query failed")
                && !hint.contains("docker logs codescout-qdrant"),
            "a dense STATUS failure must route to the embedder bucket, not the generic \
             qdrant fallback: {hint}"
        );
    }

    /// A payload-size refusal is not an outage, and must not be reported as one.
    ///
    /// Retrying will not help and neither will raising llama.cpp's `--ctx-size`, since
    /// the model's own `n_ctx_train` is the binding ceiling — so a hint that says
    /// "restart the stack" actively misleads. Checked ahead of every other arm.
    #[test]
    fn an_oversized_payload_routes_to_a_size_hint_not_an_outage_hint() {
        let err = "dense openai status 400: {\"error\":{\"code\":400,\"message\":\"input \
                   (1682 tokens) is larger than the max context size (1024 tokens). \
                   skipping\",\"type\":\"exceed_context_size_error\"}}";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(
            hint.contains("PAYLOAD SIZE"),
            "must name the cause as size, not reachability: {hint}"
        );
        assert!(
            !hint.contains("retrieval-stack.sh up"),
            "must NOT suggest restarting the stack — the payload is too big, the stack \
             is fine: {hint}"
        );
    }

    /// The variant this stack actually emits, which the first version of the arm above
    /// did NOT match — so the hint was dead on the very configuration it was written
    /// for. Green tests, dead branch, caught only by calling the real server.
    ///
    /// Measured 2026-08-26 against the running CodeRankEmbed llama-server by binary
    /// search on input length: 8000 chars → HTTP 200; 8250 chars → HTTP 500 with
    /// `{"message":"input is too large to process. increase the physical batch size",
    /// "type":"server_error"}`. Note it is a 500 and a `server_error`, not the 400
    /// `exceed_context_size_error` the originating issue documented — same class of
    /// problem, different llama.cpp code path (n_batch vs n_ctx-per-slot), different
    /// remedy.
    #[test]
    fn the_n_batch_payload_refusal_this_stack_emits_also_routes_to_the_size_hint() {
        let err = "dense openai status 500: {\"error\":{\"code\":500,\"message\":\"input is \
                   too large to process. increase the physical batch size\",\"type\":\
                   \"server_error\"}}";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(
            hint.contains("PAYLOAD SIZE"),
            "the n_batch refusal is a size problem too, not an outage: {hint}"
        );
        assert!(
            !hint.contains("retrieval-stack.sh up"),
            "must not tell the operator to restart a server that is up: {hint}"
        );
        // A 500 must not be read as "the stack went away" — that is the misrouting the
        // generic and transport buckets would produce.
        assert!(
            !hint.contains("Stack went offline") && !hint.contains("Stack reachable but"),
            "a 500 carrying a size message is not an outage: {hint}"
        );
    }

    /// The response body is arbitrary remote text, and the collection bucket matches
    /// "not found" / "Collection" very broadly. Lifting the body into the message (so
    /// the real cause is readable) therefore created a hijack path: an embedder 404
    /// whose body happens to say "not found" would be reported as a missing Qdrant
    /// collection, sending the operator to re-run sync_project for an embedder fault.
    ///
    /// This is the regression guard for the ordering that prevents it.
    #[test]
    fn an_embedder_body_mentioning_not_found_does_not_hijack_the_collection_bucket() {
        let err = "dense openai status 404: {\"error\":\"model not found\"}";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(
            !hint.contains("Qdrant collection is missing"),
            "an embedder error carrying 'not found' in its BODY must stay in the \
             embedder bucket: {hint}"
        );
        assert!(
            hint.contains("embedder problem"),
            "and it must reach the embedder hint: {hint}"
        );
    }

    #[test]
    fn resolver_path_retry_exhaustion_routes_to_embedder_hint_not_qdrant() {
        // RemoteEmbedder's retry-exhaustion wording (reached via the no-url
        // resolver path an `ollama:`/`openai:` model takes, `remote.rs`'s
        // `anyhow!("embedding server unavailable after {MAX_RETRIES}
        // attempts")`) is distinct from `EmbedderHttp`'s "embed connect
        // failed" and must not fall through to the generic qdrant-oriented
        // fallback — same misrouting class as the 2026-07-13 bug.
        let err = "could not build the 'ollama:nomic-embed-text' embedder: \
                   embedding server unavailable after 3 attempts";
        let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
        assert!(
            hint.contains("[embeddings].model") || hint.contains("CODESCOUT_EMBEDDER_MODEL"),
            "hint must point at the model config: {hint}"
        );
        assert!(
            !hint.contains("docker logs codescout-qdrant")
                && !hint.contains("Stack reachable but query failed"),
            "must NOT route a resolver-path failure to the qdrant-logs fallback: {hint}"
        );
    }

    /// Rewritten 2026-08-30 to render the crate's real error rather than a literal.
    ///
    /// The hand-written string it used — `HTTP 401 from embedding server: invalid api
    /// key` — stopped being a wording any producer emits when `EmbedError::Status`
    /// landed, so the test was pinning a shape that could no longer occur. It still
    /// passed, which is the whole problem with a literal standing in for a producer.
    ///
    /// Its assertion is unchanged and still its own: a 401 must not reach the generic
    /// Qdrant fallback. Which embedder bucket it lands in is the differential test's
    /// question, not this one's.
    #[test]
    fn resolver_path_http_status_failure_does_not_hit_generic_fallback() {
        let produced = codescout_embed::EmbedError::Status {
            url: "https://api.openai.com/v1/embeddings".into(),
            status: 401,
            body: "invalid api key".into(),
        }
        .to_string();
        let err =
            format!("could not build the 'openai:text-embedding-3-small' embedder: {produced}");
        let hint = classify_search_error(&err, "codescout", VectorBackend::Qdrant);
        assert!(
            !hint.contains("Stack reachable but query failed"),
            "an embedding-server HTTP failure must route to the resolver-path \
             embedder bucket, not the generic fallback: {hint}"
        );
    }
    /// One error string per arm that names a restart script or a container, so a hint
    /// that ignores the backend fails on the arm it forgot.
    const SCRIPT_ARM_ERRORS: [&str; 5] = [
        "stack search failed: dense openai status 500: something went wrong",
        "search_code: dense tei status (HTTP 504, upstream timeout)",
        "stack search failed: dense embed connect failed: \
         http://127.0.0.1:8081/v1/embeddings — the dense embedder is unreachable",
        "tonic::transport::Error: Connection refused (os error 111)",
        "some weird unrelated failure",
    ];

    #[test]
    fn a_lite_stack_search_failure_is_not_sent_to_the_qdrant_script() {
        for err in SCRIPT_ARM_ERRORS {
            let hint = classify_search_error(err, "codescout", VectorBackend::SqliteVec);
            assert!(
                !hint.contains("retrieval-stack.sh"),
                "the lite stack has no script to run: {err:?} -> {hint}"
            );
            assert!(
                !hint.contains("docker"),
                "the lite stack has no container to inspect: {err:?} -> {hint}"
            );
            assert!(
                hint.contains("CODESCOUT_EMBEDDER_URL"),
                "the lite hint must name the endpoint setting: {err:?} -> {hint}"
            );
        }
    }

    #[test]
    fn a_qdrant_stack_search_failure_still_names_the_script() {
        for err in SCRIPT_ARM_ERRORS {
            let hint = classify_search_error(err, "codescout", VectorBackend::Qdrant);
            assert!(
                hint.contains("retrieval-stack.sh"),
                "the Qdrant hint must name the script: {err:?} -> {hint}"
            );
        }
    }
    /// The error is produced by the real lite store, not typed here: its wording comes from the
    /// sqlite-vec C library, so a literal in this test would pass while the classifier missed
    /// the real text (the failure this arm was added for).
    #[tokio::test]
    async fn a_lite_query_at_another_width_is_told_to_rebuild() {
        use crate::retrieval::code_store::CodeVectorStore;
        use crate::retrieval::embedder::{EmbedOutput, SparseVector};
        use crate::retrieval::payload::CodePayload;
        use crate::retrieval::sqlite_code_store::SqliteVecCodeStore;

        let sparse = || SparseVector {
            indices: vec![],
            values: vec![],
        };
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        let payload = CodePayload {
            project_id: "proj".into(),
            file_path: "a.rs".into(),
            language: "rust".into(),
            start_line: 1,
            end_line: 2,
            ast_header: String::new(),
            content: "content".into(),
            content_hash: "h1".into(),
            last_indexed_commit: String::new(),
            chunk_id: "c1".into(),
        };
        store
            .upsert_chunks(
                "code_chunks",
                &[(
                    payload,
                    EmbedOutput {
                        dense: vec![0.1, 0.2, 0.3],
                        sparse: sparse(),
                    },
                )],
            )
            .await
            .unwrap();
        let err = store
            .query(
                "code_chunks",
                "proj",
                &[0.1, 0.2, 0.3, 0.4, 0.5],
                &sparse(),
                10,
                0.0,
                true,
                Default::default(),
                &[],
                None,
            )
            .await
            .expect_err("a 5-wide query against a 3-wide index must fail")
            .to_string();

        let hint = classify_search_error(&err, "codescout", VectorBackend::SqliteVec);
        assert!(
            hint.contains("codescout index --force"),
            "the lite hint must name the rebuild: {err:?} -> {hint}"
        );
        assert!(
            !hint.contains("curl") && !hint.contains("Qdrant"),
            "the lite stack has no Qdrant collection to drop: {err:?} -> {hint}"
        );
    }

    #[test]
    fn a_lite_error_that_says_not_found_is_not_a_missing_qdrant_collection() {
        let err = "open index database: No such file or directory (os error 2); model not found";
        let hint = classify_search_error(err, "codescout", VectorBackend::SqliteVec);
        assert!(
            !hint.contains("Qdrant collection"),
            "the lite store has no collection to miss: {hint}"
        );
    }
}

#[cfg(test)]
mod map_from_env_error_tests {
    use super::map_from_env_error;
    use crate::error::RecoverableError;
    use crate::retrieval::code_store::VectorBackend;

    #[test]
    fn a_recoverable_error_passes_through_without_the_stack_offline_headline() {
        // I3(b): a `RecoverableError` from `from_env` (e.g. `build_embedder`'s
        // `guard_sparse` sparse-conflict guard) must reach the caller with its
        // own message intact, not relabelled "retrieval stack offline" — that
        // headline points at a restart script that cannot fix a config
        // conflict.
        let original = RecoverableError::with_hint(
            "the local embedding backend produces no sparse vector, but the \
             hybrid sparse leg is enabled.",
            "Either set CODESCOUT_DISABLE_SPARSE=1 to run dense-only, or \
             configure an embedder url that serves both dense and sparse.",
        );
        let original_msg = original.to_string();
        let mapped = map_from_env_error(original.into(), VectorBackend::Qdrant);
        assert!(
            mapped.downcast_ref::<RecoverableError>().is_some(),
            "must remain a RecoverableError: {mapped}"
        );
        assert_eq!(
            mapped.to_string(),
            original_msg,
            "must pass through unchanged, not acquire a new headline"
        );
        assert!(
            !mapped.to_string().contains("retrieval stack offline"),
            "a config conflict must not be reported as a down service: {mapped}"
        );
    }

    #[test]
    fn a_non_recoverable_error_gets_the_stack_offline_headline() {
        let original = anyhow::anyhow!("connection refused");
        let mapped = map_from_env_error(original, VectorBackend::Qdrant);
        assert!(
            mapped.to_string().contains("retrieval stack offline"),
            "a genuine connect failure must still get the stack-offline headline: {mapped}"
        );
        assert!(
            mapped.downcast_ref::<RecoverableError>().is_some(),
            "must still be RecoverableError so sibling calls survive: {mapped}"
        );
    }
}

#[cfg(test)]
mod worktree_search_tests {
    use super::*;

    #[test]
    fn worktree_hint_names_the_delta_project_and_both_exits() {
        let h = worktree_no_index_hint("codescout@wt", NoIndexCause::ChangedUnknown);
        assert!(
            h.contains("codescout@wt"),
            "hint must name the resolved project id"
        );
        assert!(h.contains("codescout index"));
        assert!(
            h.contains("grep"),
            "hint must offer the tools that ARE correct here"
        );
    }

    #[test]
    fn no_hint_when_the_delta_is_indexed() {
        // The negative direction. A hint that fires unconditionally passes the
        // positive test while telling the user nothing.
        assert!(worktree_hint_for(
            /* delta present */ true,
            "codescout@wt",
            NoIndexCause::ChangedUnknown
        )
        .is_none());
    }

    #[test]
    fn the_two_no_index_causes_get_two_hints() {
        let empty = worktree_no_index_hint("p@wt", NoIndexCause::MainEmpty);
        let unknown = worktree_no_index_hint("p@wt", NoIndexCause::ChangedUnknown);
        assert!(empty.contains("in the main checkout"), "{empty}");
        assert!(!empty.contains("here to index them"), "{empty}");
        assert!(unknown.contains("here to index them"), "{unknown}");
        assert!(!unknown.contains("in the main checkout"), "{unknown}");
    }

    #[test]
    fn hint_fires_when_the_delta_is_not_present() {
        let hint = worktree_hint_for(
            /* delta present */ false,
            "codescout@wt",
            NoIndexCause::MainEmpty,
        );
        assert_eq!(
            hint,
            Some(worktree_no_index_hint(
                "codescout@wt",
                NoIndexCause::MainEmpty
            ))
        );
    }

    #[test]
    fn approximate_note_names_the_count_the_word_approximate_and_the_build_call() {
        let note = worktree_approximate_note(7);
        assert!(note.contains('7'), "{note}");
        assert!(note.contains("approximate"), "{note}");
        assert!(note.contains("codescout index"), "{note}");
    }

    #[test]
    fn approximate_plan_excludes_the_changed_paths_and_counts_them() {
        let plan = approximate_main_plan(Some(vec!["a.rs".into(), "b.rs".into()]), true)
            .expect("main has chunks and the changed set is known");
        assert_eq!(plan.exclude, vec!["a.rs".to_string(), "b.rs".to_string()]);
        assert!(plan.note.contains('2'), "{}", plan.note);
    }

    #[test]
    fn approximate_plan_is_none_when_main_has_no_chunks() {
        assert!(approximate_main_plan(Some(vec!["a.rs".into()]), false).is_none());
    }

    #[test]
    fn approximate_plan_is_none_when_the_changed_set_is_unknown() {
        assert!(approximate_main_plan(None, true).is_none());
    }

    #[test]
    fn approximate_plan_carries_a_note_even_when_nothing_changed() {
        let plan = approximate_main_plan(Some(Vec::new()), true).expect("main answers");
        assert!(plan.exclude.is_empty());
        assert!(
            plan.note.contains("approximate"),
            "main's index is built from main's working tree, so never exact: {}",
            plan.note
        );
    }

    #[test]
    fn approximate_main_opts_keeps_the_base_options_and_sets_the_exclusions() {
        let base = crate::retrieval::search::SearchOpts {
            limit: 7,
            overfetch: 14,
            rerank: false,
            chunks: Chunks::One(ChunkKind::Code),
            exclude_paths: Vec::new(),
            path: None,
            archived: ArchiveMode::Exclude,
            spread_files: true,
        };
        let plan = ApproximateMainPlan {
            exclude: vec!["a.rs".into(), "dir/b.rs".into()],
            note: "N".into(),
        };
        let opts = approximate_main_opts(&base, &plan);
        assert_eq!(
            opts.exclude_paths, plan.exclude,
            "the exclusions reach the query"
        );
        assert_eq!(opts.limit, 7);
        assert_eq!(opts.chunks, Chunks::One(ChunkKind::Code));
        assert!(opts.spread_files);
    }

    #[test]
    fn approximate_main_opts_keeps_the_archive_filter() {
        let base = crate::retrieval::search::SearchOpts {
            archived: ArchiveMode::Only,
            ..crate::retrieval::search::SearchOpts::new(10)
        };
        let plan = ApproximateMainPlan {
            exclude: vec!["a.rs".into()],
            note: "N".into(),
        };
        assert_eq!(
            approximate_main_opts(&base, &plan).archived,
            ArchiveMode::Only
        );
    }

    #[test]
    fn worktree_search_opts_keeps_the_archive_filter_on_both_sources() {
        let base = crate::retrieval::search::SearchOpts {
            archived: ArchiveMode::Only,
            ..crate::retrieval::search::SearchOpts::new(10)
        };
        let dir = tempfile::tempdir().unwrap();
        let main_repo = dir.path().join("main");
        std::fs::create_dir_all(&main_repo).unwrap();
        let plan = worktree_query_plan(
            &main_repo,
            "m",
            "m@wt",
            WorktreeIndexState::Healthy,
            &["src/a.rs".to_string()],
            "2026-08-13T09:00:00+00:00",
            true,
        );
        let (main_opts, delta_opts) = worktree_search_opts(&base, &plan);
        assert_eq!(main_opts.archived, ArchiveMode::Only);
        assert_eq!(delta_opts.archived, ArchiveMode::Only);
    }

    #[test]
    fn semantic_search_schema_lists_the_archive_modes() {
        let schema = SemanticSearch.input_schema();
        assert_eq!(
            schema["properties"]["archived"]["enum"],
            json!(["exclude", "only", "include"]),
            "{schema}"
        );
    }

    #[test]
    fn archived_note_is_added_only_when_something_was_hidden() {
        let mut none = serde_json::json!({"results": []});
        apply_archived_note(&mut none, ArchiveMode::Exclude, 0, false);
        assert!(none.get("hidden_archived").is_none(), "{none}");
        assert!(none.get("include_archived_hint").is_none(), "{none}");

        let mut some = serde_json::json!({"results": []});
        apply_archived_note(&mut some, ArchiveMode::Exclude, 3, false);
        assert_eq!(some["hidden_archived"], 3, "{some}");
        let hint = some["include_archived_hint"].as_str().unwrap();
        assert_eq!(hint, "pass archived=\"include\" to include them");
        assert!(
            some.get("truncated").is_none(),
            "a full window is not truncation: {some}"
        );

        // A short page whose rounds ran out must not read as complete.
        let mut short = serde_json::json!({"results": [], "total": 0, "truncated": false});
        apply_archived_note(&mut short, ArchiveMode::Exclude, 3, true);
        assert_eq!(short["truncated"], true, "{short}");
        assert!(
            short["truncated_hint"]
                .as_str()
                .unwrap()
                .contains("archived"),
            "{short}"
        );
        let mut only = serde_json::json!({"results": [], "truncated": false});
        apply_archived_note(&mut only, ArchiveMode::Only, 0, true);
        assert_eq!(only["archived"], "only", "{only}");
        assert_eq!(only["truncated"], true, "{only}");
        assert!(only.get("hidden_archived").is_none(), "{only}");
        let formatted = format_semantic_search(&only);
        assert!(
            formatted.contains("Archive filter is `only`"),
            "{formatted}"
        );
        assert!(formatted.contains("Live chunks filled"), "{formatted}");
    }

    #[test]
    fn format_semantic_search_surfaces_the_archived_hint() {
        let mut val = serde_json::json!({"results": [], "total": 0});
        apply_archived_note(&mut val, ArchiveMode::Exclude, 2, false);
        let out = format_semantic_search(&val);
        assert!(out.contains("archived=\"include\""), "{out}");
    }

    #[test]
    fn apply_approximate_note_sets_the_key() {
        let plan = ApproximateMainPlan {
            exclude: Vec::new(),
            note: "APPROX-TEXT".into(),
        };
        let mut out = serde_json::json!({});
        apply_approximate_note(&mut out, &plan);
        assert_eq!(out["approximate_note"], "APPROX-TEXT");
    }

    #[test]
    fn format_semantic_search_surfaces_the_approximate_note() {
        let val = serde_json::json!({
            "results": [],
            "total": 0,
            "approximate_note": "APPROX-MARKER",
        });
        let out = format_semantic_search(&val);
        assert!(
            out.contains("APPROX-MARKER"),
            "the agent must see the note: {out}"
        );
    }

    #[test]
    fn long_docs_names_every_worktree_response_field() {
        let docs = SemanticSearch
            .long_docs()
            .expect("semantic_search has long docs");
        for field in [
            "drift_note",
            "worktree_state_warning",
            "main_never_indexed_note",
            "approximate_note",
        ] {
            assert!(
                docs.contains(field),
                "long_docs must name the worktree response field `{field}`"
            );
        }
    }

    /// Exhaustive over the meaningful combinations (sidecar-absent collapses the
    /// other two dimensions). HUMAN RULING: `(sidecar=true, dirty_empty=true,
    /// delta_has_chunks=true)` is `Suspect`, never read as "nothing is dirty" --
    /// that combination is impossible in a healthy state (a delta only exists
    /// because something was dirty).
    #[test]
    fn classify_worktree_index_state_covers_every_combination() {
        use WorktreeIndexState::*;
        assert_eq!(
            classify_worktree_index_state(false, true, true),
            NotIndexed,
            "no sidecar at all, regardless of the delta"
        );
        assert_eq!(
            classify_worktree_index_state(false, true, false),
            NotIndexed
        );
        assert_eq!(
            classify_worktree_index_state(false, false, true),
            NotIndexed,
            "sidecar-absent short-circuits before dirty_paths is even consulted"
        );
        assert_eq!(
            classify_worktree_index_state(true, false, false),
            Healthy,
            "a non-empty dirty set is the normal, healthy in-progress state"
        );
        assert_eq!(
            classify_worktree_index_state(true, false, true),
            Healthy,
            "non-empty dirty set stays healthy even when the delta also has chunks"
        );
        assert_eq!(
            classify_worktree_index_state(true, true, false),
            NotIndexed,
            "empty dirty set + empty delta = the worktree sync has simply not run yet"
        );
        assert_eq!(
            classify_worktree_index_state(true, true, true),
            Suspect,
            "HUMAN RULING: empty dirty set + non-empty delta is impossible in a healthy state"
        );
    }

    #[test]
    fn main_reindexed_after_worktree_flags_when_main_is_strictly_newer() {
        assert!(main_reindexed_after_worktree(
            "2026-08-13T10:00:00+00:00",
            "2026-08-13T09:00:00+00:00",
        ));
        assert!(!main_reindexed_after_worktree(
            "2026-08-13T09:00:00+00:00",
            "2026-08-13T10:00:00+00:00",
        ));
        assert!(
            !main_reindexed_after_worktree(
                "2026-08-13T09:00:00+00:00",
                "2026-08-13T09:00:00+00:00",
            ),
            "equal timestamps are not 'after' -- must be strictly greater"
        );
    }

    #[test]
    fn main_reindexed_after_worktree_is_false_on_unparseable_timestamps() {
        // Undetectable drift is reported as silence, never as a false claim of
        // freshness.
        assert!(!main_reindexed_after_worktree(
            "not-a-timestamp",
            "2026-08-13T09:00:00+00:00",
        ));
        assert!(!main_reindexed_after_worktree(
            "2026-08-13T09:00:00+00:00",
            "",
        ));
    }

    #[test]
    fn worktree_query_exclusions_puts_dirty_paths_on_main_only() {
        let dirty = vec!["src/a.rs".to_string(), "src/b.rs".to_string()];
        let (main_exclude, delta_exclude) = worktree_query_exclusions(&dirty);
        assert_eq!(
            main_exclude, dirty,
            "main must exclude the worktree's dirty paths"
        );
        assert!(
            delta_exclude.is_empty(),
            "delta must exclude nothing -- it holds exactly the dirty files"
        );
    }

    /// Writes a real `.codescout/index-state.json` sidecar under `root` with
    /// an explicit `last_indexed_at`, so `worktree_query_plan`'s drift check
    /// (a plain filesystem read, not a store call) has something real to
    /// read. Used only by the tests below.
    fn write_sidecar_at(root: &std::path::Path, last_indexed_at: &str) {
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        let state = crate::retrieval::index_state::IndexState {
            last_indexed_commit: String::new(),
            last_indexed_at: last_indexed_at.to_string(),
            schema_version: crate::retrieval::index_state::INDEX_STATE_SCHEMA_VERSION,
            indexed_with_model: None,
            dirty_paths: Vec::new(),
            last_sync_skipped_count: 0,
            last_sync_skipped_sample: Vec::new(),
            // No process wrote this fixture, so `None` is the honest value -- and
            // it doubles as the pre-field sidecar case these readers must tolerate.
            written_by: None,
        };
        std::fs::write(
            root.join(".codescout").join("index-state.json"),
            serde_json::to_string(&state).unwrap(),
        )
        .unwrap();
    }

    /// Writes a sidecar recording `skipped` skipped files, so `index_skip_note`
    /// has a real durable marker to read — the same one `sync_project` writes.
    fn write_sidecar_with_skips(root: &std::path::Path, skipped: &[&str]) {
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        let state = crate::retrieval::index_state::IndexState {
            last_indexed_commit: String::new(),
            last_indexed_at: "2026-08-27T00:00:00Z".to_string(),
            schema_version: crate::retrieval::index_state::INDEX_STATE_SCHEMA_VERSION,
            indexed_with_model: None,
            dirty_paths: Vec::new(),
            last_sync_skipped_count: skipped.len(),
            last_sync_skipped_sample: skipped.iter().map(|s| s.to_string()).collect(),
            written_by: None,
        };
        std::fs::write(
            root.join(".codescout").join("index-state.json"),
            serde_json::to_string(&state).unwrap(),
        )
        .unwrap();
    }

    /// The marker `sync_project` persists must reach the tool that CONSUMES the
    /// index, not only `codescout index --status` — which a caller only runs if they
    /// already suspect a problem.
    ///
    /// Both controls are the point: a warning that fires on a clean index, or with
    /// no sidecar at all, is one a reader learns to ignore, and it would look
    /// correct in the positive case alone.
    ///
    /// BUG docs/issues/archive/2026-08-26-catalog-reindex-fails-closed-on-embedding-error.md
    #[test]
    fn index_skip_note_fires_only_when_the_last_sync_actually_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        // No sidecar at all — nothing is known, so nothing may be claimed.
        assert!(
            index_skip_note(Some(root)).is_none(),
            "absent sidecar must not read as degraded"
        );

        // Clean sync — the marker exists and says zero.
        write_sidecar_with_skips(root, &[]);
        assert!(
            index_skip_note(Some(root)).is_none(),
            "a clean sync must not warn"
        );

        // Dirty sync.
        write_sidecar_with_skips(root, &["src/a.rs", "src/b.rs", "src/c.rs"]);
        let note = index_skip_note(Some(root)).expect("a skipped sync must warn");
        assert!(note.contains('3'), "the note must name the count: {note}");
        assert!(
            note.contains("codescout index --status"),
            "the note must route to the surface holding the sample: {note}"
        );
    }

    /// The note must reach a READER, not merely sit in the JSON. `call_content`'s
    /// overflow path shows `truncate_compact(format_semantic_search(val), …)` and
    /// nothing else, so a field appended after the result rows is cut away on
    /// exactly the searches large enough to need it.
    ///
    /// Asserting on the rendered string rather than the Value is the point of this
    /// test: a correctly-populated field that no formatter renders is an inert
    /// field, and reads as done.
    #[test]
    fn the_incomplete_index_warning_survives_rendering_and_truncation() {
        let long_content = "x".repeat(200);
        let results: Vec<serde_json::Value> = (0..80)
            .map(|i| {
                serde_json::json!({
                    "file_path": format!("src/f_{i}.rs"),
                    "start_line": 1,
                    "end_line": 2,
                    "content": long_content.clone(),
                })
            })
            .collect();
        let val = serde_json::json!({
            "results": results,
            "total": 80,
            "index_degraded_note": "SKIP-MARKER-MUST-SURVIVE",
            "scope_note": "SCOPE-MARKER-MUST-SURVIVE",
        });

        let formatted = format_semantic_search(&val);
        assert!(
            formatted.contains("SKIP-MARKER-MUST-SURVIVE"),
            "the note must be rendered at all: {formatted}"
        );
        assert!(
            formatted.len() > 3_000,
            "fixture must exceed the hard cap to test anything: {} bytes",
            formatted.len()
        );
        let truncated = crate::tools::core::types::truncate_compact(&formatted, 2_000, 3_000);
        assert!(
            truncated.contains("SKIP-MARKER-MUST-SURVIVE"),
            "the note must survive the tail cut, or it vanishes on exactly the \
             searches big enough to need it: {truncated}"
        );
        assert!(
            truncated.contains("SCOPE-MARKER-MUST-SURVIVE"),
            "{truncated}"
        );
    }

    /// And it must reach the zero-results case, which is where an incomplete index
    /// is most likely to be misread: "0 results" over a partial index is the shape
    /// that reads as "the code does not contain this".
    #[test]
    fn the_incomplete_index_warning_reaches_the_zero_results_case() {
        let val = serde_json::json!({
            "results": [],
            "total": 0,
            "index_degraded_note": "SKIP-MARKER-MUST-SURVIVE",
        });
        let formatted = format_semantic_search(&val);
        assert!(
            formatted.contains("SKIP-MARKER-MUST-SURVIVE"),
            "an empty result set is exactly when this matters most: {formatted}"
        );
    }

    #[test]
    fn worktree_query_plan_excludes_dirty_paths_from_main_only() {
        let dirty = vec!["src/a.rs".to_string()];
        let dir = tempfile::tempdir().unwrap();
        let main_repo = dir.path().join("main"); // no sidecar -> no drift note
        std::fs::create_dir_all(&main_repo).unwrap();

        let plan = worktree_query_plan(
            &main_repo,
            "main-id",
            "main-id@wt",
            WorktreeIndexState::Healthy,
            &dirty,
            "2026-08-13T09:00:00+00:00",
            true,
        );
        assert_eq!(
            plan.main_exclude, dirty,
            "main must exclude the dirty paths"
        );
        assert!(plan.delta_exclude.is_empty(), "delta must exclude nothing");
        assert_eq!(plan.main_id, "main-id");
        assert_eq!(plan.delta_id, "main-id@wt");
    }

    #[test]
    fn worktree_query_plan_sets_warning_only_when_suspect() {
        let dir = tempfile::tempdir().unwrap();
        let main_repo = dir.path().join("main");
        std::fs::create_dir_all(&main_repo).unwrap();

        let healthy = worktree_query_plan(
            &main_repo,
            "m",
            "m@wt",
            WorktreeIndexState::Healthy,
            &[],
            "2026-08-13T09:00:00+00:00",
            true,
        );
        assert!(healthy.warning.is_none(), "Healthy must carry no warning");

        let suspect = worktree_query_plan(
            &main_repo,
            "m",
            "m@wt",
            WorktreeIndexState::Suspect,
            &[],
            "2026-08-13T09:00:00+00:00",
            true,
        );
        assert!(
            suspect.warning.is_some(),
            "Suspect must carry the human-ruled warning"
        );
        assert!(suspect.warning.unwrap().contains("m@wt"));
    }

    #[test]
    fn worktree_query_plan_sets_main_never_indexed_note_from_the_bool() {
        let dir = tempfile::tempdir().unwrap();
        let main_repo = dir.path().join("main");
        std::fs::create_dir_all(&main_repo).unwrap();

        let indexed = worktree_query_plan(
            &main_repo,
            "m",
            "m@wt",
            WorktreeIndexState::Healthy,
            &[],
            "2026-08-13T09:00:00+00:00",
            true,
        );
        assert!(
            indexed.main_never_indexed_note.is_none(),
            "main_has_chunks=true must carry no note"
        );
        assert!(
            indexed.query_main,
            "main holds chunks, so it must still be queried"
        );

        let not_indexed = worktree_query_plan(
            &main_repo,
            "m",
            "m@wt",
            WorktreeIndexState::Healthy,
            &[],
            "2026-08-13T09:00:00+00:00",
            false,
        );
        assert!(
            not_indexed.main_never_indexed_note.is_some(),
            "main_has_chunks=false must carry the requirement-6 note"
        );
        assert!(not_indexed.main_never_indexed_note.unwrap().contains('m'));
        // C2: the note alone is not the fix. Main holding nothing means the
        // query can only return an empty page, and the shipped code still ran
        // it -- shipping every excluded path across the wire to learn that.
        assert!(
            !not_indexed.query_main,
            "main holds no chunks: the query must be skipped entirely, not just \
             annotated"
        );
    }

    #[test]
    fn worktree_query_plan_sets_drift_note_when_main_is_strictly_newer() {
        // Real tmpdir fixture with an actual, asymmetric sidecar -- this is
        // what catches an argument-order swap inside `worktree_query_plan`'s
        // `main_reindexed_after_worktree` call. Main's real sidecar says
        // 10:00; the worktree's timestamp passed in is 09:00. Swap the two
        // arguments at the call site and this flips to `None`.
        let dir = tempfile::tempdir().unwrap();
        let main_repo = dir.path().join("main");
        write_sidecar_at(&main_repo, "2026-08-13T10:00:00+00:00");

        let plan = worktree_query_plan(
            &main_repo,
            "m",
            "m@wt",
            WorktreeIndexState::Healthy,
            &[],
            "2026-08-13T09:00:00+00:00",
            true,
        );
        assert!(
            plan.drift_note.is_some(),
            "main's sidecar is strictly newer than the worktree's -- drift_note must fire"
        );
    }

    #[test]
    fn worktree_query_plan_no_drift_note_when_worktree_is_newer_or_equal() {
        // The negative direction for the same argument-order hazard: if the
        // swap flipped it the OTHER way, this test (not the one above) would
        // catch it.
        let dir = tempfile::tempdir().unwrap();
        let main_repo = dir.path().join("main");
        write_sidecar_at(&main_repo, "2026-08-13T09:00:00+00:00");

        let plan = worktree_query_plan(
            &main_repo,
            "m",
            "m@wt",
            WorktreeIndexState::Healthy,
            &[],
            "2026-08-13T10:00:00+00:00", // worktree's delta built AFTER main
            true,
        );
        assert!(plan.drift_note.is_none());
    }

    #[test]
    fn worktree_query_plan_no_drift_note_when_main_has_no_sidecar() {
        // Undetectable drift is reported as silence, never as a false claim
        // of freshness.
        let dir = tempfile::tempdir().unwrap();
        let main_repo = dir.path().join("main");
        std::fs::create_dir_all(&main_repo).unwrap();

        let plan = worktree_query_plan(
            &main_repo,
            "m",
            "m@wt",
            WorktreeIndexState::Healthy,
            &[],
            "2026-08-13T09:00:00+00:00",
            true,
        );
        assert!(plan.drift_note.is_none());
    }

    #[test]
    fn worktree_search_opts_gives_main_the_dirty_list_and_delta_nothing() {
        // Targets the assignment hazard directly: `call()` no longer has raw
        // `main_opts.exclude_paths = ...` / `delta_opts.exclude_paths = ...`
        // statements to swap -- it just calls this function and uses the
        // tuple. A swap now has exactly one place to hide, and this is the
        // test that finds it there.
        let base = crate::retrieval::search::SearchOpts::new(10);
        let dir = tempfile::tempdir().unwrap();
        let main_repo = dir.path().join("main");
        std::fs::create_dir_all(&main_repo).unwrap();
        let plan = worktree_query_plan(
            &main_repo,
            "m",
            "m@wt",
            WorktreeIndexState::Healthy,
            &["src/a.rs".to_string()],
            "2026-08-13T09:00:00+00:00",
            true,
        );

        let (main_opts, delta_opts) = worktree_search_opts(&base, &plan);
        assert_eq!(
            main_opts.exclude_paths,
            vec!["src/a.rs".to_string()],
            "main must get the dirty list"
        );
        assert!(
            delta_opts.exclude_paths.is_empty(),
            "delta must get nothing"
        );
        // Base fields survive the clone untouched.
        assert_eq!(main_opts.limit, 10);
        assert_eq!(delta_opts.limit, 10);
    }

    #[test]
    fn apply_worktree_plan_notes_sets_only_present_fields() {
        let plan = WorktreeQueryPlan {
            main_id: "m".to_string(),
            delta_id: "m@wt".to_string(),
            main_exclude: Vec::new(),
            delta_exclude: Vec::new(),
            warning: Some("SUSPECT-TEXT".to_string()),
            query_main: true,
            main_never_indexed_note: None,
            drift_note: Some("DRIFT-TEXT".to_string()),
        };
        let mut out = serde_json::json!({});
        apply_worktree_plan_notes(&mut out, &plan);
        assert_eq!(out["worktree_state_warning"], "SUSPECT-TEXT");
        assert!(out.get("main_never_indexed_note").is_none());
        assert_eq!(out["drift_note"], "DRIFT-TEXT");
    }

    #[test]
    fn search_response_flags_truncated_only_at_the_limit() {
        fn hit(id: &str) -> crate::retrieval::search::Hit {
            crate::retrieval::search::Hit {
                chunk_id: id.to_string(),
                file_path: "src/a.rs".to_string(),
                start_line: 1,
                end_line: 1,
                content: String::new(),
                score: 1.0,
                rerank_score: None,
            }
        }
        let short = vec![hit("a")];
        let resp = search_response(&short, &[], 5);
        assert_eq!(resp["truncated"], false);
        assert!(resp.get("truncated_hint").is_none());

        let full = vec![hit("a"), hit("b")];
        let resp = search_response(&full, &[], 2);
        assert_eq!(resp["truncated"], true);
        assert!(resp["truncated_hint"].as_str().is_some());
    }

    fn hit_in(file: &str, content: &str) -> crate::retrieval::search::Hit {
        crate::retrieval::search::Hit {
            chunk_id: file.to_string(),
            file_path: file.to_string(),
            start_line: 3,
            end_line: 9,
            content: content.to_string(),
            score: 1.0,
            rerank_score: None,
        }
    }

    #[test]
    fn more_files_names_each_new_file_once_with_code_first() {
        let page = [hit_in("src/a.rs", "x"), hit_in("docs/a.md", "x")];
        let further = [
            hit_in("docs/b.md", "x"),
            hit_in("src/a.rs", "x"),
            hit_in("src/b.rs", "x"),
            hit_in("docs/b.md", "x"),
        ];
        let mut resp = search_response(&page, &further, 2);
        finish_more_files(&mut resp);
        assert_eq!(
            resp["more_files"],
            serde_json::json!(["src/b.rs:3-9", "docs/b.md:3-9"])
        );

        let many: Vec<_> = (0..MORE_FILES + 3)
            .map(|i| hit_in(&format!("src/m{i}.rs"), "x"))
            .collect();
        let resp = search_response(&page, &many, 2);
        assert_eq!(resp["more_files"].as_array().unwrap().len(), MORE_FILES);

        // Further chunks of the files on the page name nothing new.
        let resp = search_response(&page, &page, 2);
        assert!(resp.get("more_files").is_none(), "{resp}");
    }

    /// Past the inline limit the agent gets a summary in place of the text of the results, so the
    /// list must never be what pushes a page over it.
    #[test]
    fn more_files_is_left_out_when_it_would_push_the_page_into_a_buffer() {
        let further = [hit_in("src/b.rs", "x")];
        let answer = |bytes: usize| {
            let page = [hit_in("src/a.rs", &"x".repeat(bytes))];
            let mut resp = search_response(&page, &further, 10);
            finish_more_files(&mut resp);
            resp
        };
        let fixed = serde_json::to_string(&search_response(&[hit_in("src/a.rs", "")], &[], 10))
            .unwrap()
            .len();
        let list = r#","more_files":["src/b.rs:3-9"]"#.len();
        let last = crate::tools::core::types::INLINE_MAX_RESPONSE_LEN - fixed - list;
        assert!(answer(last).get("more_files").is_some());
        let over = answer(last + 1);
        assert!(over.get("more_files").is_none(), "one byte too many");
        assert_eq!(over["total"], 1, "the page itself stays");
    }

    #[test]
    fn format_semantic_search_surfaces_worktree_state_fields() {
        // These fields are only reachable this way when the response is small
        // enough to stay inline. When it's large enough to buffer,
        // `call_content` builds its summary from THIS function's output, so a
        // field this function doesn't mention is invisible to the caller even
        // though it is sitting right there in the full JSON.
        let val = serde_json::json!({
            "results": [{"file_path": "src/a.rs", "start_line": 1, "end_line": 2, "content": "fn a() {}"}],
            "total": 1,
            "truncated": false,
            "hint": "HINT-MARKER",
            "worktree_state_warning": "SUSPECT-MARKER",
            "drift_note": "DRIFT-MARKER",
        });
        let out = format_semantic_search(&val);
        assert!(out.contains("HINT-MARKER"), "must surface hint: {out}");
        assert!(
            out.contains("SUSPECT-MARKER"),
            "must surface worktree_state_warning: {out}"
        );
        assert!(
            out.contains("DRIFT-MARKER"),
            "must surface drift_note: {out}"
        );
    }

    #[test]
    fn format_semantic_search_omits_absent_state_fields() {
        let val = serde_json::json!({
            "results": [{"file_path": "src/a.rs", "start_line": 1, "end_line": 2, "content": "fn a() {}"}],
            "total": 1,
            "truncated": false,
        });
        let out = format_semantic_search(&val);
        assert!(
            !out.contains("Warning:") && !out.contains("Note:") && !out.contains("Hint:"),
            "must not fabricate a label when the field is absent: {out}"
        );
    }

    #[test]
    fn format_semantic_search_surfaces_hint_even_with_zero_results() {
        // The worktree "NotIndexed" response is the ONE place `hint` is ever
        // set, and it always carries `results: []`. A version of this
        // function that builds state fields AFTER an `if results.is_empty()`
        // early return can never reach them for this tool's own hint --
        // reproducing, one layer up, the exact "0 results, no explanation"
        // shape the worktree feature exists to eliminate.
        let val = serde_json::json!({
            "results": [],
            "total": 0,
            "truncated": false,
            "hint": "NOT-INDEXED-HINT",
        });
        let out = format_semantic_search(&val);
        assert!(
            out.contains("NOT-INDEXED-HINT"),
            "hint must reach the summary even with zero results: {out}"
        );
    }

    #[test]
    fn format_semantic_search_keeps_state_fields_above_the_truncation_cap() {
        // `call_content`'s overflow path shows the caller
        // `truncate_compact(format_semantic_search(val), soft, hard)` and
        // NOTHING else -- truncate_compact keeps only the PREFIX up to the
        // last newline within the hard cap. A large-enough result set pushes
        // this well past 3_000 bytes; state fields placed after the rows
        // (as a prior version of this function did) would be cut away here.
        let long_content = "x".repeat(200);
        let results: Vec<serde_json::Value> = (0..80)
            .map(|i| {
                serde_json::json!({
                    "file_path": format!("src/f_{i}.rs"),
                    "start_line": 1,
                    "end_line": 2,
                    "content": long_content.clone(),
                })
            })
            .collect();
        let val = serde_json::json!({
            "results": results,
            "total": 80,
            "truncated": true,
            "worktree_state_warning": "SUSPECT-MARKER-MUST-SURVIVE",
        });
        let formatted = format_semantic_search(&val);
        assert!(
            formatted.len() > 3_000,
            "fixture must actually exceed the hard cap to test anything: {} bytes",
            formatted.len()
        );
        let truncated = crate::tools::core::types::truncate_compact(&formatted, 2_000, 3_000);
        assert!(
            truncated.contains("SUSPECT-MARKER-MUST-SURVIVE"),
            "state field must survive truncation from the tail: {truncated}"
        );
    }

    /// Documents come last, and `truncate_compact` cuts the tail: the rows left out must come
    /// from both groups.
    #[test]
    fn a_shortened_summary_keeps_rows_of_both_groups() {
        use crate::tools::core::types::truncate_compact;
        let row = |file: String| {
            serde_json::json!({
                "file_path": file, "start_line": 1, "end_line": 2, "content": "x".repeat(200),
            })
        };
        let page = |code: usize, documents: usize| {
            let results: Vec<serde_json::Value> = (0..code)
                .map(|i| row(format!("src/some/module/code_{i:02}.rs")))
                .chain((0..documents).map(|i| row(format!("docs/some/folder/page_{i:02}.md"))))
                .collect();
            let val = serde_json::json!({ "results": results, "total": code + documents });
            truncate_compact(&format_semantic_search(&val), 2_000, 3_000)
        };
        let rows = |text: &str, prefix: &str| text.matches(prefix).count();

        let even = page(25, 25);
        let (code, documents) = (rows(&even, "src/some"), rows(&even, "docs/some"));
        assert!(code > 5 && code.abs_diff(documents) <= 1, "{even}");
        assert!(
            even.contains(&format!("Code (first {code} of 25):")),
            "{even}"
        );
        assert!(
            even.contains(&format!("Documents (first {documents} of 25):")),
            "{even}"
        );
        assert!(
            even.contains("code_00.rs") && even.contains("page_00.md"),
            "{even}"
        );

        // A group whose rows all fit keeps its plain heading.
        let few = page(47, 3);
        assert_eq!(rows(&few, "docs/some"), 3, "{few}");
        assert!(few.contains("\n  Documents:\n"), "{few}");
    }
}

/// Append the rows of code, then those of documents, each group under its heading.
///
/// `truncate_compact` cuts a long summary at its tail, and there it would take documents only. So
/// when the rows do not fit, both groups give up rows: they enter in turns while there is room,
/// and the heading says how many of a group are shown.
fn push_two_groups(out: &mut String, code: &[String], documents: &[String]) {
    /// Room for the two headings and the newline at the end.
    const HEADINGS: usize = 80;
    let room = COMPACT_SUMMARY_HARD_MAX_BYTES.saturating_sub(out.len() + HEADINGS);
    let groups = [code, documents];
    let mut shown = [code.len(), documents.len()];
    if groups
        .iter()
        .flat_map(|g| g.iter())
        .map(String::len)
        .sum::<usize>()
        > room
    {
        shown = [0, 0];
        let mut used = 0;
        'fill: for turn in 0..code.len().max(documents.len()) {
            for (group, shown) in groups.iter().zip(&mut shown) {
                let Some(line) = group.get(turn) else {
                    continue;
                };
                used += line.len();
                if used > room {
                    break 'fill;
                }
                *shown += 1;
            }
        }
    }
    for ((name, group), shown) in ["Code", "Documents"].iter().zip(groups).zip(shown) {
        if shown == group.len() {
            out.push_str(&format!("\n  {name}:"));
        } else {
            out.push_str(&format!("\n  {name} (first {shown} of {}):", group.len()));
        }
        out.extend(group[..shown].iter().map(String::as_str));
    }
    if shown != [code.len(), documents.len()] {
        // `truncate_compact` cuts at the last newline: this one, not the last row.
        out.push('\n');
    }
}

#[cfg(test)]
mod empty_result_scope_hint_tests {
    use super::empty_result_scope_hint;

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_project_without_chunks_is_named_with_the_projects_that_hold_chunks() {
        let hint =
            empty_result_scope_hint("thecrew-module", false, &ids(&["kodi", "pytool"]), None)
                .expect("an id with no chunks must be named");

        assert!(hint.contains("`thecrew-module`"), "{hint}");
        assert!(
            hint.contains("`kodi`") && hint.contains("`pytool`"),
            "{hint}"
        );
        assert!(hint.contains("project_id"), "{hint}");
    }

    #[test]
    fn a_project_without_chunks_in_a_workspace_without_any_says_to_build() {
        let hint = empty_result_scope_hint("kodi", false, &[], None).expect("must be named");

        assert!(hint.contains("`kodi`"), "{hint}");
        assert!(hint.contains("codescout index"), "{hint}");
    }

    #[test]
    fn a_project_with_chunks_gets_no_note_because_the_empty_page_is_a_real_miss() {
        assert_eq!(
            empty_result_scope_hint("kodi", true, &ids(&["kodi"]), None),
            None
        );
    }

    // mutation: drop the list of projects when there is a note, or keep the advice to build.
    #[test]
    fn a_project_with_two_names_gets_the_edit_and_the_projects_that_hold_chunks() {
        let two = crate::workspace::TwoNames {
            root: "/ws/b/app".into(),
            id: "b-app".into(),
            name: "app".into(),
        };
        let edit = "name = \"b-app\"";
        let hint = |holding: &[&str]| {
            empty_result_scope_hint("app", false, &ids(holding), Some(&two)).unwrap()
        };

        let alone = hint(&[]);
        assert!(alone.contains(edit), "{alone}");
        let with_others = hint(&["b-app", "core"]);
        assert!(with_others.contains(edit), "{with_others}");
        assert!(
            with_others.contains("`b-app`, `core`. Pass one"),
            "{with_others}"
        );
        assert!(!with_others.contains("index for `app`"), "{with_others}");
    }
}

/// The refusal for a search over a registered library that has no index yet. With
/// `[libraries] auto_index = true` the search starts the background build and says so; without
/// it the refusal names the key.
async fn unindexed_library_refusal(
    ctx: &ToolContext,
    name: &str,
) -> crate::error::RecoverableError {
    use crate::agent::LibraryIndexState;
    let enabled = ctx
        .agent
        .with_project_at(ctx.workspace_override.as_deref(), |p| {
            Ok(p.config.libraries.auto_index)
        })
        .await
        .unwrap_or(false);
    if !enabled {
        return crate::error::RecoverableError::with_hint(
            format!("library '{name}' is registered but not indexed"),
            "Set `auto_index = true` under `[libraries]` in .codescout/project.toml: a search over \
             the library then starts its index in the background.",
        );
    }
    ctx.agent.maybe_auto_index_library(name).await;
    let failure = match ctx
        .agent
        .library_index_states
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(name)
    {
        Some(LibraryIndexState::Failed(why)) => Some(why.clone()),
        _ => None,
    };
    match failure {
        Some(why) => crate::error::RecoverableError::with_hint(
            format!("library '{name}' is registered but not indexed: the background build did not run ({why})"),
            "Narrow the library root, or raise security.max_index_bytes in .codescout/project.toml.",
        ),
        None => crate::error::RecoverableError::with_hint(
            format!("library '{name}' is not indexed yet: its index is building in the background"),
            "Search again when `workspace(action='libraries')` shows it as indexed.",
        ),
    }
}
