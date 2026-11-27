# Artifact identity Plan E7c-2: `move` and `rekey_prefix` are file operations, `graft` goes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `doc(move)` and `doc(rekey_prefix)` run behind the write guard on files only: no old-catalog row, no hex id, no graft. `doc(graft)` is removed. The exempt list `EXEMPT_UNTIL_E7C2` of `write_guard_tests.rs` is deleted, and with it the last write action that asks no opt-in.

**Architecture:** One verb per task, smallest first, so every commit builds and passes. Task 1 removes `graft`. Task 2 rewrites `rekey_prefix` over the ledger file and its declared sidecar. Task 3 reduces `move` to a rename plus the citation rewrite it already does. Task 4 deletes what nothing calls any more and fixes the text. Task 5 integrates.

**Tech Stack:** Rust (`src/librarian/tools/`, `src/librarian/catalog/`), `cargo test --lib`, `scripts/with-slot.sh`, `./scripts/gate.sh --check`.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`: § *Tools that change meaning* (lines 325-327: `graft` removed, `rekey_prefix` stays as a file rewrite), § *Removed* (`graft_rows` on the move path, the frontmatter `id:` stamp and its repair), and the plan order (line 400: `doc(move)` as a rename).

## Status (2026-11-27)

Written with the operator. Not started. The operator chose two things on 2026-11-27: `graft` is removed (R1), and `move` is a thin file operation (R2). Follows E7c-1, landed on `experiments` at `41e15ca02`. Built by subagents in the worktree `.worktrees/e7b2-params-refusal-20261125` (branch `feat/e7b2-params-refusal-20261125`): merge `experiments` into it first. Next plans: E7d (overlay), E7e (reads).

## Global Constraints

- No backward compatibility (D11). A refusal replaces a fall back to an old arm.
- A refusal is a `LibrarianRecoverableError`, returned before any write: no file byte, no catalog row changes. No refusal names an absolute path. Refusal text, one line, three parts: what, why, where instead.
- Stays, and is not touched except where a task says so: `gather` (`refresh.rs`) with `refuse_rowless_if_stopped` and `rowless_refusal` (E7e); `catalog/graft.rs` and `graft_rows` (callers: `merge_worktree.rs`, `doctor.rs`, `reindex.rs`, `old_row.rs`; E7d); the old-row upkeep (`old_row.rs`, `row_upkeep.rs`); the overlay (`worktree.rs`, `merge_worktree.rs`; E7d); `derived_checkout*`, `opted_in`, `IGNORE_LINE`, `DerivedSource` (E7e).
- No new tool, parameter, environment variable or guide. One model, one method. Removing the action `graft` touches the four prompt surfaces: run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib prompts`, and bump `ONBOARDING_VERSION` only if `builders.rs` or the onboarding slice changes.
- Agent-facing text is English and states the current situation only: no "was removed", "formerly", "no longer", "still".
- A test never stays on `DerivedSource::Absent`. Its fixture is `testfixture::derived_ctx` (a git checkout with the committed opt-in line), and a test that writes through `codescout box` calls `opt_in(&fx)` first.
- Read `docs/conventions/testing-discipline.md` before any test that pins a known defect. A reproduction is never `#[ignore]`.
- Never write the machine-wide catalog from a test or a script.
- Tests: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <filter>`. `cargo clippy --all-targets -- -D warnings` before each commit: its dead-code warnings are the list of what to delete. The full `./scripts/gate.sh --check` runs once, at integration, in the background.
- Commit by pathspec; stage by name; read `git diff --cached --name-only --no-renames` first; never `--no-verify`, never `git add -f`; never stage `Cargo.lock`. Trailer: `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Nothing is pushed without the operator's word.
- Every codescout call of an implementer passes `workspace="<abs path of its worktree>"`.

## Measured inputs (2026-11-27, `41e15ca02`, by `wc -l`, `grep -c` and reading; re-measure before you start)

- `src/librarian/tools/mv.rs`: 4380 lines. `call` is lines 382-1016; the `tests` module is 1110-4380 with 61 tests. `rewrite_key_citations` (197-349), `files_mentioning` (28-69) and `citations_with_dated_flag` (117-140) read no catalog row.
- `src/librarian/tools/rekey_prefix.rs`: 105 lines, no tests. `src/librarian/catalog/rekey.rs`: 2380 lines, 43 tests; `rekey_prefix_rows` (672), `rekey_augmentation` (286), `rekey_body` (395), `rekey_frontmatter` (538), `retarget_token` (107).
- `src/librarian/tools/graft.rs`: 613 lines, 8 tests. `graft` appears in about 30 files: `catalog/graft.rs` (30), `merge_worktree.rs` (16), `tools/graft.rs` (11), `adapter.rs` (11), `doctor.rs` (8), `mv.rs`, `mod.rs`, `doc_ref.rs`, `artifact.rs` (6 each), `server.rs` (5), `reindex.rs` (4), and one to three each in `read_door_tests.rs`, `old_row.rs`, `catalog/rekey.rs`, `catalog/artifact.rs`, `advertised.rs`, `worktree.rs`, `param_probe.rs`, `librarian.rs`, `indexer.rs`, `catalog/mod.rs`, `catalog/augmentation.rs`, `src/cli/py/codescout.py`, `tests/cli_call.rs`, `tests/test_measure_sampler.py`, `prompts/guides/librarian.md:173`, `docs/manual/src/concepts/artifact-graft.md`, `docs/manual/src/SUMMARY.md:67`, `docs/manual/src/experimental/index.md:35`.
- `write_guard_tests.rs`: `EXEMPT_UNTIL_E7C2 = ["move", "graft", "rekey_prefix"]`, `ALWAYS_REFUSED = ["update_entry"]`.
- `augmentation_sidecar::write_through` has two callers: `catalog/rekey.rs:933` and `tools/augment.rs:72`. A document's sidecar path is the `expects_augmentation:` value in its own frontmatter, so it travels with the file; `docs/augmentations/` holds 16 sidecars in this repository.
- `WriteTarget { rel_path, abs_path, key, row: query::DocumentRow, old_id }` and `resolve_for_write(ctx, project, field, text) -> Result<WriteTarget>` (`write_target.rs:140`) are the resolver every guarded writer uses.

## Rulings

- **R1 (operator, 2026-11-27).** `doc(graft)` is removed (spec line 325: no rows exist to graft). The action leaves the schema enum, `callable_actions()`, `advertised.rs`, the adapter lists, the guides and the manual; a call with `action="graft"` gets the refusal every unknown action gets. `catalog/graft.rs` stays until E7d. Cost if wrong: an agent that merged two rows by hand with `graft` has no verb; it uses `git mv`, `doc(move)` and `doc(delete)`.
- **R2 (operator, 2026-11-27).** `doc(move)` is a thin file operation behind `derived_checkout_for_write`. It keeps every refusal that reads only the file system or the key space (path spelling, outside the repository, dangling or relative link, destination occupied, unreadable content, the archive guard, the protected config files, the no-clobber rename), the rename, `rewrite_key_citations` and the report. It loses the row lookup, `refuse_rowless_if_stopped`, `repair_frontmatter_id`, `graft_rows`, the vector refile and the half-done-move recovery text. Cost if wrong: see R6.
- **R3.** `doc(rekey_prefix)` is a file rewrite (spec line 327) of three things, in one dry-run-first call: the ledger's headings, index rows, prose self-citations and frontmatter (`rekey_body`, `rekey_frontmatter`), and the declared sidecar's `params_schema` id patterns and `prompt` when the ledger's `expects_augmentation:` names one. Its refusals keep their text and order: same prefix, target prefix already declared, unbalanced code fence, citers of the old prefix in other documents (now found by scanning the key space with the same candidate listing as `rewrite_key_citations`, not by `entry_cite` rows). The row work (`entry_cite`, `entry_reservation`, the augmentation row, `write_through`) goes. Cost if wrong: a ledger whose counter lived only in the old catalog keeps its high-water mark in the frontmatter, which is where the allocator reads it.
- **R4 (controller's call).** `move` and `rekey_prefix` do not touch the old catalog. A checkout that keeps old rows (`old_rows_maintained`) keeps a row at the old path of a moved document until E7d and E8; nothing writes by that row (E7c-1 R2 refuses a hex id). Cost if wrong: `doctor` reports `missing_file` for that row on such a checkout.
- **R5 (controller's call).** `move` leaves the file's frontmatter alone (the `id:` stamp is removed in the spec) and does not refile vectors: the embedding cache is keyed by content hash (spec lines 103-105, 236), so the next index run reuses it. The response loses `id`, `previous_id`, `id_repair_error`, `id_changed`, `history_grafted`, `vectors_refiled`, `vectors_refile_error`, and the scan for the old hex id (`citing_ids`). It keeps `old_key`, `new_key`, `key_changed`, `key_citations_rewritten`, `key_citations_failed`, `key_rewrite_skipped`, `stage_also`, `old_abs_path`, `new_abs_path`, `stage_together` and the path-citation fields. Only `mv.rs` and `src/prompts/mod.rs` read the removed fields (grep, 2026-11-27). Cost if wrong: an agent that parsed `previous_id` finds no such field.
- **R6 (controller's call).** The worktree fork gate of `move` (`is_main_checkout_artifact`) goes with the row: a session moves the file in its own checkout, as every guarded writer does (E7c-1 R5). Cost if wrong: none beyond E7c-1 R5; E7d owns the overlay.
- **R7 (controller's call).** The safety net of `rekey_augmentation` (validate stored params against the new schema) goes, because no params are stored. Its replacement: after the sidecar rewrite, if the schema text still holds `<from>-` as an id pattern, the call refuses, names the pattern and writes nothing. Cost if wrong: a hand-rolled pattern the rewrite does not recognise is caught by this check or not at all.
- **R8 (controller's call).** `ROWS_STOPPED_REMEDY` and `rowless_refusal` stay for `gather` only. Their text names no verb that no longer asks rows: "for a move: `git mv`, then `codescout box repoint`" goes. Cost if wrong: a rowless `gather` refusal reads one clause shorter.

## Review Focus

1. `move` and `rekey_prefix` refuse in a checkout without the opt-in line before any change: file bytes equal before and after. Pinned in Tasks 2 and 3, and by the table test of `write_guard_tests.rs` once the exempt list is empty.
2. `move` moves a document that has no old-catalog row, byte for byte, and rewrites `[[old-key]]` citations in other documents; a destination that exists, or appears between the check and the rename, is refused with the file still at the source. Pinned in Task 3.
3. `rekey_prefix` dry run writes nothing, and an Ok preview means the apply succeeds: every refusal fires before the first write. Zero padding survives (`T-001` becomes `SRI-001`), another namespace (`TX-1`) is untouched, fenced text is untouched. Pinned in Task 2.
4. A document that other documents cite under the old prefix makes `rekey_prefix` refuse and name the citers; nothing is written. Pinned in Task 2.
5. `action="graft"` is refused like any unknown action, and no guide, prompt or manual page names it. Pinned in Task 1.
6. After the plan, the only caller of `refuse_rowless_if_stopped` is `gather`. Pinned in Task 4 by a test over `rowless_refusal`.

## Pattern for Tasks 2 and 3

- [ ] **Step A: list the inline tests.** Write every inline test of the verb into the report file by name with a disposition: **deleted** (it pins the row arm), **converted** (it pins a behaviour that stays, so only its fixture changes to `derived_ctx`), or **covered by** a named test. Never keep a test on `DerivedSource::Absent`.
- [ ] **Step B: write the failing tests** in `<verb>_derived_tests.rs` (create it and register it in `mod.rs` if none exists): the verb refuses in a checkout without the opt-in line and changes nothing (bytes and `catalog_snapshot`), and the behaviours named in the task. Run them: FAIL.
- [ ] **Step C: implement.** `call` asks `derived_checkout_for_write(ctx)?`, resolves its document with `resolve_for_write`, and does the file work. The row arm and every helper only it used are deleted until clippy reports no dead code in the files touched.
- [ ] **Step D: remove the verb from `EXEMPT_UNTIL_E7C2`**, add one row for it (its name and valid arguments) to the table of guarded calls in `write_guard_tests.rs`, and run that file: the table test asks the verb for `has not opted in` on a plain checkout and on an info/exclude one.

### Task 1: `doc(graft)` goes

**Files:** Delete `src/librarian/tools/graft.rs`. Modify `tools/mod.rs`, `tools/artifact.rs` (schema enum near line 190, dispatch near 511, the probes), `advertised.rs`, `adapter.rs`, `server.rs`, `tools/librarian.rs`, `src/tools/param_probe.rs`, `src/cli/py/codescout.py`, `tests/cli_call.rs`, `tests/test_measure_sampler.py`, `write_guard_tests.rs`, `src/prompts/guides/librarian.md:173`, `docs/manual/src/concepts/artifact-graft.md` (delete), `docs/manual/src/SUMMARY.md`, `docs/manual/src/experimental/index.md`.

**Interfaces:** Produces: `callable_actions()` has no `graft`. `catalog::graft::{graft_rows, repoint_history}` and what `merge_worktree`, `doctor`, `reindex`, `old_row` use of them stay.

- [ ] **Step 1:** write `graft_is_not_a_doc_action` in `write_guard_tests.rs`: `callable_actions()` lacks `"graft"`, and `Artifact.call` with `{"action":"graft"}` answers the unknown-action refusal. Run it: FAIL.
- [ ] **Step 2:** delete `tools/graft.rs` with its 8 tests, remove the action from the schema, dispatch, `advertised.rs`, the adapter lists and the probes, and `"graft"` from `EXEMPT_UNTIL_E7C2`. Run clippy: its dead-code list names the helpers only `graft::call` used; delete them. Keep every function a stay-list file still calls.
- [ ] **Step 3:** text. `librarian.md:173` ("Collisions go to `doc(action="graft")`") and the `doctor.rs` hints that name `graft` are reworded to a step that works with the actions that remain. When no such step exists for a `reseat_worktree` collision, the text says the collision is reported and E7d removes the fix; if that choice is not obvious, report NEEDS_CONTEXT. The manual page and its two index lines go.
- [ ] **Step 4:** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib prompts`, then the tests of the files touched. Commit.

### Task 2: `doc(rekey_prefix)`

**Files:** Modify `src/librarian/tools/rekey_prefix.rs`, `src/librarian/catalog/rekey.rs`; create `rekey_prefix_derived_tests.rs`.

**Interfaces:** Consumes `derived_checkout_for_write`, `resolve_for_write`, `augmentation_sidecar::{parse_declaration, read_in, render}`, `confined_path`, `write_catalogued_file` or the door `doc(update)` writes through (read how `augment.rs` writes a file today and use the same one). Produces: `call(ctx, args) -> Result<Value>` with the same arguments `id`, `from`, `to`, `force`; `RekeyReport` keeps `body_lines_rewritten`, `frontmatter_lines_rewritten`, `schema_patterns_repointed`, `prompt_rewritten` and gains `sidecar_rewritten: bool`; every row counter goes.

- [ ] **Step 0:** read how the derived arm of `augment` stores a declared shape, and which of `entry_prefix`, `entry_high_water_key`, `params_schema` and `prompt` live in the ledger file and which in its sidecar. Write the answer in the report. If a ledger can hold an id pattern anywhere else, report NEEDS_CONTEXT.
- [ ] Run the Pattern. Keep `retarget_token`, `retarget_prose`, `retarget_patterns`, `rekey_frontmatter` and the fence-aware body loop of `rekey_body`; the body rewrite takes its text from the resolved file, not from a row. Delete `rekey_prefix_rows`, `rekey_augmentation`, the SQL `grammar_citers_of`, and the `entry_cite`, `entry_reservation` and `write_through` code. The citers refusal scans the key space with the listing `rewrite_key_citations` uses and the grammar's `extract`. Preview and apply share one code path with writes suppressed (`RekeyMode`).
- [ ] **Tests (Step B, besides the refusal):** `a_preview_writes_nothing_and_an_ok_preview_means_the_apply_succeeds`; `zero_padding_survives_and_another_namespace_is_untouched` (`T-001` to `SRI-001`, `TX-1` stays); `fenced_text_is_not_rewritten`; `an_unbalanced_fence_is_refused_and_writes_nothing`; `a_citer_of_the_old_prefix_in_another_document_is_refused_and_named`; `a_declared_sidecar_follows_the_ledger` (`params_schema` pattern and `prompt`); `a_schema_that_still_holds_the_old_prefix_is_refused` (R7). Converted from `catalog/rekey.rs`: the `retarget_token` and `retarget_prose` tests, unchanged.

### Task 3: `doc(move)`

**Files:** Modify `src/librarian/tools/mv.rs`; create `mv_derived_tests.rs`.

**Interfaces:** Consumes `derived_checkout_for_write`, `resolve_for_write`, `WriteTarget` (its `row` gives `kind` and `status` for `refuse_unanchored_archive`; take them the way the derived arm of `update` does for the same guard), `rewrite_key_citations`, `files_mentioning`, `rename_no_clobber`. Produces: `call` with the same arguments `id`, `new_rel_path`; the response of R5.

- [ ] **Step 0:** grep `frontmatter_id_mismatch` in `doctor.rs` and decide, by reading, whether `doctor` would report a moved file. If it would on an opted-in checkout, report NEEDS_CONTEXT before deleting `repair_frontmatter_id`.
- [ ] Run the Pattern. Delete `repair_frontmatter_id`, the `graft_rows` call, the vector refile and its two fields, `citing_ids`, the fork gate (R6), `refuse_rowless_if_stopped`, and the half-done-move branch (`destination exists while the old path does not` becomes the plain `destination_occupied`). The 61 inline tests are dispositioned one by one: tests of the id repair, the graft, the refile and the half-done move are deleted; tests of the refusals and of the key rewrite are converted.
- [ ] **Tests (Step B, besides the refusal):** `a_document_with_no_old_catalog_row_moves`; `a_move_rewrites_the_old_key_citations_and_reports_them`; `a_destination_that_exists_is_refused_and_the_file_stays`; `a_destination_that_appears_before_the_rename_is_refused`; `a_move_into_archive_keeps_the_fix_anchor_guard`; `a_move_response_has_no_id_fields` (none of the seven fields of R5); `a_hex_id_only_the_old_catalog_holds_is_refused`; `a_move_in_a_linked_worktree_changes_only_the_worktrees_file`.

### Task 4: residual code, text and ledgers

**Files:** `old_row.rs` (`ROWS_STOPPED_REMEDY`, `refuse_rowless_if_stopped`), `write_guard_tests.rs`, `server.rs` (the "old arm" comments near 13786 and 19167), `src/prompts/guides/librarian-runtime.md:71`, the manual pages that describe `move` and `rekey_prefix`.

- [ ] Delete `EXEMPT_UNTIL_E7C2` and the partition test's use of it; the test then lists every write action as guarded or always refused.
- [ ] R8: reword `ROWS_STOPPED_REMEDY`; a test over `rowless_refusal` asserts its text names neither `move`, `rekey_prefix` nor `graft`.
- [ ] Text: `librarian-runtime.md:71` ("relocate with `doc(action="move")`, which grafts it") states the current situation: a move renames the file and rewrites the citations of its key; the declared sidecar travels with the file. Fix the manual pages and the two `server.rs` comments. Grep the tree for `graft`, `history_grafted`, `previous_id`, `repair_frontmatter_id`, `entry_reservation` outside the stay-list files and the history files, and for `git mv` with `box repoint` as a remedy; each hit is fixed or named in the report.
- [ ] File the open items: bugs and residuals through `codescout box`; the parked items of `2026-11-26-e7c-1-minors-three-test-and-comment-gaps-the-link-argument` that this plan touches are closed or carried.

### Task 5: integration

Controller, main checkout.

- [ ] **Step 1:** merge `experiments` into the branch before the gate (it moves; peers add write tests on fixtures that have not opted in: grep the incoming `tests/cli_box.rs`, `tests/cli_doc.rs` and the lib tests for writes, convert them with `opt_in(&fx)`, never `DerivedSource::Absent`). Whole-branch review on Opus (reviewer loads `codescout-companion:reconnaissance` and `buddy:architecture-snow-lion`), one fix wave, one scoped re-review. Point the reviewer at the R3 lists of Tasks 2 and 3: sample the deleted tests.
- [ ] **Step 2:** `./scripts/gate.sh --check` in the background on the merged tree; expected green.
- [ ] **Step 3:** per `docs/RELEASE.md` § *Integrating a Branch into a Moving `experiments`* (rebase, `git cherry`, tip re-read, `--ff-only`), with the operator's word. Update the `STATE` paragraph of `.codescout/memories/artifact-identity-state.md`. The worktree and branch stay for E7d. Nothing is pushed.
