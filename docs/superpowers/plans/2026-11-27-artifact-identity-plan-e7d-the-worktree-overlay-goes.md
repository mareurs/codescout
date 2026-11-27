# Artifact identity Plan E7d: the worktree overlay goes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A linked worktree is a checkout whose writes are file writes that git merges. The overlay that forked rows into shadows, registered worktrees and folded them back is removed: the action `merge_worktree`, the fix `reseat_worktree`, the fork, the registration writes and their doctor checks.

**Architecture:** One layer per task, so every commit builds and passes. Task 1 stops the writers from forking and registering. Task 2 removes the doctor checks and the fix. Task 3 removes the action and the code nothing calls. Task 4 fixes the text. Task 5 integrates. The read side of the overlay (old-catalog reads that hide shadowed main rows) stays: E7e flips reads.

**Tech Stack:** Rust (`src/librarian/tools/`, `src/librarian/catalog/`), `cargo test --lib`, `scripts/with-slot.sh`, `./scripts/gate.sh --check`.

**Spec:** `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md`: § *Worktrees and machines* (lines 273-285: the overlay is removed: shadow rows, fork and merge events, `merge_worktree`, `reseat_worktree`, `worktree_registration` and the related `doctor` checks) and § *Removed* (lines 336-341).

## Status (2026-11-27)

Written with the operator, who approved the scope ("e ok, go"). Not started. Follows E7c-2, on `experiments` at `cfbc119d3`. Built by subagents in the worktree `.worktrees/e7b2-params-refusal-20261125` (branch `feat/e7b2-params-refusal-20261125`): fast-forward it to `experiments` first (`git merge --ff-only experiments` in the worktree). Next plans: E7e (reads), E8 (migration, catalog deletion).

## Global Constraints

- No backward compatibility (D11). A refusal replaces a fall back to an old arm.
- A refusal is a `LibrarianRecoverableError`, returned before any write. No refusal names an absolute path. Refusal text, one line, three parts: what, why, where instead. A negative result names the scope it examined ([adr](../../boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md)).
- Stays, and is not touched except where a task says so: `ensure_old_row` (the only creator of the rows that typed writes hang `events`, `artifact_link`, `entry_cite` and `augmentation` on, until E8), `refresh_old_row_if_present`, `row_upkeep.rs`; the read side of the overlay (`shadow_main_pairs`, `shadowed_main_ids`, `overlay_exclusions`, `is_under_any`, `exclude_worktrees` in `scope.rs`, the worktree map of `doc_ref.rs`, `excluding_shadowed_twins` and the `overlay` flag of `find.rs`; E7e); the old-catalog schema, its audit triggers and shard, and the `worktree_fork`/`worktree_merge` event kinds in its CHECK (E8); `derived/worktree.rs` and the `worktree_layer` table (a different mechanism: the working tree's uncommitted files over HEAD); `cli/derive_shadow.rs`; `scan_unregistered_worktree_dirs` and the `unregistered_worktree_dir` check (they read git's registrations); `worktree_twin_id` and `main_path_for` (the frontmatter id check uses them; E8).
- No new tool, parameter, environment variable or guide. One model, one method. Removing the action `merge_worktree` and the fix `reseat_worktree` touches the four prompt surfaces: run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib prompts`, and bump `ONBOARDING_VERSION` only if `builders.rs` or the onboarding slice changes.
- Agent-facing text is English and states the current situation only: no "was removed", "formerly", "no longer", "still".
- A test never stays on `DerivedSource::Absent`. Its fixture is `testfixture::derived_ctx`.
- Read `docs/conventions/testing-discipline.md` before any test that pins a known defect. A reproduction is never `#[ignore]`.
- Never write the machine-wide catalog from a test or a script. Open it only with `?mode=ro`.
- Tests: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <filter>`. `cargo clippy --all-targets -- -D warnings` before each commit: its dead-code warnings are the list of what to delete. Code that production no longer calls but a kept test needs becomes `#[cfg(test)]`; code nothing calls is deleted. Run clippy with `--no-default-features` once per task too.
- Commit by pathspec; stage by name; read `git diff --cached --name-only --no-renames` first; never `--no-verify`, never `git add -f`; never stage `Cargo.lock`. Trailer: `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Nothing is pushed without the operator's word.
- Every codescout call of an implementer passes `workspace="<abs path of its worktree>"`.

## Measured inputs (2026-11-27, `22c5aef8e`, by `grep`, `wc -l` and reading; re-measure before you start)

- `tools/worktree.rs`: 709 lines (250 non-test). `resolve_write_target` (93-169) has one non-test caller, `old_row.rs:263`. `ensure_registration` (53-64) has two, `old_row.rs:288` and `create.rs:580` (inside `finalize_in_tx`).
- `tools/merge_worktree.rs`: 1940 lines (826 non-test, 24 tests), reached only from `librarian.rs:163`. `RowMade::Forked` is read only by tests in `old_row.rs` and `merge_worktree.rs`.
- `catalog/worktree.rs`: 182 lines. Non-test callers: writes `upsert_active` (`worktree.rs:57`), `set_status` (`merge_worktree.rs:91,153`); reads `get` (`merge_worktree.rs:56`), `covering_conn` (`doctor.rs:2095,2147,2397,2427,3957`), `active_roots` (`find.rs:951`, `worktree.rs:213`).
- `doctor.rs`: `reseat_worktree` 2746-2860 (dispatch 2450, enum text 2679), `merge_worktree_remedy` 2053, registered-root skips 2095 and 2147 (`prune_missing`, `rehome`) and 2397, 2427, check `ActiveWorktreeRegistrationRootMissing` (scan 3698-3760), check `WorktreeScopedRow` (scan 3918-3988). `src/cli/doctor.rs:38,52` and `librarian.rs:110` name `reseat_worktree`; `adapter.rs:3583` asserts the fix text names it.
- `catalog/graft.rs` (1506 lines): after the overlay goes its only non-test callers are gone (`graft_rows` at `doctor.rs:2807` and `merge_worktree.rs:767`). The test helper `pre_fix_move` (`read_door_tests.rs:2464`, 9 uses) calls `graft_rows`.
- Machine catalog (`?mode=ro`, 2026-11-27): 56 active registrations (17 worktree roots exist), 59 `worktree_of` links, 163 fork and merge events. The cutover counts rows under `.worktrees/` as out of scope (`cutover/old_rows.rs:227`) and drops the two event kinds (`cutover/plan.rs:1251`).
- Text naming the overlay: `src/prompts/guides/librarian.md:163-281` (two `serves: librarian.merge_worktree` markers, 240 and 265), the census row `src/prompts/shape_census.txt:63` (raw data, stays), `README.md:116`, `scripts/probe_guide_section_use.py:437`, manual pages `worktree-overlay.md`, `catalog-gc.md`, `entry-citations.md`, `artifact-cutover.md`, `worktree-delta-search.md`, `experimental/index.md`, `SUMMARY.md`; memories `worktree-merge-catalog-reconciliation.md` (+ anchors), `catalog-sql-hazards.md` (+ anchors), `albert-feedback-state.md`, `architecture.md`, `artifact-identity-state.md`.

## Rulings

- **R1 (operator, 2026-11-27).** `merge_worktree` is removed now, not kept until E8. A call with `action="merge_worktree"` gets the refusal every unknown action gets; `fix="reseat_worktree"` gets the unknown-fix refusal. Cost if wrong: unmerged catalog-only state (events, links, augmentation) of a live worktree is not folded. The cutover treats those rows as out of scope, and the files carry the real state.
- **R2 (operator, 2026-11-27).** Scope: the writes and checks of the overlay go; `ensure_old_row`, the read side, the schema and `worktree_layer` stay (Global Constraints).
- **R3 (controller's call).** `ensure_old_row` loses its fork case and its registration call. A session in a linked worktree whose file has no row gets a plain row at the worktree path (today's third case): no shadow, no `worktree_of` link, no fork event, no registration. `RowMade::Forked` is deleted. Row ids are hashes of the absolute path, so the row cannot collide with the main checkout's. Cost if wrong: rows made in a worktree are separate artifacts that nothing folds; git carries the files, and main's rows refresh on main's next write or reindex.
- **R4 (controller's call).** `doctor` loses `fix=reseat_worktree`, the check `worktree_scoped_row`, the check `active_worktree_registration_root_missing`, `merge_worktree_remedy` and the registered-root skips of `prune_missing` and `rehome`. With the skips gone, a dead registered root is pruned like any dead root (dry run first, `confirm=true` to write). Cost if wrong: `prune_missing confirm=true` on one of the 39 dead roots drops shadow rows that held unmerged catalog-only state.
- **R5 (controller's call).** The registration table stays in the schema and its read helper `active_roots` stays (the read side needs it); its write helpers go. Existing rows are not migrated or deleted. Cost if wrong: stale `active` registrations of dead roots keep feeding the read-side exclusions until E8.
- **R6 (controller's call).** `catalog/graft.rs` becomes `#[cfg(test)]` (one line in `catalog/mod.rs`): `pre_fix_move` and the module's own tests keep working, and the release binary drops a mover nothing calls. E8 deletes it with `pre_fix_move`. Cost if wrong: about 1500 test-only lines stay until E8.
- **R7 (controller's call).** The kept read-side tests that seeded shadows through `resolve_write_target` (`find.rs` 2589-2854, `get.rs` 2613-2635, `refresh.rs:597`, `read_door_tests.rs` 2122, 2980, 3062) seed them through one new helper `test_support::seed_shadow(cat, ctx, main_id) -> String` in `tools/worktree.rs`, which inserts the shadow row, the `worktree_of` link and the registration directly. Cost if wrong: the helper is a second copy of the fork's row shape; E7e deletes it with the read side.
- **R8 (controller's call).** The runbook memory `worktree-merge-catalog-reconciliation.md` and its anchors file, the manual page `worktree-overlay.md` and the guide section "Worktree overlay" are deleted; other texts state that git merges a worktree's files. Cost if wrong: an operator with leftover shadow rows has no written procedure; `doctor` still lists their rows.

## Review Focus

1. A write in a linked worktree (`create`, `augment`, `link`, `event_create`, `append_entry`): the row is plain at the worktree path, no `worktree_registration`, `worktree_of` or fork event row appears, and main's row is unchanged (Task 1).
2. `librarian(action="merge_worktree")` and `doctor(fix="reseat_worktree")`: a refusal that lists the real actions or fixes, and nothing changes (Task 2, Task 3).
3. A catalog that already holds shadow rows and registrations: `find`, `get` (its `overlay_hint`) and `shadow_main_pairs` answer as before (Task 3).
4. `prune_missing` on a root that has a registration: a dry run lists it, `confirm` omitted writes nothing (Task 2).
5. The lean build (`--no-default-features`) compiles: nothing `#[cfg(test)]` is used by production (Task 3).

## Task 1: Writers stop forking and registering

**Files:** modify `tools/old_row.rs` (`ensure_old_row`, `RowMade`, its tests at 808 and 892), `tools/create.rs:580`, `tools/worktree.rs` (`test_support`). Test: `tools/old_row.rs` tests.

**Interfaces:** Produces `RowMade { Found, Inserted(ArtifactRow) }`; `ensure_old_row` signature unchanged. Consumes nothing.

- [ ] **Step 1: Write the failing tests** in `old_row.rs` tests, on a linked-worktree context whose main checkout has a row for the same `rel_path`: `a_worktree_session_gets_a_plain_row_at_its_own_path` (assert `made` is `Inserted`, `id == artifact_id_from_abs(worktree_file)`, the main row is byte-identical) and `a_worktree_write_leaves_no_overlay_rows` (assert zero rows in `worktree_registration`, zero `worktree_of` links, zero `worktree_fork` events). Rewrite the two tests that expect `RowMade::Forked` (808, 892) to expect `Inserted`. Run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib old_row`: the two new tests FAIL.
- [ ] **Step 2: Implement.** Delete case 2 of `ensure_old_row` and the `ensure_registration` calls at `old_row.rs:288` and `create.rs:580`; delete `RowMade::Forked` and fix the doc comment of `ensure_old_row` to describe two cases. In `create.rs` check what the `finalize_in_tx` tests at 993-1064 count (`worktree_registration`) and change them to expect zero.
- [ ] **Step 3: Run** `cargo test --lib old_row create augment link_derived event_create_derived append_entry_derived`: PASS. `cargo clippy --all-targets -- -D warnings` clean.
- [ ] **Step 4: Commit** by pathspec.

## Task 2: Doctor loses the overlay checks and the fix

**Files:** modify `tools/doctor.rs`, `tools/doctor/scope.rs:67`, `tools/doctor/derived_tests.rs` (lists at 125, 169, 859, 879, 1017-1018, 1281), `tools/librarian.rs:110`, `src/cli/doctor.rs:38,52`, `adapter.rs:3583`.

**Interfaces:** Produces the fix enum `prune_missing | rehome | repair_frontmatter_id | mint_slugs | export_augmentations`; the check set without the two overlay checks.

- [ ] **Step 1: Write the failing tests** in `doctor.rs` tests: `a_registered_dead_root_is_listed_by_prune_missing_without_confirm` (seed a registration with `reg::upsert_active` under `#[cfg(test)]`; dry run lists the root; zero rows change), `reseat_worktree_is_an_unknown_fix` (the refusal text lists the five real fixes), and `doctor_reports_no_overlay_check` (the report's check names contain neither `worktree_scoped_row` nor `active_worktree_registration_root_missing`; it still contains `unregistered_worktree_dir`). FAIL first.
- [ ] **Step 2: Measure** whether `prune_missing confirm=true` deletes the registration row of the root it prunes; record the answer in the task report and, if it does not, make no change (R5).
- [ ] **Step 3: Implement.** Delete `reseat_worktree`, the `Check` variants `WorktreeScopedRow` and `ActiveWorktreeRegistrationRootMissing` with their scans, `merge_worktree_remedy`, and the `covering_conn` skips at 2095, 2147, 2397, 2427; keep `main_path_for` and `worktree_twin_id`. Update the fix enums and help texts. Delete the tests that pin the removed items (about 35 overlay-named tests; each deleted test is listed in the report with the behaviour it pinned).
- [ ] **Step 4: Run** `cargo test --lib doctor adapter librarian`: PASS; clippy clean.
- [ ] **Step 5: Commit** by pathspec.

## Task 3: The action and the code nothing calls

**Files:** delete `tools/merge_worktree.rs`; modify `tools/librarian.rs` (dispatch 163, schema 46/60/111-115, test list 415), `tools/mod.rs:1044`, `adapter.rs` (512-531, 1408, 1531, 1554-1616), `tools/worktree.rs`, `catalog/worktree.rs`, `catalog/mod.rs`, and the tests named in R7.

**Interfaces:** Produces `test_support::seed_shadow(cat: &Catalog, ctx: &ToolContext, main_id: &str) -> String` (`#[cfg(test)]`).

- [ ] **Step 1: Write the failing test** in `librarian.rs` tests: `merge_worktree_is_an_unknown_action` (the refusal names `merge_worktree` and lists the real actions). FAIL first.
- [ ] **Step 2: Implement.** Remove the module, the dispatch arm, the schema entries (`merge_worktree` in the action enum, `dry_run`, `abandon`, the `root` text), the adapter rows. In `worktree.rs` delete `resolve_write_target`, `ensure_registration`, `shadow_coordinates`, `read_branch`, `FORK_EVENT_KIND`, `LINEAGE_REL` and `is_main_checkout_artifact` unless clippy shows the read side uses them; keep the read-side functions. In `catalog/worktree.rs` delete `set_status`; delete `get`, `covering` and `covering_conn` too unless a kept test calls them (`old_row.rs:856` and `worktree.rs:361` are tests that Tasks 1 and 3 rewrite or delete); make `upsert_active` `#[cfg(test)]`; keep `active_roots`. Put `pub mod graft` behind `#[cfg(test)]` (R6). Write `seed_shadow` and move the seven R7 callers to it; delete the fork tests of `worktree.rs` and `shadow_main_pairs_follows_a_main_twin_re_keyed_by_a_move`.
- [ ] **Step 3: Run** `cargo test --lib librarian find get refresh read_door worktree catalog`: PASS. `cargo clippy --all-targets -- -D warnings` and with `--no-default-features`: clean.
- [ ] **Step 4: Commit** by pathspec.

## Task 4: Text

**Files:** the list under "Text naming the overlay" in Measured inputs.

- [ ] **Step 1: Write the failing pin.** Extend the guide-text test of `src/prompts` (the one that pins `no_guide_describes_a_move_as_minting_or_grafting_an_id` in `src/prompts/mod.rs`) with `no_guide_names_the_removed_overlay_verbs`: no guide or `call_help` text contains `merge_worktree` or `reseat_worktree`. `shape_census.txt` is raw usage data (`src/prompts/mod.rs:3007`) and is not scanned. FAIL first.
- [ ] **Step 2: Implement.** Delete the guide section "Worktree overlay". The census row `librarian.merge_worktree 4` stays (raw data); the gate `every_observed_shape_of_a_declaring_topic_has_a_section` (`server.rs`, around line 7955) then judges that shape against the guide and finds no section, so add a `SECTION_WAIVERS` entry for it in `src/prompts` that says the action is not callable, and run that gate. Delete the memory `worktree-merge-catalog-reconciliation.md` and its anchors, the manual page `worktree-overlay.md` and its `SUMMARY.md` row; rewrite the other mentions to state that git merges a worktree's files and that `doctor` lists the old rows of a dead root. Fix the stale comments `old_row.rs`, `artifact.rs:141,753`, `util.rs:490,729,808`, `schema.sql`, `augmentation.rs`. Run `scripts/probe_guide_section_use.py`'s test and `cargo test --lib prompts`.
- [ ] **Step 3: Commit** by pathspec (docs and memories in their own commit).

## Task 5: Integrate

- [ ] Merge `experiments` into the branch; run `./scripts/gate.sh --check` once, in the background; whole-branch Opus review; one fix wave; then wait for the operator's word and follow `docs/RELEASE.md` § *Integrating a Branch into a Moving `experiments`*. Update the STATE paragraph of `.codescout/memories/artifact-identity-state.md`, file the carried items (E7e: the read side and `seed_shadow`; E8: `graft.rs`, `pre_fix_move`, the registration table, the audit shard) and delete this plan's SDD workspace.
