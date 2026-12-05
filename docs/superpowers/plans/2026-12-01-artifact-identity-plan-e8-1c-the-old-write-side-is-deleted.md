# E8-1c: the old write side is deleted

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Delete the old catalog's write-side machinery that no live path needs any more: the `catalog_frontmatter_sync` hook, the old reindex phase, `indexer.rs`, `artifact_store.rs` with `ToolContext.artifact_store`, the `backfill-chunks` CLI, `reindex_cli`, and the code that only they keep alive. Fix the two E8-1b residuals first.

**Architecture:** Seven tasks, each a green tree, in the order a read-only scout proved: the independent derived fix; the hook (the one live old-row writer left); the keepers moved out of `indexer.rs`; the old reindex phase; the store's readers and the CLI; the two files and the field; residue. `reindex` keeps its opt-in refusal, temp guard, orphan sweep, commits backfill, audit export and the derived embed phase.

**Tech Stack:** Rust (`src/librarian/`, `src/cli/`, `src/main.rs`, `src/server.rs`, `src/tools/markdown/edit_markdown.rs`, `src/util/`), guides and manual text, tests.

**Spec:** roadmap `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md` (E8-1 row, "Found while executing E8-0"); ADR `docs/boxes/knowledge/adr/2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone.md`. Merged before this plan: E8-0, E8-1a, E8-1b. The map this plan rests on was read at `experiments` `71adaf041`; line numbers below are from that read. Each task's implementer re-greps its own symbols before deleting.

## Decisions made in this plan (rulings; each with its cost if wrong)

- **D1.** `row_upkeep.rs` stays. After Task 4 its only live caller is `doctor/population.rs:748`, which decides whether 11 doctor checks run; deleting it changes doctor behavior, which E8-2 owns. Cost: one 237-line file lives until E8-2.
- **D2.** `old_row.rs` shrinks, it is not deleted: `row_id_at` serves `delete.rs` `call_gone` (exempt until E8-2/H1), and the `cfg(test)` seeds `OldRowFacts`, `ensure_old_row`, `refresh_old_row_at` back fixtures used across tests. Only `attach_declared_augmentation` and the header comment go. Cost: the seeds live until E8-4.
- **D3.** `reindex` after Task 4: `force` leaves the advertised schema and the guides; the parser still accepts and ignores it (IRON LAW 6: an agent that sends it gets the run). The documented `embed_cache` response object is dropped, not ported (no derived reader of it). Cost: an agent that read `embed_cache` loses a status line.
- **D4.** The ten vector-cache tests in `reindex.rs` die with the old phase unless a surviving test pins their contract. The Task 4 implementer lists, per test, the surviving twin or a new derived twin. Three contracts must have a derived twin: a rebuilt store reuses the cache; a cache that cannot open never fails the reindex and is reported; a cache hit counts as embedded so the next run skips it. The rest are old-store specific (batching, per-batch transaction, staged writes) and are dropped with that reason in the commit message. Cost: a cache regression the old tests caught goes unseen if a twin is weak.
- **D5.** `backfill_commits` and `delete_orphan_repos` stay in `reindex` (old-catalog writes that survive; E8-2 and E8-3 own them).
- **D6.** The config keys `ignored_paths.force_include` and `[librarian] chunk_grain` lose their only reader. They stay parsed (a project file that sets them keeps loading); their doc comments say nothing reads them; removal waits for E8-5. Cost: two dead keys.
- **D7.** Doctor's `Check::RetiredVectorCollectionPresent` goes in Task 5: its only source is the old store. The rest of doctor's old-catalog surface is E8-2.

## Global Constraints

- Run `cargo` only as `TMPDIR=/dev/shm scripts/with-slot.sh cargo ...`, one test filter per call, then `git checkout -- Cargo.lock`. Linked worktree: targeted tests per task; the gate runs once at integration.
- Commit by exact names: stage the paths, check `git diff --cached --name-only` in a separate call, then `git commit -m ... -- <paths>`. Stage a deletion by name (`git rm <file>`). Never stage a directory or use a blanket flag. End every commit message with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. rustfmt checks the committed bytes: format before committing.
- Every deleted or rewritten test names, in the commit message, its twin or the contract it pinned.
- Agent-facing text (guides, schema, hints, manual) states the current situation only: no "was removed", "formerly", "no longer". It never names `artifact_store`, `backfill-chunks`, `embed_cache`, or artifact vectors. Read `src/prompts/README.md` for the surface rules and whether `ONBOARDING_VERSION` moves.
- `the_live_writers_touch_no_old_catalog` (`src/librarian/writers_boundary_tests.rs`) stays green; `EXEMPT` stays `[delete.rs]`. `catalog_boundary_tests` changes only as Task 6 says.
- A task that lowers a tool description lowers `TOOL_SURFACE_CHAR_BUDGET` (`src/server.rs`, about line 6433) to the new measured total in the same commit (`cargo test --lib tool_surface_report_lengths -- --nocapture` prints it).
- Before reporting, run the tests of every module the task touched, and `cargo test --lib server::tests` once per task that changes a tool schema (the budget test lives there; E8-1a missed it once).
- Do not touch: `row_upkeep.rs`, doctor's row-upkeep checks (E8-2), the `Catalog::write_roots` machinery (E8-5), `backfill_commits`, `delete_orphan_repos`, the audit export (E8-3).

## Review Focus

1. `reindex` on an opted-in checkout with no embedder still runs the opt-in refusal, the temp guard, the orphan sweep, the commits backfill and the audit export; on a checkout that has not opted in it refuses in one line and writes nothing to the old catalog (Task 4).
2. A direct frontmatter edit through `edit_file(frontmatter=...)` succeeds with no hook and with no old catalog present (Task 2).
3. `delete` of a document whose file is gone still drops its old row and answers without `vectors_deleted` (Task 5).
4. The librarian starts, and every doc verb works, with no artifact store anywhere: the `ToolContext` has no such field (Task 6).
5. No agent-visible text names `backfill-chunks`, `embed_cache`, `force`, the artifact vector store or the frontmatter sync, and the tool-surface budget is lower than before (Tasks 4 to 7).

### Task 1: an unreachable vector backend degrades `find` and `context` at query time and at every scope

Fixes the two Important residuals of the E8-1b re-review. Independent of the deletion.

**Files:**
- Modify: `src/librarian/tools/find_semantic_derived.rs` (`dimension_refusal` and the `knn` call, about lines 410-414 and 580-615), `src/librarian/tools/find.rs` (about line 667), `src/librarian/tools/context_derived.rs` (`discover_members`, about lines 305-311)
- Test: `src/librarian/tools/find_derived_tests.rs`, `src/librarian/tools/context/derived_tests.rs`, and the test module of `find_semantic_derived.rs` (the twin at about 1254-1275, `a_qdrant_dimension_refusal_names_the_collection_and_reindex`, pins that a non-dimension error passes unchanged: rewrite it)

**Interfaces:**
- Consumes: `VectorBackendUnavailable { cause: String }` (`find_semantic_derived.rs`), `unreachable_backend_as_refusal` (`find.rs`), `is_dimension_error`.
- Produces: a `knn` error that is not a dimension error becomes `VectorBackendUnavailable` (the Qdrant derived store connects lazily, so a Qdrant that is down fails at `knn`, not at `for_checkout`); `find` at umbrella and `all` scope maps `VectorBackendUnavailable` with `.map_err(unreachable_backend_as_refusal)`; `discover_members` takes its substring branch on `e.is::<VectorBackendUnavailable>()`, as the single-checkout arm does.

- [ ] **Step 1: Write the failing tests.** (a) A store whose `knn` returns a connection error: `find(semantic=...)` answers the recoverable refusal and `context(topic=...)` answers by substring, with the cause text in the refusal. (b) An umbrella whose every member's factory fails at `for_checkout`: `find` answers the refusal and `context` falls back to the substring path of `derived_page_scoped`. (c) A store whose `knn` returns a dimension error still gives the dimension refusal that names `reindex`. Reuse `UnreachableDerivedFactory` (`derived_vectors::test_support`); add a store double whose `knn` fails if none exists.
- [ ] **Step 2: Run them and see them fail** on the raw error, one filter per call.
- [ ] **Step 3: Implement** the three edits in Interfaces. Correct the comments and the `VectorBackendUnavailable` docstring so they say what is true: a backend that fails at `for_checkout` or at `knn`.
- [ ] **Step 4: Run** `find_derived`, `context::derived_tests`, `find_semantic_derived`, `derived_vectors` (one per call), then `git checkout -- Cargo.lock`.
- [ ] **Step 5: Commit** the touched files: `fix(librarian): a vector backend that fails at query time degrades find and context at every scope`.

### Task 2: the frontmatter sync hook is deleted

Forced first: the [[2026-11-26-bl-48-edit-markdown-s-frontmatter-write-never-touches-the:BL-48]] test seeds its row through the old reindex phase, and Task 4 removes that phase.

**Files:**
- Modify: `src/server.rs` (the install, about 447-449), `src/librarian/adapter.rs` (`CatalogFrontmatterSyncer` about 46-125, `install_catalog_frontmatter_sync` about 128-132, its 3 tests about 3482-3571 and their row helper), `src/librarian/mod.rs` (the re-export, line 5), `src/util/mod.rs` (line 9), `src/tools/markdown/edit_markdown.rs` (the call and comment, about 1676-1690)
- Delete: `src/util/librarian_sync.rs` (191 lines), `tests/edit_markdown_catalog_sync.rs` (137 lines), `tests/server_installs_librarian_hooks.rs` (326 lines)

**Interfaces:**
- Produces: `edit_file(frontmatter=...)` writes the file and calls no hook. No code references `CatalogFrontmatterSync`, `install_catalog_sync`, `sync_after_frontmatter_write` or `install_catalog_frontmatter_sync`.

- [ ] **Step 1: Write the failing test** in the tests of `src/tools/markdown/edit_markdown.rs` (Review Focus 2): a frontmatter edit on a document that has an old row, in a context where no hook is installed, edits the file and leaves the old row byte-identical. It fails on the old code only if the hook is installed in that context: install the production hook in the test's setup (before the deletion) and assert the row is unchanged, which is red while the hook refreshes it.
- [ ] **Step 2: Run it, see it fail,** then delete the hook chain as listed; re-grep each name to confirm no caller is left.
- [ ] **Step 3: Run** the `edit_markdown` tests, the `adapter` tests, `server::tests` (one filter per call), and the guard.
- [ ] **Step 4: Commit.** The message names the contracts of the three deleted adapter tests, the `util::librarian_sync` unit tests, `tests/edit_markdown_catalog_sync.rs` and [[2026-11-26-bl-48-edit-markdown-s-frontmatter-write-never-touches-the:BL-48]] `the_server_wires_a_frontmatter_write_through_to_the_catalog_row`: each pinned that the hook writes an existing old row; the new contract is that nothing writes it.

### Task 3: what `indexer.rs` still hosts for live code moves out

Adds and rewires only; nothing is deleted. After it, `indexer.rs` has no live importer.

**Files:**
- Modify: `src/librarian/derived/build.rs` (line 83 imports `first_h1` from `indexer`; line 1031 uses it), `src/librarian/indexer.rs` (remove `first_h1`, move its tests), and the test seeds that call the indexer and are not going to die: `src/memory/intent/decisions.rs` (helper `reindex`, about 930, 13 uses), `src/librarian/tools/link_dir_tests.rs` (helper `index` about 525, and about 1158), `src/librarian/tools/link_write_tests.rs` (about 55), `tests/cli_doc.rs` (about 747, helper `seeded_note`, 5 uses). Leave `read_door_tests.rs`: its indexer tests die in Task 6.
- Test: the moved `first_h1` tests land in the test module of `derived/build.rs`.

**Interfaces:**
- Produces: `derived::build::first_h1` (same signature as the indexer's `first_h1`, indexer.rs line 159); seeds that build an old row directly: in-crate with `OldRowFacts` or `create_with_old_row`; in `tests/cli_doc.rs` with the public `catalog::artifact::upsert` and `ids::artifact_id_from_abs` (`OldRowFacts` is `pub(crate)` and `cfg(test)`).

- [ ] **Step 1:** Move `first_h1` and its tests to `derived/build.rs`; point the import at it. Run the `derived::build` tests.
- [ ] **Step 2:** Replace each surviving indexer-as-seed use with a direct seed that yields the same rows (same ids; same chunks where a test reads chunks). Run each touched module's tests, one filter per call.
- [ ] **Step 3: Commit** the touched files: `refactor(librarian): first_h1 lives in the derived build; test seeds stop calling the indexer`. The message lists each seed rewritten and the row facts it keeps.

### Task 4: the old reindex phase is deleted

**Files:**
- Modify: `src/librarian/tools/reindex.rs`. Delete the old phase: the `force` use, `flush_vectors` (58-116), `restore_declared_augmentations` (133-205), `publish_progress` (286-291), the old-phase gating (550-600, including the `old_rows_maintained` call at 572-577), the `index_repo_sync` walk (614-626), the vector deletes (650-660), the embed drain (670-909) and its `set_embedded_sha256` stamping (917-935), the `restore_declared_augmentations` call (941-946), the `last_reindex_embed_error*` meta (948-966), the old response fields (1076-1225). Keep: `ERROR_SAMPLE`, `unopted_targets`, `reindex_refusal`, the all-unopted refusal, target resolution, the `_flush_on_exit` cache guard, `backfill_commits` and its closure, `project_root`, the audit export, the derived phase match, the `scope` and `targets` keys.
- Modify: `src/librarian/tools/old_row.rs` (delete `attach_declared_augmentation`; fix the header comment and the imports that became unused), `src/librarian/tools/mod.rs` (`unopted_reason` about line 899 and `with_kept_checkouts` about 291 if no caller is left), `src/librarian/embedding.rs` (guard `every_embed_call_outside_the_seam_is_the_dimension_probe`, about 1255-1275: drop the `tools/reindex.rs` entry of `want_cached`; its doc about 1185-1197), `src/librarian/tools/librarian.rs` (description about line 50, the `force` param about 87, scope text about 84, the ignored-params hint about 278-279, the `unknown_sample_note` text), `src/server.rs` (the budget constant)
- Modify tests: `src/librarian/tools/reindex_upkeep_tests.rs`, the tests of `src/librarian/tools/reindex_derived.rs` (two envelope-comparison pairs at about 1288-1291 and 1461-1465), `tests/librarian/reindex_concurrency.rs` (rewrite on the derived store, or delete with a named twin)
- Text: `src/prompts/guides/librarian-runtime.md` (about 47-48, 53, 68-76), `src/prompts/guides/librarian.md` (about 137, 145, 151), `src/librarian/prompts/companion_hint.md` (about 35, 108-110), `docs/manual/src/concepts/librarian-embedded.md` (about 87, 91-104), `docs/manual/src/concepts/artifact-cutover.md` (about 745, `old_phase_skipped`); grep the other manual pages that mention `reindex` and fix only what is now false.

**Interfaces:**
- Consumes: Task 3 (no live importer of `indexer.rs`), Task 2 ([[2026-11-26-bl-48-edit-markdown-s-frontmatter-write-never-touches-the:BL-48]] gone).
- Produces: `reindex` runs: parse args, resolve targets, refuse when no target has opted in, temp guard, orphan sweep (`scope=all`), per target `backfill_commits`, audit export, then the derived phase when an embedder is configured. The response keeps `scope`, `targets` and `derived_embed`. `force` is accepted and ignored.

- [ ] **Step 1: Write the failing tests first** (Review Focus 1): (a) a reindex of an opted-in checkout with no embedder answers with the commits backfilled, runs no derived phase, and writes no `artifact` row; (b) a checkout that has not opted in is refused in one line and the old catalog is byte-identical (rewrite `reindex_on_a_checkout_that_has_not_opted_in_refuses_and_runs_no_old_phase`); (c) `force: true` is accepted and changes nothing. They fail on the old code because the old phase writes rows.
- [ ] **Step 2: Delete** the old phase and what it alone keeps alive. Re-grep every deleted name. Run `cargo clippy --lib --no-default-features -- -D warnings` and the same with default features, once each: it names the helpers and imports that became dead.
- [ ] **Step 3: Tests.** Delete the old-phase tests (embedding drain, vectors, progress, response fields, `force`, project and umbrella walks over old rows, sidecar re-attach): the scout listed them by name in its section C5(c); re-derive the list from the file. Apply D4 to the ten vector-cache tests. Rewrite the survivors without `has_row` and `indexed_documents`: the three refusal tests of `reindex_upkeep_tests.rs`, the audit-export tests, `reindex_backfills_commits_table`, `reindex_refuses_temp_root_into_real_catalog`, the scope tests, the umbrella tests, `scope_all_runs_no_derived_phase`.
- [ ] **Step 4: Text.** Rewrite the agent-facing text above to what `reindex` now does (derived embed plus housekeeping). Lower `TOOL_SURFACE_CHAR_BUDGET`. Run `server::tests` and the prompt tests.
- [ ] **Step 5: Run** `reindex`, `reindex_derived`, `reindex_upkeep`, `embedding`, `librarian::tools::librarian`, `server::tests` and the guard (one filter per call).
- [ ] **Step 6: Commit** in one or two commits (code and text may split). The message names each deleted test with its twin or reason (D4) and the survivors it rewrote.

### Task 5: the old store's readers and the CLI

**Files:**
- Modify: `src/cli/mod.rs` (line 13 `pub mod backfill_chunks;`; `reindex_cli`, about 711-858, and its tests `reindex_cli_indexes_repo` about 905 and `reindex_cli_never_wipes_augmentations_under_the_root` about 1133; in `a_qdrant_backend_that_cannot_connect_leaves_the_derived_vectors_wired` delete the `ctx.artifact_store.is_none()` precondition and fix the doc, about 219-264; keep the test), `src/main.rs` (the `BackfillChunks` variant about 402-411 and its dispatch about 838-840), `src/librarian/tools/delete.rs` (`call_gone`: the vector delete about 263-272, `file_and_row_deleted_but_vectors_kept`, `out["vectors_deleted"]` about 278, and the tests about 451-538 and 949), `src/librarian/tools/delete_derived_tests.rs` (drop the `ctx.artifact_store = Some(...)` lines; rewrite `delete_of_a_document_deleted_from_the_working_tree_drops_its_row_and_vectors`, about 736, to the new answer), `src/librarian/tools/doctor.rs` (`Check::RetiredVectorCollectionPresent` at about 247, 281, 425, 789, 877, 14883, 14992 and `scan_retired_vector_collections` about 774-808, tests about 8291-8420), `src/librarian/tools/doctor/derived_tests.rs` (about 158 and 864), `src/librarian/catalog/find.rs` (`semantic_find`, about 320, and its tests: no non-test caller), `src/librarian/indexer.rs` (`backfill_chunk_vectors`, `BackfillTarget`, `index_repo`), `src/librarian/workspace.rs` (the runtime warning about 58-61 that names `reindex_cli`), `docs/manual/src/concepts/librarian-embedded.md` (about 100, 104)
- Delete: `src/cli/backfill_chunks.rs` (371 lines, 9 tests)

**Interfaces:**
- Produces: no `backfill-chunks` subcommand; `delete` of a gone file answers without `vectors_deleted` and without `file_and_row_deleted_but_vectors_kept`; doctor has no retired-collection check; the `cfg(test)` `reindex_cli` is gone.

- [ ] **Step 1: Write the failing test** (Review Focus 3): rewrite `delete_of_a_document_deleted_from_the_working_tree_drops_its_row_and_vectors` so that `delete` of a document whose file is gone, on a checkout with an old row, drops the row and the answer has no `vectors_deleted` key; see it fail.
- [ ] **Step 2: Delete** the items above; re-grep; clippy as in Task 4.
- [ ] **Step 3: Run** `cli::tests`, `delete`, `delete_derived`, `doctor`, `catalog::find`, the guard, and `cargo test --lib server::tests`.
- [ ] **Step 4: Commit.** The message names the contracts of the deleted tests: the nine `backfill_chunks` tests (the backend choice is pinned by a `derived_vectors` test: name it), `reindex_cli_*`, the `call_gone` vector tests, `RetiredOnlyStore` and `Down`, the nine `semantic_find` tests (twin: the derived `semantic_page` tests).

### Task 6: `indexer.rs`, `artifact_store.rs` and `ToolContext.artifact_store` are deleted

`indexer.rs` and `artifact_store.rs` import each other: one commit.

**Files:**
- Delete: `src/librarian/indexer.rs` (7941 lines), `src/librarian/artifact_store.rs` (1189 lines)
- Modify: `src/librarian/mod.rs` (`pub mod artifact_store;` line 23, `pub mod indexer;` about line 36, the store construction about 498-566 and the field in the returned struct, and `project_path` if only that block used it), `src/librarian/tools/mod.rs` (field at line 118, builder field about 212, default about 232, `with_artifact_store` about 338-343, `build()` copy about 367), `src/librarian/adapter.rs` (line 670), every `.with_artifact_store(` and `artifact_store: None` in tests (`src/librarian/tools/{read_gate_tests,context_derived_tests,read_door_tests}.rs`, `src/tools/memory/tests/intent.rs`, `tests/audit_shards_cross_machine.rs`, `tests/librarian/audit_doc_refs/checkout.rs`, `tests/librarian/timemachine_smoke.rs`, `tests/librarian/reindex_concurrency.rs` if it remains), `src/librarian/catalog_boundary_tests.rs` (guard `the_vector_backend_selector_is_defined_in_derived_vectors`: delete the `artifact_store.rs` read and the `in_store != 0` check, keep the `in_home == 1` count, fix its doc; fix the stale `ChunkGrain` comment about 157), `src/librarian/embedding.rs` (the `want_cached` entry for `indexer.rs`, 2 occurrences), `src/librarian/augmentation_sidecar.rs` (the cluster `write_through`, `Authored`, `WriteThrough`, `declared_target` with its 5 tests, only if grep confirms no other caller, including of `drifting_fields`)
- Modify tests that die with the indexer: `src/librarian/tools/read_door_tests.rs` from about line 1068 to the end (the old walker's read-door removal, kept-row clearing, audit elision, and the 50 `reindex::call` calls). For each deleted test name the surviving contract and its twin (`read_door.rs` unit tests, `read_gate_tests.rs`); where no twin pins a contract, write one.

**Interfaces:**
- Consumes: Tasks 3, 4 and 5 (no live reader or importer remains).
- Produces: `ToolContext` has no `artifact_store` field; `build_tool_context_with` opens no vector store; a new guard `the_old_write_side_files_are_gone` in `catalog_boundary_tests.rs` asserts that `indexer.rs` and `artifact_store.rs` do not exist under `src/librarian/` and that no file there names `ArtifactVectorStore`.

- [ ] **Step 1: Write the guard** `the_old_write_side_files_are_gone` and see it fail.
- [ ] **Step 2: Delete** as listed, in this order: the files and `pub mod` lines; the field and builder; the construction; the test-side uses; the guard halves. Run `cargo check --all-targets` after each group (lean and default), then clippy once each.
- [ ] **Step 3: Run** the guard, `catalog_boundary_tests`, `read_door`, `read_gate`, `embedding`, `adapter`, `tools::tests`, `server::tests`, and the integration tests that build contexts (`audit_shards_cross_machine`, `audit_doc_refs`, `timemachine_smoke`), one filter per call.
- [ ] **Step 4: Commit.** The message names, for the `read_door_tests` deletions, each deleted test with its twin or the new twin.

### Task 7: residue and text

**Files:**
- Modify: comments and text that name deleted items: `src/config/project.rs` (about 214-218, D6), `src/librarian/catalog/chunk.rs`, `src/librarian/derived/{build,scan,chunk}.rs`, `src/librarian/frontmatter.rs`, `src/librarian/read_door.rs`, `src/util/fs.rs`, `src/librarian/entry_token.rs`, `src/librarian/embedding.rs`, `src/librarian/tools/old_row.rs` (header), `docs/manual/src/concepts/librarian-embedded.md` (`chunk_grain`), `docs/manual/src/concepts/artifact-cutover.md`, and the E8 text pass the roadmap lists (`bundled/file-provenance.py` comment about 533, `adapter.rs` "the old path (no served)", `docs/TAXONOMY.md:91`), and the stale comments recorded in the E8-1a ledger (`create.rs`, `event_create.rs`). No behavior changes.

- [ ] **Step 1:** grep each deleted name (`indexer`, `index_repo_sync`, `artifact_store`, `ArtifactVectorStore`, `backfill-chunks`, `backfill_chunk_vectors`, `catalog_frontmatter_sync`, `embed_cache`, `reindex_cli`) over `src/`, `docs/manual/`, `bundled/` and `.codescout/system-prompt.md`; fix each live hit. `docs/superpowers/` is history and stays.
- [ ] **Step 2:** run the prompt and doc tests (`prompts`, `guide_index`, `server::tests`), one filter per call. Commit the touched files.
