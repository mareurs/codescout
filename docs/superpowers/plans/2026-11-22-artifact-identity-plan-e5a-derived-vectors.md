---
id: '9ab759160f5d1fed'
kind: plan
status: draft
title: 'Artifact identity Plan E5a: derived vectors (embedding layer, reindex fill, semantic reads)'
---

# Artifact identity Plan E5a: derived vectors — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** For a checkout that has opted in to the derived index, `reindex` embeds the derived chunks into a per-checkout vector store, and `doc(find, semantic)` and `context` topic mode read from it, while the old path stays byte-identical. (`status` keeps reading the old catalog's progress rows, R8.)

**Architecture:** A small trait `DerivedVectorStore` has two implementations chosen by the existing `ArtifactBackend::resolve`: sqlite-vec (a vec0 table in a sidecar file `.codescout/derived.db.vectors` beside `derived.db`) and Qdrant (one collection per checkout, keyed by derived chunk id). Embedding markers live in the sidecar for both backends. `reindex` gains a derived phase after its unchanged old phase; it embeds through the existing C3 cache with the old path's exact text composition, so a chunk the old path already embedded is a cache hit.

**Tech Stack:** Rust, rusqlite + sqlite-vec (`crate::sqlite_vec_ext`), qdrant-client (feature `server-stack`), tokio.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`. Handoff and decisions: `docs/research/2026-11-22-artifact-identity-e5-e8-rescout.md` (§ Decisions: question 1 revised to B). Seam evidence: `docs/research/data/2026-11-22-e5e8-rescout-e5.txt`; the full seam report of 2026-11-22 is summarised in § Measured seams below. Context mode C handoff: `docs/research/2026-11-19-artifact-identity-e4b3-context-scout.md`. C3 cache: `docs/research/2026-11-14-artifact-identity-plan-c3-execution-state.md`.

**Base:** `integration/identity-e4-e8-20261117` at `ab0a848f0` (E1–E4d plus `experiments` merged, gate green).

## Global Constraints

- Opt-in only: every new behaviour runs only when `tools::derived_checkout(ctx)?` is `Some` (committed root `.gitignore` line `/.codescout/derived.db*`). Without it, every tool output and every old-catalog write is byte-identical to the base (E4 rule, "old path unchanged until E8").
- No catalog lock is held across any derived read, sidecar access or vector-store call (E4a-R20; `get_derived::read_fresh` runs on `spawn_blocking`). Old ids are read after, with a short lock (`find_derived::old_ids`).
- Output naming on the derived path (G6/R3): an item names a document by `key` and `rel_path`, never `abs_path`, and carries `id` only where `DocNames::needs_id` says a key cannot address it.
- The old phase of `reindex` (`indexer::index_repo_sync`, old vectors, `mark_embedded`, progress rows) runs exactly as today. Vectors are produced on both paths until E8.
- No change to `derived.db`'s schema (`derived::schema::SCHEMA_VERSION` stays 3) and no `PARSER_VERSION` bump.
- No new tool parameter (tool-surface budget `TOOL_SURFACE_CHAR_BUDGET = 57_574`, `src/server.rs:6726`). New output fields are allowed.
- Every new constant whose name holds CAP, LIMIT, MAX, BUDGET or THRESHOLD carries the line above it that `tests/result_caps.rs` requires (`// cap-class: RESULT_CAP <surface>.<what> — probed` with a `cap_probe.rs` row, or `// cap-class: NOT_A_CAP — <why>`).
- A `#[cfg(test)] mod` sits below every production item of its file (`test_mod_above_production`, `src/server/schema_reads_tests.rs`).
- Targeted tests per commit: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <one filter>`. The full gate (`./scripts/gate.sh`) runs once at integration. Source-text tests run only in the gate.
- Commit by pathspec after `git add` and a read of `git diff --cached`; never `--no-verify`.

## Measured seams (2026-11-22, tree `ab0a848f0`)

- Derived chunk id: `build.rs:971` `fn chunk_id(rel_path, chunk_ix, content_hash) -> String` = sha256 hex. Chunk rows: `chunk(chunk_id PK, rel_path, chunk_ix, start_line, end_line, entry_token, entry_part, entry_parts, content, content_hash)`; nothing reads them in production today. `document.title` holds the artifact title; the `entry` table holds no entry title.
- Old composition: `indexer::embed_queue_from_chunks` (`indexer.rs:301-358`): text = content; if `entry_token` is `Some` and `content.trim_start()` does not start with `#`: `"{tok} — {title}\n\n{content}"` with the entry title from `entry_token::entry_titles_by_token(body)`, or `"{tok}\n\n{content}"` with no title. `input_hash = catalog::chunk::embed_input_hash(artifact_title, &text)`. Blank chunks are skipped.
- C3 cache: `EmbeddingService::embed_artifact_cached(title: Option<&str>, body: &str, read_cache: bool) -> CachedEmbed{vector, from_cache, cache_failed}`, `flush_cache()`, `model_key()`, `embedder.dimensions()`, `embedder.embed_query(q)`. `reindex` flushes per `UPSERT_BATCH` (`artifact_store.rs:170`, = 64).
- sqlite-vec is registered process-wide by `crate::sqlite_vec_ext::register()` (must run before `Connection::open`); `schema::open` of `derived.db` does not call it. vec0 0.1.9 refuses k > 4096 (measured: `k value in knn query too large, provided 8000 and the limit is 4096`); the old sqlite store already clamps with `max_knn_k() = 4096`.
- Measured full-scan cost, sqlite-vec 0.1.9, 53,105 × 768, file DB: k=200 p50 79.5 ms; k=1000 p50 165.4 ms; linear in size. This checkout has 53,105 derived chunks; its backend is Qdrant (server-build default).
- Qdrant point id: `retrieval::artifact::artifact_point_id(id) -> PointId` = UUIDv5 over the id string; batch write `QdrantWrap::artifact_upsert_points(collection, points)`; collection names via `artifact_store::artifact_collection_name(prefix, project_root)` with prefix `config.collection("artifact_chunks_")`.
- `semantic_find` (`catalog/find.rs:339`): k = max((limit+offset)·5·cap, 200), clamped by `max_knn_k`, doubled per widening, `K_CAP = 8000`; per-document cap 2 in `find`, 1 in `context`; returns `SemanticPage{hits, widenings, exhausted, candidates_capped, cap_suppressed, unresolved}`.
- `find_derived::page_item(root, DocumentRow, id, repo, holders, foreign) -> PageItem` sets `distance: None, chunk: None`; `PageItem{row, distance: Option<f32>, chunk: Option<ChunkHit>, derived: Option<DerivedFacts>}` (`find.rs:82`). `find.rs:~940` skips the derived path when `semantic` is set.
- `status` reads `reindex_progress::read_all(&ctx.catalog.lock().conn)`; `context` topic mode calls `semantic_find(.., 1, 51, 0, ..)` with `project_id` = the containing root.
- Test kit: `derived::testkit::opted_in(files) -> (TempDir, PathBuf)`, `tools::testfixture::derived_ctx(project, rows)`, `embedding::test_support::CountingEmbedder`, `VectorCache::in_memory()`, `InMemoryArtifactStore`.

## Rulings

- **R1 — Vectors and markers go in a sidecar file, `.codescout/derived.db.vectors`, not in `derived.db`.** The operator chose per-checkout storage (question 1, then B). A vec0 table inside `derived.db` would add shadow tables that break `holds_the_current_schema`, `holds_exactly`, `table_names == V2_TABLES`, `dump_tables` and the seed check, would force a v4 bump with a v3 rebuild arm, and `seed_from_main` would copy about 173 MB into every linked worktree. The sidecar matches the committed ignore glob `derived.db*`. Cost if wrong: the guard must know one more file name (Task 2); moving the tables into `derived.db` later is a schema change plus a copy.
- **R2 — No derived schema change; entry titles are read from the working-tree file at embed time.** The marker stores `input_hash`, so a title read that raced an edit produces a hash mismatch at the next `reindex` and re-embeds. Cost if wrong: one extra file read per document with entry tokens during `reindex`.
- **R3 — One shared composition function.** `embed_queue_from_chunks` and the derived phase both call `embed_text::compose`, so equal content gives an equal `input_hash` and the C3 cache serves the derived phase. Chunk-boundary parity between the old chunker and `build_chunks` is tested, not assumed (Task 1).
- **R4 — Markers in the sidecar for both backends**, keyed by `(chunk_id, store_id)`. `store_id` is `"sqlite-vec"` or the Qdrant collection name, so a seeded or copied sidecar never claims vectors that another checkout's collection holds.
- **R5 — Qdrant: one collection per checkout root**, `{config prefix}derived_chunks_{sanitized basename}_{artifact_id_from_abs(root)}` (amended in execution: the first draft, `artifact_chunks_derived_…`, started with the prefix the old fan-outs list by, so `knn(None)` swept derived collections in; the derived prefix is `DERIVED_COLLECTION_PREFIX` and a test keeps it disjoint from `ARTIFACT_COLLECTION_PREFIX`), point id `artifact_point_id(chunk_id)`, payload `chunk_id`, `rel_path`, `project_id` (= checkout root). Collections of removed worktrees are not collected in E5a; the horizon experiment `2026-11-22-measure-the-qdrant-vector-path-against-sqlite-vec-and-decide` owns that question.
- **R6 — Semantic reads on the derived path cover `Scope::Project` and `Scope::Repo` only.** Umbrella and All stay on the old path in E5a. Cost: a semantic search across members still reads old vectors until a later plan.
- **R7 — No seeding (E5b parked).** The first derived `reindex` of a checkout embeds what the C3 cache misses. Cost: a one-off embedding run per machine for chunks the old path embedded before the cache existed. Task 7 measures it.
- **R8 — `status` keeps reading the old catalog's progress rows.** The derived phase publishes its progress there with `scope = "derived"`. Moving the progress store is E8's.
- **R9 — `context` topic mode takes only its candidates from the derived path** (cap 1, limit 51), mapped to old ids with `old_ids`; the graph ranking stays on the old catalog. A candidate with no old id is dropped and counted.
- **R10 — Distances keep the existing contract:** lower is closer, sqlite-vec L2, Qdrant cosine converted as today, not comparable across backends. `max_knn_k`: sqlite-vec 4096 (measured), Qdrant `usize::MAX`.

## Review Focus

1. **A checkout with a derived index but no derived vectors yet** (never reindexed after this plan): `doc(find, semantic)` returns what it has plus a coverage field and a hint naming `reindex`; it never falls back to the old path silently. Test in Task 5.
2. **Stale vectors after an edit:** a vector whose chunk id is no longer in the `chunk` table never surfaces in results (counted as `unresolved`) and is removed by the next `reindex`. Tests in Tasks 4 and 5.
3. **A model change** (different `model_key` or dimension): markers of the old model do not count as embedded; the sqlite-vec table is dropped and recreated at the new dimension; no query mixes dimensions. Tests in Tasks 3 and 4.
4. **A linked worktree whose `derived.db` was seeded from the main checkout:** it has no sidecar (or a copied one whose markers name another store id), so its first `reindex` embeds (from the cache) into its own store. Test in Task 4.
5. **The embedder or the store fails mid-run:** markers are written only for vectors that landed; errors are counted in the output; a rerun finishes the rest. Test in Task 4.

---

### Task 1: One composition function, and the parity test

**Files:**
- Create: `src/librarian/embed_text.rs` (and `pub mod embed_text;` in `src/librarian/mod.rs`)
- Modify: `src/librarian/indexer.rs` (`embed_queue_from_chunks` calls `embed_text::compose`)
- Test: `src/librarian/embed_text.rs` (unit), `src/librarian/indexer.rs` tests (parity)

**Interfaces:**
- Produces: `pub fn compose(entry_token: Option<&str>, entry_title: Option<&str>, content: &str) -> String` — the exact rule of `embed_queue_from_chunks` today.

- [ ] **Step 1: Write the failing tests** in `embed_text.rs`:
  - `no_token_gives_the_content_unchanged`: `compose(None, Some("T"), "body")` == `"body"`.
  - `a_heading_chunk_is_not_prefixed`: `compose(Some("F-3"), Some("Title"), "## F-3 — Title\nx")` == `"## F-3 — Title\nx"`; also with leading spaces before `#`.
  - `a_continuation_chunk_gets_token_and_title`: `compose(Some("F-3"), Some("Title"), "x")` == `"F-3 — Title\n\nx"`.
  - `a_continuation_chunk_without_title_gets_the_token`: `compose(Some("F-3"), None, "x")` == `"F-3\n\nx"`.
- [ ] **Step 2:** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib embed_text` → FAIL (no module).
- [ ] **Step 3:** Implement `compose`; replace the inline rule in `embed_queue_from_chunks` with a call to it. No other change in `indexer.rs`.
- [ ] **Step 4: Parity test** in `indexer.rs` tests, `derived_chunks_compose_to_the_old_input_hashes`: build a fixture document with a front-matter title, two `## F-1 — …` / `## F-2 — …` entries, one entry longer than `CHUNK_CHARS` (2048) so it has a continuation chunk. Collect the old path's `EmbedQueueItem.input_hash` set (via `embed_queue_items` on an in-memory catalog) and the set computed from the derived chunk rows of the same file (`derived::testkit::opted_in` + build, then `compose` with `document.title` and `entry_titles_by_token(body)`, then `embed_input_hash`). Assert the two sets are equal. If the chunkers differ, the test fails: report it as BLOCKED with the first differing chunk; do not change either chunker.
- [ ] **Step 5:** `cargo test --lib embed_text` and `cargo test --lib derived_chunks_compose_to_the_old_input_hashes` → PASS; `cargo test --lib indexer` → PASS (old path unchanged).
- [ ] **Step 6: Commit** `refactor(librarian): one embed-text composition for the old and the derived chunk (E5a-R3)`.

### Task 2: The sidecar file and its guard

**Files:**
- Create: `src/librarian/derived/vectors.rs` (`pub mod vectors;` in `derived/mod.rs`)
- Modify: `src/librarian/derived/guard.rs` (the sidecar names join the guarded names), `src/librarian/derived/schema.rs` only if the path helper lives there
- Test: `src/librarian/derived/vectors.rs`

**Interfaces:**
- Produces:
  - `pub const VECTORS_REL: &str = ".codescout/derived.db.vectors";` and `pub fn vectors_in(root: &Path) -> PathBuf`
  - `pub fn open(path: &Path) -> anyhow::Result<rusqlite::Connection>` — calls `crate::sqlite_vec_ext::register()` before opening; busy timeout `schema::BUSY_TIMEOUT_MS`; WAL; creates `marker(chunk_id TEXT NOT NULL, store_id TEXT NOT NULL, model_key TEXT NOT NULL, input_hash TEXT NOT NULL, PRIMARY KEY (chunk_id, store_id)) WITHOUT ROWID`; `PRAGMA user_version = 1`; refuses a newer version unchanged, rebuilds-empty an older one.
  - `pub fn markers(conn: &Connection, store_id: &str, model_key: &str) -> anyhow::Result<HashMap<String, String>>` (chunk_id → input_hash)
  - `pub fn record(conn: &mut Connection, store_id: &str, model_key: &str, rows: &[(String, String)]) -> anyhow::Result<()>` (one transaction, upsert)
  - `pub fn forget(conn: &mut Connection, store_id: &str, chunk_ids: &[String]) -> anyhow::Result<u64>`
  - `pub fn forget_model(conn: &mut Connection, store_id: &str) -> anyhow::Result<u64>` (all markers of a store, used on a dimension change)

- [ ] **Step 1: Failing tests:** `open_creates_the_marker_table_once` (reopen keeps rows); `markers_of_another_model_or_store_are_not_returned`; `record_then_forget_round_trips`; `a_newer_sidecar_is_refused_and_left_unchanged`; `the_guard_refuses_a_sidecar_that_is_a_link_or_tracked` (mirror the existing `derived.db` guard tests in `guard.rs` for the new name); `the_committed_ignore_line_covers_the_sidecar` (`git check-ignore` in an `opted_in` fixture returns the sidecar path).
- [ ] **Step 2:** run `cargo test --lib derived::vectors` → FAIL.
- [ ] **Step 3:** Implement. Guard: the same refusals that `reader::open_fresh_body` applies to `derived.db` (`refuse_unsafe_catalog_path`, `refuse_unless_ignored`) apply to the sidecar path before `open`; add its `-wal`/`-shm` names wherever `guard::CATALOG_NAMES` lists `derived.db`'s.
- [ ] **Step 4:** run the filter and `cargo test --lib derived::guard` → PASS.
- [ ] **Step 5: Commit** `feat(derived): the vectors sidecar beside derived.db, with markers and the derived.db guard (E5a-R1, R4)`.

### Task 3: `DerivedVectorStore` and its two backends

**Files:**
- Create: `src/librarian/derived_vectors.rs` (trait, sqlite-vec impl, factory, in-memory double under `#[cfg(test)] pub mod test_support`), `src/librarian/derived_vectors_qdrant.rs` (`#[cfg(feature = "server-stack")]`)
- Modify: `src/librarian/mod.rs` (`build_tool_context_with` builds the factory beside `artifact_store`), `src/tools/core/types.rs` or wherever `ToolContext` is defined (new field), the test-context builder (`TestToolContextBuilder::with_derived_vectors`)
- Test: in each new file

**Interfaces:**
- Produces:
  - `pub struct DerivedVector<'a> { pub chunk_id: &'a str, pub rel_path: &'a str, pub vector: &'a [f32] }`
  - `#[async_trait] pub trait DerivedVectorStore: Send + Sync { fn store_id(&self) -> String; fn max_knn_k(&self) -> usize; async fn upsert(&self, items: &[DerivedVector<'_>]) -> anyhow::Result<()>; async fn remove(&self, chunk_ids: &[String]) -> anyhow::Result<()>; async fn knn(&self, query: &[f32], k: usize) -> anyhow::Result<Vec<(String, f32)>>; }` — `knn` returns chunk ids, closest first, lower is closer.
  - `pub trait DerivedVectorsFactory: Send + Sync { fn for_checkout(&self, root: &Path) -> anyhow::Result<Arc<dyn DerivedVectorStore>>; }`
  - `ToolContext.derived_vectors: Option<Arc<dyn DerivedVectorsFactory>>` — `Some` exactly when `ctx.artifact_store` is `Some`; backend from `ArtifactBackend::resolve(Some(root))` per checkout.
  - sqlite-vec: `SqliteVecDerivedStore` over `vectors::open(vectors_in(root))`; vec0 table `chunk_vec(chunk_id TEXT PRIMARY KEY, embedding FLOAT[<dim>])` created at the first `upsert` with that batch's dimension; a batch of another dimension drops and recreates the table and calls `vectors::forget_model`; `max_knn_k` = 4096 (`// cap-class: NOT_A_CAP — sqlite-vec 0.1.9 refuses a larger k (measured 2026-11-22)`); `store_id` = `"sqlite-vec"`.
  - Qdrant: `QdrantDerivedStore` per R5, cosine, created lazily at the first `upsert` with that dimension; `store_id` = the collection name.
  - Test double: `test_support::InMemoryDerivedStore` (exact L2, records calls).

- [ ] **Step 1: Failing tests (sqlite-vec):** `knn_returns_the_nearest_chunk_first`; `upsert_twice_keeps_one_vector_per_chunk`; `remove_drops_the_vectors`; `a_new_dimension_recreates_the_table_and_forgets_the_markers`; `k_above_4096_is_clamped_by_the_caller_contract` (`max_knn_k() == 4096`). Qdrant tests follow the pattern of the existing `QdrantArtifactStore` tests (behind the same feature and test gating they use); at least `the_collection_name_is_per_checkout_and_starts_with_the_prefix` runs without a server.
- [ ] **Step 2:** `cargo test --lib derived_vectors` → FAIL.
- [ ] **Step 3:** Implement; wire the factory in `build_tool_context_with`. The source-text test on `src/librarian/mod.rs` (every `EmbeddingService::with_budget(` followed by `.with_vector_cache`) must stay green; do not add a `with_budget` call.
- [ ] **Step 4:** `cargo test --lib derived_vectors` → PASS; `cargo build --no-default-features` succeeds (lean build has no Qdrant).
- [ ] **Step 5: Commit** `feat(librarian): DerivedVectorStore with sqlite-vec and Qdrant backends (E5a-R5, R10)`.

### Task 4: The derived phase of `reindex`

**Files:**
- Create: `src/librarian/tools/reindex_derived.rs` (production first, tests module last)
- Modify: `src/librarian/tools/reindex.rs` (call the phase after the old phase; add the output field), `src/librarian/derived/query.rs` (chunk reader)
- Test: `src/librarian/tools/reindex_derived.rs`

**Interfaces:**
- Consumes: `embed_text::compose` (Task 1), `vectors::{open, markers, record, forget}` (Task 2), `DerivedVectorsFactory` (Task 3).
- Produces:
  - `pub struct ChunkForEmbed { pub chunk_id: String, pub rel_path: String, pub entry_token: Option<String>, pub content: String }` and `pub fn chunks_for_embed(conn: &Connection) -> anyhow::Result<Vec<ChunkForEmbed>>` in `derived/query.rs` (ordered by rel_path, chunk_ix)
  - `pub struct DerivedEmbedReport { pub chunks: usize, pub embedded: usize, pub from_cache: usize, pub up_to_date: usize, pub removed: usize, pub errors: Vec<String> }` (serialised as the `reindex` output field `derived_embed`; `errors` capped like `embed_errors`, 20)
  - `pub async fn run(ctx: &ToolContext, project: &CurrentProject, svc: &EmbeddingService, reembed: bool) -> anyhow::Result<DerivedEmbedReport>`

Flow of `run` (the order is the contract): `read_fresh` → `chunks_for_embed` + document titles (`query::documents`) → for each document with an entry token, `entry_titles_by_token` over its working-tree text → `compose` + `embed_input_hash(document title, text)`, skipping blank content → open the store (`for_checkout(root)`) and the sidecar → `markers(store_id, svc.model_key())` → a chunk is up to date when its marker hash equals its hash and `!reembed` → embed the rest with `embed_artifact_cached(title, text, !reembed)` (concurrency `svc.concurrency()`, as the old phase) → per `UPSERT_BATCH`: `store.upsert`, then `record` for that batch only, then `svc.flush_cache()` → `remove` and `forget` every marked chunk id that is not live → publish and clear a progress row with `scope = "derived"` the way the old phase does.

`reindex` calls `run` only when `derived_checkout(ctx)?` is `Some`, the scope is `Project` or `Repo`, and both `ctx.embedding` and `ctx.derived_vectors` are `Some`; otherwise `derived_embed` is absent from the output.

- [ ] **Step 1: Failing tests** (fixture: `opted_in` with two documents, one with entries; `CountingEmbedder::new(4)`; `VectorCache::in_memory()`; `InMemoryDerivedStore`):
  - `the_first_run_embeds_every_chunk_and_records_markers` (`embedded == chunks`, markers == chunk ids).
  - `a_second_run_embeds_nothing` (`up_to_date == chunks`, embedder calls unchanged).
  - `a_chunk_the_cache_holds_is_not_sent_to_the_embedder` (pre-stage one hash in the cache; `from_cache == 1`).
  - `an_edited_document_re_embeds_only_its_changed_chunks_and_removes_the_stale_ones` (commit an edit; `removed >= 1`; the store no longer holds the old ids).
  - `reembed_re_embeds_every_chunk_without_reading_the_cache`.
  - `a_failing_batch_leaves_no_marker_for_its_chunks` (store fails on the second upsert; markers only for batch one; `errors` non-empty; a rerun completes).
  - `a_new_model_key_counts_nothing_as_up_to_date`.
  - `a_seeded_worktree_embeds_into_its_own_store` (sidecar copied from another checkout with markers under another `store_id`: all chunks embedded).
  - `a_checkout_that_has_not_opted_in_has_no_derived_embed_field` and the old-phase output is byte-identical to the base for it.
  - `the_derived_phase_publishes_a_progress_row_with_scope_derived` (read through `status`).
- [ ] **Step 2:** `cargo test --lib reindex_derived` → FAIL.
- [ ] **Step 3:** Implement `chunks_for_embed`, `run`, and the call in `reindex.rs`.
- [ ] **Step 4:** `cargo test --lib reindex_derived` and `cargo test --lib reindex` → PASS.
- [ ] **Step 5: Commit** `feat(reindex): embed the derived chunks into the checkout's vector store (E5a-R2, R7, R8)`.

### Task 5: `doc(find, semantic)` on the derived path

**Files:**
- Create: `src/librarian/tools/find_semantic_derived.rs`
- Modify: `src/librarian/tools/find.rs` (route `semantic` at `Project`/`Repo` when opted in), `src/librarian/derived/query.rs` (chunk rows by ids)
- Test: `src/librarian/tools/find_semantic_derived.rs`

**Interfaces:**
- Consumes: Tasks 2–4; `find_derived::{page_item, old_ids}`; the filter evaluation that `find_derived::derived_page` applies (read it before writing; reuse it, do not write a second filter evaluator).
- Produces:
  - `pub fn chunks_by_ids(conn: &Connection, ids: &[String]) -> anyhow::Result<Vec<ChunkHit>>` in `derived/query.rs`
  - `pub struct DerivedSemanticPage { pub items: Vec<PageItem>, pub widenings: u32, pub exhausted: bool, pub candidates_capped: bool, pub cap_suppressed: usize, pub unresolved: usize, pub embedded: usize, pub chunks: usize }`
  - `pub async fn semantic_page(ctx: &ToolContext, project: &CurrentProject, query: &[f32], filter: Option<&FilterNode>, archived: bool, max_per_doc: usize, limit: usize, offset: usize) -> anyhow::Result<DerivedSemanticPage>` — the widening loop of `semantic_find` (start k = max((limit+offset)·5·max_per_doc, 200), clamp by `store.max_knn_k()`, double per widening, stop on enough hits, store exhausted, or the clamp), hydrating through `read_fresh` (`chunks_by_ids` + `query::documents`); a chunk id with no chunk row counts as `unresolved`.

Output: items as the derived non-semantic path renders them (`key`, `rel_path`, `id` per `needs_id`), plus `distance` (3 dp) and `matched` exactly as the old semantic path renders them. Page-level: `semantic_coverage: {"embedded": <markers of this store and model>, "chunks": <chunk rows>}` and, when `embedded < chunks`, a hint that names `reindex` and the two counts.

- [ ] **Step 1: Failing tests:** `the_nearest_document_comes_first_with_its_matched_chunk`; `two_chunks_of_one_document_count_once_per_cap` (cap 2); `a_filter_on_kind_widens_until_the_page_is_full`; `a_vector_whose_chunk_is_gone_is_counted_unresolved_and_not_shown`; `a_checkout_with_no_vectors_returns_an_empty_page_with_coverage_and_the_reindex_hint`; `items_name_key_and_rel_path_and_no_abs_path`; `umbrella_scope_semantic_stays_on_the_old_path` (R6); `not_opted_in_is_byte_identical_to_the_base`.
- [ ] **Step 2:** `cargo test --lib find_semantic_derived` → FAIL.
- [ ] **Step 3:** Implement and route in `find.rs`.
- [ ] **Step 4:** `cargo test --lib find_semantic_derived` and `cargo test --lib find` → PASS.
- [ ] **Step 5: Commit** `feat(find): semantic search on the derived index at project and repo scope (E5a-R6)`.

### Task 6: `context` topic mode takes its candidates from the derived path

**Files:**
- Modify: `src/librarian/tools/context.rs`
- Test: `src/librarian/tools/context.rs` tests (or a `context_derived_tests.rs` beside it, matching how the file organises tests)

**Interfaces:**
- Consumes: `find_semantic_derived::semantic_page` (Task 5) with `max_per_doc = 1`, `limit = 51`, `offset = 0`; `find_derived::old_ids`.
- Produces: when `derived_checkout(ctx)?` is `Some` and the scope is `Project`, the topic candidates are the old ids of the derived hits, in hit order; a hit with no old id is dropped and counted in a new output field `derived_candidates_without_old_id`. Everything after candidate selection is unchanged.

- [ ] **Step 1: Failing tests:** `topic_candidates_come_from_the_derived_vectors_when_opted_in`; `a_derived_hit_with_no_old_id_is_dropped_and_counted`; `not_opted_in_context_is_byte_identical_to_the_base`.
- [ ] **Step 2:** `cargo test --lib context` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `cargo test --lib context` → PASS.
- [ ] **Step 5: Commit** `feat(context): topic candidates from the derived vectors when opted in (E5a-R9)`.

### Task 7: Guides, a live measurement, and the gate

**Files:**
- Modify: the `librarian` guide (`get_guide("librarian")` source under `src/prompts/guides/`) — one short paragraph: on an opted-in checkout, semantic search reads the checkout's own vectors; `reindex` fills them; `semantic_coverage` says how far. State the current situation only, no history.
- Modify: `docs/PROBES.md` if a probe row names the old semantic path as the only one.
- Create: `docs/research/data/2026-11-2x-e5a-first-derived-reindex.txt` (the measurement below).

- [ ] **Step 1:** Edit the guide; run `cargo test --lib prompts` → PASS (byte budgets).
- [ ] **Step 2: Measure** on a copy, never on the main checkout's live store: a fresh linked worktree of the branch, opted in, release build, `reindex` at `scope=project`; record wall time, `derived_embed` (`embedded`, `from_cache`, `up_to_date`), and then 10 `doc(find, semantic)` calls (with and without a `kind` filter) with their wall times. This is the R7 cost and the first real-query data point for the horizon experiment.
- [ ] **Step 3:** `./scripts/gate.sh` with `timeout_secs`, in the background → all lanes 0.
- [ ] **Step 4: Commit** `docs(librarian): semantic search on the derived index; first derived reindex measured (E5a)`.

## Left to the implementer

- Names of private helpers, file-internal structure, and how tests share fixtures.
- Qdrant test gating: follow the existing `QdrantArtifactStore` tests.
- The exact wording of the hint in Task 5, within the negative-results ADR (`docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`): name the scope and the counts.

## Self-review notes

- Spec coverage: E5's scope in the re-scout (reindex drives derived embedding; store keyed by derived chunk id; `doc(find, semantic)`, `status`, `context` mode C) maps to Tasks 3–6; seeding is parked (R7); deletion of `refile` belongs to E7 (re-scout).
- Types: `DerivedVector`, `DerivedVectorStore`, `DerivedVectorsFactory`, `ChunkForEmbed`, `DerivedEmbedReport`, `DerivedSemanticPage`, `ChunkHit` (existing) are used with the same names in every task.
