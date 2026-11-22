---
id: '06e3ac12451907c8'
kind: plan
status: draft
title: 'Artifact identity Plan E5c: umbrella semantic search, status and reindex on the derived stores; Qdrant dimension recovery'
---

# Artifact identity Plan E5c: umbrella, status and dimension recovery — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On opted-in checkouts, `doc(find, semantic)` at scope `umbrella`/`all`, `reindex` at scope `umbrella` and `status` use the derived vector stores of E5a instead of the old catalog, and a Qdrant derived store recovers by itself from an embedding-dimension change.

**Architecture:** Umbrella semantic search fans out over the umbrella's member checkouts (`scope::derived_members`, the structured page's rule: every member opted in, or the whole call goes to the old catalog), runs E5a's one-checkout semantic page per member concurrently against one deadline, and merges the pages by distance. `reindex` at scope `umbrella` runs E5a's derived phase once per opted-in member. The derived phase publishes its progress rows into a new `progress` table of the vectors sidecar, and `status` reads them read-only beside the old catalog's rows. `DerivedVectorStore` gains `dimension`, `recreate` and `metric`; the derived phase probes the dimension before embedding.

**Tech Stack:** Rust, rusqlite + sqlite-vec, qdrant-client (feature `server-stack`), tokio, futures.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`. Decision: D2 of `docs/research/2026-11-22-artifact-identity-e6-e8-remeasure.md` (id `22da747e854dd556`). Previous plan: `docs/superpowers/plans/2026-11-22-artifact-identity-plan-e5a-derived-vectors.md` (id `9ab759160f5d1fed`). Bug fixed here: bugs box `2026-11-22-qdrant-backed-derived-store-cannot-recover-from-an-embedding` (its **Fix** section is the design of Task 1). E5a residuals that touch this code: local box `identity-e5-e8` (`~/.cache/codescout-resident/codescout/local`).

**Base:** `integration/identity-e4-e8-20261117` at `9a8655548` (E1–E5a plus `experiments` `399f8f209`, gate green).

## Global Constraints

- Opt-in only: a member or checkout is read on the derived path only when it has opted in (committed root `.gitignore` line `/.codescout/derived.db*`; `derived::guard::opted_in`). A context that does not read derived, or a checkout that has not opted in, gets output byte-identical to the base.
- Pages never mix stores (E4b2-R9): at scope `umbrella`/`all`, one member that has not opted in sends the whole semantic call to the old catalog, marked with `find_derived::mark_old_catalog` as the structured page is.
- No catalog lock is held across any derived read, sidecar access or vector-store call (E4a-R20).
- Output naming on the derived path: items name a document by `key` and `rel_path`, never `abs_path`; members are named by repo name (`query::checkout_name`) or directory name (`fanout::dir_name`), never by path.
- The old phase of `reindex` and the old catalog's progress rows are unchanged: the old phase still publishes into `catalog_meta`, `status` still shows those rows.
- No change to `derived.db`'s schema (`SCHEMA_VERSION` stays 3); the vectors sidecar keeps `FORMAT_VERSION = 1` (R2).
- No new tool parameter (`TOOL_SURFACE_CHAR_BUDGET = 57_574`, `src/server.rs:6726`). New output fields are allowed.
- Every new constant whose name holds CAP, LIMIT, MAX, BUDGET or THRESHOLD carries its `// cap-class:` line (`tests/result_caps.rs`).
- A `#[cfg(test)] mod` sits below every production item of its file.
- Expected failures are `RecoverableError`, not `anyhow::bail!` (`get_guide("error-handling")`).
- Targeted tests per commit: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <filter>`; the full gate once at integration. Run `cargo clippy --workspace --all-targets --features server-stack -- -D warnings` by hand before integration whenever a Qdrant file changed (the gate has no server-stack lane, `scripts/gate.sh:349`).
- Commit by pathspec after `git add` and a read of `git diff --cached`; never `--no-verify`.

## Measured seams (2026-11-22, tree `9a8655548`)

- `find.rs:984-992`: the derived semantic page runs only for `Scope::Project | Scope::Repo`. `find.rs:993-1048`: the structured page at `Umbrella | All` calls `scope::derived_members(ctx, scope)?` and, when `not_opted_in` is empty, `find_derived::derived_page_scoped(ctx, members, base, archived, limit, offset) -> (page, FanoutNotes)`; otherwise `mark_old_catalog(response, names, no_git)` (`find_derived.rs:279`).
- `scope::Members{checkouts: Vec<Member{git_root, prefixes}>, not_opted_in, no_git}`; `members_of` maps `All` to the umbrella (`resolve_scope` refuses `All` without an umbrella). A member's `prefixes` are `""` (whole checkout) or `"<dir>/"`.
- `find_semantic_derived::semantic_page(ctx, project: &CurrentProject, scope, query, filter, max_per_doc, limit, offset) -> Result<DerivedSemanticPage>`; it computes `under` from `scope` (`Project` → `subdirectory_prefix(project)`, `Repo` → `None`) and bails on `Umbrella | All` (`:114-121`). `DerivedSemanticPage{items: Vec<PageItem>, widenings, exhausted, candidates_capped, cap_suppressed, unresolved, embedded, chunks, store_empty}`; `PageItem.distance: Option<f32>`. `dimension_refusal` builds the recoverable dimension error.
- `fanout::fanout_budget(tool_timeout_secs) -> Duration` (half the tool timeout); `FanoutNotes{pending, failed: Vec<(String, String)>, members}` and its hint rendering (`find_derived.rs:218-272`).
- Distances: `SqliteVecDerivedStore` uses vec0's default L2 (`derived_vectors.rs:201-255`); `QdrantDerivedStore::knn` returns cosine distance `1 - similarity` (`derived_vectors_qdrant.rs:154`). The backend is chosen per checkout (`ArtifactBackend::resolve`, env first, then `.codescout/project.toml` `[librarian] vector_backend`), so members can differ.
- `reindex.rs:309-374`: scope `All` targets every workspace root (or `--repo`), `Umbrella` the umbrella's members; `reindex.rs:857-874`: the derived phase runs only at `Project | Repo`, through `derived_checkout(ctx)` and `reindex_derived::run(ctx, project: &CurrentProject, svc, reembed) -> Result<DerivedEmbedReport>`. `run` reads the checkout through `get_derived::read_fresh(project, …)`; it publishes progress with `scope = "derived"` into the old catalog (`reindex_derived.rs:274-386`: `prune_dead`, `publish`, `clear` on `ctx.catalog`).
- `reindex_progress` (`src/librarian/reindex_progress.rs`): rows `reindex_in_progress:<pid>` in `catalog_meta`, JSON `ReindexProgress{pid, started_ms, heartbeat_ms, done, total, scope}`; `publish`, `clear`, `read_all -> Snapshot{runs, unparseable}`, `prune_dead`, `is_alive`. `status.rs:46-102` renders `running`, `note`, and `stale`/`unparseable` only when non-empty; it never takes a write lock.
- Sidecar `derived/vectors.rs`: `FORMAT_VERSION = 1`, one table `marker`; `open(path)` takes an IMMEDIATE transaction and runs DDL only when the version differs; `open_in(git_root)` adds the guard refusals.
- Qdrant: the derived collection is per checkout (`derived_collection_name`), so recreating it touches no other checkout. `QdrantDerivedStore::upsert` calls `ensure_artifacts_collection` once (`ensured` flag), which returns as soon as the collection exists (`retrieval/artifact.rs:49-52`). A collection's vector size is read by `client.collection_info(name)` + `dense_vector_size(&info)` (private, `retrieval/code_store.rs:428,487`); `client.delete_collection(name)` exists.
- `CurrentProject{abs_path, git_root, main_root, umbrella}`.

## Rulings

- **R1 — Umbrella semantic merges member pages by distance, one metric per page.** Each answering member's page is asked for `limit + offset` items at offset 0, the items are merged by `distance` ascending (ties: member repo name, then `rel_path`), and the merged list is cut at `offset..offset + limit`. When the answering members' stores report different `DistanceMetric`s, distances are not comparable: the page interleaves the members' items by rank (first of each member in member order, then second, …) and sets `hints.semantic_mixed_metrics_hint`. Cost if wrong: a mixed-backend umbrella ranks by rank, not by closeness.
- **R2 — The sidecar keeps `FORMAT_VERSION = 1` and gains `progress` additively.** `open` runs `CREATE TABLE IF NOT EXISTS progress (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID` in its transaction on every open, so a v1 sidecar keeps its markers (no re-embed) and an older binary still opens a sidecar that holds the extra table. A version bump was rejected: an older binary would refuse the file, and four profiles run mixed binaries. Cost if wrong: a later real format change must bump to 2 knowing `progress` exists.
- **R3 — `status` reads the derived rows read-only.** A new reader opens the sidecar with `SQLITE_OPEN_READ_ONLY`, creates nothing, and returns no rows when the file or the table is absent; an error there is reported in the output field `derived_progress_error` and never fails `status`. Rows from the sidecar render with `"store": "derived"`; old rows are rendered as today (no new field), so a checkout that has not opted in gets byte-identical output. `status` reads the current checkout's sidecar only (it has no scope parameter).
- **R4 — `reindex` at scope `umbrella` runs the derived phase per opted-in member, one after another**, after the old phase. Output: `derived_embed = {"members": [{"checkout": <name>, …DerivedEmbedReport fields}], "not_opted_in": [<names>]}`; at `project`/`repo` the E5a shape stays. A member's phase that cannot start is its entry's `errors`. Scope `all` keeps no derived phase: its targets are the workspace roots list (`[[roots]]`, deprecated), not checkouts. Sequential, because the embedder is the bottleneck.
- **R5 — One member's failure does not fail the umbrella page.** A member whose page errs (including a dimension refusal) is named in `FanoutNotes.failed` with its message; a member not done at the deadline is in `pending`; both are left out of the page and of `semantic_coverage`. Only when every member fails does the call return the first member's error.
- **R6 — The dimension probe runs before embedding, forget before recreate.** `reindex_derived::run` compares `store.dimension()` with `svc.embedder.dimensions()`; on a mismatch it calls `vectors::forget_model(&mut sidecar, &store_id)` first, then `store.recreate(dim)` (a crash between them leaves vectors without markers, which re-embed: the safe direction). After the first batch whose upsert fails with a dimension error the loop stops and names it in `errors`. `dimension()` returns `Ok(None)` for an absent store or table; Qdrant maps a failed `collection_info` to `Ok(None)` (the upsert then fails loudly, and the loop stop caps the cost at one batch).
- **R7 — `context` topic mode is out of scope.** It reads the derived store at project scope only (E5a); nothing here changes it.

## Review Focus

1. An umbrella with one member whose store holds another model's dimension → that member is in `semantic_fanout` `failed` with the dimension message naming `reindex`; the others answer (Task 4 test `a_member_with_a_stale_dimension_is_named_and_the_others_answer`).
2. A v1 sidecar written by E5a (markers, no `progress` table) opened by this build → the markers survive and the table is added (Task 2 test `an_e5a_sidecar_keeps_its_markers_and_gains_the_progress_table`).
3. `status` while a reindex holds the sidecar's write transaction → `status` returns the derived row promptly and takes no write lock (Task 2 test `status_reads_a_derived_row_while_a_writer_holds_the_sidecar`).
4. An umbrella whose members use different backends → interleaved by rank with `semantic_mixed_metrics_hint`, never a merged distance order (Task 4 test `members_with_different_metrics_are_interleaved_and_say_so`).
5. A Qdrant probe that cannot read the collection (`dimension()` → `None`) followed by a refused upsert → the loop stops after that batch, records no marker, and the next run retries (Task 1 test `a_dimension_error_the_probe_missed_stops_the_loop_after_one_batch`).

---

### Task 1: Dimension recovery for every derived store

**Files:**
- Modify: `src/librarian/derived_vectors.rs` (trait, `SqliteVecDerivedStore`, `test_support::InMemoryDerivedStore`)
- Modify: `src/librarian/derived_vectors_qdrant.rs`
- Modify: `src/retrieval/artifact.rs` (or `code_store.rs`: expose the dense vector size)
- Modify: `src/librarian/tools/reindex_derived.rs`
- Test: in those files' test modules; the ignored live-Qdrant test beside the existing one in `derived_vectors_qdrant.rs`

**Interfaces:**
- Produces: on `DerivedVectorStore`: `async fn dimension(&self) -> anyhow::Result<Option<usize>>`, `async fn recreate(&self, dim: usize) -> anyhow::Result<()>`, `fn metric(&self) -> DistanceMetric`; `pub enum DistanceMetric { L2, Cosine }` in `derived_vectors.rs`. `InMemoryDerivedStore::with_dimension(dim)` for tests (and it records `recreate` calls). `QdrantWrap::collection_dense_size(&self, name) -> Result<Option<u64>>` (fail-open to `None`, as `code_store.rs` does).

- [ ] **Step 1: Write the failing tests** (`reindex_derived.rs` tests, `InMemoryDerivedStore` and `CountingEmbedder::new(8)`):
  - `a_dimension_change_forgets_the_markers_then_recreates_and_lands_every_chunk`: store reports `Some(4)`, service dimension 8, sidecar holds markers → after `run`: `recreate(8)` was called once, the markers under the old model are gone before it (assert the order with a store double that reads the sidecar's marker count inside `recreate` and records it: 0), and `report.embedded == report.chunks`.
  - `a_dimension_error_the_probe_missed_stops_the_loop_after_one_batch`: `dimension()` → `None`, every upsert fails with a dimension message → exactly one upsert attempt, `report.errors` names the dimension, no marker recorded.
  - `a_matching_dimension_does_not_recreate`: `Some(8)` and 8 → no `recreate` call.
  - In `derived_vectors.rs`: `sqlite_dimension_reads_the_table_and_recreate_drops_it` (`None` before the first upsert, `Some(d)` after, `recreate(e)` leaves an empty table of `e`), `metrics_are_l2_for_sqlite_and_cosine_for_qdrant` (Qdrant via a constructed store, no server).
- [ ] **Step 2: Run them** — `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib reindex_derived` and `… derived_vectors`. Expected: FAIL to compile (methods absent).
- [ ] **Step 3: Implement.** sqlite-vec maps `dimension` onto its existing table-dimension read and `recreate` onto its existing drop-and-create path (the one `upsert` takes on a new dimension). Qdrant: `dimension` via `collection_dense_size`; `recreate` deletes and creates the collection at `dim`, then resets `ensured` to true. The probe and the stop follow R6; recognise a dimension error by the store's own message shape (one helper, `is_dimension_error(&anyhow::Error) -> bool`, used by the loop and documented next to the stores' messages).
- [ ] **Step 4: Run the tests again** — expected PASS; also `cargo clippy --workspace --all-targets --features server-stack -- -D warnings`.
- [ ] **Step 5: Commit** — `fix(librarian): a derived store recovers from an embedding-dimension change: probe, forget the markers, recreate (E5c Task 1)`. The controller closes the bug entry on `experiments` in the main checkout after integration, with a terminal status the bugs readme declares (`codescout box bugs` lists them), citing SHA and patch-id — box writes refuse a linked worktree.

### Task 2: Derived progress rows in the sidecar, and `status` reads them

**Files:**
- Modify: `src/librarian/derived/vectors.rs`
- Modify: `src/librarian/reindex_progress.rs`
- Modify: `src/librarian/tools/reindex_derived.rs`
- Modify: `src/librarian/tools/status.rs`

**Interfaces:**
- Produces: `reindex_progress::Table { CatalogMeta, Sidecar }`; `publish_in(conn, table, p)`, `clear_in(conn, table, pid)`, `read_all_in(conn, table) -> Result<Snapshot>`, `prune_dead_in(conn, table) -> Result<usize>`; the existing `publish`/`clear`/`read_all`/`prune_dead` delegate with `Table::CatalogMeta` (old callers unchanged). `vectors::read_progress(git_root: &Path) -> anyhow::Result<Option<reindex_progress::Snapshot>>` (R3).

- [ ] **Step 1: Write the failing tests:**
  - `vectors.rs`: `an_e5a_sidecar_keeps_its_markers_and_gains_the_progress_table` (build a v1 sidecar with only `marker` and one row, as E5a's `open` made it; `open` again → the marker row is still there, `progress` exists, `user_version` is 1); `read_progress_creates_nothing_and_answers_none_without_a_file`.
  - `reindex_progress.rs`: `sidecar_rows_round_trip_and_stay_out_of_catalog_meta` (publish into `Table::Sidecar` on a sidecar connection, `read_all_in` finds it; a catalog connection's `read_all` does not).
  - `reindex_derived.rs`: `the_derived_phase_publishes_into_the_sidecar_not_the_catalog` (during the loop a row with `scope == "derived"` is in the sidecar — read it from inside an embedder double — and the catalog's `read_all` is empty; after `run`, the sidecar row is cleared).
  - `status.rs`: `status_shows_a_derived_row_with_its_store` (opted-in context with a published sidecar row → `running[0]["store"] == "derived"`); `status_on_a_checkout_that_has_not_opted_in_is_unchanged` (same JSON as the base function on the same catalog rows); `status_reads_a_derived_row_while_a_writer_holds_the_sidecar` (another connection holds `BEGIN IMMEDIATE` on the sidecar → `status` returns within 1 s with the row).
- [ ] **Step 2: Run them** — `… cargo test --lib reindex_progress`, `… derived::vectors`, `… tools::status`, `… reindex_derived`. Expected: FAIL.
- [ ] **Step 3: Implement** per R2 and R3. `status` reads `read_progress` for `derived_checkout(ctx)`'s git root when it is `Some`, renders those rows with `"store": "derived"` into `running`/`stale`, puts their `unparseable` keys under `unparseable` too, and extends the negative note by one sentence naming the sidecar when the checkout is opted in. `reindex_derived::run` uses `Table::Sidecar` on its sidecar connection for `prune_dead_in`/`publish_in`/`clear_in`.
- [ ] **Step 4: Run the tests again** — expected PASS.
- [ ] **Step 5: Commit** — `feat(librarian): the derived phase publishes its progress in the vectors sidecar and status reads it (E5c Task 2)`.

### Task 3: `reindex` at scope `umbrella` runs the derived phase per member

**Files:**
- Modify: `src/librarian/tools/reindex.rs` (`derived_embed`, ~857-874 and the output ~1097)
- Modify: `src/librarian/tools/reindex_derived.rs` (a serialisable member report)

**Interfaces:**
- Consumes: `scope::derived_members(ctx, Scope::Umbrella) -> Result<Option<Members>>` (it also checks that the context reads derived; `None` → no derived phase); `reindex_derived::run` (Task 1/2 version).
- Produces: `reindex_derived::UmbrellaEmbedReport { members: Vec<MemberEmbedReport>, not_opted_in: Vec<String> }`, `MemberEmbedReport { checkout: String, #[serde(flatten)] report: DerivedEmbedReport }`.

- [ ] **Step 1: Write the failing tests** (`reindex.rs` tests, umbrella of two opted-in members and one that has not opted in, `InMemoryDerivedFactory`, `CountingEmbedder`):
  - `an_umbrella_reindex_embeds_every_opted_in_member`: `derived_embed.members` has two entries named by checkout, each `embedded == chunks > 0`; `not_opted_in` names the third; the factory saw both member roots.
  - `an_umbrella_reindex_with_no_opted_in_member_has_no_derived_embed`: field absent, rest of the output equal to the base.
  - `a_member_that_cannot_start_is_its_entrys_error`: one member's derived index unreadable → its entry has `errors`, the other member is embedded.
  - `scope_all_runs_no_derived_phase`.
- [ ] **Step 2: Run them** — `… cargo test --lib tools::reindex::`. Expected: FAIL.
- [ ] **Step 3: Implement** per R4: build a `CurrentProject{abs_path: git_root, git_root, main_root: None, umbrella: current.umbrella.clone()}` per `Member` (a linked-worktree session's own checkout is already the member, `members_of`), name it by `fanout::dir_name`, run members sequentially.
- [ ] **Step 4: Run the tests again** — expected PASS.
- [ ] **Step 5: Commit** — `feat(librarian): reindex at scope umbrella embeds each opted-in member's derived chunks (E5c Task 3)`.

### Task 4: `doc(find, semantic)` at scope `umbrella`/`all` reads the members' derived stores

**Files:**
- Modify: `src/librarian/tools/find_semantic_derived.rs`
- Modify: `src/librarian/tools/find.rs` (routing ~984-1070, response fields)
- Test: `find_semantic_derived.rs` tests (fixtures `find_derived_tests::{base_of, in_umbrella, md, member}`)

**Interfaces:**
- Consumes: `scope::derived_members`, `FanoutNotes`, `fanout_budget`, `mark_old_catalog`, `DerivedVectorStore::metric` (Task 1).
- Produces: `semantic_page_under(ctx, project: &CurrentProject, prefixes: &[String], query, filter, max_per_doc, limit, offset) -> Result<DerivedSemanticPage>` (the body of today's `semantic_page`, `under` given; `semantic_page` keeps its signature and calls it); `DerivedSemanticPage.metric: DistanceMetric`; `semantic_page_scoped(ctx, members: &Members, query, filter, max_per_doc, limit, offset) -> Result<(DerivedSemanticPage, FanoutNotes, Vec<MemberCoverage>)>` with `MemberCoverage { checkout: String, embedded: usize, chunks: usize }`.

- [ ] **Step 1: Write the failing tests:**
  - `umbrella_scope_semantic_reads_every_members_store` (replaces E5a's `umbrella_scope_semantic_stays_on_the_old_path`): two opted-in members with vectors → items from both, ordered by distance; `semantic_coverage` is the sum, `semantic_coverage_members` lists both; same answer for `scope: "all"`.
  - `a_member_that_has_not_opted_in_sends_the_umbrella_to_the_old_path`: the answer equals the base old-path answer plus `mark_old_catalog`'s hints.
  - `a_member_with_a_stale_dimension_is_named_and_the_others_answer` (Review Focus 1).
  - `members_with_different_metrics_are_interleaved_and_say_so` (Review Focus 4; one store double reports `Cosine`).
  - `offset_and_limit_cut_the_merged_order` (three members, `limit 2 offset 1` → items 2 and 3 of the merged order).
  - `a_member_past_the_deadline_is_pending_and_left_out` (a store double whose `knn` sleeps past a 1 s tool timeout).
  - `every_member_failing_returns_the_first_error`.
- [ ] **Step 2: Run them** — `… cargo test --lib find_semantic_derived`. Expected: FAIL.
- [ ] **Step 3: Implement** per R1 and R5. Members' pages run concurrently, each wrapped in `tokio::time::timeout_at(deadline, …)` with `deadline = now + fanout_budget(ctx.tool_timeout_secs)`. Routing in `find.rs`: for `semantic` at `Umbrella | All` with `ctx.derived_vectors` and `ctx.embedding` set, take `derived_members`; all opted in → `semantic_page_scoped`; some not → old path plus `mark_old_catalog`; `None` → old path as today. Response: `semantic_coverage` (summed), `semantic_coverage_members`, the fan-out hints as the structured page renders them, `semantic_mixed_metrics_hint` per R1; the coverage hints of E5a apply to the sum.
- [ ] **Step 4: Run the tests again** — expected PASS; also `… cargo test --lib tools::find` (E5a's routing tests must still hold at `project`/`repo`).
- [ ] **Step 5: Commit** — `feat(librarian): semantic find at scope umbrella reads the members' derived stores (E5c Task 4)`.

### Task 5: Guide, live measurement, gate

**Files:**
- Modify: `src/prompts/guides/librarian-runtime.md` (the derived paragraph)
- Create: `docs/research/data/2026-11-2x-e5c-umbrella-semantic.txt` (run date in the name)

- [ ] **Step 1:** Update the derived paragraph in one or two sentences: umbrella semantic search reads the members' derived stores when every member has opted in; `status` shows derived progress rows with `"store": "derived"`. Run `… cargo test --lib prompts` (guide budgets).
- [ ] **Step 2: Measure** on this machine with a release build in a scratch worktree: umbrella semantic `find` over the umbrella of this repository, old path (a member not opted in, or the base binary) against derived, 10 runs each, p50/p90; the coverage per member; one `reindex scope=umbrella`. Record the method, commands, numbers and blind spots (`docs/PROBES.md`) in the data file. If the umbrella has a member that has not opted in, record that the derived path was not reachable and measure at `repo` scope instead.
- [ ] **Step 3: Commit** guide and data file.
- [ ] **Step 4: Gate** — `./scripts/gate.sh` in the background with `timeout_secs`, plus the server-stack clippy by hand.

## Left to the implementer

- The exact text of new hints and of `derived_progress_error`, following the house style of the neighbouring hints.
- Whether `is_dimension_error` matches on a typed error or on the message; prefer typed if the stores can return one without widening the trait's error type.

## Self-review notes

- Spec coverage: D2's three parts map to Tasks 4 (umbrella semantic), 2 (status) and 1 (Qdrant bug); Task 3 is required so that umbrella semantic does not read stores no umbrella reindex fills.
- Types: `DistanceMetric`, `MemberCoverage`, `UmbrellaEmbedReport`, `Table` are defined once (Tasks 1, 4, 3, 2) and used with those names.
- Out of scope, recorded: `context` topic at umbrella (R7); reindex `all` (R4); E5a residuals (per-call cost, markerless vectors) stay in the local box.
