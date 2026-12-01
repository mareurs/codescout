use anyhow::{Context, Result};
use ignore::WalkBuilder;
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::SystemTime;

use crate::librarian::catalog::chunk::ChunkGrain;
use crate::librarian::catalog::{artifact, Catalog};
use crate::librarian::classify::{classify, CompiledRule};
use crate::librarian::embedding::CachedEmbed;
use crate::librarian::frontmatter;
use crate::librarian::preview::row::ArtifactRow;

#[derive(Debug, Default)]
pub struct IndexReport {
    /// Why this root was NOT walked, or `None` when it was. An all-zero report is otherwise
    /// the same bytes whether a root held nothing or was deliberately skipped, and the
    /// skip used to reach only `tracing::warn!`, which no caller reads
    /// (`docs/issues/archive/2026-09-03-reindex-walks-zero-files-in-a-worktree-and-reports-success.md`).
    pub skipped: Option<String>,
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub removed: usize,
    pub embedded: usize,
    /// Artifacts under the indexed root that want an embedding and have **no
    /// chunk rows** — never queued for embedding, by any run. `None` means *not
    /// measured* (embeddings are off), which is why this is not a bare `usize`:
    /// `0` would otherwise read the same for a clean corpus and for a run that
    /// never looked.
    ///
    /// Fix (c) of
    /// `docs/issues/archive/2026-09-02-indexer-stamps-content-seen-before-it-embeds.md`.
    /// The stamp/gate ordering in [`index_repo_sync`] can commit content as
    /// "seen" while leaving it unembedded, and the resulting state is ABSORBING —
    /// every later run computes `content_unchanged == true` and skips it. This
    /// count is the only thing that makes a re-formed hole visible.
    ///
    /// It measures CHUNK ROWS rather than vectors on purpose; see the comment at
    /// the query for why the vector table would false-alarm at 100% under an
    /// external store, and for the neighbouring state it deliberately excludes.
    pub vectorless: Option<usize>,
    pub unknown_ids: Vec<String>,
    /// Artifact ids whose file vanished from disk, so their catalog row was
    /// dropped by this walk. Carried out to the async caller so it can drop
    /// their VECTORS too.
    ///
    /// The ids and not just a count, because the vector store needs the id to
    /// delete by. This exists at all because [`index_repo_sync`] is sync and the
    /// store's `delete` is async — a removal here cannot reach the store from
    /// inside the walk, and the previous behaviour was simply to leave the
    /// vectors behind.
    ///
    /// **The sqlite backend does not need this and Qdrant does**, which is why
    /// the gap survived: `artifact_chunk.artifact_id` is `ON DELETE CASCADE` and
    /// `artifact_vec_v2_cascade_delete` fires on that cascade, so on sqlite the
    /// `DELETE FROM artifact` below already takes the vectors. Qdrant has no
    /// foreign keys, so the same delete leaves points that answer KNN and resolve
    /// to nothing. One code path, correct on the backend the tests use and
    /// leaking on the default one.
    /// `docs/issues/archive/2026-09-04-artifact-vector-delete-has-no-production-caller-so-every-archive-strands-its-vectors.md`
    pub removed_ids: Vec<String>,
    /// Rows this walk reclaimed because the path they name RESOLVES OUTSIDE the repository
    /// (the read door refuses it: a link out, in the leaf or a parent directory), as opposed to a
    /// file that vanished. A
    /// policy deletion, so it is counted and NAMED. The id list is deliberately NOT capped: it
    /// names exactly what was deleted (a subset of `removed_ids`, which is already unbounded),
    /// and a silent cap would hide ids from the one report that explains the deletion; a large
    /// response is already buffered by the progressive-disclosure layer. Also included in
    /// `removed` / `removed_ids`.
    pub reclaimed_escaping: usize,
    pub reclaimed_escaping_ids: Vec<String>,
    /// Escaping rows that were KEPT because they carry an augmentation or events, which exist
    /// nowhere else. Reported on every run until the link is removed or re-pointed (the file
    /// then no longer exists and the row, still carrying its history, is kept as a vanished one:
    /// see `vanished_kept_ids`). Each is cleared of everything its file supplied
    /// (`clear_kept_row`).
    pub escaping_kept_ids: Vec<String>,
    /// The PATHS of `reclaimed_escaping_ids` and `escaping_kept_ids`, in the same order: an id of
    /// a deleted row resolves to nothing afterwards, and the path is what a reader can act on.
    /// Uncapped for the reason `reclaimed_escaping_ids` is.
    pub reclaimed_escaping_paths: Vec<String>,
    pub escaping_kept_paths: Vec<String>,
    /// Vanished rows (the file no longer exists at the stored path) that were KEPT because they
    /// carry an augmentation or events, which exist nowhere else on this machine. The artifact id
    /// is `sha256(abs_path)`, so a move this catalog did not make (a `git pull` that brings another
    /// host's rename or archive) leaves the old row without a file, and deleting it would cascade
    /// away its events and augmentation. Cleared of everything its file supplied
    /// (`clear_kept_row`) and reported on every run while the file stays gone. The reconcile pass
    /// (`catalog::gc::reconcile_missing_since`) stamps it and `find` hides it after the grace
    /// window; nothing deletes it. Not counted in `removed` or listed in `removed_ids`. A vanished
    /// row whose stored path is risky (`stored_path_is_risky`) is not kept: it is removed with its
    /// trail elided.
    pub vanished_kept_ids: Vec<String>,
    /// The PATHS of `vanished_kept_ids`, in the same order. Uncapped, for the reason
    /// `reclaimed_escaping_ids` is.
    pub vanished_kept_paths: Vec<String>,
    /// Paths THIS walk reached and refused to read because the read door refuses them (a link
    /// out of the repository, a file below a directory link out, a deny-listed location), whether
    /// or not a row existed for them. The reported form of what used to be a silent omission (or,
    /// before 2026-10-18, a read). Uncapped for the same reason.
    pub escaping_skipped_paths: Vec<String>,
}

/// One item queued for embedding — one per CHUNK, not per artifact.
///
/// **Both ids travel together, and that is the whole point of this being a
/// struct rather than the `(String, Option<String>, String)` tuple it used to
/// be.** A vector needs two identities: `chunk_id` is what it IS (the key
/// `artifact_vec_v2` and the Qdrant point are keyed on, and what `knn` returns),
/// while `artifact_id` is what it BELONGS TO (the catalog key every filter,
/// scope and hydration step downstream is expressed in).
///
/// Carrying only one of them is the defect this shape exists to prevent. Before
/// 2026-09-03 the queue carried the chunk id alone, so `ArtifactVectorStore::upsert`
/// had a single `id` slot; sqlite-vec survived because it can recover the
/// artifact id by joining `artifact_chunk`, and Qdrant could not — it has no
/// join, so it spent the one id twice, as both the point id and the payload
/// field named `artifact_id`. See
/// `docs/issues/archive/2026-09-03-editing-an-artifact-removes-it-from-qdrant-backed-semantic-search.md`.
#[derive(Debug, Clone)]
pub struct EmbedQueueItem {
    /// UUID v4, minted by `replace_chunks`. The identity of the vector itself.
    pub chunk_id: String,
    /// `sha256(abs_path)` hex[..16]. The catalog key this chunk belongs to.
    pub artifact_id: String,
    pub title: Option<String>,
    pub text: String,
    /// The artifact's content hash at the moment this item was queued, so the
    /// drain can stamp `artifact.embedded_sha256` with what it ACTUALLY
    /// embedded rather than with whatever is on disk when the drain finishes.
    ///
    /// `Option` because `embed_queue_items` cannot know it — the hash belongs to
    /// the walk, not to the chunking — so the indexer fills it in at its two
    /// production call sites. `None` means "do not stamp": a caller that did
    /// not supply a hash has not established which content these vectors
    /// represent, and stamping a guess would re-create the very false
    /// "embedded" claim this field exists to prevent.
    ///
    /// Reading `artifact.file_sha256` back at drain time would be wrong under
    /// concurrency: a peer session re-indexing the same artifact between this
    /// walk and this drain would leave us stamping a hash we never embedded.
    /// Several sessions share this checkout, so that race is live.
    pub file_sha256: Option<String>,
    /// [`crate::librarian::derived::chunk::embed_input_hash`] of `title` and `text`: what the
    /// drain records as this chunk's `embedded_input_hash` once its vector has landed.
    pub input_hash: String,
    /// True when the chunk already carries a vector embedded from exactly this input. Set by
    /// [`embed_queue_items`] from the stored marker and by nothing else. The MCP reindex drain
    /// counts such an item as landed without embedding it; every other consumer ignores the
    /// flag and embeds as before, which is always safe.
    pub up_to_date: bool,
}

/// Return the text of the first H1 in a markdown body, or `None` if none is
/// found. Handles both ATX (`# Title`) and setext (`Title\n=====`) headings.
/// Text inside fenced code blocks is correctly ignored.
pub fn first_h1(body: &str) -> Option<String> {
    use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};
    let parser = Parser::new(body);
    let mut in_h1 = false;
    let mut title = String::new();
    for event in parser {
        match event {
            Event::Start(Tag::Heading {
                level: HeadingLevel::H1,
                ..
            }) => in_h1 = true,
            Event::End(TagEnd::Heading(HeadingLevel::H1)) => {
                if !title.trim().is_empty() {
                    return Some(title.trim().to_string());
                }
                in_h1 = false;
                title.clear();
            }
            Event::Text(t) if in_h1 => title.push_str(&t),
            Event::Code(t) if in_h1 => title.push_str(&t),
            _ => {}
        }
    }
    None
}

/// Run `f` as ONE catalog commit: a SAVEPOINT, released on `Ok` and rolled back on `Err`.
///
/// Without it every statement of a multi-row write is its own autocommit transaction, and
/// under WAL with `synchronous=FULL` each one fsyncs. Measured 2026-10-30 on a file-backed
/// catalog: `replace_chunks` over a 400-chunk body took 4,691 ms bare and 12 ms in one
/// commit; a rewrite that shifted every chunk took 8,592 ms against 14 ms.
///
/// A SAVEPOINT rather than `unchecked_transaction()` so a composite caller that already
/// holds a transaction can still call this: `BEGIN` inside a transaction is an error, a
/// nested SAVEPOINT is not. The rollback also takes `replace_chunks`' sentinel ordinals
/// (step 2 of its write) back with it when a later step fails.
pub(crate) fn in_one_commit<T>(
    conn: &rusqlite::Connection,
    f: impl FnOnce() -> Result<T>,
) -> Result<T> {
    conn.execute_batch("SAVEPOINT one_commit")?;
    match f() {
        Ok(v) => {
            conn.execute_batch("RELEASE one_commit")?;
            Ok(v)
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK TO one_commit; RELEASE one_commit");
            Err(e)
        }
    }
}

/// Build the embed-queue entries for `doc`: ONE PER CHUNK, keyed by chunk id.
///
/// **`doc` is the WHOLE file, frontmatter and all** — not a pre-stripped body.
/// The split happens here rather than at the call sites because the body and
/// its line offset have to come from ONE parse: a caller that passed a body
/// from one parse and an offset from another (or forgot the offset) would
/// store ranges silently short by the frontmatter's height, which is the
/// defect this signature exists to prevent recurring. See
/// `docs/issues/archive/2026-09-02-chunk-line-ranges-are-body-relative-but-published-as-file-lines.md`.
///
/// A document whose frontmatter does not parse is chunked whole, at offset 0.
/// That aligns the two former callers, which disagreed: `index_repo_sync` fell
/// back to an EMPTY body (so a malformed-frontmatter file was chunked into
/// nothing and silently never became searchable), while
/// [`backfill_chunk_vectors`] fell back to the full content. Whole-content is
/// the better of the two — a file with a bad `---` block is still a file
/// someone wants to find.
///
/// Writes the artifact's `artifact_chunk` rows as a side effect, because the
/// chunk ids the queue is keyed on are assigned there — the queue and the rows
/// cannot be built independently without the two disagreeing.
///
/// Empty/whitespace-only chunks are filtered PER CHUNK, not per artifact: the
/// embedder's guard bails the WHOLE batch on a single empty input (see
/// `docs/issues/archive/2026-05-17-reindex-embedding-dim-mismatch.md`), and
/// with N chunks per artifact one blank section would otherwise abort an entire
/// bulk reindex.
///
/// Shared by both enqueue sites in [`index_repo_sync`] — the changed-content
/// path and the forced-re-embed path through the unchanged-row early return —
/// and by [`backfill_chunk_vectors`] when no stored chunks exist. Input composition
/// is shared with persisted-chunk repair through [`embed_queue_from_chunks`].
///
/// `grain` decides how many vectors this artifact costs — see [`ChunkGrain`],
/// whose default is `Chunk`. It is an explicit parameter
/// at every call site, with no defaulting overload, for the same reason
/// [`crate::librarian::derived::chunk::build_chunks`]'s `line_offset` is: a
/// caller that forgets it silently writes the wrong thing, and the version of
/// this argument that defaults is the version nobody notices is wrong.
pub(crate) fn embed_queue_items(
    cat: &Catalog,
    id: &str,
    title: Option<String>,
    doc: &str,
    grain: ChunkGrain,
) -> Result<Vec<EmbedQueueItem>> {
    // 2048 chars = 512 tokens. Do NOT swap this for chunk_size_for_model:
    // that returns a CEILING (2048 tokens for CodeRankEmbed), and this project
    // deliberately chunks below it for ranking sharpness. See
    // docs/issues/archive/2026-08-11-chunk-size-for-model-dead-on-production-path.md.
    const CHUNK_CHARS: usize = 512 * 4;

    // One parse, two derived values. `body_line_offset` re-derives the height
    // from the pair rather than being told it, and returns 0 for a pair that is
    // not a suffix match — so the worst this can do is fall back to the old
    // behaviour, never invent a plausible wrong line.
    let (_, body) = frontmatter::parse(doc).unwrap_or((None, doc));
    let line_offset = frontmatter::body_line_offset(doc, body);

    let built = match grain {
        ChunkGrain::Chunk => {
            crate::librarian::derived::chunk::build_chunks(id, body, CHUNK_CHARS, line_offset)
        }
        // One row spanning the whole body. NOT `build_chunks` with a huge
        // budget: headings start a section before the budget is consulted, so
        // that returns one chunk per heading however large the number is.
        ChunkGrain::Artifact => {
            crate::librarian::derived::chunk::build_single_chunk(id, body, line_offset)
        }
    };
    let stored = in_one_commit(&cat.conn, || {
        crate::librarian::catalog::chunk::replace_chunks(cat, id, &built)
    })?;
    // Built once per artifact, not per chunk: a ledger has hundreds of chunks and
    // one heading table.
    let titles = crate::librarian::entry_token::entry_titles_by_token(body);
    let mut items = embed_queue_from_chunks(id, title, stored, &titles);
    // A chunk whose stored marker equals its current input already has the vector this item
    // would produce. Marked here, where the queue and the stored rows are both in hand; the
    // flag only says so, and the reindex drain decides whether to honour it.
    let markers = crate::librarian::catalog::chunk::embedded_input_hashes(cat, id)?;
    for item in &mut items {
        item.up_to_date = markers.get(&item.chunk_id) == Some(&item.input_hash);
    }
    Ok(items)
}
/// Compose embedding inputs from stored rows and their entry-title context.
/// Ordinary indexing supplies the current body; repair supplies persisted chunks.
fn embed_queue_from_chunks(
    id: &str,
    title: Option<String>,
    stored: Vec<crate::librarian::derived::chunk::ChunkRow>,
    titles: &std::collections::HashMap<String, String>,
) -> Vec<EmbedQueueItem> {
    stored
        .into_iter()
        .filter(|r| !r.content.trim().is_empty())
        .map(|r| {
            // Give a MID-entry chunk its entry's identity. `## W-81 — Choose a
            // gate's surface` may be thousands of characters upstream, so a
            // chunk from the middle of a five-chunk entry would otherwise embed
            // with no idea what it belongs to. Skipped when the chunk already
            // opens with its own heading, which is the common case.
            //
            // THE TITLE, NOT JUST THE TOKEN. This prepended a bare `W-81` from
            // 2026-09-03 until 2026-09-04, which satisfied the paragraph above
            // and could not do the job it describes: `W-81` is an opaque
            // identifier with no semantic content, so a query like "choosing
            // where a gate lives by how fast it reports" has nothing to match
            // against it. The mechanism was built, wired, and carrying a payload
            // that could not work — only the chunk physically containing the
            // heading was findable by a query about the entry. Costs one line and
            // a re-embed.
            let text = crate::librarian::embed_text::compose(
                r.entry_token.as_deref(),
                r.entry_token
                    .as_deref()
                    .and_then(|tok| titles.get(tok))
                    .map(String::as_str),
                &r.content,
            );
            let input_hash =
                crate::librarian::derived::chunk::embed_input_hash(title.as_deref(), &text);
            EmbedQueueItem {
                chunk_id: r.chunk_id,
                // `id` is the artifact this whole call is about. It was being
                // dropped here; carrying it is what lets a backend with no join
                // (Qdrant) key the point by chunk and still say what it belongs to.
                artifact_id: id.to_string(),
                title: title.clone(),
                text,
                // Filled in by the caller that knows the walk's hash; see the
                // field's doc comment for why it is not derived here.
                file_sha256: None,
                input_hash,
                // Only `embed_queue_items` reads the stored markers. This function also
                // serves the backfill repair arm, whose queue must never skip.
                up_to_date: false,
            }
        })
        .collect()
}

/// Stamp every queued chunk with the artifact hash the walk computed.
///
/// Exists so the two production call sites in [`index_repo_sync`] cannot
/// disagree about it, and so [`embed_queue_items`] keeps its signature — it has
/// sixteen callers, most of them tests that have no walk and therefore no hash
/// to supply. The hash travels with the item rather than being re-read at drain
/// time; `EmbedQueueItem::file_sha256` says why.
fn with_walk_hash(mut items: Vec<EmbedQueueItem>, sha: &str) -> Vec<EmbedQueueItem> {
    for item in &mut items {
        item.file_sha256 = Some(sha.to_string());
    }
    items
}

/// Synchronous part of indexing: walk files, upsert artifact rows, collect embedding queue.
/// Returns `(report, embed_queue)` where `embed_queue` is a list of [`EmbedQueueItem`].
///
/// `force_rewalk` bypasses the unchanged-row early-return (metadata is
/// re-derived/re-written even when nothing changed) but does NOT by itself
/// force re-embedding — re-classification alone doesn't need a new vector.
/// `force_embed` is the separate, explicit lever for "queue this file for
/// embedding even though its content hash is unchanged": the backfill case
/// when embeddings are enabled/reconfigured (new model, new backend) for a
/// project that was already indexed without them. Without it, already-indexed
/// unchanged content never gets embedded, silently, forever.
pub fn index_repo_sync(
    cat: &Catalog,
    rules: &[CompiledRule],
    abs_root: &Path,
    ignore: &globset::GlobSet,
    want_embeddings: bool,
    force_rewalk: bool,
    force_embed: bool,
) -> Result<(IndexReport, Vec<EmbedQueueItem>)> {
    let mut report = IndexReport::default();

    // A linked git worktree is a duplicate, stale-on-merge checkout of its main
    // tree — never index it into the (machine-global) catalog. The root-anchored
    // `/.worktrees/` gitignore that excludes it from the MAIN tree does not match
    // when the worktree is itself the walk root, so without this guard every
    // worktree file is indexed as a separate artifact (32b58e13).
    if crate::librarian::current_project::is_linked_worktree(abs_root) {
        // Where the files ARE indexed, when the `.git` pointer says: the one concrete next
        // step a caller can take. A pointer that does not resolve still reports the skip.
        let reason = match crate::librarian::current_project::worktree_main_root(abs_root) {
            Some(main) => format!(
                "linked git worktree: its files are indexed through the main checkout ({}), \
                 never as separate artifacts",
                main.display()
            ),
            None => "linked git worktree: its files are indexed through the main checkout, \
                     never as separate artifacts"
                .to_string(),
        };
        tracing::warn!("skipping index of {} — {reason}", abs_root.display());
        report.skipped = Some(reason);
        return Ok((report, Vec::new()));
    }

    let mut seen_ids: Vec<String> = Vec::new();
    let mut embed_queue: Vec<EmbedQueueItem> = Vec::new();

    // Resolved ONCE per walk, not per file: it is a `.codescout/project.toml`
    // read, and every artifact under this root shares the answer. Same
    // raw-TOML-read pattern as `read_force_include` below, for the same reason.
    let grain = ChunkGrain::resolve(abs_root.to_str());

    // Candidate .md files: the normal ignore-respecting walk, PLUS a
    // supplemental scan for any `[ignored_paths] force_include` patterns
    // declared in <abs_root>/.codescout/project.toml — directories that are
    // gitignore/git-exclude'd from the repo's publish branch but should still
    // be walked into the librarian catalog (e.g. a locally-tracked-only
    // `docs/trackers/`). Deduplicated by path; force_include entries win no
    // priority over the main walk, they just fill in what it skipped.
    let mut seen_paths: std::collections::HashSet<std::path::PathBuf> =
        std::collections::HashSet::new();
    let mut candidate_paths: Vec<std::path::PathBuf> = Vec::new();

    let walker = WalkBuilder::new(abs_root).standard_filters(true).build();
    for entry in walker.flatten() {
        let path = entry.path().to_path_buf();
        if seen_paths.insert(path.clone()) {
            candidate_paths.push(path);
        }
    }

    for path in force_include_candidates(abs_root)? {
        if seen_paths.insert(path.clone()) {
            candidate_paths.push(path);
        }
    }

    // Canonicalized ONCE per walk for the symlink check inside the loop; see there for
    // why BOTH sides of that comparison have to be canonical. `None` when the root
    // cannot be resolved, which the check reads as "do not skip".
    let canonical_root = std::fs::canonicalize(abs_root).ok();

    // The root "outside" is judged against: the GIT root of the walk root, resolved, and the walk
    // root itself when there is none. NOT the walk root alone: under `scope=project` the walk root
    // is the project directory, while `doc(move)`, `doc(delete)` and the write door judge against
    // the managed root with the git root first, so in a monorepo a row legitimately moved to
    // `pkg/docs/x.md` (a link to `../shared/docs`, inside the repository) "escaped" the project
    // and was reclaimed, with its augmentation, by the next reindex of that project.
    let escape_root: Option<std::path::PathBuf> =
        crate::librarian::current_project::lookup_git_root(abs_root)
            .or_else(|| Some(abs_root.to_path_buf()))
            .and_then(|r| std::fs::canonicalize(r).ok());
    // The walk reads every file through the read door, judged against `escape_root` (the
    // invariant is stated in `read_door`): a file whose path, as opened, resolves outside the
    // repository is never read, hashed, chunked or queued for the embedder. The same door judges
    // the unseen rows in reclamation below, so the walk and reclamation cannot disagree.
    let door = crate::librarian::read_door::ReadDoor::new(escape_root.iter().cloned().collect());
    // Ids of files this walk skipped because the read door refuses them.
    // Kept apart from `skipped_duplicate_ids`: a duplicate name carries no history of its own,
    // while an ESCAPING row may carry an augmentation or events that exist nowhere else, which
    // reclamation reports and spares instead of deleting.
    let mut skipped_escaping_ids: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    // Ids of paths this walk DELIBERATELY skipped as duplicates, so the reclamation pass
    // below can tell them from paths it merely did not reach.
    //
    // WHY THIS EXISTS RATHER THAN A SECOND PREDICATE. Reclamation selects rows this walk
    // did not see and then re-asks liveness with `Path::exists()`. That was exactly
    // co-extensive with `unseen` until the symlink skip below created a SECOND reason to
    // go unseen, and `exists()` follows links, so a skipped duplicate answers `true` on
    // the strength of its target and is never reclaimed
    // (docs/issues/archive/2026-09-17-the-reclamation-predicate-follows-the-symlink-it-was-asked-about.md).
    //
    // Two repairs were considered and both are worse. Re-deriving the symlink predicate at
    // the reclamation site puts one law at two call sites, which is the defect that
    // produced that record. And DELETING the `exists()` check to trust this set alone is
    // not the free removal of a redundant guard it looks like: `walker.flatten()` above
    // silently discards `Err` entries, so a transient IO error shrinks `seen_ids`, widens
    // the candidate set, and with no liveness check would turn a partial walk into mass
    // reclamation. The decision is recorded HERE, where it is made, and consulted there.
    let mut skipped_duplicate_ids: std::collections::HashSet<String> =
        std::collections::HashSet::new();

    for path in &candidate_paths {
        let path = path.as_path();
        if !path.is_file() || path.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        // A symlink resolving back INSIDE this root is a second NAME for a document the
        // walk already reaches by its real path. `is_file()` above FOLLOWS links, so it
        // answers `true` here, and `artifact_id_from_abs` then keys on the LINK's path —
        // minting a second artifact id, a second chunk set and a second catalog row for
        // one set of bytes, with no error anywhere. Measured 2026-09-16: `AGENTS.md ->
        // CLAUDE.md` gave 2 artifact rows and 84 chunk rows for one 68,939-byte file, and
        // `doctor` reported every per-artifact finding for it twice
        // (docs/issues/archive/2026-09-16-a-symlinked-instruction-file-is-cataloged-as-a-second-artifact.md).
        //
        // A link pointing OUTSIDE the repository is NOT catalogued: the read door below refuses
        // it, and the walk reports its path (`escaping_skipped_paths`), so the omission is a
        // reported one rather than a silent one. Until 2026-10-18 such a FILE link was kept on
        // purpose ("skipping it would trade a silent duplicate for a silent omission"), and its
        // target, whatever it was (`notes.md -> ~/.ssh/id_rsa`), was read, chunked into the
        // catalog and sent to the embedder
        // (docs/issues/archive/2026-10-17-the-librarian-applies-no-read-deny-list-to-a-catalogued-outward-link.md).
        // The main walk never descends a symlinked directory (see
        // `a_symlinked_directory_is_not_descended_into_by_the_walk`); `force_include_candidates`
        // runs `WalkBuilder::new(<anchor>)`, which follows a symlinked ROOT, so a file below an
        // anchor that is a link reaches here and the door judges its whole resolved path.
        //
        // BOTH SIDES ARE CANONICALIZED, and that is load-bearing rather than defensive.
        // `abs_root` is whatever the caller held, while `canonicalize` always returns a
        // fully-resolved path — and on macOS `tempfile::tempdir()` hands back `/var/...`,
        // itself a symlink to `/private/var/...`. Comparing a canonical target against a
        // raw root makes `starts_with` false for EVERY link, so the skip silently never
        // fires, on the one platform CI runs and most sessions do not. That is
        // `docs/issues/archive/2026-09-06-the-unpushed-ledger-guard-goes-silent-on-a-symlinked-path.md`
        // exactly, one layer up: same asymmetry, same silent-allow direction.
        //
        // An unresolvable link (broken, or a permission error) falls through and is
        // indexed. Deliberate: we have not established that it duplicates anything, and
        // the cost of being wrong that way is a duplicate row rather than a lost document.
        if path.is_symlink() {
            if let (Ok(target), Some(root)) = (std::fs::canonicalize(path), &canonical_root) {
                if target.starts_with(root) {
                    // Recorded, not just skipped: a row may already exist for this path
                    // from before this guard, and reclamation cannot re-derive that it is
                    // a duplicate. See `skipped_duplicate_ids`.
                    skipped_duplicate_ids.insert(crate::librarian::ids::artifact_id_from_abs(path));
                    continue;
                }
            }
        }
        let rel = crate::librarian::util::normalize_rel_path(
            &path.strip_prefix(abs_root)?.to_string_lossy(),
        );
        // Judged before the ignore set, so a refused path is recorded as escaping whether or not
        // the librarian's ignore rules would also have skipped it (its row, if one exists, is
        // then reclaimed or kept for that reason, not left as an unseen survivor).
        if door.refusal(path).is_some() {
            skipped_escaping_ids.insert(crate::librarian::ids::artifact_id_from_abs(path));
            report
                .escaping_skipped_paths
                .push(path.to_string_lossy().into_owned());
            continue;
        }
        if ignore.is_match(&rel) {
            continue;
        }
        let id = crate::librarian::ids::artifact_id_from_abs(path);
        // The authoritative read: opened once and judged on the opened file (`read_door`). A
        // refusal here means the path changed after the check above; it is skipped the same way.
        let bytes = match door.bytes(path) {
            Ok(b) => b,
            Err(crate::librarian::read_door::ReadError::Refused(_)) => {
                skipped_escaping_ids.insert(id);
                report
                    .escaping_skipped_paths
                    .push(path.to_string_lossy().into_owned());
                continue;
            }
            Err(crate::librarian::read_door::ReadError::Io(e)) => return Err(e.into()),
        };
        let content = String::from_utf8_lossy(&bytes);
        let sha = {
            let mut h = Sha256::new();
            h.update(&bytes);
            format!("{:x}", h.finalize())
        };
        let mtime = path
            .metadata()?
            .modified()?
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;

        let existing = artifact::get(cat, &id)?;

        // Always compute classification — rule changes must invalidate prior
        // `kind`/`status` regardless of content staleness.
        let (fm, body) = frontmatter::parse(&content).unwrap_or((None, ""));
        let rule_match = classify(rules, &rel);

        let kind = fm
            .as_ref()
            .and_then(|f| f.kind.clone())
            .or_else(|| rule_match.as_ref().map(|r| r.kind.clone()))
            .unwrap_or_else(|| "unknown".into());
        let status = fm
            .as_ref()
            .and_then(|f| f.status.clone())
            .or_else(|| rule_match.as_ref().and_then(|r| r.status.clone()))
            .unwrap_or_else(|| {
                if kind == "unknown" {
                    "unknown".into()
                } else {
                    "draft".into()
                }
            });
        let time_scope = fm
            .as_ref()
            .and_then(|f| f.time_scope.clone())
            .or_else(|| rule_match.as_ref().and_then(|r| r.time_scope.clone()));
        let confidence = if fm.as_ref().and_then(|f| f.kind.as_ref()).is_some() {
            1.0
        } else {
            0.5
        };
        let title = fm
            .as_ref()
            .and_then(|f| f.title.clone())
            .or_else(|| first_h1(body));
        let owners = fm.as_ref().map(|f| f.owners.clone()).unwrap_or_default();
        // Tags are the union of frontmatter tags and any tags the matching
        // classifier rule contributes. Rule tags never overwrite — they add,
        // so a hand-authored `tags:` list is preserved and augmented.
        let mut tags = fm.as_ref().map(|f| f.tags.clone()).unwrap_or_default();
        if let Some(rm) = rule_match.as_ref() {
            for t in &rm.tags {
                if !tags.contains(t) {
                    tags.push(t.clone());
                }
            }
        }
        let topic = fm.as_ref().and_then(|f| f.topic.clone());

        // Decide whether anything needs writing.
        let content_unchanged = existing
            .as_ref()
            .map(|ex| ex.file_sha256 == sha)
            .unwrap_or(false);
        let meta_unchanged = existing
            .as_ref()
            .map(|ex| {
                ex.kind == kind
                    && ex.status == status
                    && ex.time_scope == time_scope
                    && ex.title == title
                    && ex.owners == owners
                    && ex.tags == tags
                    && ex.topic == topic
                    && (ex.confidence - confidence).abs() < f32::EPSILON as f64
            })
            .unwrap_or(false);

        // Does this content still need a vector? Read the stamp written by the
        // code that actually EMBEDS — never `file_sha256`, which
        // `upsert_and_mint_slug` below writes unconditionally and so can
        // manufacture the "unchanged" condition on content that was never
        // embedded. That substitution is the defect in
        // docs/issues/archive/2026-09-02-indexer-stamps-content-seen-before-it-embeds.md.
        //
        // Subsumes the old `!content_unchanged` test rather than sitting beside
        // it: changed content has a stale stamp, so it still queues.
        //
        // Queried only when an embedder is configured. On the no-embedder path
        // the answer cannot change what happens, and this is one indexed
        // lookup per file.
        let needs_embed = if want_embeddings {
            artifact::embedded_sha256(cat, &id)?.as_deref() != Some(sha.as_str())
        } else {
            false
        };

        if !force_rewalk && content_unchanged && meta_unchanged {
            // A forced re-embed must still queue the file even though the row
            // itself needs no rewrite. `force_embed` is documented as being
            // independent of `force_rewalk`, but this early return used to skip
            // the embed branch below outright — which made
            // `librarian(reindex, reembed=true)` a silent no-op on any
            // already-indexed project: it reported `unchanged: N` with
            // `backfill_error_count: 0` while sending the embedder nothing.
            // See docs/issues/archive/2026-07-25-reindex-reembed-noop-without-force.md.
            //
            // The row stays `unchanged` on purpose: nothing about it changed,
            // only its vector needs recomputing. Falling through to the upsert
            // path instead would rewrite every row and misreport them as
            // `updated`.
            // `needs_embed`, not just `force_embed`: this is the branch an
            // ORDINARY reindex takes for an already-indexed file, and gating it
            // on the force lever alone is what made the trap absorbing —
            // `index_repo` hardcodes both levers false, so no automatic caller
            // could ever supply the escape.
            if want_embeddings && (needs_embed || force_embed) {
                embed_queue.extend(with_walk_hash(
                    embed_queue_items(cat, &id, title, &content, grain)?,
                    &sha,
                ));
            }
            seen_ids.push(id);
            report.unchanged += 1;
            continue;
        }

        let now = chrono::Utc::now().timestamp_millis();
        let row = ArtifactRow {
            id: id.clone(),
            abs_path: path.to_path_buf(),
            kind: kind.clone(),
            status,
            title: title.clone(),
            owners,
            tags,
            topic,
            time_scope,
            source: Some("repo".into()),
            created_at: existing.as_ref().map(|ex| ex.created_at).unwrap_or(now),
            updated_at: now,
            file_mtime: mtime,
            file_sha256: sha,
            confidence,
        };
        artifact::upsert_and_mint_slug(cat, &row)?;

        // (Re-)embed when content actually changed, OR when the caller
        // explicitly opted into a re-embed backfill via `force_embed` (e.g.
        // embeddings were just enabled/reconfigured for an already-indexed
        // project). Re-classification alone, without either signal, does not
        // require recomputing the embedding.
        if want_embeddings && (needs_embed || force_embed) {
            // `row.file_sha256`, not `sha` — the row literal above moved it, and
            // this is the same value by construction.
            embed_queue.extend(with_walk_hash(
                embed_queue_items(cat, &id, title, &content, grain)?,
                &row.file_sha256,
            ));
        }

        seen_ids.push(id.clone());
        if existing.is_some() {
            report.updated += 1;
        } else {
            report.added += 1;
        }
        if kind == "unknown" {
            report.unknown_ids.push(id);
        }
    }

    // Delete rows under abs_root that were not seen in this walk AND whose
    // underlying file is genuinely gone from disk.
    //
    // "Not seen in this walk" alone is NOT equivalent to "file no longer
    // exists": the walker (`ignore::WalkBuilder::standard_filters(true)`)
    // also skips paths matched by `.gitignore`, `.git/info/exclude`, or a
    // global excludesfile — none of which mean the file was deleted. Before
    // this existence check, any reindex over a repo with such an ignore rule
    // (e.g. a `.git/info/exclude` entry for a locally-tracked-but-never-
    // published `docs/trackers/` directory) silently deleted the catalog rows
    // for every file under it on every single reindex, even though the files
    // were sitting right there on disk the whole time (found live, 2026-07-07,
    // debugging Mercury BOM's "reindex succeeds but find/get come back empty"
    // — the docs/trackers/*.md rows were being deleted by this exact path).
    // The prefix is BOUND as a parameter, so it must not be SQL-quoted (`'` -> `''` made every
    // path containing an apostrophe match nothing), and the comparison is EXACT, not `LIKE`:
    // `LIKE` reads `_` and `%` in the path as wildcards (the rows of `b/myXapp` were "under"
    // `b/my_app`) and ignores ASCII case (so did `b/MY_APP`'s), and an `ESCAPE` clause cures only
    // the first. `path_at_or_under_sql` compares bytes, so a sibling is never this walk's row and
    // no Rust-side re-filter is needed (the one that was here masked the SQL being wrong).
    let (root_str, root_prefix) =
        crate::librarian::util::root_and_prefix(crate::util::fs::RepoPath::from(abs_root).as_str());
    let under_root = crate::librarian::util::path_at_or_under_sql("abs_path", "?1", "?2");
    let candidates: Vec<(String, String)> = if seen_ids.is_empty() {
        cat.conn
            .prepare(&format!(
                "SELECT id, abs_path FROM artifact WHERE {under_root}"
            ))?
            .query_map(rusqlite::params![root_str, root_prefix], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?
    } else {
        let placeholders = seen_ids
            .iter()
            .enumerate()
            .map(|(i, _)| format!("?{}", i + 3))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT id, abs_path FROM artifact WHERE {under_root} AND id NOT IN ({placeholders})"
        );
        let mut params: Vec<Box<dyn rusqlite::ToSql>> =
            vec![Box::new(root_str.clone()), Box::new(root_prefix.clone())];
        for id in &seen_ids {
            params.push(Box::new(id.clone()));
        }
        cat.conn
            .prepare(&sql)?
            .query_map(
                rusqlite::params_from_iter(params.iter().map(|p| p.as_ref())),
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )?
            .collect::<rusqlite::Result<_>>()?
    };

    let mut removed = 0usize;
    // A row the read door refuses: a file link out of the repository, a row below a directory
    // that was swapped for a link after indexing (the main walk does not descend a link directory,
    // so such rows go unseen and `exists()` follows the link and answers `true`), or a row a
    // pre-fix walk catalogued through either. Judged by the SAME door the walk read through.
    let escapes_root = |p: &str| door.refusal(std::path::Path::new(p)).is_some();
    // Does this row carry state that exists nowhere else (an augmentation, or events)?
    let has_history = |id: &str| -> bool {
        cat.conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM artifact_augmentation WHERE artifact_id = ?1) \
                     OR EXISTS(SELECT 1 FROM events WHERE artifact_id = ?1)",
                rusqlite::params![id],
                |r| r.get::<_, bool>(0),
            )
            .unwrap_or(true)
    };
    for (cand_id, cand_abs_path) in &candidates {
        let gone = !std::path::Path::new(cand_abs_path).exists();
        let escaping =
            !gone && (skipped_escaping_ids.contains(cand_id) || escapes_root(cand_abs_path));
        // An escaping row is reclaimed for a POLICY reason, with augmentation params and events
        // that may exist nowhere else. One that carries any is KEPT and reported (every run, until
        // the link is removed or re-pointed, after which the file is gone and it is kept as a
        // vanished row, below); one that carries none is reclaimed and reported. A kept row is
        // CLEARED of everything its file supplied (`clear_kept_row`), so it shows its id,
        // path, augmentation and events and nothing read from the file behind the link.
        if escaping && has_history(cand_id) {
            in_savepoint(&cat.conn, || {
                let plan = plan_risky_audit(cat, cand_id)?;
                clear_kept_row(cat, cand_id)?;
                elide_risky_audit(cat, &plan)
            })?;
            report.escaping_kept_ids.push(cand_id.clone());
            report.escaping_kept_paths.push(cand_abs_path.clone());
            continue;
        }
        // A row whose file is gone and which carries history is KEPT too. The artifact id is
        // `sha256(abs_path)`, so a move this catalog did not make (a pulled rename or archive) is a
        // new row, and the old row, without a file, would take its events and augmentation with it
        // through the `ON DELETE CASCADE` foreign keys. A risky stored path (a dangling link, a
        // lossy name) is not kept here: that row is removed below with its trail elided.
        if gone
            && !door.stored_path_is_risky(std::path::Path::new(cand_abs_path))
            && has_history(cand_id)
        {
            in_savepoint(&cat.conn, || {
                clear_kept_row(cat, cand_id)?;
                // The file is gone, so the row is missing now. The daily reconcile would stamp it
                // too, but until it ran the row still held its key: a file that moved kept its
                // key, and the key was refused as held by two documents.
                cat.conn.execute(
                    "UPDATE artifact SET missing_since = ?1 WHERE id = ?2 AND missing_since IS NULL",
                    rusqlite::params![chrono::Utc::now().timestamp_millis(), cand_id],
                )?;
                Ok(())
            })?;
            report.vanished_kept_ids.push(cand_id.clone());
            report.vanished_kept_paths.push(cand_abs_path.clone());
            continue;
        }
        // Two disjoint reasons a row must go, and `exists()` can only see the first:
        // the file is gone, or this walk deliberately skipped the path as a duplicate
        // (where `exists()` answers `true` via the symlink's target). Neither subsumes
        // the other; `skipped_duplicate_ids` says why the second is not a re-derivation.
        if gone || skipped_duplicate_ids.contains(cand_id) || escaping {
            // The delete trigger copies the whole old row into the trail. For a row whose file the
            // door refuses that is the outside file's text, and the door's refusal is not the only
            // way to know it: a row below a link that now DANGLES (the leaf or a parent directory)
            // or whose stored path is a lossy record of a non-UTF-8 name that names nothing was
            // catalogued from a file nobody can judge now, and is elided the same way (review
            // rounds 2 and 3: R2-1a, R2-2, R3-1). One predicate, `stored_path_is_risky`, decides.
            let elide = escaping || door.stored_path_is_risky(std::path::Path::new(cand_abs_path));
            in_savepoint(&cat.conn, || {
                // Planned BEFORE the delete and the elision (which rewrites the slug mint rows
                // the bound is read from); the lineage and the bound are review round 4 (R4-1,
                // R4-2).
                let plan = if elide {
                    Some(plan_risky_audit(cat, cand_id)?)
                } else {
                    None
                };
                cat.conn.execute(
                    "DELETE FROM artifact WHERE id = ?1",
                    rusqlite::params![cand_id],
                )?;
                if let Some(plan) = &plan {
                    elide_risky_audit(cat, plan)?;
                }
                Ok(())
            })?;
            // Recorded for the async caller to drop the vectors with. On sqlite
            // the DELETE above already took them via the artifact_chunk cascade
            // and its trigger; Qdrant has no FK and keeps them, so this id is
            // the only thing that can reach them.
            report.removed_ids.push(cand_id.clone());
            if escaping {
                report.reclaimed_escaping += 1;
                report.reclaimed_escaping_ids.push(cand_id.clone());
                report.reclaimed_escaping_paths.push(cand_abs_path.clone());
            }
            removed += 1;
        }
    }
    report.removed = removed;

    // FIX (c) of docs/issues/archive/2026-09-02-indexer-stamps-content-seen-before-it-embeds.md.
    //
    // 729 of codescout's 1373 artifacts were measured with no searchable
    // representation of any kind — 53% of the corpus invisible to semantic
    // search, with no error, no warning, and NO COUNT ANYWHERE reporting it.
    // The stamp/gate ordering above (`:302` writes `file_sha256`, the branch
    // seven lines later reads it) is what puts an artifact there; this is what
    // makes the state observable, and it is the half that must ship whichever
    // reorder lands, because a repair without it leaves the next occurrence as
    // unreconstructable as this one was.
    //
    // `Option`, not a bare count, and the distinction is the whole point: `0`
    // would read identically for "measured, no hole" and "embeddings are off so
    // everything is vectorless and the number is noise". Same reasoning as
    // `embedded` in reindex.rs, which exists because `unchanged: N` could not
    // distinguish work-not-needed from work-skipped-by-mistake.
    // `artifact_chunk`, NOT the vector table, and that choice is load-bearing.
    // `embed_queue_items` writes an artifact's chunk rows as a side effect of
    // QUEUEING it, so "has no chunk rows" means "was never queued" — which is the
    // absorbing state's exact signature, and is true whichever backend the vector
    // later lands in. Counting `artifact_vec_v2` instead would report EVERY
    // artifact as vectorless whenever an external store is configured, because
    // `index_repo` writes to `store.upsert` and leaves that table empty: a false
    // alarm at 100%, which is worse than the silence it replaces.
    //
    // Deliberately NOT detected here: chunks present but the vector write failed.
    // That is a different state — recoverable, non-absorbing — and `reindex`
    // already reports it through `embed_errors` / `embed_note`.
    if want_embeddings {
        let vectorless: i64 = cat.conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM artifact a \
                 WHERE {} \
                   AND NOT EXISTS ( \
                     SELECT 1 FROM artifact_chunk c WHERE c.artifact_id = a.id \
                   )",
                crate::librarian::util::path_at_or_under_sql("a.abs_path", "?1", "?2")
            ),
            rusqlite::params![root_str, root_prefix],
            |r| r.get(0),
        )?;
        report.vectorless = Some(vectorless.max(0) as usize);
    }

    Ok((report, embed_queue))
}

/// Read `[ignored_paths] force_include` from `<abs_root>/.codescout/project.toml`,
/// if present. Absent file / unparseable TOML / missing key all resolve to
/// "no force-includes" — this is a best-effort opt-in, never a hard error.
///
/// Mirrors `ArtifactBackend::resolve`'s raw-TOML-read pattern (no project.toml
/// struct threading needed here — librarian's `ToolContext` doesn't carry the
/// main server's parsed `IgnoredPathsSection`, and reading it fresh keeps this
/// self-contained and independent of the config-loading path).
fn read_force_include(abs_root: &Path) -> Vec<String> {
    let cfg_path = abs_root.join(".codescout").join("project.toml");
    // Through the read door, judged against the walk root: a `project.toml` that is a link out of
    // the repository is refused and reads as absent, like an unparseable one.
    let Ok(text) = crate::librarian::read_door::for_project(abs_root).text(&cfg_path) else {
        return Vec::new();
    };
    let Ok(parsed) = toml::from_str::<toml::Value>(&text) else {
        return Vec::new();
    };
    parsed
        .get("ignored_paths")
        .and_then(|t| t.get("force_include"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// Resolve the [`ChunkGrain`] for one artifact FILE, memoized by its containing
/// directory.
///
/// [`index_repo_sync`] does not need this — it resolves once from its walk root,
/// because every file it touches is under one project. [`backfill_chunk_vectors`]
/// does: the catalog is machine-global, so a single page of rows can span several
/// projects, and one grain applied across them would silently write one project's
/// setting into another project's vectors. That failure has no symptom at write
/// time and reads, later, as a project whose opt-in did not take.
///
/// The root is the nearest ancestor holding `.codescout/project.toml` — the same
/// file [`ChunkGrain::resolve`] reads, so "which directory decides" and "which
/// file decides" cannot drift apart. A file with no such ancestor gets the
/// default, exactly like an unconfigured project.
///
/// Memoized on the file's PARENT rather than on the resolved root, so a directory
/// of 200 bug files costs one upward walk instead of 200.
fn chunk_grain_for_file(
    abs_path: &Path,
    cache: &mut std::collections::HashMap<std::path::PathBuf, ChunkGrain>,
) -> ChunkGrain {
    let Some(dir) = abs_path.parent() else {
        return ChunkGrain::default();
    };
    if let Some(hit) = cache.get(dir) {
        return *hit;
    }
    let mut cur = Some(dir);
    let grain = loop {
        match cur {
            Some(d) if d.join(".codescout").join("project.toml").is_file() => {
                break ChunkGrain::resolve(d.to_str());
            }
            Some(d) => cur = d.parent(),
            None => break ChunkGrain::default(),
        }
    };
    cache.insert(dir.to_path_buf(), grain);
    grain
}

/// Clear a KEPT row, an escaping one or a vanished one, of everything its file supplied (decision
/// D4 of
/// `docs/issues/archive/2026-10-17-the-librarian-applies-no-read-deny-list-to-a-catalogued-outward-link.md`).
/// A vanished row is cleared by the same rule because it may be a former escaping row whose link
/// was removed: the file behind the link is outside the repository whatever the row's path is now.
///
/// Dropped: the chunk rows, which hold the TEXT (the delete cascades to `artifact_vec_v2` through
/// its trigger; the reindex tool drops an external store's vectors for every kept id), the title,
/// every frontmatter-derived field (owners, tags, topic, time scope), the content hash, the mtime
/// and the embedded stamp; kind and status become `unknown` and confidence that of a file with no
/// frontmatter. Kept: the id and path (what the row IS), the augmentation and the events (the
/// history it is kept for, which nothing read from the file produced), and the slug, which is
/// immutable once minted and is the key entry citations hang on. Idempotent: a row already
/// cleared is not rewritten, so `updated_at` does not move on every reindex.
fn clear_kept_row(cat: &Catalog, id: &str) -> Result<()> {
    cat.conn.execute(
        "DELETE FROM artifact_chunk WHERE artifact_id = ?1",
        rusqlite::params![id],
    )?;
    cat.conn.execute(
        "UPDATE artifact SET embedded_sha256 = NULL WHERE id = ?1",
        rusqlite::params![id],
    )?;
    let Some(mut row) = artifact::get(cat, id)? else {
        return Ok(());
    };
    let already = row.title.is_none()
        && row.kind == "unknown"
        && row.status == "unknown"
        && row.owners.is_empty()
        && row.tags.is_empty()
        && row.topic.is_none()
        && row.time_scope.is_none()
        && row.file_sha256.is_empty()
        && row.file_mtime == 0;
    if !already {
        row.title = None;
        row.kind = "unknown".into();
        row.status = "unknown".into();
        row.owners.clear();
        row.tags.clear();
        row.topic = None;
        row.time_scope = None;
        row.file_sha256 = String::new();
        row.file_mtime = 0;
        row.confidence = 0.5;
        row.updated_at = chrono::Utc::now().timestamp_millis();
        artifact::upsert(cat, &row)?;
    }
    Ok(())
}
/// **Invariant (review round 1, F1): removing what the read door refuses never copies it.** When
/// a row is reclaimed or cleared because its file resolves outside its repository, every audit
/// payload of that row loses the values of the columns its file supplied
/// (`audit::ARTIFACT_FILE_DERIVED`), in the same savepoint as the removal, so neither another
/// connection nor the audit shard export (which runs later in the same reindex) ever reads them.
/// Historic rows of that id are elided too: they hold the same file-supplied values (the slug a
/// pre-fix walk minted from the target's title, a title diff from a re-read), and the trail cannot
/// tell an earlier legitimate value from a target-derived one. What this cannot reach: shard lines
/// exported before the removal (committed, possibly pushed), text an embedder already received,
/// and pages SQLite has freed but not yet reused (the database file and its WAL are not scrubbed).
fn elide_escaping_audit(cat: &Catalog, id: &str) -> Result<()> {
    crate::librarian::catalog::audit::elide_values(
        &cat.conn,
        "artifact",
        id,
        crate::librarian::catalog::audit::ARTIFACT_FILE_DERIVED,
    )?;
    Ok(())
}

/// The `entry_cite` rows of a removed row cascade away with it, and their delete images carry the
/// row's slug (minted from the file's title) and the cited tokens (from its text). The PAYLOAD
/// copies are elided; the `row_id` (`slug:local→dst_ref`) is the trail's routing key and stays,
/// which is recorded as the open part of the issue's Deviation 8.
///
/// Only rows written AFTER `since` (`slug_acquired_at`): a slug is unique among live rows only, so
/// a freed slug is minted again for another artifact, and the earlier holder's citation history
/// under the same prefix is that artifact's, not this one's (review round 3, R3-7).
fn elide_cascaded_citations(cat: &Catalog, slug: &str, since: i64) -> Result<()> {
    crate::librarian::catalog::audit::elide_values_by_row_prefix_since(
        &cat.conn,
        "entry_cite",
        &format!("{slug}:"),
        since,
        &["src_slug", "src_local", "dst_ref"],
    )?;
    Ok(())
}

/// The audit `seq` from which the lineage `ids` held `slug`: for each id, its EARLIEST mint of the
/// slug (an UPDATE whose new `slug` is `slug`, the graft handover included), or failing that its
/// earliest INSERT (a kept row's own mint row is already elided); the earliest over the lineage.
/// Earliest, not latest: a row that vanished and came back with the same id and slug (a branch
/// switch) has an earlier incarnation whose citations are its own (review round 4, R4-1). `0`
/// when the trail holds neither (a catalog older than the trail), which bounds nothing: every row
/// under the prefix is elided.
fn slug_acquired_at(cat: &Catalog, ids: &[String], slug: &str) -> Result<i64> {
    let mut earliest: Option<i64> = None;
    for id in ids {
        let seq: Option<i64> = cat.conn.query_row(
            "SELECT COALESCE( \
               (SELECT MIN(seq) FROM catalog_audit WHERE tbl = 'artifact' AND row_id = ?1 \
                AND op = 'update' AND json_valid(payload) \
                AND json_extract(payload, '$.slug[1]') = ?2), \
               (SELECT MIN(seq) FROM catalog_audit WHERE tbl = 'artifact' AND row_id = ?1 \
                AND op = 'insert'))",
            rusqlite::params![id, slug],
            |r| r.get(0),
        )?;
        earliest = match (earliest, seq) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }
    Ok(earliest.unwrap_or(0))
}

/// How many ids a lineage walk collects at most (each step is one pre-fix `doc(move)` of one
/// document). A longer lineage is not cut: `slug_lineage` returns an error naming this cap.
// cap-class: NOT_A_CAP — past it the walk errors and the reindex fails, so no partial result is ever presented as complete
const LINEAGE_DEPTH_CAP: usize = 64;

/// `id` and every row that handed `slug` over to a member, transitively: the earlier ids of a
/// document moved by a pre-fix `doc(move)` (or reseated, or grafted). `graft_rows` records no
/// lineage, so it is read from the trail (review round 4, R4-2): a handover is an UPDATE of the
/// old row whose `slug` is `[slug, null]`, followed by the UPDATE of the new row to `[null, slug]`
/// (one transaction, in that order). Nothing else sets a slug to null. A graft of a row with NO
/// slug leaves no such pair and is not found. Walked from `id` backwards, one handover at a time,
/// with a visited set (a chain can return to an earlier path, so an id). A lineage longer than
/// `LINEAGE_DEPTH_CAP` ids is an error, never a cut (review round 5, R5-6).
fn slug_lineage(cat: &Catalog, id: &str, slug: &str) -> Result<Vec<String>> {
    // Every handover of `slug`: (from, into).
    let handovers: Vec<(String, Option<String>)> = cat
        .conn
        .prepare(
            "SELECT h.row_id, ( \
               SELECT n.row_id FROM catalog_audit n WHERE n.tbl = 'artifact' \
                 AND n.op = 'update' AND n.seq > h.seq AND json_valid(n.payload) \
                 AND json_type(n.payload, '$.slug[0]') = 'null' \
                 AND json_extract(n.payload, '$.slug[1]') = ?1 \
               ORDER BY n.seq LIMIT 1) \
             FROM catalog_audit h WHERE h.tbl = 'artifact' AND h.op = 'update' \
               AND json_valid(h.payload) \
               AND json_extract(h.payload, '$.slug[0]') = ?1 \
               AND json_type(h.payload, '$.slug[1]') = 'null'",
        )?
        .query_map(rusqlite::params![slug], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut lineage = vec![id.to_string()];
    let mut visited: std::collections::HashSet<String> = lineage.iter().cloned().collect();
    let mut queue = vec![id.to_string()];
    while let Some(member) = queue.pop() {
        for (from, into) in &handovers {
            if into.as_deref() == Some(member.as_str()) && visited.insert(from.clone()) {
                // Fail closed (review round 5, R5-6): a lineage cut short would leave its oldest
                // ids' outside values in the trail with no signal. The error rolls the row's
                // savepoint back (the row stays, nothing half-elided) and stops the reindex, which
                // then exports nothing.
                anyhow::ensure!(
                    lineage.len() < LINEAGE_DEPTH_CAP,
                    "the slug lineage of artifact {id} (slug `{slug}`) is longer than \
                     LINEAGE_DEPTH_CAP ({LINEAGE_DEPTH_CAP} ids): its audit elision cannot be \
                     completed, so the row is left in place"
                );
                lineage.push(from.clone());
                queue.push(from.clone());
            }
        }
    }
    Ok(lineage)
}

/// What the audit elision of a risky row needs, read BEFORE the row's own audit values are
/// elided (the elision rewrites the slug mint rows the bound is read from).
struct RiskyAudit {
    lineage: Vec<String>,
    citations: Option<(String, i64)>,
}

/// Plan the elision for risky row `id`: its slug, its lineage, and the citation bound.
fn plan_risky_audit(cat: &Catalog, id: &str) -> Result<RiskyAudit> {
    // An error here is the database's, and is returned: swallowing it would skip the citation
    // elision silently (review round 3, R3-13).
    let slug: Option<String> = cat
        .conn
        .query_row(
            "SELECT slug FROM artifact WHERE id = ?1",
            rusqlite::params![id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    let Some(slug) = slug else {
        return Ok(RiskyAudit {
            lineage: vec![id.to_string()],
            citations: None,
        });
    };
    let lineage = slug_lineage(cat, id, &slug)?;
    let since = slug_acquired_at(cat, &lineage, &slug)?;
    Ok(RiskyAudit {
        lineage,
        citations: Some((slug, since)),
    })
}

/// Elide, per `plan`: the file-derived audit values of every id in the lineage, and the cascaded
/// citation payloads under the slug written since the lineage acquired it.
fn elide_risky_audit(cat: &Catalog, plan: &RiskyAudit) -> Result<()> {
    for id in &plan.lineage {
        elide_escaping_audit(cat, id)?;
    }
    if let Some((slug, since)) = &plan.citations {
        elide_cascaded_citations(cat, slug, *since)?;
    }
    Ok(())
}

/// Run `f` inside a SAVEPOINT on `conn`: released on `Ok`, rolled back on `Err`, so a removal and
/// its audit elision commit together or not at all (and nest inside an outer transaction).
fn in_savepoint(conn: &rusqlite::Connection, f: impl FnOnce() -> Result<()>) -> Result<()> {
    conn.execute_batch("SAVEPOINT read_door_removal")?;
    match f() {
        Ok(()) => {
            conn.execute_batch("RELEASE read_door_removal")?;
            Ok(())
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK TO read_door_removal; RELEASE read_door_removal");
            Err(e)
        }
    }
}
#[cfg(test)]
mod read_door_removal_tests {
    use super::*;

    /// A removal and its audit elision commit together or not at all: when the closure fails
    /// after the DELETE, the savepoint rolls the DELETE back (mutating the rollback to a bare
    /// release survived the integration tests, which never make the elision fail).
    #[test]
    fn a_failed_elision_rolls_the_removal_back() {
        let cat = Catalog::open_in_memory().unwrap();
        let row = crate::librarian::preview::row::TestArtifactRowBuilder::new("r1").build();
        artifact::upsert(&cat, &row).unwrap();
        let r = in_savepoint(&cat.conn, || {
            cat.conn
                .execute("DELETE FROM artifact WHERE id = 'r1'", [])?;
            anyhow::bail!("the elision failed")
        });
        assert!(r.is_err());
        assert!(
            artifact::get(&cat, "r1").unwrap().is_some(),
            "the removal must be rolled back with the failed elision"
        );
        // Control: a successful closure keeps its write.
        in_savepoint(&cat.conn, || {
            cat.conn
                .execute("DELETE FROM artifact WHERE id = 'r1'", [])?;
            Ok(())
        })
        .unwrap();
        assert!(artifact::get(&cat, "r1").unwrap().is_none());
    }
}

/// The literal (non-glob) prefix of a glob pattern — the portion before the
/// first metacharacter. `"docs/trackers/**"` → `"docs/trackers"`;
/// `"docs/trackers"` (no metacharacters at all) → `"docs/trackers"` itself.
/// Used to scope the force_include supplemental walk to a specific
/// subdirectory instead of re-walking the whole repo with ignore files
/// disabled (which would be needlessly slow over large ignored trees like
/// `node_modules`/`.venv` that force_include was never meant to reach).
fn literal_glob_prefix(pattern: &str) -> &str {
    let end = pattern.find(['*', '?', '[', '{']).unwrap_or(pattern.len());
    pattern[..end].trim_end_matches('/')
}

/// Resolve `[ignored_paths] force_include` patterns (if any) into concrete
/// `.md` file paths that the main ignore-respecting walk would have skipped.
///
/// For each pattern, scopes a supplemental walk to its literal directory
/// prefix (see [`literal_glob_prefix`]) with `.gitignore`/`.git/info/exclude`/
/// global-excludesfile checks all disabled — bypassing exactly the mechanism
/// that made these paths invisible to the main walk in the first place — then
/// confirms each candidate file actually matches the full force_include
/// globset before including it (defensive: the anchor directory may contain
/// files the glob itself doesn't cover, e.g. a non-recursive pattern).
fn force_include_candidates(abs_root: &Path) -> Result<Vec<std::path::PathBuf>> {
    let patterns = read_force_include(abs_root);
    if patterns.is_empty() {
        return Ok(Vec::new());
    }
    let force_include_globset = crate::librarian::workspace::compile_ignore(&patterns)?;

    let mut anchors: Vec<String> = patterns
        .iter()
        .map(|p| literal_glob_prefix(p).to_string())
        .filter(|a| !a.is_empty())
        .collect();
    anchors.sort();
    anchors.dedup();

    let mut results = Vec::new();
    for anchor in anchors {
        let anchor_dir = abs_root.join(&anchor);
        if !anchor_dir.is_dir() {
            continue;
        }
        let supplemental = WalkBuilder::new(&anchor_dir)
            .git_ignore(false)
            .git_exclude(false)
            .git_global(false)
            .ignore(false)
            .build();
        for entry in supplemental.flatten() {
            let path = entry.path();
            if !path.is_file() || path.extension().and_then(|s| s.to_str()) != Some("md") {
                continue;
            }
            let Ok(rel_raw) = path.strip_prefix(abs_root) else {
                continue;
            };
            let rel = crate::librarian::util::normalize_rel_path(&rel_raw.to_string_lossy());
            if force_include_globset.is_match(&rel) {
                results.push(path.to_path_buf());
            }
        }
    }
    Ok(results)
}

/// Does this raw `LIBRARIAN_ARTIFACT_VEC_MIGRATE` value opt into the destructive
/// `artifact_vec_v2` rebuild?
///
/// Pure on purpose. The opt-in used to be read from process-global env deep inside
/// the (since retired) v1 writer, which forced tests to mutate that global — the exact
/// `set_var`-in-tests race that `a656f8cec220d347` removed project-wide. Keeping the
/// decision a value means the mapping is testable without touching env at all, and
/// the only untestable line left is the `env::var` read itself.
/// See `docs/issues/archive/2026-07-27-embedder-batch-env-test-race-reintroduces-fixed-ub.md`.
fn migrate_opt_in(raw: Option<&str>) -> bool {
    raw == Some("1")
}

/// Drop the artifact id from a `(chunk_id, artifact_id, vector)` batch for the
/// sqlite-vec fallback, which is chunk-keyed and recovers the artifact id by
/// joining `artifact_chunk`.
///
/// The clone is deliberate and cheap next to what produced these vectors: one
/// batch is 100 x 768 f32, and every element of it just came back from an HTTP
/// embedding call. Threading a borrowed form through `write_embeddings_v2`
/// would mean re-shaping its two-pass dimension guard for no measurable gain.
fn pairs_for_sqlite(batch: &[(String, String, Vec<f32>)]) -> Vec<(String, Vec<f32>)> {
    batch
        .iter()
        .map(|(chunk_id, _artifact_id, vector)| (chunk_id.clone(), vector.clone()))
        .collect()
}

/// Write pre-computed CHUNK vectors into `artifact_vec_v2`.
///
/// The v2 table is keyed by `chunk_id`, not `artifact_id` — one row per chunk.
/// `vec0` does not honor `INSERT OR REPLACE` conflict resolution, so each id is
/// explicitly `DELETE`d before insert, which keeps re-embedding idempotent
/// (BUG-045).
///
/// The dimension guard has three parts — zero-dim, intra-batch consistency, and
/// agreement with the table — and all three run BEFORE the first `DELETE`, so a
/// rejected batch is a loud, safe stop rather than a silent partial write. The
/// intra-batch check is the F-6b case: an embedder returning a 1-element error
/// sentinel mixed into an otherwise good batch.
///
/// A dimension mismatch against the table's current dimension (e.g. after
/// switching embedding models) is a loud, safe stop unless `allow_dim_migration`
/// — see [`rebuild_artifact_vec_v2_at_dim`] for the explicit, backed-up
/// migration path. This used to have no migration path at all — the doc
/// comment here claimed "a model change is handled by re-running [the
/// backfill]", but nothing rebuilt the table at the new dimension, so
/// re-running the backfill hit the same hardcoded-dimension schema and failed
/// identically. See
/// docs/issues/2026-09-14-artifact-vec-v2-hardcoded-768-dim-no-migration-path.md.
///
/// The table's current dimension is read from row content when a row exists,
/// but falls back to [`vec0_table_dim`] (the schema's own declared width) when
/// the table is empty — an EMPTY `artifact_vec_v2` is still fixed at whatever
/// dimension it was `CREATE`d with, so a row-content-only check has nothing to
/// compare against and lets a mismatched INSERT reach the raw `vec0`
/// constraint uncaught. This is not hypothetical: it is exactly what broke the
/// first version of this migration on this catalog, whose `artifact_vec_v2`
/// had never been successfully populated even at the old dimension.
pub fn write_embeddings_v2_with(
    cat: &Catalog,
    embeddings: &[(String, Vec<f32>)],
    allow_dim_migration: bool,
) -> Result<()> {
    if embeddings.is_empty() {
        return Ok(());
    }

    let batch_dim = embeddings[0].1.len();
    if batch_dim == 0 {
        anyhow::bail!(
            "embedding dim is 0 — embedder produced an empty vector. \
             Likely an embedder misconfiguration or an error sentinel returned by \
             the backend. Inspect the embedder service before retrying."
        );
    }
    for (id, vec) in embeddings {
        if vec.len() != batch_dim {
            anyhow::bail!(
                "embedding dim mismatch within batch: id={} expected {} got {}. \
                 All embeddings in one batch must share the same dimensionality.",
                id,
                batch_dim,
                vec.len()
            );
        }
    }

    ensure_artifact_vec_v2_dim(cat, batch_dim, allow_dim_migration)?;

    for (chunk_id, vec) in embeddings {
        let blob: Vec<u8> = vec.iter().flat_map(|f| f.to_le_bytes()).collect();
        cat.conn.execute(
            "DELETE FROM artifact_vec_v2 WHERE id = ?1",
            rusqlite::params![chunk_id],
        )?;
        cat.conn.execute(
            "INSERT INTO artifact_vec_v2 (id, embedding) VALUES (?1, ?2)",
            rusqlite::params![chunk_id, blob],
        )?;
        // This vector may come from an input other than the one a stored marker vouches
        // for (the backfill repair arm embeds from persisted rows). Drop the marker; the
        // reindex drain sets it again, after this write, for the vectors it produced.
        cat.conn.execute(
            "UPDATE artifact_chunk SET embedded_input_hash = NULL WHERE chunk_id = ?1",
            rusqlite::params![chunk_id],
        )?;
    }
    Ok(())
}
/// Validate the searched table before selecting work or writing a vector batch.
/// An opted-in rebuild is backed up and invalidates vectors across every project.
fn ensure_artifact_vec_v2_dim(cat: &Catalog, dim: usize, allow_dim_migration: bool) -> Result<()> {
    use rusqlite::OptionalExtension;
    let existing_blob_len: Option<i64> = cat
        .conn
        .query_row(
            "SELECT length(embedding) FROM artifact_vec_v2 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let existing_dim = match existing_blob_len {
        // Each f32 takes 4 bytes in the little-endian blob serialization.
        Some(blob_len) => Some((blob_len / 4) as usize),
        None => vec0_table_dim(&cat.conn, "artifact_vec_v2")?,
    };
    if let Some(existing_dim) = existing_dim {
        if dim != existing_dim {
            if !allow_dim_migration {
                anyhow::bail!(
                    "embedding dim mismatch vs artifact_vec_v2: batch={}, existing={}. \
                     To rebuild artifact_vec_v2 for the new model, set \
                     {ARTIFACT_VEC_MIGRATE_ENV}=1 and retry: this backs up catalog.db, \
                     then drops + recreates artifact_vec_v2 at the new dimension. \
                     artifact_vec_v2 is a SHARED table (one catalog.db per user, not per \
                     repo) — this destroys existing chunk vectors for EVERY project \
                     sharing this catalog (artifact_chunk rows are untouched; re-running \
                     backfill-chunks regenerates their vectors).",
                    dim,
                    existing_dim
                );
            }
            tracing::warn!(
                "{ARTIFACT_VEC_MIGRATE_ENV}=1: rebuilding artifact_vec_v2 {existing_dim}->{dim} \
                 — this deletes chunk vectors for every project sharing this catalog; \
                 re-run backfill-chunks to regenerate them"
            );
            rebuild_artifact_vec_v2_at_dim(&cat.conn, dim)?;
        }
    }

    Ok(())
}

/// The dimension a `vec0` virtual table was created with, parsed from its own
/// `sqlite_master` SQL text. Row content alone cannot answer this for an
/// EMPTY table — the column width is fixed at `CREATE VIRTUAL TABLE` time,
/// independent of how many rows currently exist.
fn vec0_table_dim(conn: &rusqlite::Connection, table: &str) -> Result<Option<usize>> {
    use rusqlite::OptionalExtension;
    let sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
            rusqlite::params![table],
            |r| r.get(0),
        )
        .optional()?;
    let Some(sql) = sql else {
        return Ok(None);
    };
    let Some(start) = sql.find("FLOAT[") else {
        anyhow::bail!("could not find a FLOAT[N] embedding column in {table}'s schema: {sql}");
    };
    let rest = &sql[start + "FLOAT[".len()..];
    let end = rest
        .find(']')
        .with_context(|| format!("unterminated FLOAT[ in {table}'s schema: {sql}"))?;
    let dim: usize = rest[..end]
        .parse()
        .with_context(|| format!("non-numeric FLOAT[...] dimension in {table}'s schema: {sql}"))?;
    Ok(Some(dim))
}

/// Write pre-computed CHUNK vectors into `artifact_vec_v2`.
///
/// Reads the migration opt-in from the environment once, here at the edge, and
/// hands it to [`write_embeddings_v2_with`] as data (see [`migrate_opt_in`] for
/// why the split exists). Tests call [`write_embeddings_v2_with`] directly with an
/// explicit flag rather than mutating process-global env.
pub fn write_embeddings_v2(cat: &Catalog, embeddings: &[(String, Vec<f32>)]) -> Result<()> {
    let raw = std::env::var(ARTIFACT_VEC_MIGRATE_ENV).ok();
    write_embeddings_v2_with(cat, embeddings, migrate_opt_in(raw.as_deref()))
}

/// Delete every `artifact_vec_v2` row belonging to `artifact_id`, returning the
/// number removed.
///
/// **This is NOT what collects vectors when an artifact is deleted**, and an
/// earlier draft of the chunk-grain plan said it was. That path is handled by
/// the schema: `artifact_chunk.artifact_id` is `ON DELETE CASCADE`, and the
/// `artifact_vec_v2_cascade_delete` trigger fires `AFTER DELETE ON
/// artifact_chunk` (both in `catalog::apply_migrations_in_txn`), so deleting an
/// artifact already collects its chunk vectors with no help from here.
///
/// This exists for the one caller that removes an artifact's vectors **without
/// deleting the artifact row** — `SqliteVecArtifactStore::delete`. No
/// `artifact_chunk` delete occurs there, so the trigger is unavailable and the
/// chunk ids have to be read out and deleted explicitly.
///
/// It follows that this must run while the chunk rows still exist. That is not
/// a hazard to guard against so much as a statement of when the function is
/// useful at all: once the artifact is gone the trigger has already done the
/// work, and this would find nothing to delete.
pub fn delete_chunk_vectors(cat: &Catalog, artifact_id: &str) -> Result<usize> {
    let ids: Vec<String> = {
        let mut stmt = cat
            .conn
            .prepare("SELECT chunk_id FROM artifact_chunk WHERE artifact_id = ?1")?;
        // Bound to a local before the block ends: returning the collect()
        // directly keeps a temporary alive past `stmt`'s drop (E0597).
        let rows = stmt
            .query_map([artifact_id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        rows
    };
    for id in &ids {
        cat.conn.execute(
            "DELETE FROM artifact_vec_v2 WHERE id = ?1",
            rusqlite::params![id],
        )?;
    }
    // The vectors the markers vouched for are gone, so the markers must go with them:
    // a marker that outlives its vector makes the reindex drain skip a chunk that has
    // none.
    cat.conn.execute(
        "UPDATE artifact_chunk SET embedded_input_hash = NULL WHERE artifact_id = ?1",
        rusqlite::params![artifact_id],
    )?;
    Ok(ids.len())
}

/// What a [`backfill_chunk_vectors`] run did. Seven counts and a sample of failures
/// rather than four counts, and the split is the same argument the original four rested on: a file that is *gone*, a
/// file that is *not text*, and a file that is *unreadable* are different outcomes
/// with different remedies, and folding them into one number makes the report assert
/// a cause it never checked.
///
/// **The fourth count used to do exactly that.** `missing_file` was incremented from
/// `Err(_)` on `read_to_string`, which discards the [`std::io::ErrorKind`], while its
/// own doc comment said "no longer on disk" and named a remedy conditioned on that
/// (`librarian(action="reindex")` owns removal). Found 2026-09-07 by chasing the one
/// artifact still vectorless after a full backfill: it was present, readable, 20133
/// bytes, and a `.docx` carrying a `.md` extension — ZIP magic `PK\x03\x04`, failing
/// UTF-8 at byte 16 — so the read returned `InvalidData`. The named remedy could never
/// clear it: `reindex` removes rows whose file is gone, and that file is not. The count
/// sat at 1 forever, pointing at a repair that cannot apply.
/// `docs/issues/archive/2026-09-07-missing-file-counts-every-read-failure-including-non-utf8.md`
#[derive(Debug, Default, PartialEq, Eq)]
pub struct BackfillReport {
    /// Chunk vectors written to the store, whether the embedder made them or the vector cache
    /// supplied them. `embed_cache.hits` is how many vectors the cache supplied. It can count
    /// vectors that are not in `embedded`, because a store run that rolls an artifact back still
    /// counts its hits.
    pub embedded: usize,
    /// Artifacts whose body yielded no embeddable chunk (blank, or
    /// frontmatter-only). These are correctly vectorless and will stay so.
    pub skipped_empty: usize,
    /// Artifacts with no chunk rows whose file is absent (`ErrorKind::NotFound`). An
    /// absent file whose chunk rows exist is repaired from those rows and not counted. A
    /// catalog-vs-filesystem drift this run declines to repair —
    /// `librarian(action="reindex")` owns removal, and for THIS arm that remedy
    /// actually applies.
    pub missing_file: usize,
    /// Artifacts with no chunk rows whose file is present but is not valid UTF-8
    /// (`ErrorKind::InvalidData`) — a binary payload behind a text extension.
    /// `reindex` will not clear these: the file is on disk, so there is nothing for
    /// it to remove, and `NOT EXISTS` re-selects the row on every future run. The
    /// remedy is upstream — exclude it at the classifier, or fix the extension.
    pub unreadable_encoding: usize,
    /// Artifacts with no chunk rows whose file could not be read for any other reason — permissions,
    /// I/O error, a path that is a directory. Deliberately not folded into either
    /// arm above: both of those name a specific remedy, and this one means "go look".
    pub unreadable_other: usize,
    /// Artifacts the read door refused (`read_door`): the file resolves outside its repository
    /// or is on the read deny-list. Neither its file NOR its stored chunk text is sent to the
    /// embedder. `reindex` reclaims such a row, or keeps it cleared when it carries history.
    pub refused_by_read_door: usize,
    /// Artifacts visited.
    pub artifacts: usize,
    /// Chunks whose embed call failed. The run goes on to the next chunk, so one input the
    /// embedder always rejects holds back only itself. The chunk has no vector. A sqlite-vec run
    /// keeps its row and selects the artifact again; a store run deletes the artifact's rows and
    /// selects it again as an artifact with none. Either way the next run embeds the chunk.
    pub embed_failed: usize,
    /// The first 20 failures, as `"<chunk_id>: embed failed: <error>"` (the reindex's form).
    /// `embed_failed` is the full count.
    pub embed_errors: Vec<String>,
    /// What the vector cache did in this run: `hits` is how many vectors it supplied instead of
    /// the embedder, `stored` how many fresh vectors it kept, `errors` how many cache operations
    /// failed (a failed lookup degrades to an embed and a failed write drops that batch's rows;
    /// each is counted in `errors`). A store run drops the vectors of an artifact that
    /// had a failed chunk, so they are not in `embedded`; the cache still keeps the fresh ones,
    /// and the retry reads them back. `status` is read at the end of the run, `off` without a
    /// cache.
    pub embed_cache: crate::librarian::vector_cache::CacheTally,
}
/// Where [`backfill_chunk_vectors`] writes its vectors. It must be the store this run's
/// search reads: a vector written anywhere else is counted as embedded and found by no query.
#[derive(Clone, Copy)]
pub enum BackfillTarget<'a> {
    /// The shared sqlite-vec table, `artifact_vec_v2`.
    SqliteVec,
    /// One project's vectors in another store, under `project_id`: the project's `abs_path`,
    /// the id its `find` and `reindex` use, so the vectors land in the collection they read.
    Store {
        store: &'a dyn crate::librarian::artifact_store::ArtifactVectorStore,
        project_id: &'a str,
    },
}

/// `catalog_meta` key for a run's progress marker, as `"<updated_at>|<id>"`: the last
/// page whose vectors are durable. Each run clears it at entry and again at the end, and
/// no code resumes from it; every run re-selects from coverage instead.
const BACKFILL_CURSOR: &str = "chunk_backfill_cursor";

/// How many failed chunks a [`BackfillReport`] names. The count it keeps is complete.
const BACKFILL_ERROR_SAMPLE: usize = 20;

/// Every character `str::trim` strips (Unicode `White_Space`), for SQL's two-argument
/// `trim(content, BLANK_CHARS)`. The one-argument `trim()` strips spaces only, so a blank
/// test written with it disagrees with the embed queue's `content.trim().is_empty()`.
const BLANK_CHARS: &str = "\t\n\u{b}\u{c}\r \u{85}\u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}";

/// Repair artifacts with no chunk metadata and, when `target` is sqlite-vec, chunks
/// with no `artifact_vec_v2` vector, without a filesystem walk or the ordinary
/// indexer's content-hash gate.
///
/// `target` is the store this run's search reads ([`BackfillTarget`]). A missing
/// `artifact_vec_v2` row is a gap only for [`BackfillTarget::SqliteVec`]; any other store
/// leaves that table empty by design and offers no coverage query, so the run selects
/// only artifacts with no chunk rows. That arm stays on every target: `reembed=true`
/// reaches existing chunk rows only, so creating them is the one way out of the no-chunk
/// state. A blank chunk is never embedded, so it is never a gap ([`BLANK_CHARS`]).
///
/// Existing chunks are repaired from persisted content and title context without
/// re-chunking changed files or changing their grain. Healthy vectors are kept.
/// Durable vector rows are the resume checkpoint:
/// each invocation re-selects incomplete coverage rather than trusting a legacy cursor
/// that may have advanced before its vectors were written. A page's progress marker is
/// recorded only after all of that page's pending vectors are durable.
///
/// The catalog mutex is released across every embedding await. `batch` bounds the
/// number of artifacts in a page; every nonempty page is flushed before checkpointing.
///
/// A chunk whose embed call fails is counted in [`BackfillReport::embed_failed`] and the
/// run goes on, so an input the embedder always rejects holds back only its own chunk. A
/// failed catalog or store write is a different fault and still ends the run.
///
/// A store run keeps no trace of an artifact that had a chunk fail: it deletes the rows it
/// created for that artifact and stores none of its vectors, because the store target
/// selects only artifacts without rows and could not otherwise select it again.
///
/// `scope_root` is the optional project root (a path, not a pattern): the run selects rows at or
/// under it by exact comparison ([`crate::librarian::util::path_at_or_under_sql`]), so a sibling
/// whose path merely resembles it (`/x/app2`, `/x/my_app` against `/x/myXapp`) is never reached.
/// `None` explicitly walks the whole catalog. A backed-up dimension change requires
/// that catalog-wide scope because `artifact_vec_v2` is shared across projects.
///
/// The migration opt-in is read once at this entry point and passed as data to the
/// implementation, so tests exercise the same recovery path without changing global env.
///
/// `roots` are the caller's managed roots for the read door (`read_door`): a row whose file
/// the door refuses is counted in `refused_by_read_door`, and neither its file nor its stored
/// chunk text reaches the embedder. Empty where the caller has none (the door then judges each
/// row against the repository its path spells).
pub async fn backfill_chunk_vectors(
    catalog: &parking_lot::Mutex<Catalog>,
    svc: &crate::librarian::embedding::EmbeddingService,
    batch: usize,
    scope_root: Option<&str>,
    target: BackfillTarget<'_>,
    roots: &[std::path::PathBuf],
) -> Result<BackfillReport> {
    let raw = std::env::var(ARTIFACT_VEC_MIGRATE_ENV).ok();
    backfill_chunk_vectors_with(
        catalog,
        svc,
        batch,
        scope_root,
        migrate_opt_in(raw.as_deref()),
        target,
        roots,
    )
    .await
}
async fn backfill_chunk_vectors_with(
    catalog: &parking_lot::Mutex<Catalog>,
    svc: &crate::librarian::embedding::EmbeddingService,
    batch: usize,
    scope_root: Option<&str>,
    allow_dim_migration: bool,
    target: BackfillTarget<'_>,
    roots: &[std::path::PathBuf],
) -> Result<BackfillReport> {
    use crate::librarian::catalog::gc::set_meta;
    let door = crate::librarian::read_door::ReadDoor::new(roots.to_vec());

    // A cache that failed to open in an earlier call is tried again by this one (C3-R13). The
    // guard writes what the run staged however the run ends: this function leaves through a `?`
    // at many places, and one taken after a page's embeds would drop what that page staged.
    svc.rearm_cache();
    let _flush_on_exit = svc.flush_on_drop();

    let flush = batch.max(1);
    let mut report = BackfillReport::default();

    // Scope-keyed; see the doc comment. A shared key would let an interrupted scoped run
    // advance the cursor a later catalog-wide run resumes from.
    let cursor_key = match scope_root {
        Some(p) => format!("{BACKFILL_CURSOR}:{p}"),
        None => BACKFILL_CURSOR.to_string(),
    };
    // The scope's two bound values for `path_at_or_under_sql`, in the forward-slash form the
    // catalog stores paths in.
    let scope_bounds = scope_root.map(|r| {
        crate::librarian::util::root_and_prefix(
            crate::util::fs::RepoPath::from(std::path::Path::new(r)).as_str(),
        )
    });

    // Remote embedders learn their dimensions from their first response.
    // Probe outside the catalog lock and before any catalog write; the probe
    // is compatibility information, never a persisted or reported vector.
    let expected_dim = svc
        .probe_dimensions("codescout backfill dimension probe")
        .await?;
    if expected_dim == 0 {
        anyhow::bail!("embedding dim is 0 — configure an embedder before backfilling");
    }
    {
        let cat = catalog.lock();
        // Only a run that writes `artifact_vec_v2` checks its dimension. Checked for a store
        // run, a stale table refused it, and the opt-in would drop every project's vectors.
        if matches!(target, BackfillTarget::SqliteVec) {
            // Ahead of `ensure_artifact_vec_v2_dim`, and whatever the opt-in: that refusal
            // would tell a scoped run to set the opt-in and retry, and the retry would land here.
            if scope_root.is_some()
                && vec0_table_dim(&cat.conn, "artifact_vec_v2")?
                    .is_some_and(|dim| dim != expected_dim)
            {
                anyhow::bail!(
                    "artifact_vec_v2 is shared across projects: dimension migration requires \
                     backfill-chunks --all with {ARTIFACT_VEC_MIGRATE_ENV}=1. \
                     No vectors have been changed."
                );
            }
            ensure_artifact_vec_v2_dim(&cat, expected_dim, allow_dim_migration)?;
        }
        // Older runs could checkpoint chunk metadata before vectors were durable, and a run
        // that resumed from that marker skipped the gap. Clear it: the walk below re-selects
        // from coverage, and completed chunks are excluded, so it repeats no completed embedding.
        set_meta(&cat.conn, &cursor_key, "")?;
    }
    let (mut cur_updated, mut cur_id) = (i64::MIN, String::new());

    let mut pending: Vec<(String, String, Vec<f32>)> = Vec::with_capacity(flush);

    // A missing `artifact_vec_v2` row is a gap only for a process whose search reads that
    // table. On any other backend `index_repo` leaves it empty, and the arm selected every
    // chunked artifact. A blank chunk is never embedded, so it is never a gap either.
    // docs/issues/archive/2026-10-14-backfill-vector-gap-selector-reads-sqlite-vec-coverage-on-a-host-that-searches-qdrant.md
    // docs/issues/archive/2026-10-14-backfill-reselects-whitespace-only-chunks-because-the-selector-and-the-embed-queue-disagree-on-blank.md
    let gap_arm = if matches!(target, BackfillTarget::SqliteVec) {
        format!(
            " OR EXISTS ( \
               SELECT 1 FROM artifact_chunk c WHERE c.artifact_id = a.id \
               AND trim(c.content, '{BLANK_CHARS}') <> '' \
               AND NOT EXISTS (SELECT 1 FROM artifact_vec_v2 v WHERE v.id = c.chunk_id) \
             )"
        )
    } else {
        String::new()
    };

    // One entry per directory seen, not per artifact — see `chunk_grain_for_file`.
    let mut grain_cache: std::collections::HashMap<std::path::PathBuf, ChunkGrain> =
        std::collections::HashMap::new();

    loop {
        // One page of vectorless artifacts past the cursor. Re-queried each round
        // rather than collected up front: the page is small, and holding a
        // 700-row snapshot across awaits would go stale against concurrent
        // writers on a shared catalog.
        let page: Vec<(String, String, Option<String>, i64)> = {
            let cat = catalog.lock();
            let sql = format!(
                "SELECT a.id, a.abs_path, a.title, a.updated_at FROM artifact a \
                 WHERE (NOT EXISTS ( \
                   SELECT 1 FROM artifact_chunk c WHERE c.artifact_id = a.id \
                 ){gap_arm}) \
                 AND (a.updated_at > ?1 OR (a.updated_at = ?1 AND a.id > ?2)){scope} \
                 ORDER BY a.updated_at, a.id LIMIT ?3",
                scope = if scope_root.is_some() {
                    format!(
                        " AND {}",
                        crate::librarian::util::path_at_or_under_sql("a.abs_path", "?4", "?5")
                    )
                } else {
                    String::new()
                }
            );
            let mut stmt = cat.conn.prepare(&sql)?;
            let row = |r: &rusqlite::Row<'_>| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?));
            let rows = match &scope_bounds {
                Some((root, prefix)) => stmt
                    .query_map(
                        rusqlite::params![cur_updated, cur_id, flush as i64, root, prefix],
                        row,
                    )?
                    .collect::<rusqlite::Result<Vec<_>>>()?,
                None => stmt
                    .query_map(rusqlite::params![cur_updated, cur_id, flush as i64], row)?
                    .collect::<rusqlite::Result<Vec<_>>>()?,
            };
            rows
        };
        if page.is_empty() {
            break;
        }

        for (id, abs_path, title, updated_at) in page {
            report.artifacts += 1;
            cur_updated = updated_at;
            cur_id = id.clone();

            let stored = {
                let cat = catalog.lock();
                crate::librarian::catalog::chunk::chunks_for(&cat, &id)?
            };
            // The read door, for BOTH arms: the disk arm reads through it, and the stored arm
            // would otherwise send text an older walk read through a link to the embedder
            // without touching the file at all.
            if !stored.is_empty() && door.refusal(std::path::Path::new(&abs_path)).is_some() {
                report.refused_by_read_door += 1;
                continue;
            }
            // Whether this run creates the artifact's rows below; see the rollback after the embeds.
            let created_rows = stored.is_empty();
            let mut items = if stored.is_empty() {
                let content = match door.text(std::path::Path::new(&abs_path)) {
                    Ok(c) => c,
                    Err(crate::librarian::read_door::ReadError::Refused(_)) => {
                        report.refused_by_read_door += 1;
                        continue;
                    }
                    Err(crate::librarian::read_door::ReadError::Io(e)) => {
                        match e.kind() {
                            std::io::ErrorKind::NotFound => report.missing_file += 1,
                            std::io::ErrorKind::InvalidData => report.unreadable_encoding += 1,
                            _ => report.unreadable_other += 1,
                        }
                        continue;
                    }
                };
                // With no stored rows, create them from the whole source file.
                // Ordinary indexing owns subsequent content or grain changes.
                let grain = chunk_grain_for_file(std::path::Path::new(&abs_path), &mut grain_cache);
                let cat = catalog.lock();
                embed_queue_items(&cat, &id, title, &content, grain)?
            } else {
                // Repair persisted content, never re-chunk disk while preserving
                // healthy vectors: changed entry titles can alter embedding inputs
                // even when a mid-entry chunk's own bytes remain identical.
                // Read title context from ALL ordered stored chunks before filtering
                // missing vectors; the heading-bearing chunk may already be healthy.
                let stored_body = stored
                    .iter()
                    .map(|row| row.content.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                let titles = crate::librarian::entry_token::entry_titles_by_token(&stored_body);
                embed_queue_from_chunks(&id, title, stored, &titles)
            };
            {
                let cat = catalog.lock();
                let mut stmt = cat.conn.prepare(
                    "SELECT c.chunk_id FROM artifact_chunk c WHERE c.artifact_id = ?1 \
                     AND NOT EXISTS (SELECT 1 FROM artifact_vec_v2 v WHERE v.id = c.chunk_id)",
                )?;
                let missing = stmt
                    .query_map([&id], |row| row.get::<_, String>(0))?
                    .collect::<rusqlite::Result<std::collections::HashSet<_>>>()?;
                items.retain(|item| missing.contains(&item.chunk_id));
            }
            if items.is_empty() {
                report.skipped_empty += 1;
                continue;
            }

            // One failed chunk is counted, not fatal: a chunk the embedder rejects every time
            // would otherwise stop every run at its page, and the page's finished vectors in
            // `pending` would be dropped with it. A store or catalog write failing below still
            // ends the run.
            // docs/issues/archive/2026-10-14-backfill-restarts-at-the-first-page-so-one-input-the-embedder-always-rejects-blocks-every-later-page.md
            let futures_iter = items.into_iter().map(|item| async move {
                // Through the vector cache. A backfill has no `reembed`, so it always reads it.
                let embedded = svc
                    .embed_artifact_cached(item.title.as_deref(), &item.text, true)
                    .await;
                (item.chunk_id, item.artifact_id, embedded)
            });
            let mut s = stream::iter(futures_iter).buffer_unordered(EMBED_CONCURRENCY);
            let mut finished = Vec::new();
            let mut any_failed = false;
            while let Some((chunk_id, artifact_id, embedded)) = s.next().await {
                let CachedEmbed {
                    vector,
                    from_cache,
                    cache_failed,
                } = embedded;
                report.embed_cache.note_item(from_cache, cache_failed);
                match vector {
                    Ok(vec) => finished.push((chunk_id, artifact_id, vec)),
                    Err(e) => {
                        any_failed = true;
                        report.embed_failed += 1;
                        if report.embed_errors.len() < BACKFILL_ERROR_SAMPLE {
                            report
                                .embed_errors
                                .push(format!("{chunk_id}: embed failed: {e}"));
                        }
                    }
                }
            }
            // A sqlite-vec run selects the artifact again by its chunk row that lacks a vector, so
            // it keeps the rows and the vectors that landed. A store run has no such arm: only an
            // artifact with no rows is selected, and the failed run had already created them. So it
            // undoes its own rows, and drops the finished vectors with them: a retry mints new
            // chunk ids, and a vector kept here would sit in the store under an id no row names.
            // docs/issues/archive/2026-10-18-on-a-qdrant-host-backfill-never-retries-a-chunk-whose-embed-failed.md
            if any_failed && created_rows && matches!(target, BackfillTarget::Store { .. }) {
                let cat = catalog.lock();
                in_one_commit(&cat.conn, || {
                    crate::librarian::catalog::chunk::replace_chunks(&cat, &id, &[]).map(drop)
                })?;
            } else {
                pending.extend(finished);
            }
        }

        // Write, THEN record the marker: the other order lets the marker name a page whose
        // vectors a crash between the two never wrote.
        if !pending.is_empty() {
            match target {
                BackfillTarget::SqliteVec => {
                    let cat = catalog.lock();
                    write_embeddings_v2_with(&cat, &pairs_for_sqlite(&pending), false)?;
                }
                BackfillTarget::Store { store, project_id } => {
                    upsert_tuples(store, project_id, &pending).await?;
                }
            }
            report.embedded += pending.len();
            pending.clear();
        }
        // One cache transaction beside each page's store write. Outside the `if`: a store run
        // that dropped an artifact for a failed chunk wrote nothing, and still staged the
        // vectors of its healthy chunks, which its retry then reads from the cache.
        report.embed_cache.note_flush(svc.flush_cache());
        {
            let cat = catalog.lock();
            set_meta(&cat.conn, &cursor_key, &format!("{cur_updated}|{cur_id}"))?;
        }
    }

    // A completed run clears the marker, as every run's entry does; no run reads it back.
    // What makes one run terminate over rows it cannot fix is the in-memory
    // `(cur_updated, cur_id)` above, which every page query starts past: empty bodies and
    // missing files keep no chunk rows, so `NOT EXISTS` would select them again otherwise.
    {
        let cat = catalog.lock();
        set_meta(&cat.conn, &cursor_key, "")?;
    }
    // Read at the END of the run: the cache file opens at its first lookup, so a failed open
    // shows only now. `Off` without a cache.
    report.embed_cache.status = svc.cache_status();
    Ok(report)
}

/// Opt-in gate for [`rebuild_artifact_vec_v2_at_dim`]. Default OFF — a dimension
/// mismatch is a loud, safe stop by default (see F-6b/F-9 history in
/// `docs/archive/old-trackers/bug-tracker.md` and
/// `docs/trackers/archive/artifact-code-linkage-session-log.md`); this env var
/// is the explicit, backed-up escape hatch for a deliberate embedder-model
/// change, never a silent auto-heal.
///
/// The name predates chunk-grain retrieval and is kept for operators who already
/// know it. It gated the v1 `artifact_vec` table — which search stopped reading —
/// until that table was retired (schema v13); it now gates the table search reads.
const ARTIFACT_VEC_MIGRATE_ENV: &str = "LIBRARIAN_ARTIFACT_VEC_MIGRATE";

/// Back up `catalog.db` (if file-backed), then drop + recreate `artifact_vec_v2`
/// at `new_dim`.
///
/// Only called from [`ensure_artifact_vec_v2_dim`], when opted in AND a dimension
/// mismatch was detected. [`write_embeddings_v2_with`] and the backfill preflight both
/// reach it through that function. It is a deliberate migration for "I changed my embedding
/// model", not an automatic silent-heal path. `artifact_vec_v2` is a shared,
/// cross-project table (one catalog.db per user, not per-repo), so this affects
/// every project using this catalog — the caller logs a loud warning either way.
/// `artifact_chunk` rows survive the drop; their vectors are regenerated by
/// `backfill-chunks` / a `reembed` reindex.
///
/// Reuses the `CREATE VIRTUAL TABLE ... USING vec0(...)` shape from the v11
/// migration with `new_dim` substituted for the column width — safe to
/// interpolate since it is a `usize` computed from an embedder's own vector
/// length, never user input. That migration's `CREATE VIRTUAL TABLE IF NOT
/// EXISTS` no-ops once the table exists, whatever its width, so the new
/// dimension survives future `Catalog::open` calls. The
/// `artifact_vec_v2_cascade_delete` trigger lives on `artifact_chunk` and names
/// this table only in its body, so it stays valid across the drop + recreate.
///
/// Backup is a timestamped sibling file, `catalog.db.pre-vec-v2-dim-bak.<unix_ts>`
/// — deliberately not v1's `pre-vec-dim-bak` name, so a backup that actually rebuilt
/// the searched table is distinguishable from one taken by the v1 migration, which
/// never did. It is written by [`crate::librarian::catalog::snapshot_catalog`],
/// **not** by `fs::copy`; that function's doc comment explains why the distinction
/// is load-bearing on a WAL catalog, and why it lives in `catalog` rather than
/// here — `catalog::backup_db`, the v6-migration backup, had the same defect and
/// now shares this one implementation. In-memory catalogs (`conn.path()` empty,
/// i.e. [`Catalog::open_in_memory`]) skip the backup — there is no file to snapshot.
fn rebuild_artifact_vec_v2_at_dim(conn: &rusqlite::Connection, new_dim: usize) -> Result<()> {
    if let Some(path) = conn.path().filter(|p| !p.is_empty()) {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let db_path = std::path::Path::new(path);
        let bak = db_path.with_extension(format!("db.pre-vec-v2-dim-bak.{ts}"));
        crate::librarian::catalog::snapshot_catalog(conn, &bak).with_context(|| {
            format!(
                "backing up catalog before artifact_vec_v2 dimension migration: {} -> {}",
                db_path.display(),
                bak.display()
            )
        })?;
        tracing::warn!(
            "artifact_vec_v2 dimension migration: backup created at {} before rebuilding at dim={new_dim}",
            bak.display()
        );
    }
    conn.execute_batch(&format!(
        "DROP TABLE IF EXISTS artifact_vec_v2; \
         CREATE VIRTUAL TABLE artifact_vec_v2 USING vec0(id TEXT PRIMARY KEY, embedding FLOAT[{new_dim}]);"
    ))
    .context("rebuilding artifact_vec_v2 at new dimension")?;
    // Every vector the markers vouched for was just dropped with the table.
    conn.execute("UPDATE artifact_chunk SET embedded_input_hash = NULL", [])
        .context("clearing embed markers after the vec rebuild")?;
    Ok(())
}

use futures::stream::{self, StreamExt};

/// Write `(chunk_id, artifact_id, vector)` tuples to `store` in batches, stopping at the first
/// store error. Both ids ride to the store because a backend with no join cannot recover the
/// second one. One request per [`crate::librarian::derived_vectors::UPSERT_BATCH`] vectors
/// instead of one per vector: see that constant for the measurement.
async fn upsert_tuples(
    store: &dyn crate::librarian::artifact_store::ArtifactVectorStore,
    project_id: &str,
    tuples: &[(String, String, Vec<f32>)],
) -> Result<()> {
    use crate::librarian::artifact_store::{upsert_in_batches, ChunkVector};
    let items: Vec<ChunkVector<'_>> = tuples
        .iter()
        .map(|(chunk_id, artifact_id, vector)| ChunkVector {
            chunk_id,
            artifact_id,
            vector,
        })
        .collect();
    upsert_in_batches(store, project_id, &items).await
}

const EMBED_CONCURRENCY: usize = 8;

/// High-level async entry point: sync walk + optional async embedding with bounded concurrency.
/// Embedding calls are streamed with `buffer_unordered(EMBED_CONCURRENCY)` so up to 8 remote
/// round-trips run in parallel, and vectors are flushed to SQLite in chunks of 100 to cap memory.
pub async fn index_repo(
    cat: &Catalog,
    rules: &[CompiledRule],
    abs_root: &Path,
    ignore: &globset::GlobSet,
    embedding: Option<&crate::librarian::embedding::EmbeddingService>,
    // Vector backend + the artifact's project_id. `None` store → sqlite-vec
    // write into `artifact_vec_v2` via `write_embeddings_v2` (the offline default).
    store: Option<&dyn crate::librarian::artifact_store::ArtifactVectorStore>,
    project_id: &str,
) -> Result<IndexReport> {
    let want = embedding.is_some();
    let (mut report, embed_queue) =
        index_repo_sync(cat, rules, abs_root, ignore, want, false, false)?;

    // Drop the vectors of artifacts whose file vanished.
    //
    // The sync walk dropped their catalog rows and cannot reach the store (its
    // `delete` is async), so without this the points survive their artifact:
    // returned by KNN, unresolvable at hydration, and consuming result slots
    // silently. Only Qdrant is affected — sqlite's `artifact_chunk` cascade plus
    // `artifact_vec_v2_cascade_delete` already handled it, which is exactly why
    // this went unnoticed on the backend the tests use.
    //
    // Placed before the embed loop for two ordinary reasons: the sweep must run
    // whether or not embedding is enabled (it sits outside the `if let Some(svc)`
    // below), and a sweep failure should abort before spending embedder round-trips.
    //
    // It is NOT ordered here to avoid a delete/re-add collision, which was this
    // comment's claim until it was checked. `index_repo_sync` selects removal
    // candidates as `id NOT IN (seen_ids)` (:493), so an artifact walked this run is
    // excluded from `removed_ids` by construction — a path is in the embed queue or
    // in the removal set, never both, and the ordering carries no correctness weight
    // on that axis. Left as documentation of what the ordering does NOT buy, because
    // the plausible-sounding version invites a future reader to preserve it for a
    // reason that was never true.
    if let Some(s) = store {
        for id in report.removed_ids.iter().chain(&report.vanished_kept_ids) {
            s.delete(id).await?;
        }
    }

    if let Some(svc) = embedding {
        // A cache that failed to open in an earlier call is tried again by this one (C3-R13).
        // The guard writes what the run staged however the run ends: the loop below leaves at
        // its first failed embed or store write, and the tallies are not reported (C3-R12).
        svc.rearm_cache();
        let _flush_on_exit = svc.flush_on_drop();
        let futures_iter = embed_queue.into_iter().map(|item| async move {
            // Through the vector cache. `index_repo` has no `reembed`, so it always reads it.
            let vec = svc
                .embed_artifact_cached(item.title.as_deref(), &item.text, true)
                .await
                .vector?;
            anyhow::Ok((item.chunk_id, item.artifact_id, vec))
        });
        let mut stream = stream::iter(futures_iter).buffer_unordered(EMBED_CONCURRENCY);
        // (chunk_id, artifact_id, vector) — both ids ride to the store, because
        // a backend with no join cannot recover the second one.
        let mut batch: Vec<(String, String, Vec<f32>)> = Vec::with_capacity(100);
        while let Some(res) = stream.next().await {
            batch.push(res?);
            if batch.len() >= 100 {
                if let Some(s) = store {
                    upsert_tuples(s, project_id, &batch).await?;
                } else {
                    write_embeddings_v2(cat, &pairs_for_sqlite(&batch))?;
                }
                report.embedded += batch.len();
                batch.clear();
                // One cache transaction beside each store batch.
                svc.flush_cache();
            }
        }
        if !batch.is_empty() {
            report.embedded += batch.len();
            if let Some(s) = store {
                upsert_tuples(s, project_id, &batch).await?;
            } else {
                write_embeddings_v2(cat, &pairs_for_sqlite(&batch))?;
            }
            svc.flush_cache();
        }
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::classify::load_rules;
    use std::path::PathBuf;

    #[test]
    fn indexes_fixture_repo_with_mixed_classifications() {
        let cat = Catalog::open_in_memory().unwrap();
        let rules = load_rules(
            r#"
[[rule]]
glob = "**/docs/superpowers/specs/*.md"
kind = "spec"
status = "active"

[[rule]]
glob = "**/docs/research/*.md"
kind = "memory"
"#,
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();
        let fixture =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/librarian/fixtures/repo_a");
        let (report, _) =
            index_repo_sync(&cat, &rules, &fixture, &ignore, false, false, false).unwrap();
        assert_eq!(report.added, 3, "should index 3 .md files");
        assert_eq!(report.unknown_ids.len(), 1, "README.md is unknown");

        let (r2, _) =
            index_repo_sync(&cat, &rules, &fixture, &ignore, false, false, false).unwrap();
        assert_eq!(r2.unchanged, 3);
        assert_eq!(r2.added, 0);
    }
    #[test]
    fn a_frontmatter_kind_beats_a_built_in_rule() {
        // docs/superpowers/specs/*.md is `spec` by built-in rule; the file's own
        // frontmatter says `plan`, and the file wins.
        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::default_rules().unwrap();
        // Anchor: fails loudly if the built-in `spec` rule is ever removed, so the
        // frontmatter assertion below cannot pass vacuously.
        assert_eq!(
            crate::librarian::classify::classify(&rules, "docs/superpowers/specs/x.md")
                .expect("a built-in rule must claim docs/superpowers/specs")
                .kind,
            "spec"
        );
        let ignore = globset::GlobSet::empty();
        let dir = tempfile::tempdir().unwrap();
        let specs = dir.path().join("docs/superpowers/specs");
        std::fs::create_dir_all(&specs).unwrap();
        std::fs::write(specs.join("x.md"), "---\nkind: plan\n---\n# X\n\nbody\n").unwrap();

        index_repo_sync(&cat, &rules, dir.path(), &ignore, false, false, false).unwrap();

        let kind: String = cat
            .conn
            .query_row("SELECT kind FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            kind, "plan",
            "frontmatter `kind:` must outrank a built-in rule"
        );
    }

    /// A symlink pointing back INSIDE the walk root is a second name for one document and must not
    /// become a second artifact; one pointing OUTSIDE the repository is refused by the read door, and
    /// REPORTED, so its omission is a stated one (until 2026-10-18 it was kept and its target read:
    /// docs/issues/archive/2026-10-17-the-librarian-applies-no-read-deny-list-to-a-catalogued-outward-link.md).
    ///
    /// Both halves are in ONE test on purpose. Neither link gets a row now, by two different rules,
    /// and only the REPORT tells them apart: the outward link must be in `escaping_skipped_paths` and
    /// the inside one must not. A mutation that skips every symlink as a duplicate leaves both rowless
    /// and reports neither, so the report is what discriminates.
    ///
    /// LOAD-BEARING FIXTURE DETAIL: `outside` is a SEPARATE TempDir, and it is bound to
    /// a named local rather than used inline. A `TempDir` temporary is dropped at the end
    /// of the statement that creates it, which would delete the directory and leave the
    /// symlink dangling — `canonicalize` would then fail, the link would fall through the
    /// unresolvable branch, and the test would still pass while testing nothing.
    ///
    /// Unix-only because it needs real symlinks; Windows requires elevation to create
    /// them, and the walk has no platform-specific branch for this.
    #[cfg(unix)]
    #[test]
    fn a_symlink_resolving_inside_the_root_is_not_indexed_as_a_second_artifact() {
        let cat = Catalog::open_in_memory().unwrap();
        let rules = md_rules();
        let ignore = globset::GlobSet::empty();

        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("elsewhere.md"), "# Elsewhere\n\nbody\n").unwrap();

        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("real.md"), "# Real\n\nbody\n").unwrap();
        std::os::unix::fs::symlink("real.md", root.path().join("alias.md")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("elsewhere.md"),
            root.path().join("outward.md"),
        )
        .unwrap();

        // The walk's own precondition: `is_file()` follows links, so all three ARE
        // candidates. Without this the test could pass because the links were never
        // reached, which is a different world from the one being asserted.
        assert!(root.path().join("alias.md").is_file());
        assert!(root.path().join("outward.md").is_file());

        let (report, _) =
            index_repo_sync(&cat, &rules, root.path(), &ignore, false, false, false).unwrap();

        assert_eq!(
            report.added, 1,
            "expected real.md alone: alias.md is a second name for it, and outward.md resolves \
         outside the repository, which the read door refuses"
        );
        let id = |n: &str| crate::librarian::ids::artifact_id_from_abs(&root.path().join(n));
        assert!(artifact::get(&cat, &id("real.md")).unwrap().is_some());
        assert!(
            artifact::get(&cat, &id("alias.md")).unwrap().is_none(),
            "the inside-resolving symlink must have no row of its own"
        );
        assert!(
            artifact::get(&cat, &id("outward.md")).unwrap().is_none(),
            "the outward link's target must not be catalogued"
        );
        let outward = root
            .path()
            .join("outward.md")
            .to_string_lossy()
            .into_owned();
        let alias = root.path().join("alias.md").to_string_lossy().into_owned();
        assert_eq!(
            report.escaping_skipped_paths,
            vec![outward],
            "the outward link is reported as refused, and the duplicate name is not"
        );
        assert!(!report.escaping_skipped_paths.contains(&alias));
    }

    /// A symlinked DIRECTORY is not descended, so a document inside the directory it points at is
    /// not catalogued through it. Pins what the comment above `is_symlink` claims about this repo
    /// (".claude/skills/claude-traces" as the one kept outward link) against what the walker does:
    /// that path is a directory link, `WalkBuilder` does not follow links by default, and
    /// `is_file()` is false for it — so the walk reaches nothing through it and the only catalogued
    /// outward links are FILE links. Measured by this test, not by reading the builder's defaults.
    #[cfg(unix)]
    #[test]
    fn a_symlinked_directory_is_not_descended_into_by_the_walk() {
        let cat = Catalog::open_in_memory().unwrap();
        let rules = md_rules();
        let ignore = globset::GlobSet::empty();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("inner.md"), "# Inner\n\nbody\n").unwrap();
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("real.md"), "# Real\n\nbody\n").unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("linkdir")).unwrap();
        // Precondition: the file IS reachable through the link, so a zero is the walker's doing.
        assert!(root.path().join("linkdir/inner.md").is_file());

        let (report, _) =
            index_repo_sync(&cat, &rules, root.path(), &ignore, false, false, false).unwrap();

        assert_eq!(
            report.added, 1,
            "only real.md: a document under a symlinked directory is not catalogued through it"
        );
        let through_link =
            crate::librarian::ids::artifact_id_from_abs(&root.path().join("linkdir/inner.md"));
        assert!(artifact::get(&cat, &through_link).unwrap().is_none());
    }

    /// A row that ALREADY EXISTS for a path this walk now skips must be reclaimed.
    ///
    /// The sibling test above covers the walk declining to MINT a row. This covers the
    /// other half, which does not follow from it: every catalog written before that guard
    /// existed still holds the duplicate rows, and reclamation cannot re-derive that they
    /// are duplicates — `Path::exists()` answers `true` for an inside-resolving symlink on
    /// the strength of its target
    /// (docs/issues/archive/2026-09-17-the-reclamation-predicate-follows-the-symlink-it-was-asked-about.md).
    ///
    /// The fixture reaches that state the way reality does rather than by writing a row by
    /// hand: index a REAL file, then replace it with a symlink. A hand-inserted row would
    /// test the reclamation loop against a catalog shape the indexer never produces.
    ///
    /// LOAD-BEARING: the first index must report `added == 2` (real.md and alias.md; outward.md
    /// resolves outside the repository and the read door refuses it). Without that assertion the
    /// test passes trivially if the first walk never created the alias row at all, and the
    /// second phase's `removed == 1` would then be asserting about a row that never was.
    #[cfg(unix)]
    #[test]
    fn a_row_for_a_path_the_walk_now_skips_is_reclaimed_rather_than_stranded() {
        let cat = Catalog::open_in_memory().unwrap();
        let rules = md_rules();
        let ignore = globset::GlobSet::empty();

        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("elsewhere.md"), "# Elsewhere\n\nbody\n").unwrap();

        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("real.md"), "# Real\n\nbody\n").unwrap();
        // A REAL file for now — this is the pre-guard catalog being reconstructed.
        std::fs::write(root.path().join("alias.md"), "# Alias\n\nbody\n").unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("elsewhere.md"),
            root.path().join("outward.md"),
        )
        .unwrap();

        let (first, _) =
            index_repo_sync(&cat, &rules, root.path(), &ignore, false, false, false).unwrap();
        assert_eq!(
            first.added, 2,
            "fixture precondition: real.md and alias.md must both be indexed before alias.md \
             becomes a symlink, or the second phase asserts about nothing"
        );

        let alias_id = crate::librarian::ids::artifact_id_from_abs(&root.path().join("alias.md"));
        assert!(artifact::get(&cat, &alias_id).unwrap().is_some());

        // alias.md becomes a second NAME for real.md. Its row is now a duplicate.
        std::fs::remove_file(root.path().join("alias.md")).unwrap();
        std::os::unix::fs::symlink("real.md", root.path().join("alias.md")).unwrap();

        let (second, _) =
            index_repo_sync(&cat, &rules, root.path(), &ignore, false, false, false).unwrap();

        assert_eq!(
            second.removed, 1,
            "the stranded duplicate row must be reclaimed; `Path::exists()` alone answers \
             true for it via real.md and would leave it forever"
        );
        assert!(
            artifact::get(&cat, &alias_id).unwrap().is_none(),
            "alias.md's row must be gone"
        );
        assert!(
            second.removed_ids.contains(&alias_id),
            "the id must be reported so the async caller can drop its VECTORS too — on \
             Qdrant nothing else can reach them"
        );

        // The controls. `removed == 1` alone is also what "reclaim everything unseen"
        // produces if the other two happened to be unseen, and it is what a reclamation
        // that deleted the WRONG row produces too.
        let real = crate::librarian::ids::artifact_id_from_abs(&root.path().join("real.md"));
        assert!(
            artifact::get(&cat, &real).unwrap().is_some(),
            "real.md must survive: it is not a duplicate and the walk still indexes it"
        );
        let outward = crate::librarian::ids::artifact_id_from_abs(&root.path().join("outward.md"));
        assert!(
            artifact::get(&cat, &outward).unwrap().is_none(),
            "outward.md never gets a row: the read door refuses it on every walk"
        );
    }

    #[test]
    fn reindex_mints_a_slug_for_every_newly_indexed_row() {
        let cat = Catalog::open_in_memory().unwrap();
        let rules = load_rules(
            r#"
[[rule]]
glob = "**/docs/superpowers/specs/*.md"
kind = "spec"
status = "active"

[[rule]]
glob = "**/docs/research/*.md"
kind = "memory"
"#,
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();
        let fixture =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/librarian/fixtures/repo_a");
        index_repo_sync(&cat, &rules, &fixture, &ignore, false, false, false).unwrap();

        let without_slug: i64 = cat
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact WHERE slug IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            without_slug, 0,
            "every row the walk touched must have a slug minted, not left for a manual backfill"
        );
    }

    #[test]
    fn embed_queue_items_honours_the_grain_it_is_given() {
        // Guarded site 1 of 2 for the flag: the BRANCH. chunk.rs proves the two
        // builders differ; nothing there would notice if this function ignored
        // its `grain` argument and always called `build_chunks`.
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        let body = "# Log\n\npreamble\n\n## W-1 — first\n\nalpha\n\n## W-2 — second\n\nbeta\n";

        let chunked = embed_queue_items(&cat, "a", None, body, ChunkGrain::Chunk).unwrap();
        assert!(
            chunked.len() >= 3,
            "chunk grain: preamble + two entries, got {}",
            chunked.len()
        );

        let whole = embed_queue_items(&cat, "a", None, body, ChunkGrain::Artifact).unwrap();
        assert_eq!(
            whole.len(),
            1,
            "artifact grain: one vector, whatever the shape"
        );
        assert!(
            whole[0].text.contains("W-2"),
            "the single item must carry the WHOLE document — a build that returned \
             the first section only would also produce exactly one item, which is \
             why the count alone is not the assertion"
        );

        // The rows follow the queue. A grain switch that ADDED rows instead of
        // replacing them would leave the old chunk ids in artifact_chunk with no
        // vector, and `semantic_find` would count them as `unresolved` forever.
        let n: i64 = cat
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_chunk WHERE artifact_id = 'a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "the chunk rows were replaced, not appended to");
    }
    /// The derived index's chunk rows compose to the SAME `input_hash`es the old catalog's
    /// embed queue computes for the same file, so a vector filled from either is reusable by
    /// the other. Both chunkers call `build_chunks` at 2,048 characters; this pins that they
    /// still agree, and that `compose` is the one rule over both.
    ///
    /// LOAD-BEARING: the second entry is longer than the chunk budget, so it has a
    /// continuation chunk that takes the prefix arm of `compose`. A fixture of short entries
    /// would pass with `compose` returning the content unchanged.
    #[test]
    fn derived_chunks_compose_to_the_old_input_hashes() {
        use crate::librarian::derived::chunk::embed_input_hash;
        use crate::librarian::derived::testkit::build_files;
        use crate::librarian::embed_text::compose;
        use crate::librarian::entry_token::entry_titles_by_token;
        use std::collections::BTreeSet;

        let line = "aaaa bbbb cccc dddd eeee\n";
        let doc = format!(
            "---\ntitle: Parity Ledger\n---\n\n## F-1 — short entry\n\nalpha\n\n\
             ## F-2 — long entry\n\n{}",
            line.repeat(120)
        );
        let title = "Parity Ledger";

        // Old path.
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        let old =
            embed_queue_items(&cat, "a", Some(title.to_string()), &doc, ChunkGrain::Chunk).unwrap();
        assert!(
            old.len() >= 3,
            "fixture needs a continuation chunk; got {}",
            old.len()
        );
        let old_hashes: BTreeSet<String> = old.iter().map(|i| i.input_hash.clone()).collect();

        // Derived path.
        let built = build_files(&[("docs/ledger.md", &doc)]);
        let derived_title: Option<String> = built
            .conn
            .query_row(
                "SELECT title FROM document WHERE rel_path = 'docs/ledger.md'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(derived_title.as_deref(), Some(title));
        let (_, body) = crate::librarian::frontmatter::parse(&doc).unwrap();
        let titles = entry_titles_by_token(body);
        let mut stmt = built
            .conn
            .prepare(
                "SELECT entry_token, content FROM chunk \
                 WHERE rel_path = 'docs/ledger.md' ORDER BY chunk_ix",
            )
            .unwrap();
        let rows: Vec<(Option<String>, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let derived_hashes: BTreeSet<String> = rows
            .iter()
            .filter(|(_, content)| !content.trim().is_empty())
            .map(|(tok, content)| {
                let text = compose(
                    tok.as_deref(),
                    tok.as_deref()
                        .and_then(|t| titles.get(t))
                        .map(String::as_str),
                    content,
                );
                embed_input_hash(derived_title.as_deref(), &text)
            })
            .collect();

        assert_eq!(
            derived_hashes,
            old_hashes,
            "derived chunks ({}) and old chunks ({}) must compose to the same hashes",
            rows.len(),
            old.len()
        );
    }

    /// A mid-entry chunk embeds with its entry's TITLE, not just its token.
    ///
    /// Observed RED against the bare-token form with the assertion on `contains`
    /// of the title text. The token alone satisfied the old code and could not
    /// do the job its own comment described: `W-81` carries no words a query can
    /// match, so only the chunk physically holding the heading was findable by a
    /// query about the entry.
    ///
    /// LOAD-BEARING: the fixture's second chunk must NOT open with a heading, or
    /// it takes the `_ => r.content` arm and the prefix is never exercised — the
    /// test would pass against a tree with this feature deleted.
    #[test]
    fn a_mid_entry_chunk_embeds_with_its_entrys_title_not_just_its_token() {
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        let line = "aaaa bbbb cccc dddd eeee\n";
        // 120 lines x ~25 chars = ~3,000, comfortably past the production
        // CHUNK_CHARS of 2,048. The budget is not settable from here, so the
        // fixture has to be genuinely long; the guard below fails loudly if a
        // future budget change makes this fit in one chunk again.
        let body = format!(
            "## W-81 — choose a gate by its feedback latency\n\n{}",
            line.repeat(120)
        );
        let items = embed_queue_items(&cat, "a", None, &body, ChunkGrain::Chunk).unwrap();
        assert!(
            items.len() > 1,
            "fixture must split the entry; got {}",
            items.len()
        );

        let mid = &items[1];
        assert!(
            !mid.text.trim_start().starts_with("## "),
            "the second chunk must not open with a heading or the prefix arm is skipped: {:?}",
            &mid.text[..mid.text.len().min(40)]
        );
        assert!(
            mid.text
                .starts_with("W-81 — choose a gate by its feedback latency\n\n"),
            "a mid-entry chunk must carry its entry's TITLE — a bare `W-81` is an \
             opaque id no query can match: {:?}",
            &mid.text[..mid.text.len().min(80)]
        );
        // And the chunk that DOES open with its heading is left alone — it
        // already carries the title in its own content.
        assert!(
            items[0].text.trim_start().starts_with("## W-81 —"),
            "the heading-bearing chunk needs no prefix: {:?}",
            &items[0].text[..items[0].text.len().min(40)]
        );
    }

    /// A reused chunk row embeds with the CURRENT entry title, not the one it was
    /// first embedded under.
    ///
    /// The reuse key is `content_hash` — the chunk's own bytes — while the text
    /// that reaches the embedder is `{token} — {title}\n\n{content}`, three inputs
    /// of which the key covers one. That gap is real, and this test pins the
    /// reason it is currently harmless rather than the gap itself: `titles` is
    /// rebuilt from the CURRENT body on every call, so a stale title never reaches
    /// an `EmbedQueueItem` even when the row underneath it is reused verbatim.
    /// The day someone filters this queue against rows that already hold a vector
    /// — the obvious cost optimisation, and the one `replace_chunks`' own doc
    /// comment invites — that stops being true, and this is where it fails.
    ///
    /// LOAD-BEARING: the two headings are the SAME BYTE LENGTH (37 each), so the
    /// chunk boundary below them does not move and the mid-entry chunk's bytes are
    /// genuinely identical across the two calls. Retitle one to a different length
    /// and the row stops being reused — the `chunk_id` assertions below are what
    /// turn that into a failure instead of a silent loss of discrimination.
    #[test]
    fn a_reused_chunk_embeds_with_the_current_entry_title_not_the_stored_one() {
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        let tail = "aaaa bbbb cccc dddd eeee\n".repeat(120);
        let before = format!("## W-81 — choose a gate by its feedback latency\n\n{tail}");
        let after = format!("## W-81 — select a gate by its response latency\n\n{tail}");

        let first = embed_queue_items(&cat, "a", None, &before, ChunkGrain::Chunk).unwrap();
        assert!(
            first.len() > 1,
            "fixture must split the entry; got {}",
            first.len()
        );
        let second = embed_queue_items(&cat, "a", None, &after, ChunkGrain::Chunk).unwrap();
        assert_eq!(first.len(), second.len(), "the rename must not re-chunk");

        // Precondition, in BOTH directions: the heading-bearing chunk changed
        // (its bytes hold the title) and the mid-entry chunk did not (so it is
        // reused). Without the second assertion the fresh title below would be
        // fresh because the row was REBUILT, and the test would say nothing
        // about a reused row.
        assert_ne!(
            first[0].chunk_id, second[0].chunk_id,
            "the chunk holding the heading changed bytes; it must NOT be reused"
        );
        assert_eq!(
            first[1].chunk_id, second[1].chunk_id,
            "the mid-entry chunk's bytes are unchanged, so it must be REUSED — \
             otherwise this test is not about a reused row at all"
        );

        assert!(
            !second[1].text.trim_start().starts_with("## "),
            "the second chunk must not open with a heading or the prefix arm is skipped: {:?}",
            &second[1].text[..second[1].text.len().min(40)]
        );
        assert!(
            second[1]
                .text
                .starts_with("W-81 — select a gate by its response latency\n\n"),
            "a REUSED chunk must embed with the entry's CURRENT title, not the one \
             it was stored under: {:?}",
            &second[1].text[..second[1].text.len().min(80)]
        );
    }

    /// A write that fails part-way must leave the stored chunks exactly as they were.
    ///
    /// `replace_chunks` parks the shifted rows on negative ordinals (step 2) before it
    /// inserts the new ones (step 3). Inserting a section at the top shifts all three
    /// existing chunks, so the poisoned insert fails AFTER they were parked. With each
    /// statement its own commit that leaves them on `chunk_ix < 0`; inside one commit the
    /// failure rolls them back.
    #[test]
    fn a_chunk_write_that_fails_part_way_leaves_the_stored_chunks_as_they_were() {
        use crate::librarian::catalog::chunk::chunks_for;
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        let before = "## E-1 — a\n\nalpha\n\n## E-2 — b\n\nbeta\n\n## E-3 — c\n\ngamma\n";
        embed_queue_items(&cat, "a", None, before, ChunkGrain::Chunk).unwrap();
        let stored = chunks_for(&cat, "a").unwrap();
        assert!(
            stored.len() >= 3,
            "fixture must hold three shiftable chunks, got {}",
            stored.len()
        );

        cat.conn
            .execute_batch(
                "CREATE TRIGGER poison_chunk BEFORE INSERT ON artifact_chunk
                 WHEN NEW.content LIKE '%poison%'
                 BEGIN SELECT RAISE(ABORT, 'forced chunk insert failure'); END;",
            )
            .unwrap();
        let after = format!("## E-0 — new\n\npoison\n\n{before}");
        let err = embed_queue_items(&cat, "a", None, &after, ChunkGrain::Chunk);
        assert!(err.is_err(), "the poisoned insert must fail the write");

        let key = |rows: &[crate::librarian::derived::chunk::ChunkRow]| {
            rows.iter()
                .map(|r| (r.chunk_id.clone(), r.chunk_ix, r.content.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            key(&chunks_for(&cat, "a").unwrap()),
            key(&stored),
            "a failed write left the chunk rows changed (parked ordinals, deleted rows)"
        );
    }

    /// The commit wrapper must nest: a composite caller that already holds a transaction
    /// owns the outcome, and the chunk write must neither fail nor commit behind its back.
    #[test]
    fn a_chunk_write_inside_an_open_transaction_nests_and_follows_its_outcome() {
        use crate::librarian::catalog::chunk::chunks_for;
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        let outer = cat.conn.unchecked_transaction().unwrap();
        embed_queue_items(&cat, "a", None, "## E-1 — a\n\nalpha\n", ChunkGrain::Chunk)
            .expect("a nested chunk write must not fail on BEGIN-inside-a-transaction");
        assert!(!chunks_for(&cat, "a").unwrap().is_empty());
        drop(outer); // rollback
        assert!(
            chunks_for(&cat, "a").unwrap().is_empty(),
            "the outer rollback must undo the nested chunk write"
        );
    }

    #[test]
    fn the_project_flag_reaches_the_walk_and_decides_what_an_artifact_costs() {
        // Guarded site 2 of 2, and the one that matters most: whether the flag is
        // WIRED. Every other test in this change passes against an
        // `index_repo_sync` that never calls `ChunkGrain::resolve` at all —
        // which is how `ListFunctions` and `ListDocs` carried a green suite for
        // months while registered nowhere.
        //
        // The default is CHUNK since the grain comparison of 2026-09-03, so the
        // discriminating fixture is now the OPT-OUT.
        let body = "# Log\n\npreamble\n\n## W-1 — first\n\nalpha\n\n## W-2 — second\n\nbeta\n";

        let run = |opt_out: bool| -> usize {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            std::fs::create_dir_all(root.join("docs/trackers")).unwrap();
            std::fs::write(root.join("docs/trackers/log.md"), body).unwrap();
            if opt_out {
                std::fs::create_dir_all(root.join(".codescout")).unwrap();
                std::fs::write(
                    root.join(".codescout/project.toml"),
                    "[librarian]\nchunk_grain = false\n",
                )
                .unwrap();
            }
            let cat = Catalog::open_in_memory().unwrap();
            let rules = load_rules(
                "[[rule]]\nglob = \"**/docs/trackers/*.md\"\nkind = \"tracker\"\nstatus = \"active\"\n",
            )
            .unwrap();
            let ignore = globset::GlobSet::empty();
            let (report, queue) =
                index_repo_sync(&cat, &rules, root, &ignore, true, false, false).unwrap();
            assert_eq!(
                report.added, 1,
                "fixture must index exactly one artifact, or the queue length below \
                 is a statement about the walk rather than about the grain"
            );
            queue.len()
        };

        let default_cost = run(false);
        let opted_out_cost = run(true);
        assert!(
            default_cost >= 3,
            "default is ON: one vector per chunk (preamble + two entries), got {default_cost}"
        );
        assert_eq!(
            opted_out_cost, 1,
            "[librarian] chunk_grain = false must reach the walk: one vector for \
             the whole artifact"
        );
    }

    /// A working embedder for the backfill tests. Constant vector — the
    /// backfill's contract is *which rows it reaches*, never ranking. 768 dims
    /// because `artifact_vec_v2` is declared `FLOAT[768]` and sqlite-vec rejects
    /// anything else at INSERT, which is a loud failure and not a silent one.
    fn backfill_svc() -> crate::librarian::embedding::EmbeddingService {
        backfill_svc_at_dim(768)
    }

    fn backfill_svc_at_dim(dim: usize) -> crate::librarian::embedding::EmbeddingService {
        struct FixedEmbedder(usize);
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for FixedEmbedder {
            fn dimensions(&self) -> usize {
                self.0
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                Ok(texts
                    .iter()
                    .map(|_| {
                        let mut vector = vec![0.0; self.0];
                        vector[0] = 1.0;
                        vector
                    })
                    .collect())
            }
        }
        crate::librarian::embedding::EmbeddingService::new(std::sync::Arc::new(FixedEmbedder(dim)))
    }
    /// An embedder that refuses, every time, any text containing `marker`, and embeds the
    /// rest as `backfill_svc` does. The shape of a remote embedder that answers HTTP 4xx for
    /// one payload.
    fn backfill_rejecting_svc(
        marker: &'static str,
    ) -> crate::librarian::embedding::EmbeddingService {
        struct RejectingEmbedder(&'static str);
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for RejectingEmbedder {
            fn dimensions(&self) -> usize {
                768
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                if texts.iter().any(|t| t.contains(self.0)) {
                    anyhow::bail!("fixture embedder rejected the input");
                }
                Ok(texts
                    .iter()
                    .map(|_| {
                        let mut vector = vec![0.0; 768];
                        vector[0] = 1.0;
                        vector
                    })
                    .collect())
            }
        }
        crate::librarian::embedding::EmbeddingService::new(std::sync::Arc::new(RejectingEmbedder(
            marker,
        )))
    }

    fn backfill_recording_svc(
        declared_dim: usize,
        returned_dim: usize,
        seen: std::sync::Arc<parking_lot::Mutex<Vec<String>>>,
    ) -> crate::librarian::embedding::EmbeddingService {
        struct RecordingEmbedder {
            declared_dim: usize,
            returned_dim: usize,
            seen: std::sync::Arc<parking_lot::Mutex<Vec<String>>>,
        }
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for RecordingEmbedder {
            fn dimensions(&self) -> usize {
                self.declared_dim
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                self.seen
                    .lock()
                    .extend(texts.iter().map(|text| text.to_string()));
                Ok(texts
                    .iter()
                    .map(|_| {
                        let mut vector = vec![0.0; self.returned_dim];
                        vector[0] = 1.0;
                        vector
                    })
                    .collect())
            }
        }
        crate::librarian::embedding::EmbeddingService::new(std::sync::Arc::new(RecordingEmbedder {
            declared_dim,
            returned_dim,
            seen,
        }))
    }

    async fn check_backfill_preserves_stored_chunks_after_disk_change(change: &str) {
        use crate::librarian::catalog::chunk::chunks_for;
        let catalog = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("recovery.md");
        let body = format!(
            "## W-81 — choose a gate by its feedback latency\n\n{}",
            "aaaa bbbb cccc dddd eeee\n".repeat(120),
        );
        std::fs::write(&path, body).unwrap();
        index_repo_sync(
            &catalog.lock(),
            &md_rules(),
            root.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            true,
        )
        .unwrap();
        let initial = backfill_chunk_vectors_with(
            &catalog,
            &backfill_svc(),
            100,
            None,
            false,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        let (artifact_id, stored, healthy_blob) = {
            let cat = catalog.lock();
            let id: String = cat
                .conn
                .query_row("SELECT id FROM artifact", [], |r| r.get(0))
                .unwrap();
            let stored = chunks_for(&cat, &id).unwrap();
            assert!(stored.len() > 1, "fixture must have a mid-entry chunk");
            assert_eq!(initial.embedded, stored.len());
            assert!(!stored.last().unwrap().content.trim_start().starts_with('#'));
            cat.conn
                .execute(
                    "DELETE FROM artifact_vec_v2 WHERE id = ?1",
                    [&stored.last().unwrap().chunk_id],
                )
                .unwrap();
            let mut sentinel = vec![0.0f32; 768];
            sentinel[1] = 1.0;
            write_embeddings_v2_with(&cat, &[(stored[0].chunk_id.clone(), sentinel)], false)
                .unwrap();
            let blob: Vec<u8> = cat
                .conn
                .query_row(
                    "SELECT embedding FROM artifact_vec_v2 WHERE id = ?1",
                    [&stored[0].chunk_id],
                    |r| r.get(0),
                )
                .unwrap();
            (id, stored, blob)
        };
        match change {
            "content" => std::fs::write(
                &path,
                "## W-81 — an unrelated replacement title\n\nreplacement content\n",
            )
            .unwrap(),
            "grain" => {
                std::fs::create_dir(root.path().join(".codescout")).unwrap();
                std::fs::write(
                    root.path().join(".codescout/project.toml"),
                    "[librarian]\nchunk_grain = false\n",
                )
                .unwrap();
            }
            "absent" => std::fs::remove_file(&path).unwrap(),
            _ => panic!("unknown fixture change"),
        }
        let seen = std::sync::Arc::new(parking_lot::Mutex::new(Vec::new()));
        let retry = backfill_chunk_vectors_with(
            &catalog,
            &backfill_recording_svc(768, 768, seen.clone()),
            100,
            None,
            false,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        let cat = catalog.lock();
        assert_eq!(
            chunks_for(&cat, &artifact_id).unwrap(),
            stored,
            "backfill repairs persisted rows instead of re-chunking disk ({change})"
        );
        let after: Vec<u8> = cat
            .conn
            .query_row(
                "SELECT embedding FROM artifact_vec_v2 WHERE id = ?1",
                [&stored[0].chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            after, healthy_blob,
            "healthy vector must remain byte-identical ({change})"
        );
        assert_eq!(retry.artifacts, 1);
        assert_eq!(
            retry.embedded, 1,
            "only the missing stored chunk needs embedding ({change})"
        );
        assert_eq!(retry.missing_file, 0, "stored content needs no source file");
        let missing: i64 = cat.conn.query_row(
            "SELECT COUNT(*) FROM artifact_chunk c WHERE NOT EXISTS (SELECT 1 FROM artifact_vec_v2 v WHERE v.id = c.chunk_id)",
            [], |r| r.get(0),
        ).unwrap();
        assert_eq!(missing, 0);
        let observed = seen.lock();
        assert_eq!(observed.len(), 1);
        let expected_suffix = format!(
            "W-81 — choose a gate by its feedback latency\n\n{}",
            stored.last().unwrap().content,
        );
        assert!(
            observed[0].ends_with(&expected_suffix),
            "repair must embed the stored entry title and content: {:?}",
            observed[0]
        );
    }

    #[tokio::test]
    async fn backfill_preserves_stored_chunks_after_content_changes() {
        check_backfill_preserves_stored_chunks_after_disk_change("content").await;
    }

    #[tokio::test]
    async fn backfill_preserves_stored_chunks_after_grain_changes() {
        check_backfill_preserves_stored_chunks_after_disk_change("grain").await;
    }

    #[tokio::test]
    async fn backfill_preserves_stored_chunks_when_the_source_file_is_absent() {
        check_backfill_preserves_stored_chunks_after_disk_change("absent").await;
    }

    #[tokio::test]
    async fn backfill_probes_deferred_dimensions_and_counts_only_persisted_vectors() {
        let catalog = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("remote.md"), "# Remote\n\nstored body\n").unwrap();
        index_repo_sync(
            &catalog.lock(),
            &md_rules(),
            root.path(),
            &globset::GlobSet::empty(),
            true,
            false,
            false,
        )
        .unwrap();
        let seen = std::sync::Arc::new(parking_lot::Mutex::new(Vec::new()));
        let report = backfill_chunk_vectors_with(
            &catalog,
            &backfill_recording_svc(0, 768, seen.clone()),
            100,
            None,
            false,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(report.artifacts, 1);
        assert_eq!(
            report.embedded, 1,
            "the dimension probe is not a stored vector"
        );
        let observed = seen.lock();
        assert_eq!(
            observed.len(),
            2,
            "one preflight probe, then one stored chunk"
        );
        assert!(!observed[0].trim().is_empty());
        assert!(!observed[0].contains("stored body"));
        assert!(observed[1].contains("stored body"));
        let vectors: i64 = catalog
            .lock()
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |row| row.get(0))
            .unwrap();
        assert_eq!(vectors, 1);
    }

    #[tokio::test]
    async fn backfill_failed_or_empty_dimension_probe_preserves_catalog_state() {
        struct ProbeEmbedder {
            empty: bool,
            attempts: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        }
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for ProbeEmbedder {
            fn dimensions(&self) -> usize {
                0
            }
            async fn embed(&self, _texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                self.attempts
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if self.empty {
                    Ok(vec![Vec::new()])
                } else {
                    anyhow::bail!("remote probe unavailable")
                }
            }
        }
        let catalog = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("preserve.md"), "# Preserve\n\nbody\n").unwrap();
        index_repo_sync(
            &catalog.lock(),
            &md_rules(),
            root.path(),
            &globset::GlobSet::empty(),
            true,
            false,
            false,
        )
        .unwrap();
        let (id, chunks, vector_before) = {
            let cat = catalog.lock();
            let id: String = cat
                .conn
                .query_row("SELECT id FROM artifact", [], |row| row.get(0))
                .unwrap();
            let chunks = crate::librarian::catalog::chunk::chunks_for(&cat, &id).unwrap();
            write_embeddings_v2_with(&cat, &[(chunks[0].chunk_id.clone(), vec![0.5; 768])], false)
                .unwrap();
            crate::librarian::catalog::gc::set_meta(&cat.conn, BACKFILL_CURSOR, "19|sentinel")
                .unwrap();
            let vector: Vec<u8> = cat
                .conn
                .query_row("SELECT embedding FROM artifact_vec_v2", [], |row| {
                    row.get(0)
                })
                .unwrap();
            (id, chunks, vector)
        };
        for empty in [false, true] {
            let attempts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let svc = crate::librarian::embedding::EmbeddingService::new(std::sync::Arc::new(
                ProbeEmbedder {
                    empty,
                    attempts: attempts.clone(),
                },
            ));
            let error = backfill_chunk_vectors_with(
                &catalog,
                &svc,
                100,
                None,
                true,
                BackfillTarget::SqliteVec,
                &[],
            )
            .await
            .unwrap_err();
            assert_eq!(
                attempts.load(std::sync::atomic::Ordering::Relaxed),
                1,
                "unknown dimensions must be probed before being rejected"
            );
            assert!(
                error.to_string().contains(if empty {
                    "embedding dim is 0"
                } else {
                    "remote probe unavailable"
                }),
                "{error:#}"
            );
            let cat = catalog.lock();
            assert_eq!(
                crate::librarian::catalog::chunk::chunks_for(&cat, &id).unwrap(),
                chunks
            );
            let vector_after: Vec<u8> = cat
                .conn
                .query_row("SELECT embedding FROM artifact_vec_v2", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(vector_after, vector_before);
            assert_eq!(
                vec0_table_dim(&cat.conn, "artifact_vec_v2").unwrap(),
                Some(768)
            );
            assert_eq!(
                crate::librarian::catalog::gc::get_meta(&cat.conn, BACKFILL_CURSOR)
                    .unwrap()
                    .as_deref(),
                Some("19|sentinel")
            );
        }
    }

    #[tokio::test]
    async fn backfill_probes_deferred_dimensions_before_catalog_wide_migration() {
        check_backfill_dimension_failure_then_opted_in_retry(true, true).await;
    }

    #[tokio::test]
    async fn backfill_cursor_does_not_advance_when_vector_persistence_fails() {
        let catalog = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("write-failure.md"),
            "# Write failure\n\nbody\n",
        )
        .unwrap();
        index_repo_sync(
            &catalog.lock(),
            &md_rules(),
            root.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            true,
        )
        .unwrap();
        let seen = std::sync::Arc::new(parking_lot::Mutex::new(Vec::new()));
        let err = backfill_chunk_vectors_with(
            &catalog,
            &backfill_recording_svc(768, 767, seen.clone()),
            100,
            None,
            false,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap_err();
        assert!(
            err.to_string().contains("embedding dim mismatch"),
            "{err:#}"
        );
        assert_eq!(
            seen.lock().len(),
            1,
            "embedding completed before persistence failed"
        );
        {
            let cat = catalog.lock();
            let vectors: i64 = cat
                .conn
                .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |r| r.get(0))
                .unwrap();
            assert_eq!(vectors, 0);
            let cursor =
                crate::librarian::catalog::gc::get_meta(&cat.conn, BACKFILL_CURSOR).unwrap();
            assert!(
                cursor.as_deref().unwrap_or("").is_empty(),
                "failed vector persistence must not checkpoint the artifact: {cursor:?}"
            );
        }
        let retry = backfill_chunk_vectors_with(
            &catalog,
            &backfill_svc(),
            100,
            None,
            false,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(retry.embedded, 1);
    }

    fn md_rules() -> Vec<CompiledRule> {
        load_rules("[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n").unwrap()
    }

    /// **The backfill reaches artifacts with no chunk rows without a walk, and
    /// writes a vector PER CHUNK.**
    ///
    /// Reframed on 2026-09-04, and renamed from
    /// `the_backfill_embeds_what_the_indexer_permanently_refuses_to`. That premise —
    /// that the indexer refuses these artifacts forever — was true of the code and
    /// is now false: fix (b) in
    /// `docs/issues/archive/2026-09-02-indexer-stamps-content-seen-before-it-embeds.md`
    /// makes the embed decision read `artifact.embedded_sha256` instead of
    /// `content_unchanged`, so an ordinary run queues them too. Keeping the old
    /// name would have left a test whose NAME asserts a defect the tree no longer
    /// has, which is `IC-14` in miniature.
    ///
    /// **The backfill is not thereby redundant, and the closing control now says so
    /// in the other direction.** What it still does that no walk does: it pages a
    /// machine-global catalog by cursor, resumably, selecting on `NOT EXISTS
    /// artifact_chunk` rather than by walking one project root. What it no longer
    /// is, is the ONLY escape — worth knowing, because its own doc comment cites
    /// the unclosed ordering defect as the reason Task 11's swap stays blocked, and
    /// that reason is now discharged.
    ///
    /// One thing this test cannot see, noted rather than asserted:
    /// `write_embeddings_v2` writes `artifact_vec_v2` (sqlite-vec), so on a
    /// Qdrant-backed host the vectors it writes are inert. That is precisely why the
    /// backfill must NOT stamp `embedded_sha256` — stamping would claim
    /// embeddedness for vectors nothing reads, which is the very false claim fix
    /// (b) exists to remove.
    #[tokio::test]
    async fn the_backfill_embeds_artifacts_with_no_chunk_rows_without_a_walk() {
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let rules = md_rules();
        let ignore = globset::GlobSet::empty();
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(
            tmp.path().join("ledger.md"),
            "# L\n\nintro\n\n## W-1 — a\n\nalpha\n\n## W-2 — b\n\nbeta\n",
        )
        .unwrap();
        // NOTE: no `.codescout/project.toml` here, deliberately. Chunk grain is
        // the DEFAULT since the 2026-09-03 grain comparison, so the `>= 3`
        // assertion below rides on the default and this fixture needs nothing to
        // declare. It therefore no longer exercises `chunk_grain_for_file` in a
        // discriminating direction — that job moved to
        // `the_backfill_honours_a_projects_opt_out`, which supplies the opt-out
        // the resolver has to notice. Do not "restore" a config file here: it
        // would be inert, and an inert fixture that looks load-bearing is how a
        // test gets credited with coverage it does not provide.

        // Embeddings OFF only. That is what leaves an artifact row with no chunk
        // rows, which is the backfill's selection predicate. A second run with
        // embeddings ON would now queue it and write those rows, so the backfill
        // would correctly find nothing to do — that is the fix, not a fixture bug.
        index_repo_sync(&m.lock(), &rules, tmp.path(), &ignore, false, false, false).unwrap();

        let report = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(report.artifacts, 1);
        assert_eq!(report.skipped_empty, 0);
        assert_eq!(report.missing_file, 0);
        assert!(
            report.embedded >= 3,
            "the ledger has a preamble plus two entries; the backfill must write a \
         vector PER CHUNK, not one per artifact — got {}",
            report.embedded
        );

        let vecs: i64 = m
            .lock()
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            vecs as usize, report.embedded,
            "the report must not overstate what landed"
        );

        // The control, INVERTED by fix (b): an ordinary run now also queues this
        // artifact. It has chunk rows, so the hole is empty — but the backfill did
        // not stamp `embedded_sha256` (it cannot honestly, see above), so the
        // indexer still considers it unembedded and offers to do the work. That is
        // the correct reading on a Qdrant host, where the backfill's v2 vectors are
        // unreachable, and merely wasteful on a sqlite-vec one.
        let (after, q2) =
            index_repo_sync(&m.lock(), &rules, tmp.path(), &ignore, true, false, false).unwrap();
        assert_eq!(after.vectorless, Some(0), "the hole is empty");
        assert!(
            !q2.is_empty(),
            "an ordinary run no longer declines — the ORDERING defect is closed, so \
         a new artifact can no longer fall in"
        );
    }

    #[tokio::test]
    async fn backfill_retry_recovers_chunks_left_by_an_embedding_failure() {
        use crate::librarian::artifact_store::{ArtifactVectorStore, SqliteVecArtifactStore};

        struct FailingEmbedder;
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for FailingEmbedder {
            fn dimensions(&self) -> usize {
                768
            }
            async fn embed(&self, _texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                anyhow::bail!("fixture embedding failed");
            }
        }

        let catalog =
            std::sync::Arc::new(parking_lot::Mutex::new(Catalog::open_in_memory().unwrap()));
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("recovery.md");
        std::fs::write(&path, "# Recovery\n\nalpha\n\n## Second\n\nbeta\n").unwrap();
        index_repo_sync(
            &catalog.lock(),
            &md_rules(),
            root.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();

        let failing = crate::librarian::embedding::EmbeddingService::new(std::sync::Arc::new(
            FailingEmbedder,
        ));
        // A failed embed is reported and does not end the run: the run's other chunks still
        // get their turn, so one rejected chunk cannot starve the pages behind it.
        let failed = backfill_chunk_vectors(
            &catalog,
            &failing,
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(failed.embedded, 0);
        assert_eq!(failed.embed_failed, 2, "both chunks were attempted");
        assert_eq!(failed.embed_errors.len(), 2);
        assert!(failed
            .embed_errors
            .iter()
            .all(|e| e.contains("embed failed") && e.contains("fixture embedding failed")));
        {
            let cat = catalog.lock();
            let chunks: i64 = cat
                .conn
                .query_row("SELECT COUNT(*) FROM artifact_chunk", [], |row| row.get(0))
                .unwrap();
            let vectors: i64 = cat
                .conn
                .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |row| row.get(0))
                .unwrap();
            assert_eq!(chunks, 2, "the failed embed left both chunk rows");
            assert_eq!(vectors, 0, "neither chunk was durably embedded");
        }

        let retry = backfill_chunk_vectors(
            &catalog,
            &backfill_svc(),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            retry.artifacts, 1,
            "existing chunks must not hide a failed embed"
        );
        assert_eq!(retry.embedded, 2, "both missing vectors must be repaired");
        let mut query = vec![0.0; 768];
        query[0] = 1.0;
        let hits = SqliteVecArtifactStore::new(catalog.clone())
            .knn(None, &query, 10)
            .await
            .unwrap();
        assert_eq!(
            hits.len(),
            2,
            "a successful retry must restore actual search"
        );
        let cat = catalog.lock();
        for (chunk_id, _) in hits {
            let found: String = cat.conn.query_row(
                "SELECT a.abs_path FROM artifact a JOIN artifact_chunk c ON c.artifact_id = a.id WHERE c.chunk_id = ?1",
                [chunk_id], |row| row.get(0),
            ).unwrap();
            assert_eq!(found, crate::util::fs::to_forward_slash(&path));
        }
    }
    /// **One chunk the embedder always rejects must not block the artifacts after it.**
    /// `docs/issues/archive/2026-10-14-backfill-restarts-at-the-first-page-so-one-input-the-embedder-always-rejects-blocks-every-later-page.md`
    ///
    /// The rejected artifact sorts first and `batch` is 1, so it sits alone in page one: the
    /// shape in which every run used to stop at page one and write nothing behind it.
    #[tokio::test]
    async fn a_chunk_the_embedder_rejects_does_not_block_the_artifacts_after_it() {
        let catalog = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let root = tempfile::tempdir().unwrap();
        for (name, body) in [("first", "POISON"), ("second", "fine"), ("third", "fine")] {
            std::fs::write(
                root.path().join(format!("{name}.md")),
                format!("# {name}\n\n{body}\n"),
            )
            .unwrap();
        }
        index_repo_sync(
            &catalog.lock(),
            &md_rules(),
            root.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();
        {
            // Pin the walk order; the index stamps all three alike.
            let cat = catalog.lock();
            for (at, name) in ["first", "second", "third"].iter().enumerate() {
                cat.conn
                    .execute(
                        "UPDATE artifact SET updated_at = ?1 WHERE abs_path LIKE ?2",
                        rusqlite::params![1000 + at as i64, format!("%/{name}.md")],
                    )
                    .unwrap();
            }
        }

        let report = backfill_chunk_vectors(
            &catalog,
            &backfill_rejecting_svc("POISON"),
            1,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(report.artifacts, 3, "the walk must reach every page");
        assert_eq!(report.embed_failed, 1, "the one rejected chunk");
        let covered = |cat: &Catalog| -> Vec<String> {
            let mut stmt = cat
                .conn
                .prepare(
                    "SELECT DISTINCT a.abs_path FROM artifact a \
                 JOIN artifact_chunk c ON c.artifact_id = a.id \
                 JOIN artifact_vec_v2 v ON v.id = c.chunk_id ORDER BY a.abs_path",
                )
                .unwrap();
            stmt.query_map([], |r| r.get::<_, String>(0))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
        };
        let with_vectors = covered(&catalog.lock());
        assert_eq!(
            with_vectors.len(),
            2,
            "the two artifacts behind the rejected one must get vectors: {with_vectors:?}"
        );
        assert!(
            with_vectors.iter().all(|p| !p.ends_with("/first.md")),
            "the rejected artifact has no vector: {with_vectors:?}"
        );
        assert_eq!(
            report.embedded,
            catalog
                .lock()
                .conn
                .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |r| r
                    .get::<_, i64>(0))
                .unwrap() as usize,
            "the report must count what landed"
        );

        // The rejected artifact is retried, and only it: its chunk row has no vector, so the
        // gap arm selects it again, while the two healthy artifacts are not embedded twice.
        let again = backfill_chunk_vectors(
            &catalog,
            &backfill_rejecting_svc("POISON"),
            1,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(again.artifacts, 1);
        assert_eq!(again.embed_failed, 1);
        assert_eq!(again.embedded, 0);
    }

    /// **A rejected chunk keeps the vectors of its artifact's other chunks.** The failure is
    /// per chunk: dropping the artifact would re-embed the healthy chunk on every retry.
    #[tokio::test]
    async fn a_rejected_chunk_keeps_the_vectors_of_its_artifacts_other_chunks() {
        let catalog = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("mixed.md"),
            "# Mixed\n\nalpha\n\n## Second\n\nPOISON beta\n",
        )
        .unwrap();
        index_repo_sync(
            &catalog.lock(),
            &md_rules(),
            root.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();

        let report = backfill_chunk_vectors(
            &catalog,
            &backfill_rejecting_svc("POISON"),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(report.embedded, 1, "the healthy chunk is written");
        assert_eq!(report.embed_failed, 1, "the rejected chunk is counted");
        let vectors: i64 = catalog
            .lock()
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |r| r.get(0))
            .unwrap();
        assert_eq!(vectors, 1);

        let retry = backfill_chunk_vectors(
            &catalog,
            &backfill_svc(),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            retry.embedded, 1,
            "only the rejected chunk is embedded on the retry"
        );
        assert_eq!(retry.embed_failed, 0);
    }

    /// **The report names a failed chunk, and its sample stops at 20.** The count stays
    /// complete: a run that rejects 25 chunks says 25, and shows 20 of them.
    #[tokio::test]
    async fn the_report_names_a_failed_chunk_and_caps_its_sample() {
        let catalog = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let root = tempfile::tempdir().unwrap();
        for n in 0..25 {
            std::fs::write(
                root.path().join(format!("doc-{n:02}.md")),
                format!("# Doc {n}\n\nPOISON {n}\n"),
            )
            .unwrap();
        }
        index_repo_sync(
            &catalog.lock(),
            &md_rules(),
            root.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();

        let report = backfill_chunk_vectors(
            &catalog,
            &backfill_rejecting_svc("POISON"),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(report.embed_failed, 25, "the count is complete");
        assert_eq!(report.embed_errors.len(), 20, "the sample is capped");
        let cat = catalog.lock();
        for message in &report.embed_errors {
            let (chunk_id, error) = message
                .split_once(": embed failed: ")
                .unwrap_or_else(|| panic!("unexpected message shape: {message}"));
            assert!(error.contains("fixture embedder rejected the input"));
            let known: i64 = cat
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM artifact_chunk WHERE chunk_id = ?1",
                    [chunk_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(known, 1, "{chunk_id} must name a real chunk");
        }
    }

    #[tokio::test]
    async fn backfill_retry_repairs_vectors_before_a_legacy_cursor_without_reembedding_healthy_chunks(
    ) {
        let catalog = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("recovery.md"),
            "# Recovery\n\nalpha\n\n## Second\n\nbeta\n",
        )
        .unwrap();
        index_repo_sync(
            &catalog.lock(),
            &md_rules(),
            root.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();
        let first = backfill_chunk_vectors_with(
            &catalog,
            &backfill_svc(),
            100,
            None,
            false,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(first.embedded, 2);
        let (healthy_id, healthy_blob, chunks_before) =
            {
                let cat = catalog.lock();
                let ids: Vec<String> = cat
                    .conn
                    .prepare("SELECT chunk_id FROM artifact_chunk ORDER BY chunk_ix")
                    .unwrap()
                    .query_map([], |row| row.get(0))
                    .unwrap()
                    .collect::<rusqlite::Result<_>>()
                    .unwrap();
                cat.conn
                    .execute("DELETE FROM artifact_vec_v2 WHERE id = ?1", [&ids[0]])
                    .unwrap();
                let mut sentinel = vec![0.0f32; 768];
                sentinel[1] = 1.0;
                write_embeddings_v2_with(&cat, &[(ids[1].clone(), sentinel)], false).unwrap();
                let blob: Vec<u8> = cat
                    .conn
                    .query_row(
                        "SELECT embedding FROM artifact_vec_v2 WHERE id = ?1",
                        [&ids[1]],
                        |row| row.get(0),
                    )
                    .unwrap();
                let (updated, artifact_id): (i64, String) = cat.conn.query_row(
                "SELECT updated_at, id FROM artifact ORDER BY updated_at DESC, id DESC LIMIT 1", [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            ).unwrap();
                crate::librarian::catalog::gc::set_meta(
                    &cat.conn,
                    BACKFILL_CURSOR,
                    &format!("{updated}|{artifact_id}"),
                )
                .unwrap();
                let chunks: Vec<(String, String, String)> = cat.conn.prepare(
                "SELECT chunk_id, artifact_id, content FROM artifact_chunk ORDER BY chunk_ix",
            ).unwrap().query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).unwrap()
                .collect::<rusqlite::Result<_>>().unwrap();
                (ids[1].clone(), blob, chunks)
            };
        let retry = backfill_chunk_vectors_with(
            &catalog,
            &backfill_svc(),
            100,
            None,
            false,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            retry.artifacts, 1,
            "a legacy cursor must not conceal missing vectors"
        );
        assert_eq!(retry.embedded, 1, "repair only the missing chunk");
        let cat = catalog.lock();
        let healthy_after: Vec<u8> = cat
            .conn
            .query_row(
                "SELECT embedding FROM artifact_vec_v2 WHERE id = ?1",
                [healthy_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            healthy_after, healthy_blob,
            "a healthy vector must remain byte-identical"
        );
        let chunks_after: Vec<(String, String, String)> = cat
            .conn
            .prepare("SELECT chunk_id, artifact_id, content FROM artifact_chunk ORDER BY chunk_ix")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            chunks_after, chunks_before,
            "recovery preserves IDs and chunk contents"
        );
        let missing: i64 = cat.conn.query_row(
            "SELECT COUNT(*) FROM artifact_chunk c WHERE NOT EXISTS (SELECT 1 FROM artifact_vec_v2 v WHERE v.id = c.chunk_id)",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(missing, 0);
    }

    #[tokio::test]
    async fn backfill_cursor_never_passes_vectors_waiting_for_the_final_flush() {
        use crate::librarian::catalog::gc::get_meta;
        struct FailSecondEmbedder(std::sync::atomic::AtomicUsize);
        #[async_trait::async_trait]
        impl codescout_embed::Embedder for FailSecondEmbedder {
            fn dimensions(&self) -> usize {
                768
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
                if self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 {
                    // An embed failure no longer ends a run, so the second page fails at its
                    // WRITE instead: a wrong-width vector embeds, and the table refuses it.
                    return Ok(texts.iter().map(|_| vec![1.0; 3]).collect());
                }
                Ok(texts
                    .iter()
                    .map(|_| {
                        let mut vector = vec![0.0; 768];
                        vector[0] = 1.0;
                        vector
                    })
                    .collect())
            }
        }
        let catalog = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("a.md"), "# A\n\nalpha\n").unwrap();
        std::fs::write(root.path().join("b.md"), "# B\n\nbravo\n").unwrap();
        std::fs::write(root.path().join("absent.md"), "# Missing\n\nbody\n").unwrap();
        index_repo_sync(
            &catalog.lock(),
            &md_rules(),
            root.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();
        std::fs::remove_file(root.path().join("absent.md")).unwrap();
        {
            let cat = catalog.lock();
            cat.conn
                .execute("UPDATE artifact SET updated_at = 1", [])
                .unwrap();
            cat.conn
                .execute(
                    "UPDATE artifact SET updated_at = 0 WHERE abs_path = ?1",
                    [crate::util::fs::to_forward_slash(
                        &root.path().join("absent.md"),
                    )],
                )
                .unwrap();
        }
        // Three artifacts with page size two: the first page holds the missing file and one
        // real document, so it writes one vector and records its marker; the write of the
        // second fails.
        let svc = crate::librarian::embedding::EmbeddingService::new(std::sync::Arc::new(
            FailSecondEmbedder(std::sync::atomic::AtomicUsize::new(0)),
        ));
        let error = backfill_chunk_vectors_with(
            &catalog,
            &svc,
            2,
            None,
            false,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap_err();
        assert!(
            error.to_string().contains("dimension"),
            "the second page must fail at its write: {error:#}"
        );
        {
            let cat = catalog.lock();
            let cursor = get_meta(&cat.conn, BACKFILL_CURSOR)
                .unwrap()
                .unwrap_or_default();
            assert!(
                !cursor.is_empty(),
                "the first durable page has a checkpoint"
            );
            let id = cursor.split_once('|').unwrap().1;
            let vectors: i64 = cat.conn.query_row(
                    "SELECT COUNT(*) FROM artifact_chunk c JOIN artifact_vec_v2 v ON v.id = c.chunk_id WHERE c.artifact_id = ?1",
                    [id], |row| row.get(0),
                ).unwrap();
            assert_eq!(
                vectors, 1,
                "a checkpoint must never name an unwritten vector"
            );
        }
        let retry = backfill_chunk_vectors_with(
            &catalog,
            &backfill_svc(),
            2,
            None,
            false,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            retry.embedded, 1,
            "the completed first page must not be repeated"
        );
        let vectors: i64 = catalog
            .lock()
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |row| row.get(0))
            .unwrap();
        assert_eq!(vectors, 2);
    }

    async fn check_backfill_dimension_failure_then_opted_in_retry(
        seed_vectors: bool,
        deferred_dimensions: bool,
    ) {
        use crate::librarian::artifact_store::{ArtifactVectorStore, SqliteVecArtifactStore};
        let scratch = tempfile::tempdir().unwrap();
        let project = scratch.path().join("projects");
        std::fs::create_dir_all(project.join("a")).unwrap();
        std::fs::create_dir_all(project.join("b")).unwrap();
        let a_path = project.join("a/a.md");
        let b_path = project.join("b/b.md");
        std::fs::write(&a_path, "# A\n\nalpha\n").unwrap();
        std::fs::write(&b_path, "# B\n\nbravo\n").unwrap();
        let catalog = std::sync::Arc::new(parking_lot::Mutex::new(
            Catalog::open(&scratch.path().join("catalog.db")).unwrap(),
        ));
        let (artifacts_before, chunks_before) = {
            let cat = catalog.lock();
            index_repo_sync(
                &cat,
                &md_rules(),
                &project,
                &globset::GlobSet::empty(),
                true,
                false,
                false,
            )
            .unwrap();
            let mut statement = cat.conn.prepare(
                    "SELECT id, abs_path, status, title, created_at, updated_at FROM artifact ORDER BY id",
                ).unwrap();
            let artifacts: Vec<(String, String, String, Option<String>, i64, i64)> = statement
                .query_map([], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                })
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            let chunks: Vec<(String, String, String)> = cat
                .conn
                .prepare(
                    "SELECT chunk_id, artifact_id, content FROM artifact_chunk ORDER BY chunk_id",
                )
                .unwrap()
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            assert_eq!(artifacts.len(), 2);
            assert_eq!(chunks.len(), 2);
            if seed_vectors {
                for (chunk_id, _, _) in &chunks {
                    let mut vector = vec![0.0f32; 768];
                    vector[0] = 1.0;
                    write_embeddings_v2_with(&cat, &[(chunk_id.clone(), vector)], false).unwrap();
                }
            }
            (artifacts, chunks)
        };
        let svc = if deferred_dimensions {
            backfill_recording_svc(
                0,
                384,
                std::sync::Arc::new(parking_lot::Mutex::new(Vec::new())),
            )
        } else {
            backfill_svc_at_dim(384)
        };
        let error = backfill_chunk_vectors_with(
            &catalog,
            &svc,
            100,
            None,
            false,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap_err();
        assert!(
            error.to_string().contains("embedding dim mismatch"),
            "{error:#}"
        );
        {
            let cat = catalog.lock();
            assert_eq!(
                vec0_table_dim(&cat.conn, "artifact_vec_v2").unwrap(),
                Some(768)
            );
            let vectors: i64 = cat
                .conn
                .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |row| row.get(0))
                .unwrap();
            assert_eq!(
                vectors,
                if seed_vectors { 2 } else { 0 },
                "no opt-in means no vector destruction"
            );
        }
        let prefix = project.join("a").display().to_string();
        let scoped_error = backfill_chunk_vectors_with(
            &catalog,
            &svc,
            100,
            Some(&prefix),
            true,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap_err();
        assert!(
            scoped_error.to_string().contains("--all"),
            "a shared dimension change must require explicit catalog scope: {scoped_error:#}"
        );

        let retry = backfill_chunk_vectors_with(
            &catalog,
            &svc,
            100,
            None,
            true,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            retry.artifacts, 2,
            "both projects need recovery after a shared-table rebuild"
        );
        assert_eq!(
            retry.embedded, 2,
            "retry must not report success over an empty index"
        );
        {
            let cat = catalog.lock();
            assert_eq!(
                vec0_table_dim(&cat.conn, "artifact_vec_v2").unwrap(),
                Some(384)
            );
            let artifacts_after: Vec<(String, String, String, Option<String>, i64, i64)> = cat.conn.prepare(
                    "SELECT id, abs_path, status, title, created_at, updated_at FROM artifact ORDER BY id",
                ).unwrap().query_map([], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?,row.get(4)?,row.get(5)?)))
                    .unwrap().collect::<rusqlite::Result<_>>().unwrap();
            assert_eq!(
                artifacts_after, artifacts_before,
                "ordinary artifact metadata must survive"
            );
            let chunks_after: Vec<(String, String, String)> = cat
                .conn
                .prepare(
                    "SELECT chunk_id, artifact_id, content FROM artifact_chunk ORDER BY chunk_id",
                )
                .unwrap()
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            assert_eq!(
                chunks_after, chunks_before,
                "chunk IDs and text must survive"
            );
        }
        let mut query = vec![0.0; 384];
        query[0] = 1.0;
        let hits = SqliteVecArtifactStore::new(catalog.clone())
            .knn(None, &query, 10)
            .await
            .unwrap();
        let found: std::collections::HashSet<String> = {
            let cat = catalog.lock();
            hits.into_iter().map(|(id,_)| cat.conn.query_row(
                    "SELECT a.abs_path FROM artifact a JOIN artifact_chunk c ON c.artifact_id = a.id WHERE c.chunk_id = ?1",
                    [id], |row| row.get(0),
                ).unwrap()).collect()
        };
        assert_eq!(
            found,
            [
                crate::util::fs::to_forward_slash(&a_path),
                crate::util::fs::to_forward_slash(&b_path)
            ]
            .into_iter()
            .collect(),
            "search must work for both projects"
        );
        let backups: Vec<_> = std::fs::read_dir(scratch.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .contains(".pre-vec-v2-dim-bak.")
            })
            .collect();
        assert_eq!(
            backups.len(),
            1,
            "the destructive dimension change must be backed up"
        );
        let backup = Catalog::open(&backups[0]).unwrap();
        assert_eq!(
            vec0_table_dim(&backup.conn, "artifact_vec_v2").unwrap(),
            Some(768)
        );
        let count: i64 = backup
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |row| row.get(0))
            .unwrap();
        assert_eq!(
            count,
            if seed_vectors { 2 } else { 0 },
            "backup precedes the shared-table drop"
        );
        let again = backfill_chunk_vectors_with(
            &catalog,
            &svc,
            100,
            None,
            false,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(again.artifacts, 0);
        assert_eq!(again.embedded, 0);
    }

    #[tokio::test]
    async fn backfill_dimension_retry_recovers_existing_chunks_in_every_project() {
        check_backfill_dimension_failure_then_opted_in_retry(false, false).await;
    }

    #[tokio::test]
    async fn backfill_model_change_detects_an_already_populated_old_dimension() {
        check_backfill_dimension_failure_then_opted_in_retry(true, false).await;
    }
    /// A project-scoped run whose embedder changed dimension must name the command that can
    /// work in its FIRST refusal. The shared preflight answered before the scope guard ran and
    /// told a scoped caller to set the opt-in and retry; the retry then met the scope guard,
    /// which named `--all`. Two round trips, the first on advice that could not work.
    /// BUG docs/issues/archive/2026-10-14-backfill-dimension-refusal-tells-a-scoped-run-to-retry-a-command-the-scope-guard-refuses.md
    #[tokio::test]
    async fn a_scoped_dimension_change_names_the_catalog_wide_command_in_its_first_refusal() {
        let catalog = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("a.md"), "# A\n\nalpha\n").unwrap();
        index_repo_sync(
            &catalog.lock(),
            &md_rules(),
            root.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();
        // `open_in_memory` creates `artifact_vec_v2` at FLOAT[768]; this embedder returns 384.
        let prefix = root.path().display().to_string();
        let error = backfill_chunk_vectors_with(
            &catalog,
            &backfill_svc_at_dim(384),
            100,
            Some(&prefix),
            false,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap_err();
        let text = error.to_string();
        assert!(
            text.contains("--all") && text.contains(ARTIFACT_VEC_MIGRATE_ENV),
            "the first refusal must name the catalog-wide command and its opt-in: {error:#}"
        );
        assert_eq!(
            vec0_table_dim(&catalog.lock().conn, "artifact_vec_v2").unwrap(),
            Some(768),
            "a refusal changes no vectors"
        );
    }

    /// The backfill's per-file resolver, guarded in the direction that
    /// discriminates. `index_repo_sync` resolves the grain once from its walk
    /// root; `backfill_chunk_vectors` cannot, because it pages a machine-global
    /// catalog whose rows can span projects — so it walks up from each artifact's
    /// own path. With chunk grain now the default, only an OPT-OUT can show that
    /// walk happening: a resolver hard-wired to the default passes every other
    /// test in this file.
    #[tokio::test]
    async fn the_backfill_honours_a_projects_opt_out() {
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let rules = md_rules();
        let ignore = globset::GlobSet::empty();
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(
            tmp.path().join("ledger.md"),
            "# L\n\nintro\n\n## W-1 — a\n\nalpha\n\n## W-2 — b\n\nbeta\n",
        )
        .unwrap();
        // LOAD-BEARING: the whole point. Remove this file and the artifact is
        // chunked, `embedded` becomes >= 3, and the assertion below reds.
        std::fs::create_dir_all(tmp.path().join(".codescout")).unwrap();
        std::fs::write(
            tmp.path().join(".codescout/project.toml"),
            "[librarian]\nchunk_grain = false\n",
        )
        .unwrap();

        // Embeddings OFF only — that is what leaves an artifact row with no chunk
        // rows, the backfill's selection predicate.
        //
        // A second run with embeddings ON used to be here, to build the absorbing
        // state. Since fix (b) that run QUEUES the artifact and writes its chunk
        // rows, so the backfill would then select nothing and this test's own
        // `report.artifacts == 1` sanity assertion would red — which is how the
        // fix announced itself. The state this fixture needs is "no chunk rows",
        // and one embeddings-off run is the whole of it.
        index_repo_sync(&m.lock(), &rules, tmp.path(), &ignore, false, false, false).unwrap();

        let report = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(report.artifacts, 1, "sanity: one artifact was reached");
        assert_eq!(
            report.embedded, 1,
            "an opted-out project gets ONE vector for the whole artifact — a \
             resolver that ignored the file would write one per chunk"
        );
        let rows: i64 = m
            .lock()
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_chunk", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1, "and exactly one chunk row backs it");
    }

    /// An empty body and a missing file are different outcomes with different
    /// remedies, and a single `skipped` count would say the same word about both.
    /// Neither is an error, and neither may be counted as `embedded`.
    #[tokio::test]
    async fn a_blank_artifact_and_a_vanished_one_are_counted_apart() {
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let rules = md_rules();
        let ignore = globset::GlobSet::empty();
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(tmp.path().join("blank.md"), "---\ntitle: B\n---\n").unwrap();
        std::fs::write(tmp.path().join("gone.md"), "# G\n\nbody\n").unwrap();

        index_repo_sync(&m.lock(), &rules, tmp.path(), &ignore, false, false, false).unwrap();
        std::fs::remove_file(tmp.path().join("gone.md")).unwrap();

        let report = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(report.artifacts, 2);
        assert_eq!(report.embedded, 0, "neither had anything to embed");
        assert_eq!(report.skipped_empty, 1, "the blank one");
        assert_eq!(report.missing_file, 1, "the deleted one");
    }

    /// A scoped run touches only its own root, and leaves the rest of the catalog alone.
    ///
    /// **The defect this pins was invisible from the interface.** `backfill_chunk_vectors` had
    /// no scope parameter and its page query had no `abs_path` predicate, while the CLI wrapping
    /// it accepted `--project` and was naturally run from inside one repo. One catalog serves
    /// every project on a host, so a run invoked for 10 artifacts in one repo processed 2807
    /// across all of them (measured 2026-09-07). Nothing errored and no output named a scope.
    ///
    /// Two roots in one catalog is the minimum fixture that can express it: a single-root test
    /// passes identically whether the predicate is present or absent, which is why the original
    /// five tests here could not have caught this.
    #[tokio::test]
    async fn a_scoped_backfill_leaves_other_roots_untouched() {
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let rules = md_rules();
        let ignore = globset::GlobSet::empty();
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("projA")).unwrap();
        std::fs::create_dir_all(tmp.path().join("projB")).unwrap();
        std::fs::write(tmp.path().join("projA/a.md"), "# A\n\nalpha body\n").unwrap();
        std::fs::write(tmp.path().join("projB/b.md"), "# B\n\nbravo body\n").unwrap();

        index_repo_sync(&m.lock(), &rules, tmp.path(), &ignore, false, false, false).unwrap();
        // Induce the absorbing state for BOTH: chunk rows gone, content unchanged.
        m.lock()
            .conn
            .execute("DELETE FROM artifact_chunk", [])
            .unwrap();

        // Derive the prefix from what the catalog actually stored rather than from
        // `tmp.path()`: the indexer may canonicalize, and a prefix that silently matches
        // nothing would make this test pass for the wrong reason.
        let a_path: String = m
            .lock()
            .conn
            .query_row(
                "SELECT abs_path FROM artifact WHERE abs_path LIKE '%projA%' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .expect("projA artifact must be catalogued, or the fixture proves nothing");
        let a_dir = std::path::Path::new(&a_path).parent().unwrap();
        let prefix = a_dir.to_string_lossy().into_owned();

        let scoped = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            Some(&prefix),
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            scoped.artifacts, 1,
            "a scoped run must visit ONE artifact; visiting 2 means the path predicate is \
             absent and the walk is catalog-wide"
        );

        // The other root is still vectorless — the positive half. Asserting only on
        // `artifacts == 1` would be satisfied by a run that visited the WRONG one.
        let b_chunks: i64 = m
            .lock()
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_chunk c JOIN artifact a ON a.id = c.artifact_id \
                 WHERE a.abs_path LIKE '%projB%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(b_chunks, 0, "projB must be untouched by a projA-scoped run");

        // And an unscoped run still reaches it, so the scoping narrowed rather than broke.
        let wide = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            wide.artifacts, 1,
            "the catalog-wide run picks up the root the scoped one skipped"
        );
    }

    /// The scope is a PATH root, compared exactly. As `a.abs_path LIKE '<root>%'` it had no `/`
    /// boundary (`/x/app` also selected `/x/app2/..`), read `_` and `%` in the path as wildcards
    /// (`my_app` selected `myXapp`) and folded ASCII case (`MY_APP`), so a scoped run embedded a
    /// sibling project's artifacts and filed their vectors under the scoped project.
    /// docs/issues/archive/2026-10-18-the-remaining-like-prefix-sites-are-case-folded-or-unbounded-and-none-is-destructive-today.md
    #[tokio::test]
    async fn a_scoped_backfill_does_not_reach_a_sibling_whose_path_merely_matches_the_root() {
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let rules = md_rules();
        let ignore = globset::GlobSet::empty();
        let tmp = tempfile::TempDir::new().unwrap();
        for dir in ["my_app", "my_app2", "myXapp", "MY_APP"] {
            std::fs::create_dir_all(tmp.path().join(dir)).unwrap();
            std::fs::write(tmp.path().join(dir).join("a.md"), "# A\n\nalpha body\n").unwrap();
        }
        index_repo_sync(&m.lock(), &rules, tmp.path(), &ignore, false, false, false).unwrap();
        m.lock()
            .conn
            .execute("DELETE FROM artifact_chunk", [])
            .unwrap();
        // Derive the root from what the catalog stored (the indexer may canonicalize), so a scope
        // that matched nothing could not make this pass for the wrong reason.
        let stored: String = m
            .lock()
            .conn
            .query_row(
                "SELECT abs_path FROM artifact WHERE abs_path GLOB '*/my_app/a.md'",
                [],
                |r| r.get(0),
            )
            .expect("the my_app artifact must be catalogued");
        let root = std::path::Path::new(&stored).parent().unwrap();
        let scope = root.to_string_lossy().into_owned();

        let scoped = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            Some(&scope),
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();

        assert_eq!(
            scoped.artifacts, 1,
            "only the artifact under the root itself; more means a sibling's path matched it"
        );
        let embedded_paths: Vec<String> = {
            let cat = m.lock();
            let mut stmt = cat
                .conn
                .prepare(
                    "SELECT a.abs_path FROM artifact a \
                     WHERE EXISTS (SELECT 1 FROM artifact_chunk c WHERE c.artifact_id = a.id)",
                )
                .unwrap();
            stmt.query_map([], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert_eq!(embedded_paths, vec![stored], "and it is the right one");
    }

    /// A file that is present but not UTF-8 is `unreadable_encoding`, never `missing_file`.
    ///
    /// Reproduces the observed case rather than a synthetic one: a `.docx` carrying a `.md`
    /// extension (ZIP magic `PK\x03\x04`), which `read_to_string` rejects with
    /// `ErrorKind::InvalidData`. The old `Err(_)` arm counted it as `missing_file`, whose doc
    /// named `reindex` removal as the remedy — a repair that can never apply to a file that is
    /// on disk, so the count sat at 1 forever and `NOT EXISTS` re-selected the row every run.
    #[tokio::test]
    async fn a_present_non_utf8_file_is_not_counted_as_missing() {
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let rules = md_rules();
        let ignore = globset::GlobSet::empty();
        let tmp = tempfile::TempDir::new().unwrap();
        let binary = tmp.path().join("looks-like-markdown.md");
        std::fs::write(&binary, "# Real\n\nbody\n").unwrap();
        std::fs::write(tmp.path().join("gone.md"), "# G\n\nbody\n").unwrap();

        index_repo_sync(&m.lock(), &rules, tmp.path(), &ignore, false, false, false).unwrap();
        m.lock()
            .conn
            .execute("DELETE FROM artifact_chunk", [])
            .unwrap();

        // Now make it binary, keeping the row and the path. This is the real shape: the row
        // was catalogued while the bytes were readable, or by an earlier classifier.
        //
        // THE TRAILING `\xd2l` IS LOAD-BEARING — do not shorten this literal. The ZIP magic
        // and everything through `\xdf\xa4` is VALID UTF-8: `0xDF` opens a two-byte sequence
        // and `0xA4` is a legal continuation, decoding to U+07E4. A fixture truncated there
        // reads back fine, embeds normally, and this test passes while asserting nothing —
        // which is exactly what its first version did. Invalidity begins at `0xD2`, which
        // opens a sequence that `l` (0x6C) cannot continue: byte 16, matching the real
        // artifact this reproduces.
        std::fs::write(
            &binary,
            b"PK\x03\x04\x14\x00\x06\x00\x08\x00\x00\x00!\x00\xdf\xa4\xd2lZ\x01",
        )
        .unwrap();
        assert!(
            std::fs::read_to_string(&binary).is_err(),
            "fixture must be unreadable as UTF-8, or every assertion below is vacuous"
        );
        std::fs::remove_file(tmp.path().join("gone.md")).unwrap();

        let report = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();

        assert_eq!(
            report.unreadable_encoding, 1,
            "the present-but-binary file must land in its own counter"
        );
        assert_eq!(
            report.missing_file, 1,
            "and ONLY the genuinely deleted file may be called missing — this is the \
             discrimination: a single `Err(_)` arm reports 2 here, and both tests below \
             would still pass"
        );
        assert_eq!(report.unreadable_other, 0);
        assert_eq!(report.embedded, 0, "neither yielded a vector");
    }

    /// **A completed run must clear its cursor.** Parked at the end of the
    /// corpus, the next run's `updated_at > cursor` predicate skips any artifact
    /// that becomes vectorless later with an EARLIER timestamp — which is exactly
    /// what a re-formed hole looks like, since the trap is entered by content the
    /// walk considers old.
    ///
    /// This is the assertion a cursor-as-watermark implementation fails, and it
    /// fails SILENTLY: the second run returns `artifacts: 0, embedded: 0`, which
    /// reads as "nothing to do" rather than as a skip.
    #[tokio::test]
    async fn a_second_run_still_finds_an_artifact_that_fell_in_afterwards() {
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let rules = md_rules();
        let ignore = globset::GlobSet::empty();
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(tmp.path().join("a.md"), "# A\n\nalpha\n").unwrap();
        std::fs::write(tmp.path().join("b.md"), "# B\n\nbeta\n").unwrap();
        index_repo_sync(&m.lock(), &rules, tmp.path(), &ignore, false, false, false).unwrap();

        let first = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(first.artifacts, 2);
        assert!(first.embedded >= 2);

        // Both fall back in, keeping their ORIGINAL `updated_at` — behind
        // wherever a watermark cursor would have been parked.
        {
            let cat = m.lock();
            cat.conn.execute("DELETE FROM artifact_chunk", []).unwrap();
            cat.conn.execute("DELETE FROM artifact_vec_v2", []).unwrap();
        }

        let second = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            second.artifacts, 2,
            "a run that parks its cursor at the end of the corpus reports 0 here, and \
             0 reads as 'nothing to do' rather than as a skip"
        );
        assert!(second.embedded >= 2, "and it must actually re-embed them");
    }
    /// Chunk vectors of `id` that `artifact_vec_v2` holds.
    fn sqlite_vectors_of(cat: &Catalog, id: &str) -> i64 {
        cat.conn
            .query_row(
                "SELECT count(*) FROM artifact_chunk c WHERE c.artifact_id = ?1 \
                 AND EXISTS (SELECT 1 FROM artifact_vec_v2 v WHERE v.id = c.chunk_id)",
                [id],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn artifact_id_named(cat: &Catalog, file: &str) -> String {
        cat.conn
            .query_row(
                "SELECT id FROM artifact WHERE abs_path LIKE ?1",
                [format!("%/{file}")],
                |r| r.get(0),
            )
            .unwrap()
    }

    /// **A missing `artifact_vec_v2` row is a gap only for a process that searches that
    /// table.** A Qdrant process's `index_repo` writes through the store and leaves the
    /// table empty, so the gap arm selected every chunked artifact there — measured on the
    /// live catalog as 2,043 of 2,043 for this project, against 10 before `62177b8c`. The
    /// no-chunk arm must survive on Qdrant: `reembed=true` reaches existing chunk rows only,
    /// so creating them is the only way out of the no-chunk state.
    /// BUG docs/issues/archive/2026-10-14-backfill-vector-gap-selector-reads-sqlite-vec-coverage-on-a-host-that-searches-qdrant.md
    #[tokio::test]
    async fn a_qdrant_process_backfills_only_artifacts_with_no_chunk_rows() {
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(tmp.path().join("chunked.md"), "# Chunked\n\nalpha\n").unwrap();
        std::fs::write(tmp.path().join("bare.md"), "# Bare\n\nbeta\n").unwrap();
        index_repo_sync(
            &m.lock(),
            &md_rules(),
            tmp.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();
        // `chunked.md` gets chunk rows and no sqlite-vec vector: what a Qdrant reindex leaves.
        let (chunked, bare) = {
            let cat = m.lock();
            let chunked = artifact_id_named(&cat, "chunked.md");
            let content = std::fs::read_to_string(tmp.path().join("chunked.md")).unwrap();
            let queued =
                embed_queue_items(&cat, &chunked, None, &content, ChunkGrain::Chunk).unwrap();
            assert!(!queued.is_empty(), "the fixture needs a chunk row");
            assert_eq!(sqlite_vectors_of(&cat, &chunked), 0);
            (chunked, artifact_id_named(&cat, "bare.md"))
        };

        let store =
            crate::librarian::artifact_store::test_support::InMemoryArtifactStore::default();
        let project_id = tmp.path().to_string_lossy().into_owned();
        let prefix = project_id.clone();
        let qdrant = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            Some(&prefix),
            BackfillTarget::Store {
                store: &store,
                project_id: &project_id,
            },
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            qdrant.artifacts, 1,
            "only the artifact with no chunk rows: {qdrant:?}"
        );
        {
            let cat = m.lock();
            assert_eq!(
                sqlite_vectors_of(&cat, &chunked),
                0,
                "not this process's gap"
            );
            assert!(
                !crate::librarian::catalog::chunk::chunks_for(&cat, &bare)
                    .unwrap()
                    .is_empty(),
                "the no-chunk arm still gives the bare artifact its rows"
            );
        }

        // Control: the same gap IS one for a sqlite-vec process, so the store run above
        // skipped a real candidate rather than finding nothing. `bare.md` is a gap here too:
        // the store run filed its vectors in the store, never in `artifact_vec_v2`.
        let sqlite = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(sqlite.artifacts, 2, "{sqlite:?}");
        assert!(sqlite_vectors_of(&m.lock(), &chunked) > 0);
        assert!(sqlite_vectors_of(&m.lock(), &bare) > 0);
    }
    /// A backfill into a store other than sqlite-vec must write there. It always wrote into
    /// `artifact_vec_v2`, so on a Qdrant host an artifact gained chunk rows, and left the
    /// `vectorless` count, while the collection its search reads stayed empty.
    /// BUG docs/issues/archive/2026-10-14-on-a-qdrant-host-backfill-writes-its-vectors-to-sqlite-vec-and-clears-vectorless-without-a-searchable-vector.md
    #[tokio::test]
    async fn a_store_backfill_writes_its_vectors_to_the_store_and_not_to_artifact_vec_v2() {
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(tmp.path().join("bare.md"), "# Bare\n\nbeta\n").unwrap();
        index_repo_sync(
            &m.lock(),
            &md_rules(),
            tmp.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();
        let bare = artifact_id_named(&m.lock(), "bare.md");
        let store =
            crate::librarian::artifact_store::test_support::InMemoryArtifactStore::default();
        let project_id = tmp.path().to_string_lossy().into_owned();

        let report = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            Some(project_id.as_str()),
            BackfillTarget::Store {
                store: &store,
                project_id: &project_id,
            },
            &[],
        )
        .await
        .unwrap();

        let chunks = crate::librarian::catalog::chunk::chunks_for(&m.lock(), &bare)
            .unwrap()
            .len();
        assert!(chunks > 0, "the no-chunk arm gives the artifact its rows");
        assert_eq!(
            store.chunks_under(&bare),
            chunks,
            "every chunk's vector is in the store"
        );
        assert_eq!(
            store.project_ids(),
            vec![project_id.clone()],
            "filed under the scope's project, the collection its search reads"
        );
        assert_eq!(
            sqlite_vectors_of(&m.lock(), &bare),
            0,
            "nothing in the table this process does not search"
        );
        assert_eq!(report.embedded, chunks);
    }

    /// `artifact_vec_v2`'s dimension is no concern of a run that does not write it. Checked
    /// first, a stale table from an older model refused a store run outright, and with the
    /// opt-in set it would have dropped every project's sqlite-vec vectors for nothing.
    #[tokio::test]
    async fn a_store_backfill_does_not_check_artifact_vec_v2s_dimension() {
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(tmp.path().join("bare.md"), "# Bare\n\nbeta\n").unwrap();
        index_repo_sync(
            &m.lock(),
            &md_rules(),
            tmp.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();
        let bare = artifact_id_named(&m.lock(), "bare.md");
        let store =
            crate::librarian::artifact_store::test_support::InMemoryArtifactStore::default();
        let project_id = tmp.path().to_string_lossy().into_owned();

        // `open_in_memory` creates `artifact_vec_v2` at FLOAT[768]; this embedder returns 384.
        backfill_chunk_vectors_with(
            &m,
            &backfill_svc_at_dim(384),
            100,
            Some(project_id.as_str()),
            false,
            BackfillTarget::Store {
                store: &store,
                project_id: &project_id,
            },
            &[],
        )
        .await
        .unwrap();

        let chunk = crate::librarian::catalog::chunk::chunks_for(&m.lock(), &bare).unwrap()[0]
            .chunk_id
            .clone();
        assert_eq!(store.chunk(&chunk).map(|(_, v)| v.len()), Some(384));
        assert_eq!(
            vec0_table_dim(&m.lock().conn, "artifact_vec_v2").unwrap(),
            Some(768),
            "the table this run does not write is left as it was"
        );
    }
    /// One catalog-wide `Store` backfill, batch 100.
    async fn store_backfill(
        m: &parking_lot::Mutex<Catalog>,
        svc: &crate::librarian::embedding::EmbeddingService,
        store: &crate::librarian::artifact_store::test_support::InMemoryArtifactStore,
        project_id: &str,
    ) -> BackfillReport {
        backfill_chunk_vectors_with(
            m,
            svc,
            100,
            None,
            false,
            BackfillTarget::Store { store, project_id },
            &[],
        )
        .await
        .unwrap()
    }

    /// Writes `files` under a fresh directory and indexes them. The embedder is not involved,
    /// so no artifact has a chunk row afterwards.
    fn index_files(m: &parking_lot::Mutex<Catalog>, files: &[(&str, &str)]) -> tempfile::TempDir {
        let tmp = tempfile::TempDir::new().unwrap();
        for (name, body) in files {
            std::fs::write(tmp.path().join(name), body).unwrap();
        }
        index_repo_sync(
            &m.lock(),
            &md_rules(),
            tmp.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();
        tmp
    }

    /// **A chunk the embedder rejected is embedded by the next `Store` run.**
    /// `Store` selects only artifacts with no chunk rows, and a failed embed had already
    /// created them, so the artifact was never selected again: the second report read as a
    /// clean no-op while the chunk had no vector in the store search reads.
    /// BUG docs/issues/archive/2026-10-18-on-a-qdrant-host-backfill-never-retries-a-chunk-whose-embed-failed.md
    #[tokio::test]
    async fn a_store_run_retries_a_chunk_whose_embed_failed() {
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let tmp = index_files(&m, &[("bare.md", "# Bare\n\nbeta\n")]);
        let bare = artifact_id_named(&m.lock(), "bare.md");
        let store =
            crate::librarian::artifact_store::test_support::InMemoryArtifactStore::default();
        let project_id = tmp.path().to_string_lossy().into_owned();

        let first = store_backfill(&m, &backfill_rejecting_svc("beta"), &store, &project_id).await;
        assert_eq!(first.embed_failed, 1, "the fixture's one chunk is rejected");

        let again = store_backfill(&m, &backfill_svc_at_dim(768), &store, &project_id).await;
        assert_eq!(again.embedded, 1, "the second run must embed the chunk");
        let rows = crate::librarian::catalog::chunk::chunks_for(&m.lock(), &bare).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(
            store.chunk(&rows[0].chunk_id).is_some(),
            "the second run must embed the chunk the first run could not"
        );
    }

    /// **One rejected chunk leaves its artifact with neither rows nor vectors.**
    /// The chunk ids of a retry are new, so a vector that the first run stored for the
    /// artifact's healthy chunk would sit in the store under an id no catalog row names.
    #[tokio::test]
    async fn a_store_run_leaves_no_vector_behind_for_an_artifact_with_a_rejected_chunk() {
        use crate::librarian::catalog::chunk::chunks_for;
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let tmp = index_files(&m, &[("two.md", "# Two\n\nalpha\n\n## Second\n\nbeta\n")]);
        let two = artifact_id_named(&m.lock(), "two.md");
        let store =
            crate::librarian::artifact_store::test_support::InMemoryArtifactStore::default();
        let project_id = tmp.path().to_string_lossy().into_owned();

        let first = store_backfill(&m, &backfill_rejecting_svc("beta"), &store, &project_id).await;
        assert_eq!(first.embed_failed, 1, "only the `beta` chunk is rejected");
        assert_eq!(
            store.chunks_under(&two),
            0,
            "the healthy chunk's vector would be an orphan after the retry"
        );
        assert!(
            chunks_for(&m.lock(), &two).unwrap().is_empty(),
            "an artifact with a rejected chunk keeps no rows, so it is selected again"
        );

        let again = store_backfill(&m, &backfill_svc_at_dim(768), &store, &project_id).await;
        assert_eq!(again.embedded, 2, "the retry embeds both chunks");
        let rows = chunks_for(&m.lock(), &two).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| store.chunk(&r.chunk_id).is_some()));
        assert_eq!(store.chunks_under(&two), 2, "no vector outside the rows");
    }

    /// **A rejected chunk costs only its own artifact.**
    /// Guards the rollback: one that ran for every artifact of the page would delete the
    /// rows of the artifacts that embedded.
    #[tokio::test]
    async fn a_store_run_keeps_the_artifacts_whose_chunks_all_embedded() {
        use crate::librarian::catalog::chunk::chunks_for;
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let tmp = index_files(
            &m,
            &[
                ("bad.md", "# Bad\n\nbeta\n"),
                ("good.md", "# Good\n\nalpha\n"),
            ],
        );
        let (bad, good) = {
            let cat = m.lock();
            (
                artifact_id_named(&cat, "bad.md"),
                artifact_id_named(&cat, "good.md"),
            )
        };
        let store =
            crate::librarian::artifact_store::test_support::InMemoryArtifactStore::default();
        let project_id = tmp.path().to_string_lossy().into_owned();

        let report = store_backfill(&m, &backfill_rejecting_svc("beta"), &store, &project_id).await;
        assert_eq!(report.embed_failed, 1);
        assert_eq!(report.embedded, 1, "the good artifact's one chunk");

        let rows = chunks_for(&m.lock(), &good).unwrap();
        assert_eq!(rows.len(), 1, "the good artifact keeps its row");
        assert!(store.chunk(&rows[0].chunk_id).is_some());
        assert!(chunks_for(&m.lock(), &bad).unwrap().is_empty());
    }

    /// **A sqlite-vec run keeps the vectors that landed and embeds only the chunk that failed.**
    /// Its gap arm sees a row without a vector, so it needs no rollback; a rollback there would
    /// re-embed the healthy chunk too.
    #[tokio::test]
    async fn a_sqlite_vec_run_keeps_the_finished_chunks_of_an_artifact_with_a_rejected_chunk() {
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let _tmp = index_files(&m, &[("two.md", "# Two\n\nalpha\n\n## Second\n\nbeta\n")]);
        let vectors = |m: &parking_lot::Mutex<Catalog>| -> i64 {
            m.lock()
                .conn
                .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |r| r.get(0))
                .unwrap()
        };

        let first = backfill_chunk_vectors(
            &m,
            &backfill_rejecting_svc("beta"),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!((first.embedded, first.embed_failed), (1, 1));
        assert_eq!(vectors(&m), 1, "the healthy chunk's vector landed");

        let again = backfill_chunk_vectors(
            &m,
            &backfill_svc_at_dim(768),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(again.embedded, 1, "only the chunk without a vector");
        assert_eq!(vectors(&m), 2);
    }

    /// **A blank chunk never gets a vector, so lacking one does not mean it needs repair.**
    /// `embed_queue_from_chunks` drops whitespace-only rows; the gap arm counted them as
    /// missing, so a complete artifact was selected on every run and reported under
    /// `skipped_empty`. The live catalog holds 2,811 such rows (`''` in 2,782 of them).
    /// `\u{3000}\n` is here because SQLite's one-argument `trim()` strips spaces only, so a
    /// filter written with it keeps selecting that row.
    /// BUG docs/issues/archive/2026-10-14-backfill-reselects-whitespace-only-chunks-because-the-selector-and-the-embed-queue-disagree-on-blank.md
    #[tokio::test]
    async fn a_blank_chunk_without_a_vector_does_not_reselect_a_complete_artifact() {
        use crate::librarian::catalog::chunk::chunks_for;
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(
            tmp.path().join("done.md"),
            "# Done\n\nalpha\n\n## Second\n\ngamma\n\n## Third\n\ndelta\n",
        )
        .unwrap();
        std::fs::write(tmp.path().join("gap.md"), "# Gap\n\nbeta\n").unwrap();
        index_repo_sync(
            &m.lock(),
            &md_rules(),
            tmp.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();
        let first = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(first.artifacts, 2);
        {
            let cat = m.lock();
            let done = chunks_for(&cat, &artifact_id_named(&cat, "done.md")).unwrap();
            assert!(
                done.len() >= 3,
                "the fixture needs three chunks: {}",
                done.len()
            );
            for (row, blank) in done[1..3].iter().zip(["", "\u{3000}\n"]) {
                cat.conn
                    .execute(
                        "UPDATE artifact_chunk SET content = ?1 WHERE chunk_id = ?2",
                        [blank, row.chunk_id.as_str()],
                    )
                    .unwrap();
                cat.conn
                    .execute("DELETE FROM artifact_vec_v2 WHERE id = ?1", [&row.chunk_id])
                    .unwrap();
            }
            let gap = chunks_for(&cat, &artifact_id_named(&cat, "gap.md")).unwrap();
            cat.conn
                .execute(
                    "DELETE FROM artifact_vec_v2 WHERE id = ?1",
                    [&gap[0].chunk_id],
                )
                .unwrap();
        }

        let second = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            None,
            BackfillTarget::SqliteVec,
            &[],
        )
        .await
        .unwrap();
        assert_eq!(
            (second.artifacts, second.embedded, second.skipped_empty),
            (1, 1, 0),
            "only the real gap is visited: {second:?}"
        );
    }

    /// The SQL blank test and `str::trim` must strip the same characters, or a chunk the
    /// embed queue drops is still selected as missing (or the reverse).
    #[test]
    fn blank_chars_is_every_character_str_trim_strips() {
        let want: std::collections::BTreeSet<char> = (0..=0x10FFFF_u32)
            .filter_map(char::from_u32)
            .filter(|c| c.is_whitespace())
            .collect();
        let have: std::collections::BTreeSet<char> = BLANK_CHARS.chars().collect();
        assert_eq!(have, want);
        assert_eq!(
            BLANK_CHARS.chars().count(),
            want.len(),
            "no character twice"
        );
    }

    /// **A run with no embedder measures nothing, and an ordinary run afterwards
    /// escapes on its own.**
    ///
    /// Run 1 indexes with embeddings OFF: `file_sha256` is stamped and no vector is
    /// written. Run 2 turns embeddings ON, with both force levers false — exactly
    /// how `index_repo` calls it — and the artifact is queued.
    ///
    /// **This test's run-2 assertions INVERTED on 2026-09-04, and that inversion is
    /// the fix.** They previously read `q2.is_empty()` and `vectorless == Some(1)`
    /// with the comment *"this IS the trap"*: the embed decision consulted
    /// `content_unchanged`, which the unconditional row write had just made true,
    /// so no ordinary reindex would ever give this artifact a vector. It now
    /// consults `artifact.embedded_sha256` — written only by code that actually
    /// embedded — so a stamp from a non-embedding run no longer suppresses the
    /// embed. See fix (b) in
    /// `docs/issues/archive/2026-09-02-indexer-stamps-content-seen-before-it-embeds.md`.
    ///
    /// What the test still guards, and why it is kept rather than deleted:
    ///
    /// LOAD-BEARING that run 1 asserts `None` and not `Some(0)`. A run with
    /// embeddings off has measured nothing, and a bare `usize` would report `0` —
    /// indistinguishable from a clean corpus, which is the exact confusion the
    /// field exists to prevent. That half is untouched by fix (b) and is the
    /// reason `vectorless` is an `Option`.
    #[test]
    fn an_artifact_stamped_without_a_vector_is_counted_rather_than_silent() {
        let cat = Catalog::open_in_memory().unwrap();
        let rules = load_rules("[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n").unwrap();
        let ignore = globset::GlobSet::empty();
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(tmp.path().join("note.md"), "# Note\n\nbody\n").unwrap();

        // Run 1 — embeddings off. Stamps the content, writes no vector.
        let (r1, q1) =
            index_repo_sync(&cat, &rules, tmp.path(), &ignore, false, false, false).unwrap();
        assert_eq!(r1.added, 1);
        assert!(q1.is_empty(), "embeddings off must queue nothing");
        assert_eq!(
            r1.vectorless, None,
            "a run that did not want embeddings measured nothing, and must not report \
         a number that reads as a clean corpus"
        );

        // Run 2 — embeddings on, NO force levers. The row is unchanged on disk, but
        // it has never been embedded, and those are now different questions.
        let (r2, q2) =
            index_repo_sync(&cat, &rules, tmp.path(), &ignore, true, false, false).unwrap();
        assert_eq!(r2.unchanged, 1, "the row itself still needs no rewrite");
        assert!(
            !q2.is_empty(),
            "an ordinary run must queue content that no run has embedded — this is \
         the assertion that inverted, and gating it on `force_embed` alone is \
         what made the state absorbing, since `index_repo` passes false"
        );
        assert_eq!(
            r2.vectorless,
            Some(0),
            "queueing IS the escape, and the count says so: `embed_queue_items` writes \
         the chunk rows, so the artifact has left the absorbing state. Whether the \
         vector then lands is a separate, RECOVERABLE failure that `reindex` \
         reports through `embed_errors` — conflating the two would make a \
         transient embedder outage look permanent."
        );

        // Run 3 — `force_embed` still queues, and still matters: it is the lever for
        // re-embedding content that IS already stamped (a model or grain change),
        // which no amount of correct gating can detect from the hash alone.
        let (_r3, q3) =
            index_repo_sync(&cat, &rules, tmp.path(), &ignore, true, false, true).unwrap();
        assert!(
            !q3.is_empty(),
            "force_embed remains the escape hatch for already-embedded content"
        );
    }

    #[test]
    fn index_repo_sync_skips_linked_worktree() {
        let tmp = tempfile::TempDir::new().unwrap();
        let wt = tmp.path().join("wt");
        std::fs::create_dir_all(wt.join("docs")).unwrap();
        // .git as a FILE pointing into .../worktrees/<name> → linked worktree.
        std::fs::write(
            wt.join(".git"),
            format!(
                "gitdir: {}/main/.git/worktrees/feat\n",
                tmp.path().display()
            ),
        )
        .unwrap();
        std::fs::write(wt.join("docs/a.md"), "# a\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules: Vec<CompiledRule> = Vec::new();
        let ignore = globset::GlobSet::empty();
        let (report, queue) =
            index_repo_sync(&cat, &rules, &wt, &ignore, false, false, false).unwrap();
        assert_eq!(report.added, 0, "a linked worktree must not be indexed");
        assert!(queue.is_empty());
        let n: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "no artifact rows created for the worktree");
    }
    #[test]
    fn index_repo_sync_says_why_it_skipped_a_linked_worktree() {
        // The skip above is deliberate, but it used to be silent: the report was all zeros, the
        // same bytes as an empty root, and the reason reached only `tracing::warn!`
        // (f4f0929b). The report itself must now carry it, naming where the files ARE indexed.
        let tmp = tempfile::TempDir::new().unwrap();
        let main = tmp.path().join("main");
        let wt = tmp.path().join("wt");
        std::fs::create_dir_all(wt.join("docs")).unwrap();
        std::fs::create_dir_all(main.join(".git/worktrees/feat")).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}/.git/worktrees/feat\n", main.display()),
        )
        .unwrap();
        std::fs::write(wt.join("docs/a.md"), "# a\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules: Vec<CompiledRule> = Vec::new();
        let ignore = globset::GlobSet::empty();
        let (report, _) = index_repo_sync(&cat, &rules, &wt, &ignore, false, false, false).unwrap();
        let why = report.skipped.expect("a skipped root must say so");
        assert!(
            why.contains("linked git worktree"),
            "the reason should name what was detected: {why}"
        );
        assert!(
            why.contains(&main.display().to_string()),
            "the reason should name where the files are indexed instead: {why}"
        );

        // Control, and the guard against the opposite change: an ordinary root that was walked
        // reports no skip, or a reason attached to every report would satisfy the above.
        let plain = tmp.path().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        std::fs::write(plain.join("a.md"), "# a\n").unwrap();
        let (walked, _) =
            index_repo_sync(&cat, &rules, &plain, &ignore, false, false, false).unwrap();
        assert_eq!(walked.skipped, None);
        assert_eq!(walked.added, 1, "the control root really was walked");
    }

    #[test]
    fn index_removes_deleted_files() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(root.join("docs/specs/a.md"), "# a\n").unwrap();
        std::fs::write(root.join("docs/specs/b.md"), "# b\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();

        let (r1, _) = index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();
        assert_eq!(r1.added, 2);

        std::fs::remove_file(root.join("docs/specs/b.md")).unwrap();
        let (r2, _) = index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();
        assert_eq!(r2.removed, 1);
    }

    #[test]
    fn index_does_not_delete_still_existing_file_newly_matched_by_ignore() {
        // Found live (2026-07-07) debugging Mercury BOM's "reindex succeeds
        // but find/get come back empty": a `.git/info/exclude` entry for
        // docs/trackers/ made the walker (standard_filters) silently skip
        // that whole directory, and the orphan-cleanup then deleted every
        // row under it on every reindex, purely because it was "not seen in
        // this walk" — even though the files were sitting right there on
        // disk. A file must survive reindex as long as it still exists,
        // regardless of WHY the walker didn't visit it this pass.
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/trackers")).unwrap();
        std::fs::write(root.join("docs/trackers/a.md"), "# a\nbody\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/trackers/*.md\"\nkind = \"tracker\"\n",
        )
        .unwrap();

        // Pass 1: no ignore rule yet — the file gets indexed normally.
        let no_ignore = globset::GlobSet::empty();
        let (r1, _) = index_repo_sync(&cat, &rules, root, &no_ignore, false, false, false).unwrap();
        assert_eq!(r1.added, 1);
        let id = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/trackers/a.md"));
        assert!(crate::librarian::catalog::artifact::get(&cat, &id)
            .unwrap()
            .is_some());

        // Pass 2: an ignore rule now matches the SAME file (simulating a
        // .git/info/exclude entry the standard_filters walker would also
        // respect) — the file is not walked this pass, but it still exists
        // on disk. Its row must survive.
        let now_ignored =
            crate::librarian::workspace::compile_ignore(&["**/docs/trackers/**".to_string()])
                .unwrap();
        let (r2, _) =
            index_repo_sync(&cat, &rules, root, &now_ignored, false, false, false).unwrap();
        assert_eq!(
            r2.removed, 0,
            "a file that still exists must not be deleted just because this \
             walk didn't visit it"
        );
        assert!(
            crate::librarian::catalog::artifact::get(&cat, &id)
                .unwrap()
                .is_some(),
            "row for the still-existing, now-ignored file must survive"
        );
    }

    #[test]
    fn force_include_recovers_files_hidden_by_gitignore() {
        // Companion to the orphan-cleanup fix above: that fix stops
        // deletion, but the walker still never VISITS an ignored
        // directory, so a never-before-indexed file under it stays
        // invisible forever without an explicit opt-in. `[ignored_paths]
        // force_include` in `.codescout/project.toml` is that opt-in —
        // this proves it actually works end to end (config → walk →
        // catalog row), not just that it's a no-op key some other
        // session assumed existed (Mercury BOM's project.toml already had
        // it, silently doing nothing, before this feature existed).
        //
        // Uses a plain `.ignore` file (the `ignore` crate's own,
        // git-independent ignore mechanism) rather than `.gitignore` /
        // `.git/info/exclude` — those require an actual `.git` directory
        // to be detected before `WalkBuilder` will honor them, which
        // `.ignore` does not. The real Mercury BOM bug used
        // `.git/info/exclude`; the earlier
        // `index_does_not_delete_still_existing_file_newly_matched_by_ignore`
        // test already covers that specific mechanism via a custom deny
        // globset. This test only needs SOME walker-level exclusion that
        // is independent of the `ignore: &GlobSet` deny-list parameter
        // (force_include candidates are still filtered by that param —
        // see `index_repo_sync` — so it can't double as the "hidden"
        // mechanism here).
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/trackers")).unwrap();
        std::fs::write(root.join("docs/trackers/a.md"), "# a\nbody\n").unwrap();
        std::fs::write(root.join(".ignore"), "docs/trackers/\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules("").unwrap();
        let no_ignore = globset::GlobSet::empty();

        // Baseline: no project.toml at all — the .ignore'd file is
        // never walked, so it's never indexed in the first place.
        let (r1, _) = index_repo_sync(&cat, &rules, root, &no_ignore, false, false, false).unwrap();
        assert_eq!(
            r1.added, 0,
            "ignore'd file must be invisible without force_include"
        );

        // Opt in via project.toml — same shape as Mercury BOM's existing
        // (previously inert) config.
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(
            root.join(".codescout").join("project.toml"),
            "[ignored_paths]\nforce_include = [\"docs/trackers\", \"docs/trackers/**\"]\n",
        )
        .unwrap();

        let (r2, _) = index_repo_sync(&cat, &rules, root, &no_ignore, false, false, false).unwrap();
        assert_eq!(r2.added, 1, "force_include must recover the ignore'd file");
        let id = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/trackers/a.md"));
        assert!(crate::librarian::catalog::artifact::get(&cat, &id)
            .unwrap()
            .is_some());
    }

    #[test]
    fn reindex_refreshes_stale_metadata() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        let path = root.join("docs/specs/a.md");
        std::fs::write(&path, "---\ntitle: Original\n---\nbody\n").unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();
        index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();
        let id = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/a.md"));

        // 1. Baseline
        let before = crate::librarian::catalog::artifact::get(&cat, &id)
            .unwrap()
            .unwrap();
        assert_eq!(before.title.as_deref(), Some("Original"));

        // 2. Mutate file on disk (NOT via our API).
        std::fs::write(&path, "---\ntitle: Updated\n---\nbody\n").unwrap();

        // 3. Assert stale.
        let stale = crate::librarian::catalog::artifact::get(&cat, &id)
            .unwrap()
            .unwrap();
        assert_eq!(
            stale.title.as_deref(),
            Some("Original"),
            "must be stale before reindex"
        );

        // 4. Reindex.
        index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();

        // 5. Fresh.
        let fresh = crate::librarian::catalog::artifact::get(&cat, &id)
            .unwrap()
            .unwrap();
        assert_eq!(fresh.title.as_deref(), Some("Updated"));
    }

    // FINDING C ANNOTATION (post-Task-6): this fixture's body has no blank line
    // after the frontmatter, so it happens to yield exactly one chunk — the
    // `count == 1` assertion below passes for that reason, not because
    // embed_queue_items/write_embeddings_v2 only ever produce one vector per
    // artifact. It does NOT cover a multi-chunk body; on one, this test would
    // fail for the wrong reason (a real N-to-1 regression looks identical to
    // this passing for the right reason). Task 7/8 own re-pointing this area.
    #[tokio::test]
    async fn embeds_artifact_into_vec_table() {
        use crate::librarian::embedding::EmbeddingService;
        use async_trait::async_trait;
        use codescout_embed::{Embedder, Embedding};
        use std::sync::Arc;

        struct MockEmbedder;

        #[async_trait]
        impl Embedder for MockEmbedder {
            fn dimensions(&self) -> usize {
                768
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Embedding>> {
                Ok(texts.iter().map(|_| vec![0.1f32; 768]).collect())
            }
        }

        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(
            root.join("docs/specs/a.md"),
            "---\ntitle: Test\n---\n# Body\n\nSome content.\n",
        )
        .unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();

        let svc = EmbeddingService::new(Arc::new(MockEmbedder));

        // Phase 1: sync walk
        let (report, embed_queue) =
            index_repo_sync(&cat, &rules, root, &ignore, true, false, false).unwrap();
        assert_eq!(report.added, 1);

        // Phase 2: embed
        let mut computed: Vec<(String, Vec<f32>)> = Vec::new();
        for item in &embed_queue {
            let vec = svc
                .embed_artifact(item.title.as_deref(), &item.text)
                .await
                .unwrap();
            computed.push((item.chunk_id.clone(), vec));
        }

        // Phase 3: write
        write_embeddings_v2_with(&cat, &computed, false).unwrap();

        let count: i64 = cat
            .conn
            .query_row("SELECT count(*) FROM artifact_vec_v2", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1, "embedding should be written to artifact_vec_v2");
    }

    #[test]
    fn rule_change_reclassifies_existing_rows_without_content_change() {
        // BUG-046: reindex after rule change must update kind/status on rows
        // whose content (SHA) did not change.
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/trackers")).unwrap();
        let path = root.join("docs/trackers/foo.md");
        std::fs::write(&path, "# Foo\nbody\n").unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let ignore = globset::GlobSet::empty();
        let id = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/trackers/foo.md"));

        // 1. Index with no matching rules → kind=unknown.
        let no_rules = crate::librarian::classify::load_rules("").unwrap();
        index_repo_sync(&cat, &no_rules, root, &ignore, false, false, false).unwrap();
        let before = crate::librarian::catalog::artifact::get(&cat, &id)
            .unwrap()
            .unwrap();
        assert_eq!(before.kind, "unknown");
        assert_eq!(before.status, "unknown");

        // 2. Sanity: row still unknown without reindex.
        let stale = crate::librarian::catalog::artifact::get(&cat, &id)
            .unwrap()
            .unwrap();
        assert_eq!(stale.kind, "unknown", "must be stale before reindex");

        // 3. Add rule that matches; content unchanged so SHA matches.
        let with_rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/trackers/*.md\"\nkind = \"tracker\"\nstatus = \"active\"\n",
        )
        .unwrap();
        index_repo_sync(&cat, &with_rules, root, &ignore, false, false, false).unwrap();

        // 4. Row must be reclassified.
        let after = crate::librarian::catalog::artifact::get(&cat, &id)
            .unwrap()
            .unwrap();
        assert_eq!(after.kind, "tracker");
        assert_eq!(after.status, "active");
    }

    #[test]
    fn write_embeddings_v2_is_idempotent_on_same_id() {
        // BUG-045: re-embedding a chunk must not fail on the vec0 primary key,
        // which does not honor INSERT OR REPLACE.
        let cat = Catalog::open_in_memory().unwrap();
        write_embeddings_v2_with(&cat, &[("c1".into(), vec![0.1f32; 768])], false).unwrap();
        // Second write with same id must succeed (replace, not error).
        write_embeddings_v2_with(&cat, &[("c1".into(), vec![0.2f32; 768])], false).unwrap();

        let count: i64 = cat
            .conn
            .query_row("SELECT count(*) FROM artifact_vec_v2", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1, "second write must replace, not duplicate");
        // The count alone is satisfied by a writer that skips an id it already
        // holds; only the stored VALUE tells replace from keep-the-first.
        let blob: Vec<u8> = cat
            .conn
            .query_row(
                "SELECT embedding FROM artifact_vec_v2 WHERE id = 'c1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let expected: Vec<u8> = [0.2f32; 768].iter().flat_map(|f| f.to_le_bytes()).collect();
        assert_eq!(
            blob, expected,
            "the second write's vector must be the one stored"
        );
    }

    /// The env value → opt-in mapping, tested as a pure function so no test in
    /// this module mutates process-global env. `set_var` in a concurrently-run
    /// test is the UB that `a656f8cec220d347` removed project-wide; see
    /// `docs/issues/archive/2026-07-27-embedder-batch-env-test-race-reintroduces-fixed-ub.md`.
    #[test]
    fn migrate_opt_in_requires_exactly_one() {
        assert!(migrate_opt_in(Some("1")));
        assert!(!migrate_opt_in(None), "unset must not opt in");
        assert!(!migrate_opt_in(Some("0")));
        assert!(
            !migrate_opt_in(Some("true")),
            "only the literal \"1\" opts into a destructive rebuild"
        );
        assert!(!migrate_opt_in(Some("")));
    }

    #[test]
    fn index_repo_sync_force_embed_requeues_unchanged_content() {
        // Without force_embed, ALREADY-EMBEDDED content does not re-enter the embed
        // queue even when want_embeddings=true — the "embeddings were just
        // enabled/reconfigured for an already-indexed project" gap `force_embed`
        // exists to close.
        //
        // The predicate under test changed on 2026-09-04 and the difference is the
        // point. This test used to index once with no embedder and then assert an
        // empty queue, calling the content "unchanged" — but content stamped by a
        // run that never embedded it is not "already embedded", it is content with
        // NO VECTOR, and declining to queue it is the absorbing trap in
        // docs/issues/archive/2026-09-02-indexer-stamps-content-seen-before-it-embeds.md.
        // The assertion was true of the code and wrong about the world.
        //
        // So the setup now establishes the state the assertion NAMES: a completed
        // embed, stamped the way the drain stamps it. The guarantee this test
        // protects — no pointless re-embedding of content that already has vectors
        // — is unchanged and still asserted; only its premise is now real. The
        // un-stamped case it used to cover by accident has its own test,
        // `index_repo_sync_embeds_content_stamped_by_a_run_that_did_not_embed_it`.
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(root.join("docs/specs/a.md"), "# a\nbody\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();

        // First pass: index without embeddings (simulates "already indexed
        // before embeddings were configured").
        let (r1, q1) = index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();
        assert_eq!(r1.added, 1);
        assert!(q1.is_empty());

        // Stand in for a drain that succeeded: every chunk landed, so the artifact
        // is stamped with the content that was embedded. This is what the real
        // drain does in `reindex.rs`, and without it the file below has no vector.
        let id = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/a.md"));
        let sha = crate::librarian::catalog::artifact::get(&cat, &id)
            .unwrap()
            .expect("row must exist after the first pass")
            .file_sha256;
        crate::librarian::catalog::artifact::set_embedded_sha256(&cat, &id, &sha).unwrap();

        // Second pass: embeddings now wanted, force_rewalk=true (bypasses the
        // unchanged-row skip), but force_embed=false — the content is unchanged on
        // disk AND already embedded, so it must NOT be queued.
        let (r2, q2) = index_repo_sync(&cat, &rules, root, &ignore, true, true, false).unwrap();
        assert_eq!(r2.updated, 1, "force_rewalk must still process the row");
        assert!(
            q2.is_empty(),
            "already-embedded content must not be queued without force_embed"
        );

        // Third pass: force_embed=true must queue it despite unchanged, embedded
        // content — the lever overrides the stamp, which is what makes it an
        // escape hatch rather than an optimisation.
        let (r3, q3) = index_repo_sync(&cat, &rules, root, &ignore, true, true, true).unwrap();
        assert_eq!(r3.updated, 1);
        assert_eq!(
            q3.len(),
            1,
            "force_embed must queue unchanged content for re-embedding"
        );
    }

    #[test]
    fn index_repo_sync_force_embed_alone_requeues_without_force_rewalk() {
        // Regression: `force_embed` is documented as an INDEPENDENT lever —
        // "the separate, explicit lever for 'queue this file for embedding even
        // though its content hash is unchanged'". It was in fact reachable only
        // when `force_rewalk` was also set, because the unchanged-row
        // early-return `continue`d before the embed-queue branch ever ran.
        //
        // The sibling test above passes force_rewalk=true in every pass, so it
        // proved force_embed works GIVEN force_rewalk and never covered the
        // combination the `reindex(reembed=true)` tool call actually produces.
        // See docs/issues/archive/2026-07-25-reindex-reembed-noop-without-force.md.
        //
        // The final pass's premise was corrected on 2026-09-04 for the reason given
        // in the sibling test: returning a queue is not the same event as draining
        // it, so after pass two the content still has no vector and an ordinary run
        // must queue it. The no-op this pass protects is real, but it is a no-op
        // over ALREADY-EMBEDDED content, so the stamp has to exist for the
        // assertion to mean what it says.
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(root.join("docs/specs/a.md"), "# a\nbody\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();

        // Already indexed, embeddings were not configured at the time.
        let (r1, q1) = index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();
        assert_eq!(r1.added, 1);
        assert!(q1.is_empty());

        // force_embed=true, force_rewalk=FALSE — exactly what
        // `librarian(reindex, reembed=true)` passes. The row itself genuinely
        // needs no rewrite, so it must still be reported `unchanged`; the file
        // must nevertheless be queued for embedding.
        let (r2, q2) = index_repo_sync(&cat, &rules, root, &ignore, true, false, true).unwrap();
        assert_eq!(
            q2.len(),
            1,
            "force_embed alone must queue unchanged content — it is documented \
         as independent of force_rewalk"
        );
        assert_eq!(
            r2.unchanged, 1,
            "a re-embed pass must not claim the row was updated — nothing about \
         the row changed, only its vector needs recomputing"
        );
        assert_eq!(r2.updated, 0);

        // Stand in for the drain completing on that queue. Until this happens the
        // chunks have no vectors, and pass three below SHOULD re-queue them —
        // covered by `index_repo_sync_embeds_content_stamped_by_a_run_that_did_not_embed_it`.
        let id = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/a.md"));
        let sha = crate::librarian::catalog::artifact::get(&cat, &id)
            .unwrap()
            .expect("row must exist")
            .file_sha256;
        crate::librarian::catalog::artifact::set_embedded_sha256(&cat, &id, &sha).unwrap();

        // Neither flag, and the content is now genuinely embedded: a true no-op.
        let (r3, q3) = index_repo_sync(&cat, &rules, root, &ignore, true, false, false).unwrap();
        assert!(
            q3.is_empty(),
            "no flags and already embedded: content must not be re-queued"
        );
        assert_eq!(r3.unchanged, 1);
    }
    /// Content stamped by a run that did not embed it must still be embeddable by
    /// an ORDINARY run — no force levers.
    ///
    /// This is the un-forced path, and until this test it had no coverage at all.
    /// The two sibling tests above both pass `force_embed=true`, so they exercise
    /// only the escape hatch — and they are **monotone under the defect**, because
    /// the trap state is precisely the state in which `force_embed` still works. A
    /// green suite there was never evidence about this path.
    ///
    /// Why it matters that the levers are `false`: `index_repo` hardcodes
    /// `index_repo_sync(.., want, false, false)`, so **no automatic caller can
    /// supply the lever that escapes the trap.** An artifact that lands in this
    /// state is unembeddable by every path the system takes on its own, forever,
    /// and a metadata-only edit does not release it either — that only refreshes
    /// `updated_at`, making the row look freshly processed while the embed
    /// decision still declines.
    ///
    /// The assertion is about the SEQUENCE, not either run's outcome: run one
    /// commits `file_sha256` with `want_embeddings=false`, so run two sees
    /// `content_unchanged == true` for content that has no vector.
    #[test]
    fn index_repo_sync_embeds_content_stamped_by_a_run_that_did_not_embed_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(root.join("docs/specs/a.md"), "# a\nbody\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();

        // Run A — indexed with no embedder. Commits `file_sha256`; queues nothing.
        let (r1, q1) = index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();
        assert_eq!(r1.added, 1);
        assert!(q1.is_empty(), "no embedder: nothing to queue");

        // Run B — an embedder is now configured. Both force levers false, exactly
        // as `index_repo` calls it. The content has NEVER been embedded, so it must
        // be queued; `file_sha256` matching disk says only that the row was
        // written, never that a vector exists.
        let (_r2, q2) = index_repo_sync(&cat, &rules, root, &ignore, true, false, false).unwrap();
        assert_eq!(
            q2.len(),
            1,
            "content stamped by a non-embedding run must be queued by an ordinary \
         run — `file_sha256` means 'written to the catalog', and reading it as \
         'embedded' is what makes this state absorbing"
        );
    }

    #[test]
    fn index_repo_sync_skips_empty_body_from_embed_queue() {
        // BUG (found live during an Azure-embedder bulk backfill): a single
        // empty/frontmatter-only body aborted the ENTIRE reindex, because
        // the embedder's own guard bails the whole batch on any empty input.
        // Empty bodies must never reach the embed queue in the first place.
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        // Frontmatter-only, no body content at all.
        std::fs::write(root.join("docs/specs/empty.md"), "---\ntitle: Empty\n---\n").unwrap();
        // Body is present but whitespace-only.
        std::fs::write(
            root.join("docs/specs/whitespace.md"),
            "---\ntitle: Whitespace\n---\n   \n\n\t\n",
        )
        .unwrap();
        std::fs::write(
            root.join("docs/specs/real.md"),
            "# Real\n\nSome body text.\n",
        )
        .unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();

        let (report, queue) =
            index_repo_sync(&cat, &rules, root, &ignore, true, false, false).unwrap();
        assert_eq!(report.added, 3);
        assert_eq!(
            queue.len(),
            1,
            "only the file with real body content may reach the embed queue, got: {queue:?}"
        );

        // Element 0 is a CHUNK id now (Task 6), not an artifact id — resolve it
        // back to `real.md`'s artifact via the artifact_chunk row it names.
        let real_id = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/real.md"));
        let owner: String = cat
            .conn
            .query_row(
                "SELECT artifact_id FROM artifact_chunk WHERE chunk_id = ?1",
                [&queue[0].chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            owner, real_id,
            "the queued chunk must belong to the only artifact with real content"
        );
    }

    #[test]
    fn embed_queue_items_emits_every_chunk_not_just_the_first() {
        // The regression test for this whole plan. Mutating the implementation back
        // to `.next()` must fail HERE.
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        let body = "# Log\n\npreamble\n\n## W-1 — first\n\nalpha\n\n## W-2 — second\n\nbeta\n";
        let items =
            embed_queue_items(&cat, "a", Some("Log".into()), body, ChunkGrain::Chunk).unwrap();
        assert!(
            items.len() >= 3,
            "preamble + two entries, got {}",
            items.len()
        );
        let texts: Vec<&str> = items.iter().map(|i| i.text.as_str()).collect();
        assert!(
            texts.iter().any(|t| t.contains("alpha")),
            "W-1's body must be embedded"
        );
        assert!(
            texts.iter().any(|t| t.contains("beta")),
            "W-2's body must be embedded"
        );
    }

    #[test]
    fn embed_queue_items_keys_on_chunk_ids_that_exist_in_artifact_chunk() {
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        let items = embed_queue_items(
            &cat,
            "a",
            None,
            "# T\n\n## W-1 — t\n\nx\n",
            ChunkGrain::Chunk,
        )
        .unwrap();
        for item in &items {
            let chunk_id = &item.chunk_id;
            let n: i64 = cat
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM artifact_chunk WHERE chunk_id = ?1",
                    [chunk_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "every queued id must be a real chunk row");
        }
    }

    #[test]
    fn a_stored_chunks_range_points_at_that_text_in_the_file() {
        // The Task-12 regression guard. Chunk ranges leave the process through
        // `artifact(find, semantic=)`'s `matched` block as FILE lines and a
        // caller opens the file at them. Until 2026-09-02 they were
        // body-relative, so every hit on a frontmatter-carrying document was
        // short by the block's height and landed inside the PREVIOUS entry
        // (measured: 7793 against a true 7808 on bug-fix-session-log.md).
        //
        // LOAD-BEARING — the fixture's frontmatter must stay NON-EMPTY. At zero
        // frontmatter lines the offset is 0, body- and file-relative coincide,
        // and the defect is UNREPRESENTABLE: the test would pass against the
        // broken implementation. That is exactly how every other
        // embed_queue_items test here missed it — all of them pass a bare body.
        let doc =
            "---\nkind: tracker\nstatus: active\n---\n# Log\n\npre\n\n## W-2 — second\n\nbeta\n";
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        embed_queue_items(&cat, "a", None, doc, ChunkGrain::Chunk).unwrap();

        let file_lines: Vec<&str> = doc.lines().collect();
        let mut stmt = cat
            .conn
            .prepare(
                "SELECT start_line, end_line, entry_token, content FROM artifact_chunk \
                 WHERE artifact_id = 'a' ORDER BY chunk_ix",
            )
            .unwrap();
        let rows: Vec<(i64, i64, Option<String>, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert!(
            rows.len() >= 2,
            "fixture must yield a preamble plus an entry chunk, got {}",
            rows.len()
        );

        // The round trip, asserted PER CHUNK rather than over the set: slice the
        // FILE at the stored range and the chunk's own text must come back. This
        // is monotone in neither direction — it fails under a dropped offset, a
        // doubled one, and an off-by-one either way, none of which a
        // `start_line >= 1`-shaped assertion can see.
        for (start, end, _, content) in &rows {
            assert_eq!(
                file_lines[*start as usize - 1..*end as usize].join("\n"),
                *content,
                "chunk stored as file lines {start}-{end} is not the text at those lines"
            );
        }

        // And the token survived the shift. It is looked up body-relative
        // BEFORE the offset is applied; folding the offset in earlier slides
        // every token one entry along — measured, the preamble chunk inherited
        // `W-2` at range (5, 8) while the real one lost it.
        let w2 = rows
            .iter()
            .find(|(_, _, t, _)| t.as_deref() == Some("W-2"))
            .expect("the W-2 entry chunk must still carry its token");
        assert_eq!(
            (w2.0, w2.1),
            (9, 11),
            "`## W-2 — second` is line 9 of the fixture and `beta` is line 11"
        );
    }

    #[test]
    fn a_whitespace_only_section_is_dropped_without_dropping_the_batch() {
        // The embedder's guard bails the WHOLE batch on one empty input
        // (archive/2026-05-17-reindex-embedding-dim-mismatch.md). With N chunks the
        // filter has to be per-chunk, or one blank section aborts a full reindex.
        //
        // FINDING A FIX: `"##    "` is a valid H2 with empty text per
        // `heading_level` (crates/codescout-embed/src/chunker.rs:138-145, "1-6
        // hashes followed by a space") — its own section trims to "##", which is
        // NOT empty, so a fixture built only from that shape never produces an
        // empty chunk and never reaches the per-chunk filter. The genuinely empty
        // chunk here is the body's own leading blank line before the first
        // heading (the dominant real shape: frontmatter.rs starts the body right
        // after the closing `---\n`, so any file with a blank line after
        // frontmatter yields an empty first section).
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        let body = "\n# T\n\n## W-1 — real\n\ncontent\n\n## W-2 — also real\n\nmore\n";
        let built = crate::librarian::derived::chunk::build_chunks("a", body, 512 * 4, 0);
        let empties = built.iter().filter(|r| r.content.trim().is_empty()).count();
        // LOAD-BEARING: this is what stops the fixture silently going vacuous
        // again if the chunker's heading/section rules change — without it, a
        // future rule change could make every chunk non-empty (as `"##    "` did
        // here) and this test would keep passing while proving nothing.
        assert_eq!(
            empties, 1,
            "fixture must contain exactly one empty chunk or this test proves nothing"
        );
        let items = embed_queue_items(&cat, "a", None, body, ChunkGrain::Chunk).unwrap();
        assert!(!items.is_empty(), "the real chunks survive");
        assert!(
            items.iter().all(|i| !i.text.trim().is_empty()),
            "no empty text may reach the embedder"
        );
        assert_eq!(
            items.len(),
            built.len() - empties,
            "the empty chunk is dropped and the real ones are NOT"
        );
    }

    #[test]
    fn embed_queue_items_on_empty_body_deletes_every_chunk_and_vector_via_the_cascade() {
        // build_chunks(id, "", _) returns vec![], so replace_chunks deletes every
        // existing row for the artifact — and, via
        // `artifact_vec_v2_cascade_delete`, every vector that named one of those
        // rows. Correct for an emptied artifact, but nothing asserted it before,
        // and embed_queue_items is the path that reaches it.
        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();

        // Seed non-empty chunks first, so there is something for an empty body to delete.
        let seeded = embed_queue_items(
            &cat,
            "a",
            None,
            "# T\n\n## W-1 — t\n\nsome content\n",
            ChunkGrain::Chunk,
        )
        .unwrap();
        assert!(!seeded.is_empty(), "sanity: the seed body produced chunks");
        let before: i64 = cat
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_chunk WHERE artifact_id = 'a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(before > 0);

        // FINDING B FIX: insert a real artifact_vec_v2 row keyed by one of the
        // seeded chunk ids, so the "and vector" half of this test's name is
        // actually exercised rather than just mentioned in a comment.
        // `artifact_vec_v2` is keyed by chunk_id, not artifact_id — see
        // src/librarian/catalog/mod.rs:285.
        let seeded_chunk_id = &seeded[0].chunk_id;
        cat.conn
            .execute(
                "INSERT INTO artifact_vec_v2 (id, embedding) VALUES (?1, ?2)",
                rusqlite::params![seeded_chunk_id, vec![0u8; 768 * 4]],
            )
            .unwrap();
        let vec_before: i64 = cat
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_vec_v2 WHERE id = ?1",
                [seeded_chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(vec_before, 1, "sanity: the vector row was seeded");

        // Now reindex with an empty body.
        let items = embed_queue_items(&cat, "a", None, "", ChunkGrain::Chunk).unwrap();
        assert!(
            items.is_empty(),
            "an empty body queues nothing for embedding"
        );

        let after: i64 = cat
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_chunk WHERE artifact_id = 'a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            after, 0,
            "every chunk row for the emptied artifact must be gone"
        );

        let vec_after: i64 = cat
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_vec_v2 WHERE id = ?1",
                [seeded_chunk_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            vec_after, 0,
            "artifact_vec_v2_cascade_delete must remove the vector for the deleted chunk"
        );
    }

    #[test]
    fn delete_chunk_vectors_removes_every_chunk_vector_not_only_the_first() {
        // Mutation target: narrowing the SELECT that feeds the delete (a
        // `LIMIT 1`, or an added `AND chunk_ix = 0`). The fixture MUST yield
        // >1 chunk or that mutation is UNREPRESENTABLE — a single-chunk
        // artifact behaves identically under "delete all" and "delete first".
        //
        // SCOPE, verified 2026-09-02 — do not widen this test's name to
        // "deleting an artifact": that path does NOT go through this function.
        // `artifact_chunk.artifact_id` is `ON DELETE CASCADE` (catalog/mod.rs)
        // and the `artifact_vec_v2_cascade_delete` trigger collects the vectors,
        // pinned by `deleting_an_artifact_cascades_its_vec_v2_row_via_the_chunk_trigger`.
        // `delete_chunk_vectors` exists for `SqliteVecArtifactStore::delete`,
        // which drops an artifact's vectors WITHOUT deleting the artifact row,
        // so no `artifact_chunk` delete occurs and the trigger cannot fire.
        let cat = Catalog::open_in_memory().unwrap();
        crate::librarian::catalog::artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        let built = crate::librarian::derived::chunk::build_chunks(
            "a",
            "# T\n\n## W-1 — x\n\nalpha\n\n## W-2 — y\n\nbeta\n",
            2048,
            0,
        );
        let stored = crate::librarian::catalog::chunk::replace_chunks(&cat, "a", &built).unwrap();
        assert!(
            stored.len() > 1,
            "fixture must yield >1 chunk or this proves nothing, got {}",
            stored.len()
        );

        let vecs: Vec<(String, Vec<f32>)> = stored
            .iter()
            .map(|r| (r.chunk_id.clone(), vec![0.5f32; 768]))
            .collect();
        write_embeddings_v2(&cat, &vecs).unwrap();
        // Pairs with the `== 0` below. Without this, a writer that silently
        // wrote nothing satisfies the final assertion — the absence assertion
        // is monotone under the write never happening.
        let before: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            before as usize,
            stored.len(),
            "every chunk vector must be written before the delete is meaningful"
        );

        let removed = delete_chunk_vectors(&cat, "a").unwrap();
        assert_eq!(removed, stored.len(), "must report every vector it removed");
        let n: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "every chunk vector must go, not only the first");
    }

    /// A marker vouches for a vector, so every path that removes or rewrites vectors outside
    /// the reindex drain must drop it: the drain skips a marked chunk, and a marker that
    /// outlives its vector leaves the chunk with no vector and no retry.
    ///
    /// Three paths, one mutation target each: `delete_chunk_vectors`, `write_embeddings_v2`
    /// (the backfill repair writer) and `rebuild_artifact_vec_v2_at_dim`.
    #[test]
    fn a_marker_does_not_outlive_the_vector_it_vouched_for() {
        let cat = Catalog::open_in_memory().unwrap();
        crate::librarian::catalog::artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("a")
                .with_kind("tracker")
                .with_status("active")
                .build(),
        )
        .unwrap();
        let built = crate::librarian::derived::chunk::build_chunks(
            "a",
            "# T\n\n## W-1 — x\n\nalpha\n\n## W-2 — y\n\nbeta\n",
            2048,
            0,
        );
        let stored = crate::librarian::catalog::chunk::replace_chunks(&cat, "a", &built).unwrap();
        assert!(stored.len() > 1, "fixture must yield >1 chunk");
        let vecs: Vec<(String, Vec<f32>)> = stored
            .iter()
            .map(|r| (r.chunk_id.clone(), vec![0.5f32; 768]))
            .collect();
        let marked = |cat: &Catalog| -> i64 {
            cat.conn
                .query_row(
                    "SELECT COUNT(*) FROM artifact_chunk WHERE embedded_input_hash IS NOT NULL",
                    [],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let mark_all = |cat: &Catalog| {
            let marks: Vec<(&str, &str)> =
                stored.iter().map(|r| (r.chunk_id.as_str(), "h")).collect();
            crate::librarian::catalog::chunk::mark_embedded(cat, &marks).unwrap();
            assert_eq!(marked(cat) as usize, stored.len(), "setup: all marked");
        };

        write_embeddings_v2(&cat, &vecs).unwrap();
        mark_all(&cat);
        write_embeddings_v2(&cat, &vecs).unwrap();
        assert_eq!(marked(&cat), 0, "rewriting a vector drops its marker");

        mark_all(&cat);
        delete_chunk_vectors(&cat, "a").unwrap();
        assert_eq!(marked(&cat), 0, "deleting the vectors drops their markers");

        write_embeddings_v2(&cat, &vecs).unwrap();
        mark_all(&cat);
        rebuild_artifact_vec_v2_at_dim(&cat.conn, 768).unwrap();
        assert_eq!(marked(&cat), 0, "a table rebuild drops every marker");
    }

    #[test]
    fn write_embeddings_v2_refuses_a_dim_mismatch_against_existing_rows() {
        let cat = Catalog::open_in_memory().unwrap();
        write_embeddings_v2(&cat, &[("c1".into(), vec![0.1f32; 768])]).unwrap();
        let err = write_embeddings_v2(&cat, &[("c2".into(), vec![0.1f32; 384])]).unwrap_err();
        assert!(err.to_string().contains("dim"), "got: {err}");
        // The doc-comment promises a "loud, safe stop rather than a silent
        // partial write". Asserting only the Err leaves that half unchecked —
        // a writer that DELETEs then bails also returns Err.
        let n: i64 = cat
            .conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_vec_v2 WHERE id = 'c2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 0, "a refused batch must leave nothing behind");
    }

    #[test]
    fn write_embeddings_v2_refuses_a_dim_mismatch_within_one_batch() {
        // The F-6b shape: an embedder returns a 1-element error sentinel mixed
        // into an otherwise good batch. The guard must catch this
        // BEFORE any DELETE, or the delete-then-insert loop
        // half-writes the batch and only then bails.
        let cat = Catalog::open_in_memory().unwrap();
        let err = write_embeddings_v2(
            &cat,
            &[
                ("c1".into(), vec![0.1f32; 768]),
                ("c2".into(), vec![0.1f32; 1]),
            ],
        )
        .unwrap_err();
        assert!(err.to_string().contains("within batch"), "got: {err}");
        let n: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "nothing may be written when the batch is rejected");
    }

    #[test]
    fn write_embeddings_v2_dim_mismatch_migrates_when_opted_in() {
        let cat = Catalog::open_in_memory().unwrap();
        write_embeddings_v2_with(&cat, &[("c1".into(), vec![0.1f32; 768])], true).unwrap();

        // Opted in: the 3072-dim batch must migrate the table instead of erroring.
        write_embeddings_v2_with(&cat, &[("c2".into(), vec![0.2f32; 3072])], true).unwrap();

        // The old 768-dim row is gone (table was dropped + recreated), only
        // the new 3072-dim row survives.
        let count: i64 = cat
            .conn
            .query_row("SELECT count(*) FROM artifact_vec_v2", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1, "table rebuild must drop the old-dim row");
        let blob_len: i64 = cat
            .conn
            .query_row(
                "SELECT length(embedding) FROM artifact_vec_v2 WHERE id = 'c2'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(blob_len / 4, 3072, "surviving row must be at the new dim");

        // The new dim is now the catalog's baseline — a second 3072-dim batch
        // must succeed without further migration.
        write_embeddings_v2_with(&cat, &[("c1".into(), vec![0.3f32; 3072])], true).unwrap();
    }

    #[test]
    fn write_embeddings_v2_migration_backs_up_file_backed_catalog() {
        let tmp = tempfile::TempDir::new().unwrap();
        let db_path = tmp.path().join("catalog.db");
        let cat = Catalog::open(&db_path).unwrap();
        write_embeddings_v2_with(&cat, &[("c1".into(), vec![0.1f32; 768])], true).unwrap();

        write_embeddings_v2_with(&cat, &[("c2".into(), vec![0.2f32; 3072])], true).unwrap();

        let backups: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .contains("pre-vec-v2-dim-bak")
            })
            .collect();
        assert_eq!(
            backups.len(),
            1,
            "exactly one backup file must be created before the migration"
        );
    }

    /// The migration backup must contain rows that were COMMITTED but not yet
    /// CHECKPOINTED — rows living only in the `-wal` sidecar when the backup runs.
    ///
    /// LOAD-BEARING: the artifact upserted while the catalog is in WAL mode. That row
    /// is the one a `fs::copy` backup leaves behind, and without a row committed after
    /// `Catalog::open` there is nothing for the assertion to miss.
    ///
    /// **The `wal_checkpoint(TRUNCATE)` above it is NOT load-bearing, and this comment
    /// claimed it was until 2026-09-15.** The claim was *"without that pair every row
    /// sits in the main `.db` file, a bare `fs::copy` backup passes, and this test
    /// discriminates nothing"* — and that is false. Measured in an isolated worktree:
    /// delete the checkpoint, mutate `snapshot_catalog` back to `std::fs::copy`, and the
    /// test still **REDS**; restore production and it passes. `Catalog::open` sets
    /// `journal_mode = WAL` before anything is written, so every row committed after it
    /// is already in the sidecar — the checkpoint does not create that condition, it only
    /// makes the boundary explicit to a reader.
    ///
    /// **A FALSE load-bearing annotation is worse than no annotation, and worse than
    /// either direction CLAUDE.md names.** § *Testing Discipline* names two — mark a
    /// load-bearing detail so it is not silently removed, mark an inert one so it is not
    /// silently credited. This was a third: *claiming a mechanism that holds in neither
    /// fixture*. It tells a tidier not to touch an inert line, and it hands the next
    /// reader a false model to reason from when they write a third fixture. The second
    /// cost is the one that propagates, and it is the reason this paragraph stays here
    /// rather than being tidied away once the text was fixed.
    ///
    /// **It is however load-bearing for the DIAGNOSTIC, which is the reason to keep it —
    /// and "it documents intent", written here first, was the wrong reason for the right
    /// decision.** Measured both ways with the production path mutated to `fs::copy`:
    ///
    /// | checkpoint | copied file | what fails |
    /// |---|---|---|
    /// | present | 12,288 bytes | `left: 0, right: 1` — the assertion fires |
    /// | removed | 4,096 bytes | `no such table: artifact` — panics on the `unwrap` |
    ///
    /// Without the checkpoint nothing has ever been flushed, so the copy carries no
    /// schema and `query_row(…).unwrap()` dies before the assertion is reached. The
    /// verdict is the same and the message is not, and the message is the half that
    /// matters here: **`no such table` reads like a fixture-setup bug**, so it sends a
    /// reader to the seed data rather than to the stale backup that is the actual defect.
    /// A test that reds pointing at the wrong subsystem is worse than one that reds
    /// loudly. Keep the checkpoint; it is what makes the assertion, rather than an
    /// `unwrap`, be the thing that fails.
    ///
    /// Corrected after sessionId `9403d62d-116b-46ea-ac9b-004acff2b1cb` measured the same
    /// detail in the v6 fixture, found it inert there for a *different* reason (a
    /// rollback-journal seed, so no `-wal` ever exists), and flagged that this fixture's
    /// claim was never re-derived. It had not been. The verdict/diagnostic split is
    /// theirs; their fixture cannot show it, because `seed_v3_db` creates the table
    /// before WAL is on and the schema is in the `.db` either way.
    ///
    /// Its sibling `write_embeddings_v2_migration_backs_up_file_backed_catalog`
    /// asserts only that a file with the right NAME appeared; it never opens it, so
    /// it is green for a 0-byte, stale, or truncated backup. That is an existence
    /// assertion, monotone under the backup being empty — this test is the other
    /// direction, and neither covers the other.
    #[test]
    fn the_migration_backup_contains_rows_still_in_the_wal() {
        let tmp = tempfile::TempDir::new().unwrap();
        let db_path = tmp.path().join("catalog.db");
        let cat = Catalog::open(&db_path).unwrap();

        // Pin the v2 table width, then force everything so far into the main .db.
        write_embeddings_v2_with(&cat, &[("c1".into(), vec![0.1f32; 768])], true).unwrap();
        cat.conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();

        // Commit an artifact that now exists ONLY in the -wal sidecar.
        artifact::upsert(
            &cat,
            &crate::librarian::preview::row::TestArtifactRowBuilder::new("in-wal")
                .with_abs_path("/test/in-wal.md")
                .with_kind("tracker")
                .with_status("active")
                .with_file_sha256("x")
                .build(),
        )
        .unwrap();

        // A width change triggers the migration, which takes the backup first.
        write_embeddings_v2_with(&cat, &[("c2".into(), vec![0.2f32; 3072])], true).unwrap();

        let bak = std::fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .find(|e| {
                e.file_name()
                    .to_string_lossy()
                    .contains("pre-vec-v2-dim-bak")
            })
            .expect("a backup file must be created before the migration");

        // Raw connection, not `Catalog::open` — opening through the catalog would
        // run migrations against the backup and mutate the thing under test.
        let restored = rusqlite::Connection::open(bak.path()).unwrap();
        let n: i64 = restored
            .query_row(
                "SELECT COUNT(*) FROM artifact WHERE id = 'in-wal'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            n, 1,
            "the backup must hold rows committed after the last checkpoint; a bare \
             fs::copy of a WAL-mode catalog leaves them behind in the -wal sidecar"
        );
    }

    #[test]
    fn write_embeddings_v2_refuses_a_dim_mismatch_when_table_is_empty() {
        // `Catalog::open_in_memory` always creates `artifact_vec_v2` at the
        // hardcoded FLOAT[768] (schema version 11) — this is the EMPTY-table
        // case with no rows for a row-content check to compare against.
        let cat = Catalog::open_in_memory().unwrap();
        let err = write_embeddings_v2_with(&cat, &[("c1".into(), vec![0.1f32; 3072])], false)
            .unwrap_err();
        assert!(
            err.to_string().contains(ARTIFACT_VEC_MIGRATE_ENV),
            "error must name the opt-in escape hatch even when the table starts \
             empty, not just when it already holds rows: {err}"
        );
        let n: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "a refused batch must leave nothing behind");
    }

    #[test]
    fn write_embeddings_v2_dim_mismatch_migrates_when_table_is_empty_and_opted_in() {
        // The regression this session's second fix closes: a table that was
        // never populated (so the row-content dimension check has nothing to
        // compare against) must still migrate on its schema-declared
        // dimension, not silently let the mismatched batch reach the raw
        // `vec0` constraint.
        let cat = Catalog::open_in_memory().unwrap();
        write_embeddings_v2_with(&cat, &[("c1".into(), vec![0.1f32; 3072])], true).unwrap();

        let blob_len: i64 = cat
            .conn
            .query_row(
                "SELECT length(embedding) FROM artifact_vec_v2 WHERE id = 'c1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            blob_len / 4,
            3072,
            "must migrate the empty table's SCHEMA, not just react to existing rows"
        );
    }

    #[test]
    fn ignore_globs_skip_matching_files() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::create_dir_all(root.join("tests/fixtures")).unwrap();
        std::fs::write(root.join("docs/specs/a.md"), "# a\n").unwrap();
        std::fs::write(root.join("tests/fixtures/b.md"), "# fixture\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n",
        )
        .unwrap();
        let ignore =
            crate::librarian::workspace::compile_ignore(&["**/tests/fixtures/**".to_string()])
                .unwrap();

        let (r, _) = index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();
        assert_eq!(r.added, 1, "fixture file must be skipped by ignore glob");
    }

    #[test]
    fn first_h1_extracts_title() {
        assert_eq!(first_h1("# Hello\n\nbody text"), Some("Hello".to_string()));
    }

    #[test]
    fn first_h1_skips_blank_and_code_fences() {
        let body = "\n```\n# not a header\n```\n\n# Real\n\nbody";
        assert_eq!(first_h1(body), Some("Real".to_string()));
    }

    #[test]
    fn first_h1_none_when_missing() {
        assert_eq!(first_h1("## Only H2\n\nno h1 here"), None);
        assert_eq!(first_h1(""), None);
    }

    #[test]
    fn first_h1_extracts_setext_heading() {
        let body = "Setext Title\n===========\n\nbody";
        assert_eq!(first_h1(body), Some("Setext Title".into()));
    }

    #[test]
    fn first_h1_ignores_h1_inside_code_fence() {
        let body = "```\n# not a heading\n```\n\n# Real Heading\n";
        assert_eq!(first_h1(body), Some("Real Heading".into()));
    }

    #[test]
    fn index_derives_title_from_h1_when_no_frontmatter() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        // No frontmatter, just an H1 heading.
        std::fs::write(root.join("docs/page.md"), "# Title X\n\nSome body text.\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/*.md\"\nkind = \"doc\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();

        let (report, _) =
            index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();
        assert_eq!(report.added, 1);

        let id = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/page.md"));
        let row = crate::librarian::catalog::artifact::get(&cat, &id)
            .unwrap()
            .unwrap();
        assert_eq!(row.title.as_deref(), Some("Title X"));
    }
    #[test]
    fn index_unions_rule_tags_with_frontmatter_tags() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("src/tools")).unwrap();
        // No frontmatter — the tag comes solely from the matching rule, and
        // the file is rescued from kind=unknown. Mirrors the embedded
        // render_prompt.md templates under src/**/tools/**.
        std::fs::write(
            root.join("src/tools/render_prompt.md"),
            "# Render Prompt\n\nbody\n",
        )
        .unwrap();
        // Hand-authored frontmatter tag must be preserved AND augmented with
        // the rule tag — union, not overwrite.
        std::fs::write(
            root.join("src/tools/with_fm.md"),
            "---\nkind: doc\ntags:\n  - manual\n---\n\n# With FM\n",
        )
        .unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"src/**/*.md\"\nkind = \"doc\"\ntags = [\"codescout\"]\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();
        let (report, _) =
            index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();
        assert_eq!(report.added, 2);

        let id_no_fm =
            crate::librarian::ids::artifact_id_from_abs(&root.join("src/tools/render_prompt.md"));
        let row = crate::librarian::catalog::artifact::get(&cat, &id_no_fm)
            .unwrap()
            .unwrap();
        assert_eq!(row.kind, "doc", "rule rescues the file from kind=unknown");
        assert_eq!(row.tags, vec!["codescout".to_string()]);

        let id_fm = crate::librarian::ids::artifact_id_from_abs(&root.join("src/tools/with_fm.md"));
        let row = crate::librarian::catalog::artifact::get(&cat, &id_fm)
            .unwrap()
            .unwrap();
        // Frontmatter tag first (preserved), rule tag appended, no dupes.
        assert_eq!(
            row.tags,
            vec!["manual".to_string(), "codescout".to_string()]
        );
    }

    /// A file that vanished takes its CHUNK VECTORS with it on sqlite, through the
    /// catalog alone: the walk's `DELETE FROM artifact` cascades to `artifact_chunk`,
    /// and `artifact_vec_v2_cascade_delete` turns each chunk delete into a vector
    /// delete. Ported from a v1 form that hand-seeded the retired `artifact_vec` by
    /// ARTIFACT id, and was annotated inert once the embed queue became chunk-keyed.
    ///
    /// Seeded through the real walk (`want_embeddings=true`), so the vector ids are
    /// the chunk ids production writes rather than ids a fixture chose.
    #[test]
    fn removed_file_also_removes_its_chunk_vectors() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(root.join("docs/specs/a.md"), "# a\n\nalpha\n").unwrap();
        std::fs::write(root.join("docs/specs/b.md"), "# b\n\nbeta\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();

        let (_, queue) = index_repo_sync(&cat, &rules, root, &ignore, true, false, false).unwrap();
        let id_a = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/a.md"));
        let id_b = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/b.md"));
        let chunks_of = |artifact_id: &str| -> Vec<String> {
            queue
                .iter()
                .filter(|q| q.artifact_id == artifact_id)
                .map(|q| q.chunk_id.clone())
                .collect()
        };
        let (a_chunks, b_chunks) = (chunks_of(&id_a), chunks_of(&id_b));
        // Without this, both assertions below hold vacuously over empty id sets.
        assert!(
            !a_chunks.is_empty() && !b_chunks.is_empty(),
            "both files must queue chunks, or nothing below is exercised"
        );
        let vecs: Vec<(String, Vec<f32>)> = queue
            .iter()
            .map(|q| (q.chunk_id.clone(), vec![0.5f32; 768]))
            .collect();
        write_embeddings_v2_with(&cat, &vecs, false).unwrap();

        std::fs::remove_file(root.join("docs/specs/b.md")).unwrap();
        index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();

        let stored = |ids: &[String]| -> i64 {
            ids.iter()
                .map(|id| {
                    cat.conn
                        .query_row(
                            "SELECT count(*) FROM artifact_vec_v2 WHERE id = ?1",
                            [id],
                            |r| r.get::<_, i64>(0),
                        )
                        .unwrap()
                })
                .sum()
        };
        assert_eq!(
            stored(&b_chunks),
            0,
            "the vanished file's chunk vectors must cascade away"
        );
        // The survivor is load-bearing: a cascade that emptied the table would
        // satisfy the assertion above.
        assert_eq!(
            stored(&a_chunks),
            a_chunks.len() as i64,
            "a surviving file keeps every chunk vector"
        );
    }

    /// A file that vanished takes its CHUNK VECTORS with it, through the store.
    ///
    /// The sibling test above covers sqlite, where the catalog cascade reaches
    /// `artifact_vec_v2` on its own. This one covers the default backend: an external store, reached from `index_repo` (async) because
    /// `index_repo_sync` cannot await one.
    ///
    /// **Why the gap survived so long is the point.** On sqlite the catalog
    /// `DELETE FROM artifact` already took the vectors, via `artifact_chunk`'s
    /// `ON DELETE CASCADE` and `artifact_vec_v2_cascade_delete`. Qdrant has no
    /// foreign keys, so the identical delete left every point behind. One code path,
    /// correct on the backend the tests exercised and leaking on the default one — so
    /// no assertion about the CATALOG can express this, and this test asserts about
    /// the STORE.
    ///
    /// `embedding: None` deliberately: the removal sweep runs outside the embed
    /// branch, and driving it without an embedder proves that rather than assuming it.
    #[tokio::test]
    async fn a_vanished_file_has_its_vectors_dropped_from_the_store() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        use crate::librarian::artifact_store::ArtifactVectorStore;

        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(root.join("docs/specs/a.md"), "# a\n").unwrap();
        std::fs::write(root.join("docs/specs/b.md"), "# b\n").unwrap();
        // TWO doomed files, not one. With a single removal a sweep that stops after
        // the first id is byte-for-byte indistinguishable from a correct one --
        // measured, that mutation SURVIVED this test until `c.md` existed.
        std::fs::write(root.join("docs/specs/c.md"), "# c\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();
        index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();

        let id_a = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/a.md"));
        let id_b = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/b.md"));
        let id_c = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/c.md"));

        // Seed vectors as a prior embedding run would have. THREE chunks for the
        // doomed artifact: a sweep that removed only the first would be invisible
        // against a single-chunk fixture, which behaves identically under both.
        let store = InMemoryArtifactStore::default();
        for c in ["b1", "b2", "b3"] {
            store.upsert("p", c, &id_b, &[1.0, 0.0]).await.unwrap();
        }
        store.upsert("p", "c1", &id_c, &[1.0, 0.0]).await.unwrap();
        store.upsert("p", "a1", &id_a, &[1.0, 0.0]).await.unwrap();

        std::fs::remove_file(root.join("docs/specs/b.md")).unwrap();
        std::fs::remove_file(root.join("docs/specs/c.md")).unwrap();
        let report = index_repo(&cat, &rules, root, &ignore, None, Some(&store), "p")
            .await
            .unwrap();

        assert_eq!(report.removed, 2);
        let mut got = report.removed_ids.clone();
        got.sort();
        let mut want = vec![id_b.clone(), id_c.clone()];
        want.sort();
        assert_eq!(
            got, want,
            "the ids are what reaches the store; a count cannot delete anything"
        );
        assert_eq!(
            store.chunks_under(&id_b),
            0,
            "vectors survived their artifact -- returned by KNN, unresolvable at hydration"
        );
        assert_eq!(
            store.chunks_under(&id_c),
            0,
            "the SECOND removal was skipped -- a sweep that stops after one id"
        );
        // The surviving artifact is load-bearing: a sweep that dropped its
        // artifact_id filter, or one keyed on the wrong id, satisfies the assertion
        // above and silently empties the index.
        assert_eq!(
            store.chunks_under(&id_a),
            1,
            "a surviving file lost its vectors"
        );
    }
    /// Reproduction for `docs/issues/archive/2026-11-11-reindex-deletes-local-history-of-a-file-moved-outside-this-catalog.md`.
    ///
    /// A plain rename stands in for a move another host made and a `git pull` brought here: the
    /// artifact id is `sha256(abs_path)`, so the old row is `gone` at the next reindex. The row
    /// carries an event that exists nowhere else, and the `has_history` guard used to be consulted
    /// only for ESCAPING rows. The assertion states the behaviour the guard's own comment promises.
    #[test]
    fn a_vanished_file_with_history_keeps_its_events() {
        use crate::librarian::catalog::events::{timeline_for_artifact, TestEventRowBuilder};

        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(root.join("docs/specs/a.md"), "# a\n").unwrap();

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();
        index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();

        let old_id = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/a.md"));
        crate::librarian::catalog::events::insert(
            &cat,
            &TestEventRowBuilder::new(&old_id, "note")
                .with_id("e-history")
                .with_payload("{\"text\":\"local history\"}")
                .build(),
        )
        .unwrap();
        assert_eq!(
            timeline_for_artifact(&cat, &old_id, None, None, 10)
                .unwrap()
                .len(),
            1,
            "setup: the event must exist before the move"
        );

        // The move this catalog did not make.
        std::fs::rename(root.join("docs/specs/a.md"), root.join("docs/specs/a2.md")).unwrap();
        index_repo_sync(&cat, &rules, root, &ignore, false, false, false).unwrap();

        let kept = timeline_for_artifact(&cat, &old_id, None, None, 10).unwrap();
        assert_eq!(
            kept.len(),
            1,
            "reindex hard-deleted a vanished row that carried an event; the cascade took the history"
        );
    }
    /// Walk `root` with a rule that classifies `docs/specs/*.md`, embeddings wanted (so the walk
    /// writes chunk rows), and return the report.
    fn walk_specs(cat: &Catalog, root: &std::path::Path) -> IndexReport {
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();
        index_repo_sync(cat, &rules, root, &ignore, true, false, false)
            .unwrap()
            .0
    }

    fn spec_chunk_count(cat: &Catalog, id: &str) -> i64 {
        cat.conn
            .query_row(
                "SELECT COUNT(*) FROM artifact_chunk WHERE artifact_id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn spec_event_count(cat: &Catalog, id: &str) -> usize {
        crate::librarian::catalog::events::timeline_for_artifact(cat, id, None, None, 10)
            .unwrap()
            .len()
    }

    /// A temp repository holding one classified file, `docs/specs/a.md`, already walked into a catalog.
    fn one_spec_catalog() -> (tempfile::TempDir, Catalog, String) {
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs/specs")).unwrap();
        std::fs::write(
            tmp.path().join("docs/specs/a.md"),
            "---\ntitle: Alpha\n---\nbody text\n",
        )
        .unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        walk_specs(&cat, tmp.path());
        let id = crate::librarian::ids::artifact_id_from_abs(&tmp.path().join("docs/specs/a.md"));
        assert!(
            spec_chunk_count(&cat, &id) > 0,
            "setup: the walk must have chunked the file"
        );
        (tmp, cat, id)
    }

    fn give_spec_an_event(cat: &Catalog, id: &str) {
        use crate::librarian::catalog::events::TestEventRowBuilder;
        crate::librarian::catalog::events::insert(
            cat,
            &TestEventRowBuilder::new(id, "note")
                .with_id("e-history")
                .with_payload("{\"text\":\"local history\"}")
                .build(),
        )
        .unwrap();
    }

    /// The kept row is a stated state, not a silent one: the report names it, it is not counted as
    /// removed, it is cleared of what its file supplied (title, kind, chunks), its history stays, and
    /// the next run keeps it again.
    #[test]
    fn a_kept_vanished_row_is_reported_cleared_and_kept_on_the_next_run() {
        let (tmp, cat, old_id) = one_spec_catalog();
        let root = tmp.path();
        give_spec_an_event(&cat, &old_id);
        std::fs::rename(root.join("docs/specs/a.md"), root.join("docs/specs/a2.md")).unwrap();

        let report = walk_specs(&cat, root);
        assert_eq!(report.vanished_kept_ids, vec![old_id.clone()]);
        assert_eq!(report.vanished_kept_paths.len(), 1);
        assert!(
            report.vanished_kept_paths[0].ends_with("docs/specs/a.md"),
            "{:?}",
            report.vanished_kept_paths
        );
        assert_eq!(report.removed, 0, "a kept row is not a removal");
        assert!(report.removed_ids.is_empty());
        assert_eq!(report.added, 1, "the renamed file is a new row");

        let row = artifact::get(&cat, &old_id)
            .unwrap()
            .expect("the vanished row is kept");
        assert_eq!(row.title, None, "nothing its file supplied stays");
        assert_eq!(row.kind, "unknown");
        assert_eq!(row.file_sha256, "");
        assert_eq!(spec_chunk_count(&cat, &old_id), 0, "its chunks are dropped");
        assert_eq!(spec_event_count(&cat, &old_id), 1, "its history stays");

        let again = walk_specs(&cat, root);
        assert_eq!(again.vanished_kept_ids, vec![old_id.clone()]);
        assert_eq!(again.removed, 0);
        assert_eq!(spec_event_count(&cat, &old_id), 1);
    }
    /// A kept vanished row is a row whose file is gone, so a run that sees it stamps it missing at
    /// once, not at the next daily reconcile. Until then it still held its key: a file that moved to
    /// another directory kept its key, the key was held by two rows, and every action that takes a
    /// key refused with "does not name one document", although only one of the two files exists.
    #[test]
    fn a_kept_vanished_row_is_stamped_missing_and_gives_up_the_key_of_the_moved_file() {
        use crate::librarian::catalog::cite_text::chosen_rows_under;
        let (tmp, cat, old_id) = one_spec_catalog();
        let root = tmp.path();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        give_spec_an_event(&cat, &old_id);
        // The file moves to another directory the rule still reaches; its key, `a`, is unchanged.
        std::fs::create_dir_all(root.join("other/docs/specs")).unwrap();
        std::fs::rename(
            root.join("docs/specs/a.md"),
            root.join("other/docs/specs/a.md"),
        )
        .unwrap();
        let report = walk_specs(&cat, root);
        assert_eq!(report.vanished_kept_ids, vec![old_id.clone()]);
        let new_id =
            crate::librarian::ids::artifact_id_from_abs(&root.join("other/docs/specs/a.md"));

        let missing = |id: &str| -> Option<i64> {
            cat.conn
                .query_row(
                    "SELECT missing_since FROM artifact WHERE id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .unwrap()
        };
        assert!(
            missing(&old_id).is_some(),
            "the kept row is stamped missing"
        );
        assert_eq!(
            missing(&new_id),
            None,
            "the row of the file that exists is not"
        );
        // The catalog's view of the repository holds one row for the key `a`: the file that exists.
        let held = chosen_rows_under(&cat.conn, root).unwrap();
        assert_eq!(
            held.get("other/docs/specs/a.md"),
            Some(&new_id),
            "the key names the document that exists"
        );
        assert!(
            !held.values().any(|id| *id == old_id),
            "the stamped row is gone from the view: {held:?}"
        );
    }

    /// `has_history` has two arms, an augmentation and events. The event arm is covered above; this
    /// pins the other, so a guard that read only `events` would fail here.
    #[test]
    fn a_vanished_row_with_only_an_augmentation_is_kept() {
        let (tmp, cat, old_id) = one_spec_catalog();
        let root = tmp.path();
        crate::librarian::catalog::augmentation::upsert(
            &cat,
            &crate::librarian::catalog::augmentation::AugmentationRow {
                artifact_id: old_id.clone(),
                prompt: "p".into(),
                params: "{\"mine\":true}".into(),
                created_at: "2026-08-01T00:00:00Z".into(),
                updated_at: "2026-08-01T00:00:00Z".into(),
                params_schema: None,
                append_mode: false,
                history_cap: None,
                entry_collection: None,
            },
        )
        .unwrap();
        std::fs::remove_file(root.join("docs/specs/a.md")).unwrap();

        let report = walk_specs(&cat, root);
        assert_eq!(report.vanished_kept_ids, vec![old_id.clone()]);
        assert_eq!(report.removed, 0);
        let aug = crate::librarian::catalog::augmentation::get(&cat, &old_id).unwrap();
        assert!(
            aug.is_some_and(|a| a.params.contains("mine")),
            "the augmentation stays"
        );
    }

    /// The control. Without it, "keep every vanished row" passes the tests above too. A row with no
    /// history is still reclaimed and its id still reaches the caller that drops the vectors.
    #[test]
    fn a_vanished_row_without_history_is_still_removed() {
        let (tmp, cat, old_id) = one_spec_catalog();
        std::fs::remove_file(tmp.path().join("docs/specs/a.md")).unwrap();

        let report = walk_specs(&cat, tmp.path());
        assert_eq!(report.removed, 1);
        assert_eq!(report.removed_ids, vec![old_id.clone()]);
        assert!(report.vanished_kept_ids.is_empty());
        assert!(artifact::get(&cat, &old_id).unwrap().is_none());
    }

    /// A kept row is not a tombstone. When the file comes back, the walk reads it again: the row has
    /// its title and kind back, is no longer reported, and still holds its history.
    #[test]
    fn a_kept_vanished_row_recovers_when_its_file_returns() {
        let (tmp, cat, old_id) = one_spec_catalog();
        let root = tmp.path();
        give_spec_an_event(&cat, &old_id);
        std::fs::rename(root.join("docs/specs/a.md"), root.join("docs/specs/a2.md")).unwrap();
        walk_specs(&cat, root);
        assert_eq!(
            artifact::get(&cat, &old_id).unwrap().expect("kept").title,
            None,
            "setup: the row was cleared"
        );

        std::fs::rename(root.join("docs/specs/a2.md"), root.join("docs/specs/a.md")).unwrap();
        let report = walk_specs(&cat, root);
        assert!(report.vanished_kept_ids.is_empty(), "{:?}", report);
        let row = artifact::get(&cat, &old_id).unwrap().expect("row");
        assert_eq!(row.title.as_deref(), Some("Alpha"));
        assert_eq!(row.kind, "spec");
        assert!(spec_chunk_count(&cat, &old_id) > 0);
        assert_eq!(spec_event_count(&cat, &old_id), 1);
    }
    /// The stamp of a kept vanished row is not permanent: when the file returns the row is live
    /// again, so `missing_since` is cleared by the walk that reads it, not by the next daily
    /// reconcile. A stamp left behind would hide the recovered row from every key lookup.
    #[test]
    fn a_recovered_row_is_no_longer_stamped_missing() {
        let (tmp, cat, old_id) = one_spec_catalog();
        let root = tmp.path();
        give_spec_an_event(&cat, &old_id);
        let missing = |id: &str| -> Option<i64> {
            cat.conn
                .query_row(
                    "SELECT missing_since FROM artifact WHERE id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .unwrap()
        };
        std::fs::rename(root.join("docs/specs/a.md"), root.join("docs/specs/a2.md")).unwrap();
        walk_specs(&cat, root);
        assert!(
            missing(&old_id).is_some(),
            "setup: the kept row was stamped"
        );

        std::fs::rename(root.join("docs/specs/a2.md"), root.join("docs/specs/a.md")).unwrap();
        walk_specs(&cat, root);
        assert_eq!(missing(&old_id), None, "the recovered row is live again");
    }

    #[tokio::test]
    async fn concurrent_embed_queue_completes_all() {
        use crate::librarian::embedding::EmbeddingService;
        use async_trait::async_trait;
        use codescout_embed::{Embedder, Embedding};
        use std::sync::Arc;

        struct MockEmbedder;

        #[async_trait]
        impl Embedder for MockEmbedder {
            fn dimensions(&self) -> usize {
                768
            }
            async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Embedding>> {
                Ok(texts.iter().map(|_| vec![0.1f32; 768]).collect())
            }
        }

        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        // Create 16 files so the queue exceeds EMBED_CONCURRENCY (8).
        for i in 0..16u32 {
            std::fs::write(
                root.join(format!("docs/specs/{i}.md")),
                format!("---\ntitle: File {i}\n---\n# File {i}\n\nContent {i}.\n"),
            )
            .unwrap();
        }

        let cat = Catalog::open_in_memory().unwrap();
        let rules = crate::librarian::classify::load_rules(
            "[[rule]]\nglob = \"**/docs/specs/*.md\"\nkind = \"spec\"\n",
        )
        .unwrap();
        let ignore = globset::GlobSet::empty();
        let svc = EmbeddingService::new(Arc::new(MockEmbedder));

        let report = index_repo(&cat, &rules, root, &ignore, Some(&svc), None, "")
            .await
            .unwrap();

        assert_eq!(report.added, 16);
        assert_eq!(report.embedded, 16);

        let count: i64 = cat
            .conn
            .query_row("SELECT count(*) FROM artifact_vec_v2", [], |row| row.get(0))
            .unwrap();
        assert_eq!(
            count, 16,
            "all 16 embeddings must be written via buffer_unordered"
        );
        // This used to assert `artifact_vec` (v1) held 0 rows: `v2 == 16` alone
        // is monotone under a writer that writes BOTH tables, which is what a
        // half-finished re-point looks like. Since schema v13 the v1 table does
        // not exist, so a writer reintroducing it fails loudly with "no such
        // table" before reaching here — and what remains to guard is the table
        // itself coming back.
        let v1_tables: i64 = cat
            .conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'artifact_vec'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(v1_tables, 0, "the retired v1 table must not be re-created");
    }

    /// `index_repo` writing to a store must send vectors in batches, not one request each: a
    /// single durable write costs a sync (24.7 ms per point against 0.66 ms in a batch of 64,
    /// measured on this host's Qdrant). 130 files flush at 100 and then the remainder, so the
    /// writes are at least three requests, none over `UPSERT_BATCH`, none single, and they carry
    /// every vector the report counted.
    #[tokio::test]
    async fn index_repo_writes_a_store_in_batches_not_one_request_per_vector() {
        use crate::librarian::artifact_store::{
            test_support::BatchRecordingStore, ArtifactVectorStore,
        };
        use crate::librarian::derived_vectors::UPSERT_BATCH;
        use std::sync::atomic::Ordering::SeqCst;
        let tmp = tempfile::TempDir::new().unwrap();
        for i in 0..130u32 {
            std::fs::write(
                tmp.path().join(format!("f{i:03}.md")),
                format!("# File {i}\n\nContent {i}.\n"),
            )
            .unwrap();
        }
        let cat = Catalog::open_in_memory().unwrap();
        let store = BatchRecordingStore::default();
        let report = index_repo(
            &cat,
            &md_rules(),
            tmp.path(),
            &globset::GlobSet::empty(),
            Some(&backfill_svc()),
            Some(&store as &dyn ArtifactVectorStore),
            "p",
        )
        .await
        .unwrap();

        assert!(
            report.embedded > 100,
            "fixture must flush twice: {report:?}"
        );
        let sizes = store.batch_sizes.lock().clone();
        assert!(
            sizes.iter().all(|&s| s <= UPSERT_BATCH),
            "oversized: {sizes:?}"
        );
        assert!(
            sizes.len() >= 3,
            "100 is two requests and the remainder one: {sizes:?}"
        );
        assert_eq!(sizes.iter().sum::<usize>(), report.embedded, "{sizes:?}");
        assert_eq!(store.single_calls.load(SeqCst), 0, "no per-vector request");
    }

    /// The same for the backfill, whose page of pending vectors can hold thousands: it must be
    /// sliced, never sent as one request that grows with the page.
    #[tokio::test]
    async fn the_backfill_writes_a_store_in_batches_not_one_request_per_vector() {
        use crate::librarian::artifact_store::test_support::BatchRecordingStore;
        use crate::librarian::derived_vectors::UPSERT_BATCH;
        use std::sync::atomic::Ordering::SeqCst;
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let tmp = tempfile::TempDir::new().unwrap();
        for i in 0..70u32 {
            std::fs::write(
                tmp.path().join(format!("b{i:02}.md")),
                format!("# Bare {i}\n\nbody {i}\n"),
            )
            .unwrap();
        }
        index_repo_sync(
            &m.lock(),
            &md_rules(),
            tmp.path(),
            &globset::GlobSet::empty(),
            false,
            false,
            false,
        )
        .unwrap();

        let store = BatchRecordingStore::default();
        let project_id = tmp.path().to_string_lossy().into_owned();
        let prefix = project_id.clone();
        let report = backfill_chunk_vectors(
            &m,
            &backfill_svc(),
            100,
            Some(&prefix),
            BackfillTarget::Store {
                store: &store,
                project_id: &project_id,
            },
            &[],
        )
        .await
        .unwrap();

        assert!(
            report.embedded >= 65,
            "fixture must exceed one batch: {report:?}"
        );
        let sizes = store.batch_sizes.lock().clone();
        assert!(
            sizes.iter().all(|&s| s <= UPSERT_BATCH),
            "oversized: {sizes:?}"
        );
        assert!(sizes.len() >= 2, "{sizes:?}");
        assert_eq!(sizes.iter().sum::<usize>(), report.embedded, "{sizes:?}");
        assert_eq!(store.single_calls.load(SeqCst), 0, "no per-vector request");
    }
    // ---- The vector cache at the backfill and `index_repo` embed sites (C3 task 4) ----

    /// Three sections, so a file is several chunks. No file name is inside the text, so a copy
    /// under another name has the same embed inputs.
    const CACHED_BODY: &str =
        "# Ledger\n\nalpha text\n\n## Second\n\nbeta text\n\n## Third\n\ngamma text\n";

    type SeenTexts = std::sync::Arc<parking_lot::Mutex<Vec<String>>>;

    /// A 4-wide recording embedder over `cache`, under the model string `test-model`.
    fn recording_cached_svc(
        seen: &SeenTexts,
        cache: &std::sync::Arc<crate::librarian::vector_cache::VectorCache>,
    ) -> crate::librarian::embedding::EmbeddingService {
        backfill_recording_svc(4, 4, seen.clone()).with_vector_cache("test-model", cache.clone())
    }

    /// A store whose every write fails: the run leaves through a `?` after it has embedded.
    struct FailingStore;

    #[async_trait::async_trait]
    impl crate::librarian::artifact_store::ArtifactVectorStore for FailingStore {
        async fn upsert(&self, _p: &str, _c: &str, _a: &str, _v: &[f32]) -> Result<()> {
            anyhow::bail!("fixture store refused the write")
        }
        async fn delete(&self, _artifact_id: &str) -> Result<()> {
            Ok(())
        }
        async fn refile(&self, _old: &str, _new: &str) -> Result<u64> {
            Ok(0)
        }
        async fn knn(
            &self,
            _project_id: Option<&str>,
            _query: &[f32],
            _k: usize,
        ) -> Result<Vec<(String, f32)>> {
            Ok(Vec::new())
        }
    }

    /// A text embedded before is not embedded again, and its cached vector lands in the store
    /// under the chunk id of the artifact that has no vector now.
    /// Mutation named: a seam that reads the cache but never writes the hit to the store fails the
    /// store assertion; a drain that still calls `embed_artifact` fails `seen`.
    #[tokio::test]
    async fn a_backfill_of_text_embedded_before_embeds_nothing_and_stores_the_cached_vectors() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        use crate::librarian::catalog::chunk::chunks_for;
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let seen: SeenTexts = Default::default();
        let cache = std::sync::Arc::new(crate::librarian::vector_cache::VectorCache::in_memory());
        let svc = recording_cached_svc(&seen, &cache);
        let store = InMemoryArtifactStore::default();

        let _a_dir = index_files(&m, &[("a.md", CACHED_BODY)]);
        let first = store_backfill(&m, &svc, &store, "p").await;
        let a = artifact_id_named(&m.lock(), "a.md");
        let chunks = chunks_for(&m.lock(), &a).unwrap().len();
        assert!(
            chunks >= 3,
            "the fixture is several chunks, or the counts below prove little"
        );
        assert_eq!(first.embedded, chunks);
        assert_eq!(first.embed_cache.hits, 0, "nothing was cached yet");
        assert_eq!(
            first.embed_cache.stored, chunks,
            "every fresh vector is kept"
        );
        assert_eq!(
            seen.lock().len(),
            chunks,
            "the first run embeds every chunk"
        );

        let _b_dir = index_files(&m, &[("b.md", CACHED_BODY)]);
        seen.lock().clear();
        let second = store_backfill(&m, &svc, &store, "p").await;

        assert!(
            seen.lock().is_empty(),
            "the same text is not embedded again: {:?}",
            seen.lock()
        );
        assert_eq!(second.embed_cache.hits, chunks);
        assert_eq!(second.embed_cache.stored, 0, "a hit is not stored again");
        assert_eq!(second.embedded, chunks, "`embedded` is vectors written");
        let b = artifact_id_named(&m.lock(), "b.md");
        let rows = chunks_for(&m.lock(), &b).unwrap();
        assert_eq!(rows.len(), chunks);
        for row in rows {
            assert_eq!(
                store.chunk(&row.chunk_id),
                Some((b.clone(), vec![1.0, 0.0, 0.0, 0.0])),
                "the cached vector lands under the new chunk id and the new artifact"
            );
        }
    }

    /// One cache transaction beside each page's write. An end-of-run flush is one transaction
    /// and fails this, and so does a flush per artifact: a page holds two artifacts here, so a
    /// page's flush is half as many transactions as artifacts.
    #[tokio::test]
    async fn a_backfill_flushes_the_cache_once_per_page() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let seen: SeenTexts = Default::default();
        let cache = std::sync::Arc::new(crate::librarian::vector_cache::VectorCache::in_memory());
        let svc = recording_cached_svc(&seen, &cache);
        let store = InMemoryArtifactStore::default();
        let _dir = index_files(
            &m,
            &[
                ("a.md", "# A\n\nalpha text\n\n## A two\n\nalpha more\n"),
                ("b.md", "# B\n\nbravo text\n\n## B two\n\nbravo more\n"),
                ("c.md", "# C\n\ncharlie text\n\n## C two\n\ncharlie more\n"),
                ("d.md", "# D\n\ndelta text\n\n## D two\n\ndelta more\n"),
            ],
        );

        // Batch 2 is two artifacts per page: four artifacts, two pages.
        let report = backfill_chunk_vectors_with(
            &m,
            &svc,
            2,
            None,
            false,
            BackfillTarget::Store {
                store: &store,
                project_id: "p",
            },
            &[],
        )
        .await
        .unwrap();

        assert_eq!(report.artifacts, 4);
        assert!(report.embedded >= 8, "{report:?}");
        assert_eq!(
            cache.transactions(),
            2,
            "one flush per page of two artifacts, not one per artifact (4) or one per run (1)"
        );
        assert_eq!(cache.len(), report.embedded);
        assert_eq!(report.embed_cache.stored, report.embedded);
    }

    /// A cache that cannot open degrades every lookup to an embed. The run is whole and the
    /// report says why the cache did nothing.
    #[tokio::test]
    async fn a_cache_failure_does_not_fail_a_backfill() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        use crate::librarian::catalog::chunk::chunks_for;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("vector-cache.db");
        let garbage = vec![0xAB_u8; 200];
        std::fs::write(&file, &garbage).unwrap();
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let seen: SeenTexts = Default::default();
        let cache = std::sync::Arc::new(crate::librarian::vector_cache::VectorCache::open(&file));
        let svc = recording_cached_svc(&seen, &cache);
        let store = InMemoryArtifactStore::default();
        let _dir = index_files(&m, &[("a.md", CACHED_BODY)]);
        let a = artifact_id_named(&m.lock(), "a.md");

        let report = store_backfill(&m, &svc, &store, "p").await;

        let chunks = chunks_for(&m.lock(), &a).unwrap().len();
        assert!(chunks >= 3);
        assert_eq!(
            report.embedded, chunks,
            "every chunk is embedded without the cache"
        );
        assert_eq!(report.embed_failed, 0);
        assert_eq!(
            report.embed_cache.status,
            crate::librarian::vector_cache::CacheStatus::Unavailable
        );
        assert_eq!(
            report.embed_cache.errors, chunks,
            "one failed lookup per chunk"
        );
        assert_eq!(report.embed_cache.hits, 0);
        assert_eq!(
            std::fs::read(&file).unwrap(),
            garbage,
            "the file is left alone"
        );
    }

    /// A run with no cache attached reports `off` and zero counts.
    #[tokio::test]
    async fn a_backfill_without_a_cache_reports_it_off() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let store = InMemoryArtifactStore::default();
        let _dir = index_files(&m, &[("a.md", CACHED_BODY)]);

        let report = store_backfill(&m, &backfill_svc(), &store, "p").await;

        assert!(report.embedded >= 3);
        assert_eq!(
            report.embed_cache,
            crate::librarian::vector_cache::CacheTally::default()
        );
        assert_eq!(report.embed_cache.status.as_str(), "off");
    }

    /// The dimension probe of a remote embedder is a compatibility check, never a vector for
    /// the cache: it stays a bare `embed_artifact` call. `learning` declares 0 until its first
    /// embed, so this run probes.
    #[tokio::test]
    async fn the_dimension_probe_is_not_cached() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        use crate::librarian::catalog::chunk::chunks_for;
        use crate::librarian::embedding::test_support::CountingEmbedder;
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let emb = CountingEmbedder::learning(4);
        let cache = std::sync::Arc::new(crate::librarian::vector_cache::VectorCache::in_memory());
        let svc = crate::librarian::embedding::EmbeddingService::new(emb.clone())
            .with_vector_cache("test-model", cache.clone());
        let store = InMemoryArtifactStore::default();
        let _dir = index_files(&m, &[("a.md", CACHED_BODY)]);
        let a = artifact_id_named(&m.lock(), "a.md");

        let report = store_backfill(&m, &svc, &store, "p").await;

        let chunks = chunks_for(&m.lock(), &a).unwrap().len();
        assert!(chunks >= 3);
        let probes = emb
            .seen()
            .iter()
            .filter(|t| t.contains("codescout backfill dimension probe"))
            .count();
        assert_eq!(probes, 1, "the run probed once: {:?}", emb.seen());
        assert_eq!(
            cache.len(),
            chunks,
            "the cache holds the chunks and not the probe"
        );
        assert_eq!(report.embed_cache.stored, chunks);
    }

    /// The cache is retried at the start of each backfill: a failed open of one run does not
    /// switch the cache off for the life of the process (C3-R13).
    #[tokio::test]
    async fn a_cache_that_failed_to_open_is_retried_by_the_next_backfill() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        use crate::librarian::catalog::chunk::chunks_for;
        use crate::librarian::vector_cache::CacheStatus;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("vector-cache.db");
        std::fs::write(&file, vec![0xAB_u8; 200]).unwrap();
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let seen: SeenTexts = Default::default();
        let cache = std::sync::Arc::new(crate::librarian::vector_cache::VectorCache::open(&file));
        let svc = recording_cached_svc(&seen, &cache);
        let store = InMemoryArtifactStore::default();
        let _a_dir = index_files(&m, &[("a.md", CACHED_BODY)]);

        let first = store_backfill(&m, &svc, &store, "p").await;
        assert_eq!(first.embed_cache.status, CacheStatus::Unavailable);

        std::fs::remove_file(&file).unwrap();
        let _b_dir = index_files(
            &m,
            &[("b.md", "# Other\n\ndelta text\n\n## More\n\nepsilon\n")],
        );
        let second = store_backfill(&m, &svc, &store, "p").await;

        let b = artifact_id_named(&m.lock(), "b.md");
        let chunks = chunks_for(&m.lock(), &b).unwrap().len();
        assert_eq!(second.embed_cache.status, CacheStatus::On);
        assert_eq!(second.embed_cache.stored, chunks);
        assert_eq!(second.embed_cache.errors, 0);
    }

    /// A run that leaves through a `?` after it embedded still writes the vectors it staged:
    /// they are valid for the next run, whatever the store did with them.
    #[tokio::test]
    async fn a_backfill_that_fails_to_write_still_flushes_what_it_staged() {
        use crate::librarian::catalog::chunk::chunks_for;
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let seen: SeenTexts = Default::default();
        let cache = std::sync::Arc::new(crate::librarian::vector_cache::VectorCache::in_memory());
        let svc = recording_cached_svc(&seen, &cache);
        let _dir = index_files(&m, &[("a.md", CACHED_BODY)]);
        let a = artifact_id_named(&m.lock(), "a.md");

        let result = backfill_chunk_vectors_with(
            &m,
            &svc,
            100,
            None,
            false,
            BackfillTarget::Store {
                store: &FailingStore,
                project_id: "p",
            },
            &[],
        )
        .await;

        assert!(result.is_err(), "the store write fails the run");
        let chunks = chunks_for(&m.lock(), &a).unwrap().len();
        assert!(chunks >= 3);
        assert_eq!(
            cache.len(),
            chunks,
            "the embedded vectors reached the cache although the run ended in an error"
        );
    }
    /// A store run drops an artifact that had a failed chunk, and writes nothing for the page.
    /// It still staged the vector of the healthy chunk, so the page's flush is not inside the
    /// "something to write" branch, and the retry reads that vector from the cache.
    #[tokio::test]
    async fn a_store_run_that_drops_an_artifact_keeps_its_embedded_vectors_in_the_cache() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        let m = parking_lot::Mutex::new(Catalog::open_in_memory().unwrap());
        let cache = std::sync::Arc::new(crate::librarian::vector_cache::VectorCache::in_memory());
        let store = InMemoryArtifactStore::default();
        let _dir = index_files(&m, &[("two.md", "# Two\n\nalpha\n\n## Second\n\nbeta\n")]);

        let rejecting =
            backfill_rejecting_svc("beta").with_vector_cache("test-model", cache.clone());
        let first = store_backfill(&m, &rejecting, &store, "p").await;
        assert_eq!(first.embed_failed, 1, "only the `beta` chunk is refused");
        assert_eq!(
            first.embedded, 0,
            "the run dropped the artifact: nothing written"
        );
        assert_eq!(
            first.embed_cache.stored, 1,
            "the page's own flush kept the healthy chunk's vector, though nothing was written"
        );

        let accepting = backfill_rejecting_svc("never-in-the-text")
            .with_vector_cache("test-model", cache.clone());
        let second = store_backfill(&m, &accepting, &store, "p").await;
        assert_eq!(second.embedded, 2, "the retry writes both chunks");
        assert_eq!(
            second.embed_cache.hits, 1,
            "the healthy chunk costs no embed"
        );
    }

    /// The same text moved to another path is not embedded again by `index_repo`, and the
    /// store holds each cached vector under the new chunk id and the new artifact id.
    #[tokio::test]
    async fn index_repo_reuses_the_vectors_of_a_moved_file() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        use crate::librarian::catalog::chunk::chunks_for;
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("docs/specs")).unwrap();
        std::fs::write(root.join("docs/specs/old.md"), CACHED_BODY).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let rules = md_rules();
        let ignore = globset::GlobSet::empty();
        let store = InMemoryArtifactStore::default();
        let seen: SeenTexts = Default::default();
        let cache = std::sync::Arc::new(crate::librarian::vector_cache::VectorCache::in_memory());
        let svc = recording_cached_svc(&seen, &cache);

        let first = index_repo(&cat, &rules, root, &ignore, Some(&svc), Some(&store), "p")
            .await
            .unwrap();
        let old_id = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/old.md"));
        let chunks = chunks_for(&cat, &old_id).unwrap().len();
        assert!(chunks >= 3);
        assert_eq!(first.embedded, chunks);
        assert_eq!(
            seen.lock().len(),
            chunks,
            "the first run embeds every chunk"
        );
        assert_eq!(cache.len(), chunks);

        std::fs::rename(
            root.join("docs/specs/old.md"),
            root.join("docs/specs/new.md"),
        )
        .unwrap();
        seen.lock().clear();
        let second = index_repo(&cat, &rules, root, &ignore, Some(&svc), Some(&store), "p")
            .await
            .unwrap();

        assert!(
            seen.lock().is_empty(),
            "a moved file is not embedded again: {:?}",
            seen.lock()
        );
        assert_eq!(second.embedded, chunks, "`embedded` is vectors written");
        let new_id = crate::librarian::ids::artifact_id_from_abs(&root.join("docs/specs/new.md"));
        let rows = chunks_for(&cat, &new_id).unwrap();
        assert_eq!(rows.len(), chunks);
        for row in rows {
            assert_eq!(
                store.chunk(&row.chunk_id),
                Some((new_id.clone(), vec![1.0, 0.0, 0.0, 0.0])),
                "the cached vector lands under the new chunk id"
            );
        }
        assert_eq!(
            store.chunks_under(&old_id),
            0,
            "the old artifact's vectors are dropped"
        );
    }

    /// One cache transaction beside each of `index_repo`'s store batches (100 vectors, then the
    /// rest). An end-of-run flush is one transaction and fails this.
    #[tokio::test]
    async fn index_repo_flushes_the_cache_with_each_batch() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        let tmp = tempfile::TempDir::new().unwrap();
        for i in 0..130u32 {
            std::fs::write(
                tmp.path().join(format!("f{i:03}.md")),
                format!("# File {i}\n\nContent {i}.\n"),
            )
            .unwrap();
        }
        let cat = Catalog::open_in_memory().unwrap();
        let store = InMemoryArtifactStore::default();
        let seen: SeenTexts = Default::default();
        let cache = std::sync::Arc::new(crate::librarian::vector_cache::VectorCache::in_memory());
        let svc = recording_cached_svc(&seen, &cache);

        let report = index_repo(
            &cat,
            &md_rules(),
            tmp.path(),
            &globset::GlobSet::empty(),
            Some(&svc),
            Some(&store),
            "p",
        )
        .await
        .unwrap();

        assert_eq!(report.embedded, 130);
        assert_eq!(cache.len(), 130, "every vector is in the cache");
        assert_eq!(cache.transactions(), 2, "the batch of 100 and the rest");
    }

    /// `index_repo` leaves at its first failed embed. The vectors it had staged are still
    /// written to the cache: the ones made before the refused chunk are good.
    #[tokio::test]
    async fn index_repo_flushes_what_it_staged_when_an_embed_fails() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(
            tmp.path().join("a.md"),
            "# A\n\nalpha text\n\n## B\n\nbeta text\n",
        )
        .unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let store = InMemoryArtifactStore::default();
        let cache = std::sync::Arc::new(crate::librarian::vector_cache::VectorCache::in_memory());
        // Refuses the chunk that holds `beta`, embeds `alpha`.
        let svc = backfill_rejecting_svc("beta").with_vector_cache("test-model", cache.clone());

        let result = index_repo(
            &cat,
            &md_rules(),
            tmp.path(),
            &globset::GlobSet::empty(),
            Some(&svc),
            Some(&store),
            "p",
        )
        .await;

        assert!(result.is_err(), "a refused chunk fails `index_repo`");
        assert_eq!(
            cache.len(),
            1,
            "the vector of the chunk embedded before the refusal reached the cache"
        );
    }

    /// The cache is retried at the start of each `index_repo` call (C3-R13).
    #[tokio::test]
    async fn a_cache_that_failed_to_open_is_retried_by_the_next_index_repo() {
        use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
        use crate::librarian::catalog::chunk::chunks_for;
        use crate::librarian::vector_cache::CacheStatus;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("vector-cache.db");
        std::fs::write(&file, vec![0xAB_u8; 200]).unwrap();
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(tmp.path().join("one.md"), CACHED_BODY).unwrap();
        let cat = Catalog::open_in_memory().unwrap();
        let rules = md_rules();
        let ignore = globset::GlobSet::empty();
        let store = InMemoryArtifactStore::default();
        let seen: SeenTexts = Default::default();
        let cache = std::sync::Arc::new(crate::librarian::vector_cache::VectorCache::open(&file));
        let svc = recording_cached_svc(&seen, &cache);

        let first = index_repo(
            &cat,
            &rules,
            tmp.path(),
            &ignore,
            Some(&svc),
            Some(&store),
            "p",
        )
        .await
        .unwrap();
        assert!(first.embedded >= 3, "a failing cache does not fail the run");
        assert_eq!(cache.status(), CacheStatus::Unavailable);

        std::fs::remove_file(&file).unwrap();
        std::fs::write(
            tmp.path().join("two.md"),
            "# Other\n\ndelta text\n\n## More\n\nepsilon\n",
        )
        .unwrap();
        index_repo(
            &cat,
            &rules,
            tmp.path(),
            &ignore,
            Some(&svc),
            Some(&store),
            "p",
        )
        .await
        .unwrap();

        let one = crate::librarian::ids::artifact_id_from_abs(&tmp.path().join("one.md"));
        let two = crate::librarian::ids::artifact_id_from_abs(&tmp.path().join("two.md"));
        assert_eq!(cache.status(), CacheStatus::On);
        // `index_repo` stamps no artifact as embedded, so the second call queued both files.
        assert_eq!(
            cache.len(),
            chunks_for(&cat, &one).unwrap().len() + chunks_for(&cat, &two).unwrap().len()
        );
    }
}
