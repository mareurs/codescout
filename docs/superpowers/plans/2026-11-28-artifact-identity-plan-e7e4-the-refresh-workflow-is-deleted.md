# E7e-4: the refresh workflow is deleted Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `doc` gather, `doc` list_stale, `update commit_refresh`, `codescout doc refresh`, the goal-tracker kernel, `render_template`, the live header of `context` and the five `params` scans of `doctor` are deleted, so no read in a Checkout context needs the live fields of `artifact_augmentation` any more. Only `params` stays on `AugmentationRow`, for `codescout cutover` (E8).

**Architecture:** Delete, do not port. Params writes are refused everywhere (`params_refusal.rs`), the committed sidecar has no `params` key, and nothing can set the live fields after `commit_refresh` goes. Task 1 deletes the workflow and its entry points. Task 2 removes the three live scalars from the struct and every surviving read of them, and retires the `params` readers that only served the workflow. Task 3 deletes `render_template` from the sidecar, the derived table and the readers.

**Tech Stack:** Rust (`src/librarian/`), SQLite derived index, Python probes (`scripts/`, `bundled/`), markdown guides and manual.

**Spec:** `docs/superpowers/specs/2026-11-25-typed-state-file-homes-design.md` (decision B: params ledgers end) and the operator's decisions of 2026-11-28 in this plan's Global Constraints. Parent series state: memory `artifact-identity-state`. Survey (read at the bytes, 2026-11-28): the tables of the E7e-4 inventory are quoted in the tasks below; re-verify each site by grep before deleting it.

## Global Constraints

- Operator, 2026-11-28: the refresh workflow is deleted, not ported. `render_template` is deleted. The five `doctor` scans that read `params` through SQL are deleted. `goal_aggregation.rs`, the `legibility_scan` write path and the `gather_from`/goal text in `tracker_design.rs` are deleted.
- `AugmentationRow.params`, `AUGMENTATION_COLUMNS` and `row_from_sql` stay until E8: `cutover/entries.rs:61-63`, `cutover/plan.rs:1365` and `cutover/old_rows.rs:196` read them.
- No backward compatibility (D11). Agent-facing text states the current situation only, no history (`src/prompts/README.md`). CLAUDE.md IRON LAW applies to every refusal and hint.
- Tests default to `Absent`; production contexts are `Checkout`. Old arms stay for `Absent` until E7e-5.
- A deleted action, flag or field leaves no stub: the dispatch, advertised list, CLI, py shim, probes, cap-probe rows, census, guides, manual and companion hint go in the same task.
- `CHANGELOG.md` gets one removal entry under [Unreleased]; history lines are not rewritten.
- Run `cargo` only through `scripts/with-slot.sh`; run `git checkout -- Cargo.lock` after cargo runs; commit by pathspec.

## Review Focus

- `doc get` on a file whose sidecar exists but whose old row is missing: `augmentation` keeps prompt and shape fields, never errors on the missing live fields.
- `context` of an augmented document: the `[LIVE]` header still names the title and the standing instruction and prints no `refresh #N`.
- A committed sidecar that still carries `render_template:` (8 of 16 in this repository) after Task 3: it parses, or refuses with one line naming the key and the remedy (decide in Task 3 step 1, pin with a test).
- `doc get` provenance with no `reviewed` event: `refreshed_at_commit` and `commits_behind_head` are absent, not null-filled or wrong.
- A call that names a deleted action (`gather`, `list_stale`) or flag (`commit_refresh`, `--commit-refresh`): the refusal names the current replacement or says there is none, in one line.

---

### Task 1: delete the workflow and its entry points

**Files:**
- Delete: `src/librarian/tools/refresh.rs`, `gather.rs`, `refresh_stale.rs`, `goal_aggregation.rs`, `src/cli/doc_refresh.rs`
- Modify: `src/librarian/tools/mod.rs` (lines 13, 1293-1296), `artifact.rs` (enum L188, strings L223/238/248, properties L253/351, dispatch L505-506, tests L874/888, `PROBE_ACTIONS` L1288-1289, `probe_required` L1360), `src/librarian/advertised.rs` (L16, L19, L33), `adapter.rs` (L368-369, L748-752 and the tests at L2748/L3330/L1458), `src/server.rs` (census and hidden-action tables, test L18721), `src/librarian/tools/doc_ref.rs` (L73, L171 and ~25 test sites), `src/librarian/tools/update.rs` (`commit_refresh` field L119-121, guard L573-580, `catalog_only_fields`, `call_derived` L697-710, `Report.committed`), `lifecycle_update.rs`, `src/librarian/catalog/augmentation.rs` (`commit_refresh` L1768-1779, `list_stale`/`StaleEntry` L1819-1890 and their 6 tests), `src/cli/doc.rs`, `src/cli/format.rs`, `src/cli/py/codescout.py`, `src/tools/core/cap_probe.rs:839-851`, `src/prompts/shape_census.txt`, `src/prompts/mod.rs` (retired-form messages L3080, L3481-3482), `src/prompts/guides/librarian.md`, `librarian-runtime.md`, `src/librarian/prompts/companion_hint.md`, `bundled/write_targets.py:324`, `scripts/probe_guide_section_use.py:411-415`, `tests/cli_doc.rs`, `docs/manual/src/concepts/artifact-refresh-stale.md` (delete page and its `SUMMARY.md:53` link), `artifact-cli.md`, `artifact-cutover.md`, `librarian-guide-resource.md`, `docs/architecture/augmented-artifacts.md`, `docs/ROADMAP.md`, `CHANGELOG.md`
- Test: the deleted modules take 107 tests with them; edited tests keep their purpose on a surviving action.

**Interfaces:**
- Consumes: none.
- Produces: `doc` has no `gather`, `list_stale` or `commit_refresh`; `AugmentationRow` is unchanged (Task 2 edits it); `resolve_doc_refs` has no action that reaches the old-resolver read arm unless step 1 finds one.

- [ ] **Step 1: Decide the old-resolver arm.** `doc_ref.rs:104-130` `resolve_one` Read path: grep which actions still reach it in production once `gather` is gone (`DERIVED_READ_ACTIONS`, `DERIVED_WRITE_ACTIONS`, `key_fields`). If none, delete the arm and the ~12 tests that exercise it through `gather`, and write the finding as a ledger `Ruling:`. If some action reaches it, switch the tests to that action.
- [ ] **Step 2: RED.** Write `a_deleted_action_is_refused_with_one_line` in `artifact.rs` tests: `doc(action="gather")`, `doc(action="list_stale")` and `update` with `commit_refresh=true` each refuse naming that the action does not exist and the surviving way (`doc get` for state, `doc find` for lists), no stub left. Run it red.
- [ ] **Step 3: Delete** the files and rows named above in one commit. Run `cargo test --lib -- librarian::tools cli prompts` and the Python lane for the probes; fix the edited tests until green.
- [ ] **Step 4: Docs and guides.** Edit the guides, manual, architecture page and ROADMAP so no present-tense text names a deleted action; add the CHANGELOG entry. Run `cargo test --test doc_tool_refs` (sidecar prompts are scanned; `docs/augmentations/docs-trackers-artifact-augmentation-followups.yaml:29` carries `gather_from:` and must be edited).
- [ ] **Step 5: Mutation.** Re-add one dispatch arm for `gather`; `a_deleted_action_is_refused_with_one_line` must go red. Restore. Run clippy (default and `--no-default-features`) and `fmt-mine --check`. Commit.

### Task 2: the live scalars and their readers

**Files:**
- Modify: `src/librarian/catalog/augmentation.rs` (`AugmentationRow`: remove `refresh_count`, `last_refreshed_at`, `refreshed_at_commit`; `AUGMENTATION_COLUMNS`, `row_from_sql`, `upsert`), `src/librarian/cutover/old_rows.rs`, `cutover/testkit.rs`, `cutover/sidecars.rs`, `tests/cli_cutover.rs` (stop selecting and filling them), `src/librarian/augmentation_sidecar.rs` (`from_row`, `to_row`), `tools/get.rs` (L548-552, L566-587, L650-652, L675-700 `entry_filter` params fallback, L742-752), `tools/context.rs` (L1033-1049) and `tools/context_derived.rs` (L496-515), `tools/augment.rs`, `tools/create.rs`, `tools/old_row.rs`, `tools/doctor.rs` (the five scans `scan_rendered_region_drift`, `scan_snapshot_drift`, `scan_undefined_entries`, `scan_params_behind_body`, `scan_params_status_drift`, `params_backed_ledgers`), `tools/legibility_scan/` (the write path and `load_backlog`), `tools/tracker_design.rs` (`gather_from`, goal prompt, `params_shape_example`, `params_schema_example`, test L1068), `catalog/graft.rs` (`graft_rows` and its one test `read_door_tests.rs:2465`), plus every struct-literal fixture (about 30 files)
- Test: the doctor scans' 29 tests go with them; add the tests below.

**Interfaces:**
- Consumes: Task 1's tree.
- Produces: `AugmentationRow { artifact_id, prompt, params, created_at, updated_at, render_template, params_schema, append_mode, history_cap, entry_collection }`; `doc get` output `augmentation` holds prompt, shape fields and timestamps, no `params`, `last_refreshed_at` or `refresh_count`; `provenance.refreshed_at_commit` comes only from the newest `reviewed` event (`get_derived.rs:46-48`).

- [ ] **Step 1: RED, context header.** `a_live_header_names_the_title_and_the_standing_instruction_only` in `context_derived_tests.rs`: an augmented document's pack starts `<!-- [LIVE]: <title> -->` with the prompt below, and contains neither `last refreshed` nor `refresh #`. Same test against the Absent arm in `context.rs`. Red.
- [ ] **Step 2: RED, doc get.** `provenance_comes_from_the_newest_reviewed_event_only` and `a_get_of_an_augmented_file_with_no_row_keeps_its_shape_fields` in `get_derived_tests.rs`. Red.
- [ ] **Step 3: Implement** the struct change, the readers listed, and the deletions. `entry_filter` loses its params fallback: a params ledger without a readme table reads as having no filter. `legibility_scan write=true` refuses with one line naming that the backlog lives in a box, or the whole verb is retired if step 4's grep shows no other caller; state the choice as a `Ruling:`.
- [ ] **Step 4: Verify callers.** `references` on `legibility_scan`, `rendered_region_drift`, `params_backed_ledgers`, `graft_rows`, `list_all_ids`; delete what has no caller. `cutover` still passes its tests (`cargo test --lib -- cutover` and `--test cli_cutover`).
- [ ] **Step 5: Mutation, gate pieces.** Re-add the `refresh #N` text to the header; the step-1 test goes red. Restore. Clippy (both feature sets), `fmt-mine --check`, `cargo test --lib -- librarian`. Commit.

### Task 3: delete `render_template`

**Files:**
- Modify: `src/librarian/augmentation_sidecar.rs` (field, `from_row`, `to_row`, `drifting_fields` L567), `src/librarian/derived/schema.rs` (`augmentation.render_template` column; `SCHEMA_VERSION` 3 to 4), `derived/build.rs` (~L2946 table writer), `derived/query.rs` (`AugmentationShape.render_template`), `tools/render.rs` (delete if no caller), `tools/augment.rs`, `tools/create.rs`, `tools/old_row.rs`, `tools/doctor.rs` (`scan_sidecar_shape_drift`), `src/prompts/guides/librarian.md`, `docs/augmentations/*.yaml` (8 of 16 carry `render_template:`), `docs/architecture/augmented-artifacts.md`
- Test: sidecar parse tests, `derived` schema tests, `context_derived_tests.rs`.

**Interfaces:**
- Consumes: Task 2's `AugmentationRow`.
- Produces: `AugmentationRow` and `AugmentationSidecar` without `render_template`; derived `user_version` 4; `AugmentationShape { prompt: String }`.

- [ ] **Step 1: Decide the old key.** Measure with `grep -l '^render_template:' docs/augmentations/*.yaml` here and in `../claude-plugins/docs/augmentations/`. If the sidecar parser ignores unknown keys, the 8 files parse and only their text is edited here. If it refuses unknown keys, the key is removed from the 8 files in this task and a sidecar carrying it refuses with one line naming the key. Write the choice as a `Ruling:` and pin it with `a_sidecar_with_a_render_template_key_<parses|refuses>`.
- [ ] **Step 2: RED.** Bump the derived schema test to expect version 4 and no `render_template` column; add the step-1 test. Red.
- [ ] **Step 3: Implement** the deletions and the schema bump (a derived index of version 3 is rebuilt; `derived/schema.rs` states how, follow it). Edit the 8 sidecars and the docs.
- [ ] **Step 4: Verify.** `cargo test --lib -- derived augmentation context find prompts`, doc_tool_refs, clippy both feature sets, `fmt-mine --check`. Mutation: restore the column; the schema test goes red. Commit.

### Task 4: integrate

- [ ] Whole-branch Opus review (`references/final-review.md`), one fix wave, one scoped re-review; triage every deferred minor; collect every `Ruling:` line.
- [ ] Rebase onto `experiments`, `git cherry -v`, full gate once on the rebased tip, re-read the tip. Merge `--ff-only` only on the operator's word. Update the STATE note in `artifact-identity-state` (E7e-4 done; E7e-5 next: old arms, `Read::OldCatalog`, `Subject::OldCatalog`, `shadow_main_pairs`, typed refusals, and the old-resolver arm if Task 1 left it) and write the E7e-5 plan.

## Non-goals

- `params` removal from `AugmentationRow`, the old-catalog DDL and `cutover` readers (E8).
- Deleting the old arms and their ~640 tests (E7e-5).
- `audit_doc_refs` and the `doctor fix=` modes: they read the `artifact` table, have no derived equivalent for hex id to path, and belong to E8.
- The `status` reindex-progress old read: it drops with the old `reindex.rs` (E7e-5).
- The serial member-index reopening in `context` (a bug entry, filed separately).
