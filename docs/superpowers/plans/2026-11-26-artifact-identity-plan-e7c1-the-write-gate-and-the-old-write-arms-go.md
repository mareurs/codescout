# Artifact identity Plan E7c-1: the write gate and the old write arms go Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every `doc` write takes the derived arm only. The opt-in gate `derived_writes_open`, the rollback switch `CODESCOUT_DERIVED_WRITES=0`, `WriteResolution::OldArm` and the old arm of `update`, `delete`, `augment`, `append_entry`, `event_create`, `link`, `create` and `write_anchors` are removed, with the tests that pin them.

**Architecture:** The gate stops choosing an arm and starts refusing: a write in a checkout without the committed opt-in line is refused with the line to commit (R1). Tasks 1 to 6 flip one writer each while the gate still exists, so every commit builds and passes; Task 7 deletes what nothing calls any more. Built by subagents in the worktree `.worktrees/e7b2-params-refusal-20261125` (branch `feat/e7b2-params-refusal-20261125`, fast-forwarded to `experiments` first). Old-row upkeep inside the derived arms, the worktree overlay and the four row-based verbs (`move`, `rekey_prefix`, `gather`, `graft`) stay: E7d and E7c-2 own them.

**Tech Stack:** Rust (`src/librarian/tools/`, `src/cli/boxes/`, `src/tools/memory/`, `src/util/librarian_guard.rs`).

**Spec:** D11 of `docs/research/2026-11-22-artifact-identity-e6-e8-remeasure.md` and the ADR [[2026-11-24-the-artifact-identity-series-ends-on-the-derived-index-alone]]; `docs/superpowers/specs/2026-11-25-typed-state-file-homes-design.md` (its non-goal "removing the old arms, the gate or the old row writes" is this plan); the E6 plan `docs/superpowers/plans/2026-11-23-artifact-identity-plan-e6-derived-writes.md` (R1, R25, R26). The scout that cut this plan: [[2026-11-26-e7c-the-series-cut-and-the-code-disagree-on-four-seams-box]].

## Status (2026-11-26)

Written with the operator. Not started. Next plan: E7c-2 (`move`, `rekey_prefix`, `gather`, `graft` as file operations), written after this one lands.

## Global Constraints

- No backward compatibility (D11). A refusal replaces a fall back to an old arm.
- A refusal is a `LibrarianRecoverableError`, returned before any write: no file byte, no catalog row, no event, edge or observation row changes. No refusal names an absolute path. Refusal text, one line, three parts: what, why, where instead. The words are the builder's; the three parts are not.
- Stays, and is not touched except where a task says so: `derived_checkout`, `derived_checkout_for_result`, `derived_checkout_for_semantic`, `opted_in`, `IGNORE_LINE` and `DerivedSource` (reads; E7e); the old-row upkeep that the derived arms run (`old_row.rs`, `row_upkeep.rs`, `refresh_old_row_if_present` and `ensure_old_row`; E7d); the overlay (`worktree.rs`, `merge_worktree.rs`, shadow rows; E7d); the bodies of `mv.rs`, `rekey_prefix.rs`, `refresh.rs` (`gather`) and `graft.rs` (E7c-2).
- No new tool, parameter, environment variable or guide. One model, one method.
- Agent-facing text is English and states the current situation only. `get_guide` guides stay repo-neutral. A guide or prompt change runs `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib prompts`.
- A test never stays on `DerivedSource::Absent` to reach a writer. Its fixture is `testfixture::derived_ctx` (a git checkout with the committed opt-in line).
- Never write the machine-wide catalog from a test or a script.
- Tests: `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib <filter>`. `cargo clippy --all-targets -- -D warnings` before each commit: its dead-code warnings are the list of what to delete. The full `./scripts/gate.sh --check` runs once at integration, in the background.
- Commit by pathspec; stage by name; read `git diff --cached --name-only --no-renames` first; never `--no-verify`, never `git add -f`. Trailer: `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Nothing is pushed without the operator's word.
- Every codescout call of an implementer passes `workspace="<abs path of its worktree>"`. A call without it writes into the main checkout.

## Measured inputs (2026-11-26, `d32df15c4`, by `wc -l`, `grep -c` and reading)

| Writer | File lines | Inline tests | Sibling test files (tests) | Gate call | Derived arm |
|---|---|---|---|---|---|
| `doc(update)` | `update.rs` 5133 | 96 | `update_derived_tests.rs` 16, `update_worktree_target_tests.rs` 2 | `:591` | `call_derived` `:833` |
| `doc(delete)` | `delete.rs` 1712 | 25 | `delete_derived_tests.rs` 19 | `:66` | `call_derived` `:307`, `call_gone` `:418` |
| `doc(augment)` | `augment.rs` 1074 | 16 | none | `:247` | `call_derived` `:277` |
| `write_anchors` | `lifecycle_anchors.rs` 949 | 15 | none | `:99` | `write_derived`; old arm `write_old` |
| `append_entry` | `append_entry.rs` 5307 | 119 | `append_entry_derived_tests.rs` 26 | `:255` | in `call` |
| `event_create` | `event_create.rs` 2396 | 35 | `event_create_derived_tests.rs` 23 | `:739` | `event_create_derived::call` returns `Option` |
| `doc(link)` | `link.rs` 1903 | 40 | `link_derived_tests.rs` 22, `link_write_tests.rs` 9, `link_dir_tests.rs` 73 | `:247` | `link_derived::call` returns `Option` |
| `doc(create)` | `create.rs` 3424 | 66 | `create_derived_tests.rs` 24, `create_lifecycle_tests.rs` 52 | `:612` | `write_new_derived` `:866` |

`update_entry.rs` has no arm of its own (`call` at `:25` refuses). The writers that skip key resolution at the door are `DERIVED_WRITE_ACTIONS` in `doc_ref.rs:55`: `update`, `delete`, `append_entry`, `event_create`, `link`, `augment`, `update_entry`.

Other callers of the gate, outside the writers: `doc_ref.rs:136,144` (door resolves keys itself when the gate is closed), `artifact.rs:221` (the overlay namer), `row_upkeep.rs:31` (`old_rows_maintained` reads `ctx.derived_writes_off`), `graft.rs:206` (`rowless_destination`), `adapter.rs:519,529,747` (`Tool::derived_writes_open`, the boot context's switch), `cli/boxes/door.rs:99` (`addresses_by_key`), `cli/boxes/write.rs:673,692` (the box worktree refusal), `tools/memory/intent.rs:333,532` (`AdapterDoor::gate_open`, `refuse_box_write_in_a_worktree`), `tools/core/types.rs:1599` (the `Tool` trait default). The switch: `LibrarianEnv::derived_writes_off`, `DERIVED_WRITES_ENV`, `derived_writes_off_from`, `derived_writes_off_in_env` (`librarian/mod.rs`), `ToolContext::derived_writes_off`, `with_derived_writes_off` (`tools/mod.rs:375`). The old-arm parity harness: `OldArmLeg`, `old_arm_legs`, `old_arm_leg` (`testfixture.rs:177-265`).

Found after the scout entry: `create::write_new` (`create.rs:611`) sends a call that passes `repo` to the old arm whatever the gate says (`Some(_) => None`, E6a-R2). `repo` is a legacy name of a workspace root (`resolve_base_dir`, `create.rs:463-502`) and can name another repository; `create_lifecycle.rs` passes it too (`:309`, `:638`, `:708`). The derived arm has no project for such a root. `tests/cli_doc.rs:1683` and `tests/cli_box.rs:9273,9478` set `CODESCOUT_DERIVED_WRITES=0` to make old-catalog rows for the row-based verbs; with the old arm gone, those tests cannot make a row that way.

## Rulings

- **R1 (operator, 2026-11-26).** A write in a checkout that has not opted in is refused, not routed to an old arm. The condition is the predicate reads still use (`derived_checkout`: the committed `.gitignore` line `/.codescout/derived.db*`), kept as a guard until E7e, so reads and writes never disagree about the checkout. Refusal, three parts: this checkout has not opted in to the derived index (what); `doc` writes go to its files and its derived index (why); commit the line `/.codescout/derived.db*` in `.gitignore`, then repeat the call (where instead). A call with no project, and an opt-in that git cannot read, are refused too: the second keeps the recoverable refusal `opted_in` already builds. Cost if wrong: a repository that never committed the line cannot write through `doc` until it does.
- **R2.** A 16-hex id that only the old catalog holds is refused like a key the index does not hold; there is no fall back (E6 R26 is reversed). The refusal names the field and says to name the document by its key. Cost if wrong: an agent that only has the hex id of a row outside the checkout gets a refusal and finds the key with `doc(find)`.
- **R3.** Every inline test of a writer gets one disposition, written in the task's report file by name: **deleted** (it pins the old arm, or a behaviour of the old arm that the derived arm does not have), **converted** (it pins a behaviour both arms share, so only its fixture changes to `derived_ctx`), or **covered by** an existing test of the sibling derived file, named. A test is never kept on `DerivedSource::Absent`. Cost if wrong: coverage of a shared behaviour is lost; the final review samples the deleted list.
- **R4.** The four row-based verbs refuse a document with no old-catalog row on a checkout that keeps no rows (`rowless_refusal`, `refuse_rowless_if_stopped`). Today their remedy is the switch, which goes. The remedy becomes a step that works today: for `move`, `git mv` then `codescout box repoint`; for the others, edit the files directly. The text names no environment variable. E7c-2 removes the refusal with the row dependence.
- **R5 (moved from E7d).** The box worktree refusals (`refuse_box_write_in_a_worktree`, `worktree_write_refusal`, `write_gate_is_open`) test only the gate, so they have no condition once it goes and are deleted here. A box write in a linked worktree of an opted-in checkout then writes the worktree's own file; a non-opted-in checkout gets the R1 refusal from the nested `doc` call. Cost if wrong: none beyond R1.
- **R6.** Task order keeps every commit green. A writer flips to the guard behind the existing gate; the door and the key resolver keep their gate-dependent behaviour until Task 7. A writer called with a closed gate refuses (R1) even while the door still resolves keys the old way, which is harmless.
- **R7.** A release that carries this plan before E7c-2 is the operator's call: the four row-based verbs then refuse a rowless document with the R4 remedy.
- **R8 (controller's call, for the operator's review).** `doc(create)` and the lifecycle creates take `repo` only as the name of the session's own root. A `repo` that names any other root is refused: this call writes into the session's checkout (what); the derived index is per checkout (why); repeat the call with `workspace=<that repository>` (where instead). Removing the `repo` parameter from the schema is a separate change that this plan does not make. Cost if wrong: an agent that wrote into a second repository with `repo=` repeats the call with `workspace=`.

## Review Focus

1. A write in a checkout without the opt-in line refuses before any change, for every writer: file bytes and `catalog_snapshot` equal before and after. Pinned in Tasks 1 to 6, one test per writer.
2. A hex id only the old catalog holds is refused and no old row, event or fork appears. Pinned in Tasks 1 and 5 (`write_target`, `link`, `event_create`).
3. A derived index that cannot be read still refuses and never falls back (`a_broken_index_refuses_and_never_falls_back`). Kept in Task 1, re-checked in Task 7.
4. A box write in a linked worktree of an opted-in checkout writes the worktree's file and refuses nothing. Pinned in Task 7 (`tests/cli_box.rs`).
5. No refusal, hint or guide text names `CODESCOUT_DERIVED_WRITES` after Task 7. Pinned in Task 7 by a test over `rowless_refusal` and by the grep in Task 8.
6. `create` with `repo` naming another root is refused with the `workspace=` remedy and writes nothing; with `repo` naming the session's own root it writes as without `repo`. Pinned in Task 6.

## Pattern for Tasks 1 to 6

Each writer task follows these steps; the task text gives only what differs.

- [ ] **Step A: list the inline tests.** Write every inline test of the writer into the report file by name, with its R3 disposition, before deleting any.
- [ ] **Step B: write the failing tests** in the writer's sibling derived test file (create `<writer>_derived_tests.rs` registered in `mod.rs` if none exists): `a_write_in_a_checkout_that_has_not_opted_in_is_refused_and_changes_nothing` (R1; compares file bytes and `catalog_snapshot`) and, where the writer takes a document id, `a_hex_id_only_the_old_catalog_holds_is_refused` (R2). Run them: FAIL, because the old arm answers.
- [ ] **Step C: implement.** `call` asks `derived_checkout_for_write(ctx)?` and runs the derived arm; the old arm and every helper that only it used are deleted until clippy reports no dead code in the files touched. The gate call in `call` is replaced, not wrapped.
- [ ] **Step D: apply R3** to the inline tests. Run the writer's filter and the sibling files: PASS.
- [ ] **Step E: commit** by pathspec: `refactor(<writer>): the old arm goes (E7c-1)`.

### Task 1: the write guard, the resolver, and `doc(update)`

**Files:** Modify `src/librarian/tools/mod.rs`, `write_target.rs`, `update.rs`, `update_derived_tests.rs`, `update_worktree_target_tests.rs`; the other writers' `match` on the resolver result (mechanical).

**Interfaces:**
- Produces `pub(crate) fn derived_checkout_for_write(ctx: &ToolContext) -> Result<&CurrentProject>` in `tools/mod.rs`, beside `derived_checkout_for_result`. `Ok(Some)` of `derived_checkout` is returned; `Ok(None)` is the R1 refusal (two texts: no project, or not opted in); `Err` passes through.
- Produces `write_target::resolve_for_write(ctx, project, field, text) -> Result<WriteTarget>`, `resolve_in(...) -> Result<WriteTarget>`, `resolve_many(...) -> Result<(Fresh, Vec<WriteTarget>)>`, `DeleteResolution::{Write(WriteTarget), Gone { rel_path, key }}`. `WriteResolution` is removed. The `ReadResolution::OldCatalog` arm of `resolve_in` is the R2 refusal.
- Consumes: `derived_checkout`, `testfixture::derived_ctx`.

- [ ] **Step 1: write the failing tests** in `tools/mod.rs` tests: `a_write_in_a_checkout_that_has_not_opted_in_is_refused_with_the_line_to_commit` (message holds `/.codescout/derived.db*` and `.gitignore`, no absolute path), `a_write_with_no_project_is_refused`, `an_opted_in_checkout_gives_its_project`, `an_opt_in_git_cannot_read_is_refused_with_the_opt_in_refusal`; and in `write_target.rs` tests: change `a_hex_id_only_the_old_catalog_holds_goes_to_the_old_arm` into `a_hex_id_only_the_old_catalog_holds_is_refused`. Run: FAIL.
- [ ] **Step 2: implement** the guard and the resolver change. The other writers keep their gate call; where they matched `WriteResolution::Derived(target)` they take the `WriteTarget` directly, and the `OldArm` arm is deleted.
- [ ] **Step 3: run the Pattern (A to E) for `doc(update)`.** `update.rs`'s old arm is the rest of `call` after the gate (`doc_ref::resolve_one`, `worktree::resolve_write_target`, `DocFacts::from_row`, `file_written_but_catalog_failed*` if nothing else calls them).

### Task 2: `doc(delete)`

**Files:** Modify `src/librarian/tools/delete.rs`, `delete_derived_tests.rs`.

**Interfaces:** Consumes `derived_checkout_for_write`, `resolve_for_delete`, `DeleteResolution`. `call_gone` stays (it is the derived arm for a document the working tree already removed).

- [ ] Run the Pattern. The delete cascade of the old arm (events, links, params, vectors by row id) goes with it; the derived arm's `old_row::row_id_at` cleanup stays (E7d).

### Task 3: `doc(augment)` and `write_anchors`

**Files:** Modify `src/librarian/tools/augment.rs`, `lifecycle_anchors.rs`, and the tests of both (`augment.rs` inline; `lifecycle_anchors.rs` inline; add `augment_derived_tests.rs`).

**Interfaces:** `write_anchors(ctx, doc, anchors) -> Result<Value>` keeps its signature (its callers: `cli/boxes/door.rs`, tests). It asks the guard, resolves, and calls `write_derived`; `write_old` is deleted.

- [ ] Run the Pattern. Prompt-only `augment` keeps working through `call_derived`; the params refusals of E7b-2 stay as they are.

### Task 4: `append_entry`

**Files:** Modify `src/librarian/tools/append_entry.rs`, `append_entry_derived_tests.rs`.

**Interfaces:** `update_entry` has no arm and is untouched.

- [ ] Run the Pattern. `append_entry.rs` holds 119 inline tests: most pin the entry grammar and the id allocator, which both arms share (convert them, do not delete them).

### Task 5: `event_create` and `doc(link)`

**Files:** Modify `src/librarian/tools/event_create.rs`, `event_create_derived.rs`, `link.rs`, `link_derived.rs`, their derived test files, `link_write_tests.rs`, `link_dir_tests.rs`.

**Interfaces:** `event_create_derived::call(ctx, project, &a) -> Result<Value>` and `link_derived::call(ctx, project, &a) -> Result<Value>` (they returned `Result<Option<Value>>`; `None` meant "take the old arm"). Each `None` return becomes a refusal: the document the index does not hold (R2), a source with no worktree copy, a destination with no `[[key]]` form where E7b-1 already refuses.

- [ ] Run the Pattern. The bug `2026-11-25-the-old-arm-of-event-create-forks-a-document-that-has-no` and the old-arm halves of `2026-11-25-e7b-1-minors-shared-reason-matching-by-string-two-doc` and `2026-11-25-e7a-minors-the-include-str-scanner-walks-the-disk-two-doc` vanish with the arm: record that in Task 8.

### Task 6: `doc(create)`

**Files:** Modify `src/librarian/tools/create.rs`, `create_derived_tests.rs`, `create_lifecycle_tests.rs`, `create_rel_path_tests.rs`.

**Interfaces:** `write_new` takes its `project` from `derived_checkout_for_write(ctx)?` for every call; `repo` is checked against `ctx.current_project` first (R8) and `resolve_base_dir` loses its `Some` branch for any other root. The temp-dir guard that ran on the old arm only (`create.rs:615-622`) goes if the derived arm's `ensure_old_row` already runs it (its comment says it does; verify). `write_new_derived`'s old-row helper stays as far as the derived arm calls it (E7d).

- [ ] Add to the Pattern's Step B: `a_repo_naming_another_root_is_refused_with_the_workspace_remedy` and `a_repo_naming_the_sessions_own_root_writes_as_without_repo`.

- [ ] Run the Pattern. `create_lifecycle_tests.rs` (52 tests) mostly pins lifecycle placement: convert, do not delete.

### Task 7: the gate and the switch go

**Files:** Modify `src/librarian/tools/mod.rs`, `write_target.rs`, `doc_ref.rs`, `artifact.rs`, `row_upkeep.rs`, `graft.rs`, `old_row.rs`, `testfixture.rs`; `src/librarian/adapter.rs`, `src/librarian/mod.rs`, `src/tools/core/types.rs`, `src/tools/memory/intent.rs`, `src/cli/boxes/door.rs`, `src/cli/boxes/write.rs`, `src/cli/mod.rs`; `tests/cli_box.rs`, `tests/cli_doc.rs`; `docs/manual/src/concepts/artifact-cutover.md`, `src/prompts/guides/librarian-runtime.md`.

**Interfaces:** Removes `derived_writes_open`, `ToolContext::derived_writes_off`, `TestToolContextBuilder::with_derived_writes_off`, `LibrarianEnv::derived_writes_off`, `DERIVED_WRITES_ENV`, `derived_writes_off_from`, `derived_writes_off_in_env`, `derived_writes_switch_is_off`, `Tool::derived_writes_open`, `OldArmLeg` and `old_arm_legs`. `door.rs` `addresses_by_key` is true for every key.

- [ ] **Step 1:** delete the items above; `doc_ref::resolve_fields` always skips key resolution for `DERIVED_WRITE_ACTIONS`, and `resolve_event_refs` with its `EventRefs` plumbing goes if nothing else calls it; `artifact.rs:221` names no overlay target for a derived write action. `row_upkeep::old_rows_maintained` loses the switch and nothing else. `graft::rowless_destination` takes `derived_checkout(ctx)?` where it took the gate.
- [ ] **Step 2: R4.** Reword `ROWS_STOPPED_REMEDY` and `rowless_refusal` per R4; add `the_rowless_refusal_names_no_environment_variable` (asserts the text holds neither `CODESCOUT_DERIVED_WRITES` nor `rollback`) and a test per verb that the refusal names a step.
- [ ] **Step 3: R5.** Delete the box worktree refusals; `AdapterDoor` loses `gate_open`; `box_root` takes the root of the call. Add `a_box_add_in_a_linked_worktree_of_an_opted_in_checkout_writes_the_worktrees_file` to `tests/cli_box.rs`; delete the tests of the refusal.
- [ ] **Step 4:** in `tests/cli_doc.rs` and `tests/cli_box.rs`, delete the cases that exist to pin the switch (the tests at `cli_box.rs:9258` and `:9478`). The case at `cli_doc.rs:1683` makes an old row with the old arm; it seeds the row through the test's own temp catalog (the catalog API, never the machine-wide one) or is deleted with the verb's row dependence in E7c-2, whichever keeps the verb's refusal covered. Record the choice in the report.
- [ ] **Step 5:** run `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib librarian`, `--lib prompts`, `--test cli_box`, `--test cli_doc`; clippy. Commit: `refactor(librarian): the write gate and the rollback switch go (E7c-1)`.

### Task 8: residual code, text and ledgers

**Files:** Modify `src/util/librarian_guard.rs`, `src/tools/edit_file/mod.rs`, `src/tools/markdown/edit_markdown.rs`, `src/librarian/tools/create.rs` (M-4); the docs the switch left; the bugs and residuals entries.

**Interfaces:** `Access` collapses to `Read` and `Write`; `guard_not_librarian_managed(path, text, abs_path, access)` drops the argument that no branch reads (E7b-2 residual `_abs_path`); every call site follows in this commit.

- [ ] **Step 1:** collapse `Access`; run `--lib librarian_guard`, `--lib edit_file`, `--lib markdown`.
- [ ] **Step 2:** `grep -rn "CODESCOUT_DERIVED_WRITES\|derived_writes_open\|derived_writes_off\|rollback switch" src docs/manual docs/conventions .codescout/memories` has no hit outside history (plans, research data, bugs, session logs). Fix the rest.
- [ ] **Step 3:** update the three bugs entries named in Task 5 and the residuals entry `e7b-2-deferred-minors-and-eight-live-ledgers-that-the-params`: close what the arm's removal fixed, say what is left.
- [ ] **Step 4: Commit.** `refactor(guard): Access is Read or Write (E7c-1)`; the text and ledger changes in their own commit(s).

### Task 9: integration

Controller, main checkout.

- [ ] **Step 1:** whole-branch review on Opus (reviewer loads `codescout-companion:reconnaissance` and `buddy:architecture-snow-lion`), one fix wave, one scoped re-review. Point the reviewer at the R3 lists of Tasks 1 to 6: sample the deleted tests.
- [ ] **Step 2:** `./scripts/gate.sh --check` in the background; expected green.
- [ ] **Step 3:** merge `experiments` into the branch, then fast-forward `experiments`; update the `STATE` line of `.codescout/memories/artifact-identity-state.md`; the worktree and branch stay for E7c-2; nothing is pushed.
