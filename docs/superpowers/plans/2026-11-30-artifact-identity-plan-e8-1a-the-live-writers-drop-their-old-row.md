# E8-1a: the live writers drop their old row — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** After this slice no live write verb opens, locks, reads or writes the old catalog; the committed file and the derived index are the only state a write touches.

**Architecture:** Each writer loses its old-catalog transaction and every behaviour that existed only to serve it. Four behaviours that cannot be rowless are ruled below (R1-R5, operator-approved 2026-11-30 "as you recommend"). A guard test lists the writer files and fails when one touches the catalog; each task removes its file from the guard's exempt list, so the guard is the red step of the task. Deletion of the dead helpers (`old_row.rs`, `row_upkeep.rs`, `indexer.rs`, `artifact_store.rs`, hooks, CLI) is E8-1c, after E8-1b. This slice leaves them compiling and unused by writers.

**Tech Stack:** Rust, `rusqlite` (old catalog, being left), the derived index `derived::query`, `cargo test` through `TMPDIR=/dev/shm scripts/with-slot.sh cargo test`.

**Spec:** `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md` (slice E8-1; Decisions R1-R4, O1-O3). Scout: `docs/research/2026-11-30-artifact-identity-plan-e8-1-writer-scout.md` (every `file:line` below comes from it unless marked "read").

## Global Constraints

- A write verb must not fail, hang or lose a file write because the old catalog is absent or locked (roadmap, Review focus).
- No agent-visible text names the catalog, `reindex` "so the catalog reads the file", or `audit_log`.
- Every deleted or rewritten test names the twin or contract it pinned in its commit message, as in E7e-5.
- The hex-id door (`doc_ref.rs` `read_by_hex`, `write_target.rs` `Input::Hex` arm and `resolve_for_delete`'s hex arm, `DeleteResolution::Gone`) is H1 and E8-2. This slice does not touch those files.
- Commit messages end with `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Use `git add <exact paths>` then `git commit -m ... -- <same paths>`. `git checkout -- Cargo.lock` after cargo runs.
- Run cargo only as `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <one filter>`. Codescout calls take `workspace=<worktree>` on every call.

## Rulings (operator-approved)

- **R1 `augment` is refused.** The verb and `create(augment=...)` refuse with one line that names the sidecar file as the way to author an augmentation, in the wording style of `params_write_refusal` (`tools/params_refusal.rs:14`). Reason: the old row is the verb's whole state; the derived `augmentation` table is derived from sidecars and has no writer; adding a writer would make `augment` commit files, which `augmentation_sidecar.rs` says it must not. Cost if wrong: callers of `doc(augment)` get a refusal where they got `"ok"`; the doctor `export_augmentations` mode (R2 of the roadmap) still creates sidecars.
- **R2 `event_create` refuses an event whose text twin would be skipped** (a kind with no twin, a document read by a program), with a one-line reason naming the document. Reason: such an event was recorded only in the old catalog. Cost if wrong: verdict and similar events on program-read documents are refused.
- **R3 `delete` drops the answer keys `old_catalog_row` and `cascades`.** It keeps `file_git_state`, `deleted`, and the file half of `recoverable`. Reason: both keys describe old rows; agent text must not name the catalog.
- **R4 the `slug:local` arm of `append_entry` cite resolution is deleted.** A `slug:local` cite falls to the path arm and is refused as unresolved. Reason: the arm matches only legacy params entries, and params writes are refused since E7b-2.
- **R5 the verdict intent check is narrowed to the same document.** `resolves_intent_event_id` is resolved with `query::events_of` of the target document. An intent event in another document is refused as not found. Reason: the old check read events by global id; no derived equivalent exists. Cost if wrong: a cross-document intent resolution is refused.
- **Controller ruling:** `tracker_row` (`tools/mod.rs:217`) has one production caller, `audit_doc_refs/mod.rs:1173`, and that tool cannot write since E7b-2 (its `create` and `augment` calls carry params and are refused: read `augment.rs:229-234`, `audit_doc_refs/mod.rs:1134-1136`). It is deleted here; `tracker_of_hit` returns the item's id as it stands.

## Review Focus

- A write against a checkout whose old catalog holds no row for the document must succeed (the common case after cutover). Pinned in every task by a test whose fixture seeds no old row.
- A linked-worktree session writes the worktree file and never reads the main checkout's rows (create, update, link, append).
- A refusal added by R1-R5 names `rel_path`, writes nothing, and leaves the file byte-identical.
- A `create` whose file write is refused or that fails after publish still removes its file and made directories.
- `update` with `append_mode` or `history_cap` in the document's sidecar still prepends the dated section and trims (it read them from the old row before).

## File Structure

- Create: `src/librarian/writers_boundary_tests.rs` (the guard); register it in `src/librarian/mod.rs` under `#[cfg(test)]`.
- Modify: `tools/create.rs`, `tools/link_derived.rs`, `tools/link.rs`, `tools/append_entry_derived.rs`, `tools/update.rs`, `tools/lifecycle_anchors.rs`, `tools/mod.rs` (`tracker_row`), `tools/audit_doc_refs/mod.rs`, `tools/delete.rs`, `tools/event_create_derived.rs`, `tools/event_create.rs`, `tools/augment.rs`, and their `*_tests.rs`.
- Not modified: `write_target.rs`, `doc_ref.rs` (H1, E8-2); `old_row.rs`, `row_upkeep.rs` and the rest of E8-1c.

---

### Task 1: the guard, then `create`

**Files:**
- Create: `src/librarian/writers_boundary_tests.rs`
- Modify: `src/librarian/mod.rs` (one `#[cfg(test)] mod writers_boundary_tests;` line), `src/librarian/tools/create.rs`, `src/librarian/tools/create_derived_tests.rs`

**Interfaces:**
- Produces: `WRITERS: &[&str]` (repo-relative paths of the writer files of this slice) and `EXEMPT: &[&str]` (those not yet converted; starts as all of `WRITERS` except `create.rs`'s guard row removed in this task). Every later task deletes its path from `EXEMPT`.

- [ ] **Step 1: Write the guard.** Test `the_live_writers_touch_no_old_catalog`: for each path in `WRITERS` not in `EXEMPT`, read the file, drop everything from the first `#[cfg(test)]` line, and assert it contains none of: `ctx.catalog`, `crate::librarian::catalog`, `old_row::`, `row_upkeep`, `OldRowFacts`, `ensure_old_row`, `refresh_old_row`, `artifact_store`. Failure message names file and the matched token. A second test `the_exempt_list_names_only_writers` asserts `EXEMPT ⊆ WRITERS`, and every path exists. `WRITERS`: `create.rs`, `link_derived.rs`, `link.rs`, `append_entry_derived.rs`, `update.rs`, `lifecycle_anchors.rs`, `delete.rs`, `event_create_derived.rs`, `event_create.rs`, `augment.rs` (all under `src/librarian/tools/`). `EXEMPT` starts with every one of them.
- [ ] **Step 2: Red for create.** Remove `create.rs` from `EXEMPT`. Run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib the_live_writers_touch_no_old_catalog`. Expected: FAIL naming `tools/create.rs` and a token.
- [ ] **Step 3: Write the behaviour tests (they fail first).** In `create_derived_tests.rs` add: `a_derived_create_with_no_old_row_anywhere_writes_the_file_and_answers_the_path_hash_id`; `a_create_with_augment_is_refused_naming_the_sidecar_and_writes_no_file` (R1: the message contains the document's `rel_path` and the word `sidecar`, the file and made directories do not exist afterwards); keep `a_stopped_checkout_create_never_reaches_ensure_old_row` green.
- [ ] **Step 4: Implement.** In `write_new_derived` (`create.rs` ~763-840) delete `writes_row`, the `OldRowFacts::read` and `record_created_row` branch, and the catalog arm of `commit_failed`; the id is `artifact_id_from_abs(full)` (the branch at ~811). Delete `record_created_row` and `finalize_in_tx`. Before the file write, refuse `augment.is_some()` with the R1 refusal (a new `pub(super) fn augment_refusal(rel_path: &str) -> LibrarianRecoverableError` in `tools/params_refusal.rs`, one line: what, why, where instead, no absolute path). Keep every file-write refusal (~783-797) and `refuse_taken_prefixes_in_index`.
- [ ] **Step 5: Rewrite or delete the catalog-touching tests of create** (scout: 19 inline in `create.rs`, 6 in `create_derived_tests.rs`, 6 in `create_lifecycle_tests.rs`). Delete the ones that only pinned old rows (`a_derived_create_refused_inside_ensure_old_row_removes_its_file`, `assert_failed_catalog_finalization_is_atomic` and its callers, `a_derived_create_with_augment_writes_the_augmentation`); each commit message names the contract it pinned and the new test that now pins what remains (file removal after a failed publish: write a test with an injected file-write failure if none exists).
- [ ] **Step 6: Run** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib librarian::tools::create` (one filter) and the guard. Expected: PASS. `git status` empty after commit.
- [ ] **Step 7: Commit** `refactor(librarian): create writes no old row; create(augment) is refused` (exact paths).

### Task 2: `link`

**Files:** Modify `tools/link_derived.rs`, `tools/link.rs`, `tools/link_derived_tests.rs`, `tools/link_write_tests.rs`, `tools/link_dir_tests.rs` (its `link` tests only), `writers_boundary_tests.rs`.

- [ ] **Step 1: Red.** Remove `link_derived.rs` and `link.rs` from `EXEMPT`; the guard fails.
- [ ] **Step 2: Tests.** `a_supersedes_link_names_both_ends_by_the_path_hash_ids_with_no_old_row`; `a_worktree_link_answers_the_worktree_path_ids` (read: `target.old_id` is the worktree path hash when no worktree row exists).
- [ ] **Step 3: Implement.** In `link_derived.rs` (`record`, ~194-207) delete the function, `link_row` and `superseded_by_event` use; the answer ids are `target.old_id` of each `WriteTarget` already built in `call` (`write_target.rs:54`). Before deleting `link::link_row` and `link::superseded_by_event`, run `references` on each (scout: not checked for other callers); delete only if the writers are the only callers, else leave and say so in the commit.
- [ ] **Step 4: Rewrite the 5+4 catalog-touching tests** (`a_supersedes_link_writes_the_dst_status_then_refreshes_its_row_and_never_upserts` becomes a test of the file writes alone; `a_worktree_link_rows_each_end_at_the_worktree_path_and_forks_none` becomes `..._names_each_end_at_the_worktree_path_and_forks_none`; `link_by_keys_with_no_rows_writes_the_line_and_rows_both_ends` becomes `..._writes_the_line`).
- [ ] **Step 5: Run** the filter `librarian::tools::link` and the guard: PASS. **Step 6: Commit** `refactor(librarian): link writes no old row`.

### Task 3: `append_entry` (R4)

**Files:** Modify `tools/append_entry_derived.rs`, `tools/append_entry_derived_tests.rs`, `src/librarian/catalog/` untouched (the dead `resolve_cite_ref` dies with `catalog/` in E8-5), `writers_boundary_tests.rs`.

- [ ] **Step 1: Red.** Remove `append_entry_derived.rs` from `EXEMPT`.
- [ ] **Step 2: Tests.** `a_slug_local_cite_is_refused_as_unresolved` (the refusal is the path arm's `cite_did_not_resolve`, the ledger is byte-identical afterwards); `an_append_with_a_cite_writes_the_line_and_no_old_row` (the answer `cites` holds the `[[key]]` form).
- [ ] **Step 3: Implement.** In `resolve_cite` (~104-108) delete the second form (`raw.contains(':')` with `resolve_cite_ref` and `grammar_form_of`): a value with `:` goes to the path arm. Delete `record_rows`, `dst_ref` and the `old_id_for` call of the path form, and `refresh_old_row_if_present`; `append_entry` returns after the ledger write (the `undone` restore stays for a failed file write).
- [ ] **Step 4: Rewrite the 5 catalog-touching tests** (`an_append_with_a_cite_in_a_worktree_rows_the_ledger_at_the_worktree_path` becomes a worktree-writes-the-worktree-file test; `a_failed_row_write_restores_the_ledger` is deleted: it pinned the row failure path; say so).
- [ ] **Step 5: Run** `librarian::tools::append_entry` and the guard. **Step 6: Commit** `refactor(librarian): append_entry writes no old row; slug:local cites are refused`.

### Task 4: `update`

**Files:** Modify `tools/update.rs`, `tools/update_derived_tests.rs`, `writers_boundary_tests.rs`.

- [ ] **Step 1: Red.** Remove `update.rs` from `EXEMPT`.
- [ ] **Step 2: Tests.** `an_update_with_append_mode_in_the_sidecar_prepends_the_dated_section_with_no_old_row` and `an_update_with_history_cap_in_the_sidecar_trims_with_no_old_row` (fixture: a sidecar declaring `append_mode: true`, `history_cap: 2`, no old row); `a_prefix_claim_in_a_worktree_is_checked_over_the_index` (replaces the worktree refusal); `an_update_claiming_a_prefix_another_document_holds_is_refused_over_the_index`.
- [ ] **Step 3: Implement.** In `call_derived` (~611-700) delete `row_id_at`, `catalog_only_fields`' row requirement and `refuse_catalog_only_in_worktree`, the `CatalogProbe` and the lock, and `refresh_old_row_if_present`. Taken-prefix check: `create::refuse_taken_prefixes_in_index(project, declaring, prefixes)` (`create.rs:873-897`, async). `append_mode`/`history_cap`: `derived::query::augmentation_of(conn, rel_path)` (`query.rs:538`). `WriteTarget` carries no connection (scout): open the read through the same `Fresh` the resolver used, by adding a `fresh: Arc<Fresh>` accessor if the resolver already holds one, otherwise one `derived_checkout_for_write` read at the top of `call_derived`. Read `write_target.rs` before choosing; record the choice as a `Ruling:` line.
- [ ] **Step 4: Rewrite the catalog-touching tests** (scout: 26 inline upper bound). Delete `a_real_catalog_failure_after_the_file_write_leaves_disk_ahead_of_the_catalog` (it pinned the row refresh failing after the write); keep the two `archiving_a_*_bug_*_is_refused_and_writes_nothing` as they are, rewired to assert on file bytes.
- [ ] **Step 5: Run** `librarian::tools::update` and the guard. **Step 6: Commit** `refactor(librarian): update writes no old row and reads its sidecar shape from the index`.

### Task 5: `lifecycle_anchors`, `tracker_row`

**Files:** Modify `tools/lifecycle_anchors.rs`, `tools/mod.rs`, `tools/audit_doc_refs/mod.rs`, their tests, `writers_boundary_tests.rs`.

- [ ] **Step 1: Red.** Remove `lifecycle_anchors.rs` from `EXEMPT`.
- [ ] **Step 2: Implement.** In `write_derived` delete the `refresh_old_row_if_present` call at ~151-156 (the file is the record: keep the file write and its refusals). Delete `tracker_row` (`tools/mod.rs:217-249`); in `tracker_of_hit` (`audit_doc_refs/mod.rs:1173`) use `id` unchanged. Run `references` on `tracker_row` first: expected two references (its definition and that call).
- [ ] **Step 3: Tests.** `writing_anchors_in_a_checkout_with_no_old_row_succeeds`; adjust the `audit_doc_refs` tests that call `tracker_row`'s refusal ("run librarian(action=\"reindex\")") to the new behaviour; the commit message names that text as the contract removed.
- [ ] **Step 4: Run** `librarian::lifecycle_anchors` and `audit_doc_refs` filters (separately) and the guard. **Step 5: Commit** `refactor(librarian): lifecycle anchors and the tracker scan write no old row`.

### Task 6: `delete` (R3)

**Files:** Modify `tools/delete.rs`, `tools/delete_derived_tests.rs`, `writers_boundary_tests.rs` (delete.rs stays exempt for `call_gone` only: see Step 1).

- [ ] **Step 1: Scope.** `call_gone` (the stale-row repair, `delete.rs:277-337`) is reached only through `DeleteResolution::Gone`, produced by the hex arm of `write_target.rs` (H1, E8-2). It stays in this slice and `delete.rs` keeps a one-line exemption comment naming H1; the guard exempts `delete.rs` with that comment. Everything else in `delete.rs` goes rowless.
- [ ] **Step 2: Tests.** `a_delete_dry_run_answers_file_git_state_and_no_catalog_keys` (the answer has `dry_run`, `deleted:false`, `file_git_state`, `recoverable`, `hint`; no key `old_catalog_row`, no key `cascades`; `recoverable` does not contain `catalog`); `a_forced_delete_removes_the_file_and_answers_deleted_true_with_no_old_row`.
- [ ] **Step 3: Implement.** In the normal path delete `row_id_at`, `cascades_of`, `artifact::delete`, the `ctx.artifact_store.delete(id)` vector call, and the errors `file_deleted_but_row_kept` and `file_and_row_deleted_but_vectors_kept`. `recoverable` keeps `file_half(git_state)` alone. Do not touch `call_gone`.
- [ ] **Step 4: Rewrite the catalog-touching tests** (scout: 5 inline, 1 in `delete_derived_tests.rs`, plus the vector-delete tests that read `artifact_store`). Delete `delete_removes_the_old_row_and_its_cascade_at_the_same_path`, `a_derived_delete_whose_catalog_delete_fails_says_delete_again`, and `delete_preview_names_the_outgoing_entry_citations_the_cascade_destroys` with their contract named; keep every `Gone` test as it is.
- [ ] **Step 5: Run** `librarian::tools::delete` and the guard. **Step 6: Commit** `refactor(librarian): delete writes no old row and its answer names no catalog`.

### Task 7: `event_create` (R2, R5)

**Files:** Modify `tools/event_create_derived.rs`, `tools/event_create.rs`, `tools/event_create_derived_tests.rs`, `writers_boundary_tests.rs`.

- [ ] **Step 1: Red.** Remove both files from `EXEMPT`.
- [ ] **Step 2: Tests.** `an_event_whose_twin_would_be_skipped_is_refused_naming_the_document_and_writes_nothing` (R2: a kind with no twin; and a document read by a program; the answer names `rel_path`, no file changed); `an_event_with_a_twin_records_no_old_row_and_answers_the_parent_from_the_index` (the default parent is the newest event of the document from `query::events_of(conn, rel_path, None, None, None, 1)`, `query.rs:327`); `a_verdict_intent_in_the_same_document_resolves` and `a_verdict_intent_in_another_document_is_refused_as_not_found` (R5).
- [ ] **Step 3: Implement.** In `event_create_derived.rs` delete `ensure_rows`, `record_in_one_transaction`, `observe`, `OldRowFacts::read`, the catalog lock blocks; `twin()`'s `Twin::Skipped` becomes a refusal before any file write (`preflight_twin` already refuses the other twin failures: extend it with the two skip reasons and keep its text style). `refuse_unresolvable_intent` (`event_create.rs:368-401`) reads `query::events_of` of the target document and keeps its three refusal texts (not found, wrong kind, already resolved).
- [ ] **Step 4: Rewrite the 13 catalog-touching tests.** Delete `a_superseded_by_target_with_no_row_gets_a_row_and_a_supersedes_link` (pinned old rows); `a_note_on_a_single_writer_document_writes_the_twin_in_the_session_checkout` keeps its twin assertion and drops row asserts; likewise the worktree test.
- [ ] **Step 5: Run** `librarian::tools::event_create` and the guard. **Step 6: Commit** `refactor(librarian): event_create writes no old row; an event with no text home is refused`.

### Task 8: `augment` (R1)

**Files:** Modify `tools/augment.rs`, `tools/augment_derived_tests.rs`, `tools/link_dir_tests.rs` (the `doc_augment_*` tests), `writers_boundary_tests.rs`.

- [ ] **Step 1: Red.** Remove `augment.rs` from `EXEMPT`.
- [ ] **Step 2: Tests.** `augment_is_refused_naming_the_document_and_the_sidecar` for a replace, a merge, a linked worktree, and a document with a declared sidecar; each leaves the file and the sidecar byte-identical and writes no row.
- [ ] **Step 3: Implement.** `call` (`augment.rs:226`) keeps the existing params refusal first, then refuses everything else with `params_refusal::augment_refusal(rel)` after resolving the document (so an unknown key keeps its resolver refusal). Delete `call_derived`, `apply`, `create_or_replace_augmentation`, `validate_initial_params`, and the sidecar write-through code this verb alone used; run `references` on `sidecar_write_through`, `preflight_write_through`, `Authored` first and keep any that `doctor export_augmentations` or the reindex restore uses.
- [ ] **Step 4: Rewrite the tests.** The three augment tests listed by the scout become refusals; the eight `doc_augment_*` tests in `link_dir_tests.rs` that assert `augmentation::get` after a refusal now assert that the sidecar link or file is untouched.
- [ ] **Step 5: Run** `librarian::tools::augment` and the guard. **Step 6: Commit** `refactor(librarian): augment is refused: an augmentation is authored in its sidecar`.

### Task 9: close the guard, text surfaces, and the gate list

**Files:** Modify `writers_boundary_tests.rs`, `src/prompts/guides/librarian.md`, `src/prompts/guides/librarian-runtime.md`, `src/librarian/prompts/companion_hint.md`, and `src/prompts/` slices if they name the verb.

- [ ] **Step 1:** `EXEMPT` must hold only `delete.rs` (for `call_gone`, naming H1). Assert in the guard that `EXEMPT.len() <= 1`.
- [ ] **Step 2:** `grep` the three prompt files for `augment` (12 hits in scout): reword each to say the sidecar file is where an augmentation is authored and `doc(augment)` refuses; state the current situation only, no history. Bump `ONBOARDING_VERSION` only if `onboarding_prompt` or `builders.rs` changed (see `src/prompts/README.md`).
- [ ] **Step 3:** `grep` (non-test code) for `old_rows_maintained`, `ensure_old_row`, `refresh_old_row_if_present`: record which callers remain (expected: `reindex.rs`, `doctor/population.rs`, `tools/mod.rs` none, `augmentation_sidecar`), in the final commit message, as the E8-1c input.
- [ ] **Step 4: Commit** `docs+test(librarian): the writer guard is closed; the prompt text says augment is refused`.
- [ ] **Step 5 (controller, not an implementer):** rebase onto `experiments`, `git cherry -v` all `+`, `./scripts/gate.sh` once in the background, final Opus review of the whole branch, merge only on the operator's word.
