# semantic_search client seam Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (native). Steps use checkbox (`- [ ]`) syntax.

**Goal:** Let one test drive `SemanticSearch` end to end with a fake store and embedder, so the worktree no-delta fallback and the `include_archived` wiring have a positive test.

**Architecture:** Split `SemanticSearch::call` into `prepare` (parse input, resolve project id, root, backend), `RetrievalClient::from_env` (the only env read) and `execute` (everything after). Tests call `prepare` and `execute` with a client built by `client_with_store_and_embedder`. This is the shape of `docs/conventions/test-env-isolation.md` option A: resolve at the edge, pass inward. No `cfg(test)` branch, no new state on `Agent` or `ToolContext`.

**Tech Stack:** Rust, git2 (real linked worktree in the fixture), sqlite-vec store.

**Spec:** residual entry `docs/boxes/runtime/runtime/2026-11-26-worktree-search-with-no-delta-index-review-findings-deferred.md` (item 6) and Opus review finding 6 (tool wiring unpinned) of bug `2026-11-26-semantic-search-returns-chunks-of-archived-documents-files`.

## Global Constraints

- Targeted tests only: `scripts/with-slot.sh cargo test --lib <filter>`; builds in the background; the gate runs once at the end.
- Commit by named file. Trailer `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- `call` keeps its behaviour byte for byte. Task 1 is a pure move.
- No `cap-class` constants are added.

## Review Focus

- A worktree whose delta index is missing must still hide archived chunks. Pinned by Task 2, test 1.
- A path the worktree changed must not show main's older chunk. Pinned by Task 2, test 1 (the same fixture).
- `include_archived=true` must reach `SearchOpts` through the tool, not only through `search_in`. Pinned by Task 2, test 2.
- A fixture that cannot reach the fallback must fail, not pass empty. Test 1 asserts `approximate_main_note` is present first.

## Task 1: Extract `prepare` and `execute`

**Files:**
- Modify: `src/tools/semantic/semantic_search.rs` (`SemanticSearch::call`)

**Interfaces:**
- Produces: `struct Prepared { query, limit, offset, limit_note, library_id, project_id, root, backend }` (private to the module, field types as the current locals).
- Produces: `async fn prepare(ctx: &ToolContext, input: &Value) -> Result<Prepared>` (current code from the top of `call` through `let backend = ...`).
- Produces: `async fn execute(ctx: &ToolContext, input: &Value, client: &RetrievalClient, p: &Prepared) -> Result<Value>` (current code from `let opts = ...` to the end).
- `call` becomes: `prepare`, then `from_env` with `map_from_env_error`, then `execute`.

- [ ] **Step 1: Baseline.** Run `scripts/with-slot.sh cargo test --lib tools::semantic` in the background. Expected: 195 passed.
- [ ] **Step 2: Move the code** as above. Do not change a line inside the moved bodies except `client.` to `client.` (already a reference) and `input` to `&input` where needed.
- [ ] **Step 3: Re-run** the same filter. Expected: 195 passed. This is a characterization check: the suite is the evidence that the move changed nothing.
- [ ] **Step 4: Commit** `refactor(semantic_search): split call into prepare and execute around the client build`.

## Task 2: Positive end-to-end tests

**Files:**
- Modify: `src/retrieval/search.rs` (`client_with_store_and_embedder`: `pub(super)` to `pub(crate)`, behind `#[cfg(test)]` as it is)
- Create: `src/tools/semantic/semantic_search_wiring_tests.rs`; register in `src/tools/semantic/mod.rs`.

**Interfaces:**
- Consumes: `prepare`, `execute` (Task 1); `client_with_store_and_embedder(store, embedder, model_dim)`; `SqliteVecCodeStore::at`; `ConstEmbedder` and the chunk helper from `archived_filter_tests` (move to a shared `pub(crate)` test helper if the visibility needs it).

- [ ] **Step 1: Fixture `linked_worktree_with_main_index()`.** Real git: `git2::Repository::init` main, commit `src/live.rs`, `docs/archive/old.md` and `src/changed.rs`; `repo.worktree("wtname", <path>, None)`; write main's index sidecar with `last_indexed_commit` set to that commit (use `index_state` writer); edit `src/changed.rs` in the worktree. Seed main's sqlite store (project id of main) with one chunk per file.
- [ ] **Step 2: Test `worktree_without_a_delta_index_hides_archived_and_changed_chunks`.** Input `{query, mode:"full"}`. Assert first that the response has the approximate-main note (the fallback ran). Then assert: no hit under `archive/`, no hit for `src/changed.rs`, `hidden_archived` is at least 1, `include_archived_hint` is the exact string.
- [ ] **Step 3: Test `include_archived_true_reaches_the_search_through_the_tool`.** Same fixture, input adds `include_archived:true`. Assert the archive chunk is returned and `hidden_archived` is absent.
- [ ] **Step 4: Run RED.** Mutation: in `execute`, set `include_archived: true` in the `SearchOpts` literal. Expected: test 1 fails. Revert the mutation in the working tree before any other command that compiles (shared tree rule: mutate, run, revert in one step; never leave it).
- [ ] **Step 5: Run GREEN** on `tools::semantic::semantic_search_wiring_tests`, then `tools::semantic` and `retrieval::`. Expected: all pass.
- [ ] **Step 6: Commit** `test(semantic_search): drive the tool end to end through an injected client`.

## Task 3: Records

- [ ] Residual entry: item 6 DONE with the two SHAs and patch-ids; review finding 6 closed.
- [ ] Run the gate once. Record the result in the bug entry's verification.
- [ ] Commit the records by named file.

## Self-review

- Spec coverage: item 6 (Task 2 test 1), finding 6 (Task 2 test 2). The one thing still unpinned is the three lines of glue in `call` (`prepare`, `from_env`, `execute`). That is accepted: a wrong order there fails every existing tool test.
- Risk: the fixture needs real git. If `repo.worktree` is refused on this platform, fall back to `git worktree add` through `std::process::Command`, and record a ruling.
