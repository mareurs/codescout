# E8-2: the live readers drop the old catalog Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** No live reader, `doctor` check or hex-id door reads the old catalog; the `ToolContext.catalog` field stays only for `delete`'s old row until T5 and for the audit export (E8-3).

**Architecture:** Five tasks, each merged green. T1 closes the hex door (H1a) and moves box verbs to keys. T2 moves the document readers to the derived index or drops them. T3 and T4 delete `doctor`'s old-row half in two cuts. T5 removes the last catalog touches of `delete`, the guard exemption and the text.

**Tech Stack:** Rust (`src/librarian/**`, `src/memory/intent/**`, `src/cli/**`), the derived index (`src/librarian/derived/`), Markdown guides and manual.

**Spec:** `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md` (slice E8-2, R1-R4, H1); scout `/dev/shm/e8-2-scout.md` (read at the bytes on `experiments` at `2c8324c1d`; copy it to `docs/research/2026-12-02-artifact-identity-plan-e8-2-reader-scout.md` in T1 step 1).

## Global Constraints

- H1 = (a), the operator's word: every 16-hex id, as `id`, `src_id`, `dst_id` or a cite, is refused in ONE line that names the key remedy. No hex arm resolves a document.
- R2: `doctor fix=export_augmentations` stays. R3: `doctor` reads only checkouts the derived index serves; any other checkout is named in `served` with its state and no check runs.
- Agent text states the present only (no "was removed"). No agent-visible text names the catalog, `reindex` "so the catalog reads the file", or a hex id as an input.
- `TOOL_SURFACE_CHAR_BUDGET` (44_710) is lower-only: each schema cut lowers it in the same commit. Do not edit `CLAUDE.md`.
- Every deleted test names a twin or the dropped contract in the commit message, as in E8-1c.
- Cargo only as `TMPDIR=/dev/shm scripts/with-slot.sh cargo ...`; then `git checkout -- Cargo.lock`. The gate runs once, at integration.

## Rulings (controller, 2026-12-02; the operator may overrule each; cost if wrong)

- **K1.** `entry_handle` (`memory/intent/boxes.rs:931`) always returns the key. A hex handle can no longer resolve. Cost: none; the worktree branch already does it.
- **K2.** A document with no key (`invalid_key`) or a shared key (`duplicate_key`) has no input form. The refusal tells the agent to rename the file; it names the rel path. Cost: such a document cannot be updated until renamed.
- **K3.** Answers stop offering a 16-hex `id`: `create`, `name_answer`, the `get` head, `delete`, `find` items and doctor `artifact_id` carry `key` (or `rel_path` when keyless). Cost: a client that reads `id` breaks; none is in this repository (verify by grep in T1).
- **K4.** `get` drops the commit distance: `provenance.commits_behind_head`, `head_commit` and freshness-by-distance leave. `backfill_commits` loses its last reader and is deleted in T5 with bug `2026-12-02-reindex-at-scope-project-backfills-no-commit-history-from-a` closed `superseded`. Cost: `get` never reports `stale` by commit distance.
- **K5.** `get` `include_observations` and `preview/memory.rs` observations are deleted (no writer exists). The CLI flag goes too. Cost: none.
- **K6.** `append_entry` `cites` accepts a path, a `<key>` and a `<key>:<TOKEN>`; the derived index resolves both key forms. Cost: one new resolver; this is the port that E8-1 named and did not do.
- **K7.** `audit_doc_refs` and `link_scan` classify a 16-hex citation as `legacy_id` with no live-or-dead split (the machine-wide id set goes). Cost: a dead-id lint verdict is lost; re-read ADR 2026-11-23 on dead artifact-id citations before step 4 of T2 and record any contradiction.
- **K8.** `tracker_design` lists trackers from `query::documents(kind=tracker)`; `existing_trackers[]` carries `key` and `rel_path`, not `id`.

## Review Focus

- A box `edit`, `now`, `close`, `reaffirm` or `supersede` in a main checkout, on an entry with no catalog row, must work (K1). Test: run each verb on a fresh checkout with no `catalog.db`.
- A hex id in every input field (`id`, `src_id`, `dst_id`, `cites`, box handle) gets one refusal line with the remedy, never "unknown artifact id".
- `get` of an augmented document with a sidecar and no old row returns its augmentation; with neither, `null`.
- `doctor` on a checkout that never opted in names it in `served` and runs no check; it opens no catalog for it.
- `delete` of a file already gone from disk does not fail or hang when `catalog.db` is absent or locked.

---

### Task 1: The hex door closes; box verbs name entries by key

**Files:**
- Modify: `src/librarian/tools/doc_ref.rs`, `write_target.rs`, `append_entry_derived.rs`, `create.rs`, `delete.rs`, `get_derived.rs`, `find.rs`, `src/librarian/tools/mod.rs` (`RefusalKind`), `src/librarian/adapter.rs` (`bridge_recoverable_error`), `src/memory/intent/boxes.rs`, `src/memory/intent/decisions.rs`, `src/cli/boxes/door.rs`, `src/tools/artifact.rs` (schema), `src/server.rs` (budget).
- Test: the files' own test modules, `src/librarian/tools/read_gate_tests.rs`.

**Interfaces:**
- Consumes: `classify` and `Input::Hex` (`doc_ref.rs:136`), `read_by_reference` (`doc_ref.rs:253`), `query::documents_with_key`, `entry_sections`.
- Produces: `RefusalKind::HexId` (one variant replaces `HexNotHeld` and `HexNotInIndex`); `bridge_recoverable_error` keeps `kind`; `entry_handle(abs) -> String` returns the key; `fn hex_refusal(field: &str) -> LibrarianRecoverableError` is the one place the refusal text lives.

- [ ] **Step 1:** Copy the scout to `docs/research/...` (path above). Write the failing tests: `a_hex_id_is_refused_in_one_line_naming_the_key` for each of `id`, `src_id`, `dst_id`, `cites` (assert the text contains the key remedy and no "unknown artifact id"); `box_edit_on_an_entry_with_no_catalog_row_works_in_a_main_checkout`; `a_keyless_document_refusal_says_rename_the_file`.
- [ ] **Step 2:** Run them; expect FAIL.
- [ ] **Step 3:** Implement `hex_refusal` and make `read_by_hex` and the `Input::Hex` arm of `resolve_for_delete` return it; collapse `RefusalKind` to `HexId`; update its consumers (`write_target.rs:293`, `append_entry_derived.rs:111-133`).
- [ ] **Step 4:** `entry_handle` returns the key always; delete `names_entries_by_key`. Delete `without_a_catalog_row` (`boxes.rs:1951`) and the inline copy at `decisions.rs:633-648` (no production code emits their prefixes); close bug `2026-11-29-without-a-catalog-row-maps-an-unknown-artifact-id-error-that` `fixed`. Carry `kind` through `bridge_recoverable_error` so a box verb sees `HexId` as the typed refusal.
- [ ] **Step 5:** Apply K3 to the answers listed in the rulings; apply K6 in `append_entry_derived.rs` (`resolve_cite`: path, `<key>`, `<key>:<TOKEN>`; reuse the shape of `context_derived.rs:615-670`); remove the hex arm `cite_by_id`. Replace `a_slug_local_cite_is_refused_as_unresolved` with twins that resolve `slug:local`.
- [ ] **Step 6:** Update the schema text (`artifact.rs:266, :408, :436`: no "16-hex" as an input) and `doc_schema_names_the_key_forms`; lower `TOOL_SURFACE_CHAR_BUDGET` to the new measured value.
- [ ] **Step 7:** Run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib librarian memory::intent cli::boxes server::tests`; expect PASS. Commit by exact names.

### Task 2: The document readers leave the catalog

**Files:**
- Modify: `get.rs`, `get_derived.rs`, `find.rs`, `find_derived.rs`, `tracker_design.rs`, `status.rs`, `preview/memory.rs`, `audit_doc_refs/mod.rs`, `link_scan/derived_report.rs`, `src/tools/core/cap_probe.rs`, `src/cli/doc.rs`, `artifact.rs` (schema), `server.rs` (budget).

**Interfaces:**
- Consumes: `query::augmentation_of`, `query::augmentation_shapes`, `query::documents`, `derived::vectors::read_progress`.
- Produces: `get` with no `ctx.catalog.lock()`; `find` `augmented` filtering on `rel_path`; `status` reading the sidecar only.

- [ ] **Step 1:** Write the failing tests for K4, K5, K8 and the Review Focus line on `get`: `get_of_a_sidecar_only_document_returns_its_augmentation`, `find_augmented_true_filters_on_the_sidecar`, `tracker_design_lists_trackers_from_the_index`, `status_reads_the_sidecar_progress_row`.
- [ ] **Step 2:** Run them; expect FAIL.
- [ ] **Step 3:** In `get.rs` delete the catalog block (`:354-402`) and the observation, commit-distance and old-timestamp merges; keep the sidecar shape. Drop `include_observations` from the schema, `artifact.rs:275` and `cli/doc.rs`.
- [ ] **Step 4:** In `find.rs` replace `augmentation::list_all_ids` and `get_batch` with the derived queries; rewrite the `augmented_*` hints so they count the checkout's sidecars and name no catalog; keep the response key `catalog` only if a client reads it (grep first; rename to `index` if none does).
- [ ] **Step 5:** `tracker_design`, `status`, `preview/memory` (delete observations, the ProbeRow `preview.observation_text`, its annotation and its cited test in one commit), `audit_doc_refs` and `link_scan` per K7 and K8.
- [ ] **Step 6:** Delete the tests the scout lists under "Need a twin" for these files; each deleted test names its twin or dropped contract in the commit message. Lower the budget.
- [ ] **Step 7:** Run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib librarian::tools preview server::tests` and `cargo test --test result_caps`; expect PASS. Commit.

### Task 3: `doctor` loses its fix modes and the row-upkeep checks

**Files:**
- Modify: `src/librarian/tools/doctor.rs`, `doctor/population.rs`, `doctor/scope.rs`, `src/librarian/tools/librarian.rs` (schema), `src/cli/doctor.rs`, `src/librarian/row_upkeep.rs` (delete), `src/tools/core/cap_probe.rs`, `server.rs`.

**Interfaces:**
- Produces: `doctor` with the single `fix` value `export_augmentations`; `Check::is_row_upkeep`, `ROW_UPKEEP_CHECKS`, `ROWS_NOT_MAINTAINED`, `old_rows_maintained` and `row_upkeep.rs` do not exist.

- [ ] **Step 1:** Write the failing test `doctor_fix_accepts_only_export_augmentations` and `doctor_on_a_checkout_with_no_old_rows_runs_every_remaining_check`.
- [ ] **Step 2:** Run them; expect FAIL.
- [ ] **Step 3:** Delete the four fix arms (`prune_missing`, `repair_frontmatter_id`, `rehome`, `mint_slugs`) with their helpers, the ten row-upkeep checks with `scan_artifact_paths`, `scan_frontmatter_status_mismatches`, `scan_frontmatter_id_mismatches`, the gate at `population.rs:748`, `outside_roots_*` health keys, `offset`, and the `doctor.outside_roots_display` annotation, ProbeRow and cited test.
- [ ] **Step 4:** Update the schema (`librarian.rs:118-130`), the CLI flags and `every_scanner_param_is_reachable_from_the_cli_or_named_as_omitted`; delete or re-point the roughly 80 tests the scout lists; lower the budget.
- [ ] **Step 5:** Run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib librarian::tools::doctor cli::doctor server::tests`; expect PASS. Commit.

### Task 4: `doctor` reads the derived index only

**Files:**
- Modify: `doctor.rs`, `doctor/population.rs`, `doctor/scope.rs`.

**Interfaces:**
- Consumes: derived problem kinds `augmentation_unparseable`, `sidecar_missing`, `sidecar_invalid` (`derived/build.rs:1385-1419`), `DocSource::cross_root_cites`.
- Produces: `DocSource::documents` without the SQL argument (R3); `DoctorScope::new` with no `conn`; `call` takes no catalog lock except for `export_augmentations`.

- [ ] **Step 1:** Write the failing tests `a_corrupt_sidecar_is_reported_from_the_derived_problem`, `a_checkout_the_index_does_not_serve_is_named_and_not_checked`.
- [ ] **Step 2:** Run them; expect FAIL.
- [ ] **Step 3:** Map the three derived problem kinds onto the checks `augmentation_declaration_unparseable`, `augmentation_declared_but_absent` and `sidecar_unparseable` in `key_violations` (`population.rs:893`); delete `sidecar_shape_drift`, `retired_object_still_present`, `backslash_in_git_root`, `known_workspace_roots`, the `hidden_rows`, `slug_coverage` and `move_candidates` health keys. Keep the other keys of `catalog_health` (scout section 1, doctor).
- [ ] **Step 4:** Remove the SQL half of `DocSource::documents` and its 16 call sites; switch `cross_root_cites` to the derived form; drop doctor `artifact_id` (K3).
- [ ] **Step 5:** Delete the matching tests; run the doctor test modules and `server::tests`; expect PASS. Commit.

### Task 5: `delete`, the writer guard, residue and text

**Files:**
- Modify: `delete.rs`, `writers_boundary_tests.rs`, `adapter.rs` (`gc::maybe_reconcile`), `reindex.rs` (`backfill_commits`, `delete_orphan_repos`, the temp guard), `src/prompts/guides/librarian.md`, `librarian-runtime.md`, `progressive-disclosure.md`, `iron-laws-detail.md`, `docs/manual/src/**` (scout section 5, except `artifact-cutover.md` and `tracker-migration.md`).

**Interfaces:**
- Produces: `delete` that touches no catalog; `EXEMPT` empty in `writers_boundary_tests.rs`; no `gc::maybe_reconcile` call on the librarian path.

- [ ] **Step 1:** Write the failing test `delete_of_a_file_already_gone_leaves_nothing_and_needs_no_catalog` (a main checkout with no `catalog.db`).
- [ ] **Step 2:** Run it; expect FAIL.
- [ ] **Step 3:** Remove `call_gone`'s old row work (`row_id_at`, `cascades_of`, `artifact::delete`): a gone committed file answers in one line that nothing is left to delete. Empty `EXEMPT` and delete `the_scan_sees_the_catalog_use_of_the_exempt_writer`.
- [ ] **Step 4:** Delete `gc::maybe_reconcile`'s call, `backfill_commits`, `delete_orphan_repos` and the temp guard in `reindex.rs` with their tests (K4); close the backfill bug `superseded`.
- [ ] **Step 5:** Text pass over scout section 5: strike every catalog, hex-input and `reindex so the catalog reads` sentence; fix the false `state_at` sentence at `reindex.rs:286` and `librarian.md:151`. Run the prompt guards (`instruction_surfaces_share_no_unlisted_passage`, `no_guide_says_a_read_falls_back_to_the_old_catalog`).
- [ ] **Step 6:** Update `.codescout/memories/artifact-identity-state.md` (STATE E8-2, strike `catalog_degraded` from the roadmap E8-2 row and E8-6 row). Run the gate once at integration; expect exit 0 on every lane. Commit.

**Added after the T2 review (2026-12-03), T5 also owns:**
- [ ] **Step 7:** The dead-id control is inert after T2 (K7): delete `Verdict::ArtifactMissing` with its severity arms, `scripts/pre-commit-dead-artifact-ids.sh` with its wiring (`scripts/pre-commit-run.sh:206-212`), `tests/pre-commit-dead-artifact-ids.sh`, the `ci.yml` step and comments (`:215-221`, `:238`); amend ADR `docs/boxes/knowledge/adr/2026-11-23-a-dead-artifact-id-citation-is-refused-at-commit-time-on-the.md` (supersede; its anchor `live_ids_or_disabled` is gone). An agent that commits a dead 16-hex citation must meet no instrument that claims to refuse it.
- [ ] **Step 8:** `reindex_progress::read_all`/`publish` (test-only callers after T2) and `catalog::commits` readers' remaining users; catalog wording in comments (`cli/audit_doc_refs.rs:65-80`, `ensure_default_tracker`).
- [ ] **Step 9:** The T1/T2 parked minors listed in the ledger (stale `needs_id` text, `DocNames::unsure` link, graph node doc, `timemachine_smoke.rs` doubled doc lines, lifecycle test asserting key set only, a direct unit test for `derived/worktree.rs` box-support filter).
- Operator item at release: the companion plugin's `tracker-hygiene` references (`catalog-repair.md:90-97`, `memory-drift.md:10`) still teach `dangling_dead_ids` and `artifact_missing`.
