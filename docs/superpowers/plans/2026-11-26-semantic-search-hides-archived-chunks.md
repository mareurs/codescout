# semantic_search hides archived chunks: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `semantic_search` no longer returns chunks of archived documents unless the caller passes `include_archived=true`, and a short or empty page is never caused by that hiding. The plan also closes two items of the residual `2026-11-26-worktree-search-with-no-delta-index-review-findings-deferred` (items 4 and 6).

**Architecture:** "Archived" is a pure function of a chunk's stored path: a markdown file with a directory segment named `archive`. `RetrievalClient::search_in` (`src/retrieval/search.rs`) is the one choke point of every query (main, worktree overlay, library). It drops archived hits from the candidates before rerank and truncation, and it refetches with a larger `overfetch` (bounded) when the drop leaves the page short. No payload field, no sidecar field, no reindex, no `CodeVectorStore` signature change.

**Design change from the bug entry.** The bug entry (`docs/boxes/quality/bugs/2026-11-26-semantic-search-returns-chunks-of-archived-documents-files.md`) proposed a payload field written at index time. Reading the code shows why not: (1) `chunk_id` encodes path and content only, and `stream_index` skips every chunk whose id the server holds (`src/retrieval/sync.rs:726`), so a status-derived field goes stale; (2) a path-derived field needs a migration and a change of the `CodeVectorStore::query` and `query_overlay` signatures across Qdrant, sqlite-vec and the test fakes (`InMemoryCodeStore`, `RecordingStore`, `DimReportingStore` and two more in `sync.rs`); (3) a sidecar list of paths would travel through `exclude_paths`, which `worktree_search_opts` and `approximate_main_opts` overwrite, the assignment hazard that file already documents. A query-time predicate has none of these and always matches the current path. Revisit if the extra fetch costs a measurable amount per query: then push the predicate into the stores.

**Tech Stack:** Rust, `tokio`, `RetrievalClient`, `CodeVectorStore`, `SqliteVecCodeStore`.

**Spec:** the bug entry named above (sections "Root cause (read 2026-11-26)", "Fix", "Measured usage"); the residual entry `docs/boxes/runtime/runtime/2026-11-26-worktree-search-with-no-delta-index-review-findings-deferred.md`.

## Global Constraints

- Rule: a file is archived when its path, split on `/`, has a segment equal to `archive` before the last one, and its extension maps to language `markdown` (`crate::embed::lang_for_ext`: `md`, `mdx`). Source files never count.
- The parameter is `include_archived` (boolean, default false), the name `doc find` already uses. The response carries `hidden_archived` (count) and `include_archived_hint`, the same two keys `doc find` uses, only when the count is above 0.
- Mode `code` already excludes markdown; the filter only matters in mode `full` and for `lib:` scopes.
- Stored paths are forward-slashed and project-relative (`to_forward_slash`). Do not handle backslashes.
- Before changing the tool: read `docs/PROGRESSIVE_DISCOVERABILITY.md` and `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`.
- Any new cap or bound constant needs the `// cap-class:` comment its neighbours carry (237 exist; `grep -rn "cap-class:" src/retrieval | head` shows the form), and the result-caps gate must stay green.
- Agent-facing text states the current situation only, with no history. Write all text in English.
- Shared checkout: stage and commit by named file, never a directory (`docs/conventions/shared-checkout-commit-sequence.md`). Run targeted tests with `scripts/with-slot.sh cargo test <name>`. Run `./scripts/gate.sh` once, in Task 6.
- Do not edit `.codescout/project.toml` (untracked, one machine).

## Review Focus

Each line has a test in the task that owns it.

1. Source under a directory named `archive` (`src/archive/lib.rs`) stays visible. Test: Task 1.
2. The bug's own query, where archive documents fill the top candidates, still returns a full page of live results. Test: Task 2, refetch.
3. A store that holds fewer chunks than asked returns what it has, with no error and no endless loop. Test: Task 2, exhausted store.
4. `offset` paging: the page is cut after the filter, so page 2 does not repeat or skip live results. Test: Task 2, limit equals `limit + offset`.
5. A worktree overlay query hides archived hits from main and from the delta. Test: Task 2, overlay.
6. `include_archived=true` survives the worktree option copies (`worktree_search_opts`, `approximate_main_opts`). Test: Task 3.
7. A sqlite store whose nearest neighbours are all excluded still fills the page. Test: Task 4.

---

### Task 0: Coordinate and baseline

**Files:** none changed.

- [ ] **Step 1: Ask who else edits the files.** Use the `session-bridge:coordinating-sessions` skill. `list_sessions`, then `ask_session` to any live session that may touch `src/retrieval/search.rs`, `src/tools/semantic/semantic_search.rs` or `src/retrieval/sqlite_code_store.rs`. Post one notice naming those three files and this plan's path.
- [ ] **Step 2: Baseline.** Run `scripts/with-slot.sh cargo test --lib retrieval::search` and `scripts/with-slot.sh cargo test --lib tools::semantic`. Expected: PASS. Record any red test by name before changing anything (another session posted a notice about a short red window in `semantic_search.rs`).

### Task 1: The archived-path predicate

**Files:**
- Create: `src/retrieval/archived.rs`
- Modify: `src/retrieval/mod.rs` (add `pub mod archived;` in alphabetical place)

**Interfaces:**
- Produces: `pub fn is_archived_path(file_path: &str) -> bool`.

- [ ] **Step 1: Write the failing test** in `archived.rs` (`#[cfg(test)] mod tests`), one table test `archived_path_rule`. Assertions, each with its path:
  - true: `docs/issues/archive/x.md`, `archive/x.md`, `docs/archive/a/b.md`, `docs/archive/x.mdx`
  - false: `src/archive/lib.rs` (source), `docs/archived/x.md`, `docs/my-archive/x.md`, `docs/archive.md` (file named archive), `docs/x.md`, `` (empty)
- [ ] **Step 2: Run it and see it fail** (`is_archived_path` does not exist). `scripts/with-slot.sh cargo test --lib retrieval::archived`.
- [ ] **Step 3: Implement `is_archived_path`** with `str::split('/')`, the last segment excluded from the directory check, extension through `crate::embed::lang_for_ext`.
- [ ] **Step 4: Run the test; expect PASS.**
- [ ] **Step 5: Commit** `src/retrieval/archived.rs src/retrieval/mod.rs` by name: `feat(retrieval): the archived-path rule`.

### Task 2: Filter and bounded refetch in `search_in`

**Files:**
- Modify: `src/retrieval/search.rs` (`SearchOpts`, `search_in`, `search_code`, `search_code_overlay`, tests)
- Modify: every `SearchOpts { .. }` literal the compiler names (`src/tools/semantic/semantic_search.rs`, `src/retrieval/sync.rs` test at the `a_library_file_under_dist_is_indexed_and_found_by_its_lib_id` test, `src/tools/memory/mod.rs` `find_semantic_anchors`)

**Interfaces:**
- Consumes: `crate::retrieval::archived::is_archived_path`.
- Produces: `SearchOpts.include_archived: bool` (default false in `new` and `Default`); `pub struct SearchPage { pub hits: Vec<Hit>, pub hidden_archived: usize }`; `search_in`, `search_code` and `search_code_overlay` return `Result<SearchPage>`; `const ARCHIVED_REFETCH_ROUNDS: usize = 3` with its `cap-class` comment.

- [ ] **Step 1: Write the failing tests** in the `dim_guard_tests` module style of `search.rs`, reusing `client_with_store_and_embedder`. Add two fakes there: `CannedStore` (implements `CodeVectorStore`; holds an ordered `Vec<Hit>`; `query` and `query_overlay` return the first `limit` of them, where the `limit` argument is `opts.overfetch`; records every requested size in a `Mutex<Vec<usize>>`) and `ConstEmbedder` (modelled on `UnknownDimEmbedder`, returns a fixed dense vector). Tests, one behavior each:
  - `archived_hits_are_dropped_by_default_and_order_is_kept`: hits `[live a, archive b, live c]`, `SearchOpts::new(3)`; expect `[a, c]` and `hidden_archived == 1`.
  - `include_archived_keeps_every_hit`: same data with `include_archived: true`; expect all three, `hidden_archived == 0`.
  - `a_page_made_short_by_the_drop_is_refetched_until_full`: 10 hits where the first 6 are archived, `SearchOpts::new(3)` (`overfetch` 6); the first fetch yields 0 live. Expect 3 live hits and a request log with at least two growing sizes.
  - `an_exhausted_store_ends_the_refetch_without_error`: 2 hits, both archived, `limit` 5; expect an empty page, `hidden_archived == 2`, and `requests.len() <= 1 + ARCHIVED_REFETCH_ROUNDS`.
  - `the_overlay_query_is_filtered_too`: the same data through `search_code_overlay`.
  - `limit_that_includes_the_offset_is_applied_after_the_drop`: `SearchOpts::new(5)` over 3 archived and 7 live hits; expect 5 live hits, in order.
- [ ] **Step 2: Run them; expect compile failure, then (after only adding the field and types) test failure.** `scripts/with-slot.sh cargo test --lib retrieval::search`.
- [ ] **Step 3: Implement.** In `search_in`, wrap the existing fetch in a loop: fetch `n = opts.overfetch`; if `opts.include_archived`, break with the result. Otherwise count and remove archived hits; stop when the kept count is at least `opts.limit`, or the store returned fewer than `n` rows (exhausted), or `ARCHIVED_REFETCH_ROUNDS` rounds ran; else double `n`. `hidden_archived` is the archived count of the last fetch. The filter runs before `should_rerank` and `take(opts.limit)`. Fix each caller the compiler names.
- [ ] **Step 4: Run the Task 2 tests and `retrieval::`; expect PASS.**
- [ ] **Step 5: Mutation check.** Remove the `retain`: tests 1 and 3 must fail. Remove the round bound: test 4 must fail. Restore.
- [ ] **Step 6: Commit** `src/retrieval/search.rs` and the literal files by name: `feat(retrieval): search_in drops archived hits and refetches to a full page`.

### Task 3: The tool parameter, the note and the docs

**Files:**
- Modify: `src/tools/semantic/semantic_search.rs` (description, `input_schema`, `call`, tests); the prompt surfaces `src/prompts/README.md` names for a parameter of this tool.

**Interfaces:**
- Consumes: `SearchOpts.include_archived`, `SearchPage.hidden_archived`.
- Produces: input parameter `include_archived`; response keys `hidden_archived` and `include_archived_hint` (only when the count is above 0).

- [ ] **Step 1: Write the failing tests** next to the existing `worktree_search_tests`: (a) `worktree_search_opts_keeps_include_archived_on_both_sources` and `approximate_main_opts_keeps_include_archived` (a base with `include_archived: true` survives; assert on the returned opts); (b) `semantic_search_schema_lists_include_archived`; (c) a pure test of the note helper: `archived_note_is_added_only_when_something_was_hidden` (count 0 leaves the JSON untouched; count 3 adds `hidden_archived: 3` and the hint text).
- [ ] **Step 2: Run; expect FAIL.**
- [ ] **Step 3: Implement.** Parse `include_archived` with `parse_bool_param` and put it in the `SearchOpts` literal in `call`. Add the schema property and one description line. Add `apply_archived_note(out: &mut Value, hidden: usize)` beside `apply_approximate_note` and call it where each branch builds its result (main, worktree, approximate-main, library); in a two-source branch pass the sum. Follow how `param_alias` treats a sibling parameter such as `include_memories`.
- [ ] **Step 4: Prompt surfaces.** `grep -rn "include_memories" src/prompts .codescout/system-prompt.md` to find where this tool's parameters are listed; mirror the new parameter there only if they list parameters. Bump `ONBOARDING_VERSION` only if `src/prompts/README.md` says this edit needs it.
- [ ] **Step 5: Run `tools::semantic` and the prompt-surface tests; expect PASS.**
- [ ] **Step 6: Commit** the touched files by name: `feat(semantic_search): include_archived, and a note when archived chunks were hidden`.

### Task 4: sqlite short page (residual item 4)

**Files:**
- Modify: `src/retrieval/sqlite_code_store.rs` (`SqliteVecCodeStore::query`, its tests)

**Interfaces:** none new; `query` keeps its signature.

- [ ] **Step 1: Write the failing test** `exclusions_that_dominate_the_neighbourhood_still_fill_the_page`: store 20 chunks where the 8 nearest to the query vector have paths in `exclude_paths`; `limit` 2; expect 2 results, none excluded. Use the module's existing test helpers.
- [ ] **Step 2: Run; expect FAIL** (it returns fewer than 2, because `k = limit * 4 = 8` holds only excluded rows).
- [ ] **Step 3: Implement.** Replace the fixed `k` with a loop that doubles `k` until `limit` rows survive the filter or `k` reaches the stored chunk count of the project. Keep the language filter in the same loop.
- [ ] **Step 4: Run `retrieval::sqlite_code_store`; expect PASS. Mutation: restore `k = limit * 4`; the test must fail.**
- [ ] **Step 5: Commit** by name: `fix(sqlite): a long exclusion list no longer leaves a short page`. Update item 4 of the residual entry in Task 6.

### Task 5: Positive end-to-end test of the no-delta wiring (residual item 6)

**Files:**
- Modify: `src/tools/semantic/semantic_search.rs` (tests only, plus a small test helper module if needed)

**Interfaces:** none.

- [ ] **Step 1: Read first.** The two negative end-to-end tests of the `NotIndexed` branch and `docs/conventions/test-env-isolation.md`. Find how `RetrievalClient::from_env` resolves the embedder URL (`[embeddings] url` in the project's `project.toml`, or an environment variable). If the URL cannot be pointed at a test server without process-global state, stop and report; do not weaken the test.
- [ ] **Step 2: Write the failing test** `a_worktree_with_no_delta_index_returns_ranked_results_from_main`: a tiny fake `/v1/embeddings` server on `127.0.0.1:0` that answers any input with one fixed vector; a main repo indexed through the real sync with that server; a linked worktree with one changed file and no sidecar; call `SemanticSearch::call`; expect a non-empty `results` array, none from the changed file, and the `approximate_note`.
- [ ] **Step 3: Run it; it should already PASS** (the feature exists). So the test is only worth keeping if it can fail: swap `&main_repo, &worktree_root` at the call site of the approximate plan, run, and expect FAIL; restore.
- [ ] **Step 4: Commit** by name: `test(semantic): a positive end-to-end test of the no-delta worktree fallback`. If Task 5 would take more than a day, split it into its own plan and keep the residual item open.

### Task 6: Gate and close-out

- [ ] **Step 1: Gate.** `./scripts/gate.sh`. Expected: green. Name any red test that is not ours in the report.
- [ ] **Step 2: Records.** In the bug entry: replace the "Mechanism" bullet with the design of this plan; close it as `fixed` with `codescout box bugs close <entry> fixed --text reason -`, citing the commit SHA and patch-id (`git patch-id --stable`). In the residual entry: mark items 4 and 6 done with their commits. File an ADR in `knowledge/adr` for the design (use `codescout box knowledge/adr` for the card): decision, alternatives (payload field, sidecar list, `language` overloading), revisit-when (measurable per-query cost).
- [ ] **Step 3: Measure once.** Run the bug's repro query in mode `full` and record how many results are archived (before: 4 of 8). Add the measurement to the bug entry.
- [ ] **Step 4: Notice.** `post_notice`: `semantic_search` hides archived chunks by default; `include_archived=true` restores them.
