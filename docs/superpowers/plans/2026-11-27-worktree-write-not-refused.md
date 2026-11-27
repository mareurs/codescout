# A write is not refused because a worktree exists: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** an unpinned write lands in the active project instead of being refused when linked worktrees exist.

**Architecture:** delete the worktree write guard and its call sites; keep `wrote_to`, the `workspace=` pin and `activate`; delete the `@ack_*` route for the guard; keep the classifier arm for history.

**Tech Stack:** Rust (codescout), cargo tests via `scripts/with-slot.sh cargo test --lib -- <names>`.

**Spec:** `docs/superpowers/specs/2026-11-27-worktree-write-not-refused-design.md`

## Global Constraints

- Agent-facing text states the current situation only (no "was removed").
- Keep `normalize_err_family` arm `worktree_activate_required` and its test rows.
- Keep the write-outside-root gate and `annotate_write_root` unchanged.
- Run targeted tests per task; the gate once at integration.

## Review Focus

- A pinned write behaves exactly as before (`workspace=` still decides root, lock and config).
- An unpinned write in a repo with linked worktrees now succeeds and its answer still carries `wrote_to`.
- A write to a path outside every known project still reaches the normal authorization (ack for out-of-scope), not a refusal from this guard.
- No dead code is left: `is_project_chosen_this_session` and `activate_main_repo_call` are removed only if nothing else uses them (grep).

### Task 1: Remove the guard from the write path

**Files:**
- Modify: `src/tools/core/guards.rs`, `src/tools/create_file.rs`, `src/tools/edit_file/mod.rs`, `src/tools/symbol/edit_code.rs`, `src/tools/markdown/edit_markdown.rs`, `src/tools/approve_write.rs`, `src/librarian/adapter.rs`, `src/cli/call.rs`, `src/peer/server.rs`, `src/tools/core/types.rs` (doc comment only), `src/tools/core/tests.rs`, `tests/cli_call.rs`, `src/tools/core/mod.rs` (re-export)
- Test: `src/tools/core/tests.rs`

**Interfaces:**
- Produces: no `guard_worktree_write*` symbol remains. Write tools call no worktree guard.

- [ ] **Step 1: Write the failing test** `an_unpinned_write_is_not_refused_when_a_linked_worktree_exists` in `src/tools/core/tests.rs`, built from the existing guard tests (lines near `guard_worktree_write_allows_when_only_probe_pool_slots_exist`): a repo with one real linked worktree, session default project, `create_file` without `workspace=`; assert the file is written and the answer carries `wrote_to`.
- [ ] **Step 2: Run it and confirm it fails** with the refusal text `git worktrees detected`.
- [ ] **Step 3: Remove** `guard_worktree_write`, `guard_worktree_write_for_target`, `target_outside_known_projects`, `WorktreeWriteTarget` and each call site; flip or delete the existing guard tests (a test that asserted a refusal now asserts success; a test of the probe-pool quiet is deleted with the guard).
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib -- an_unpinned_write_is_not_refused tools::core::tests` and the `cli_call` integration test that named the guard. Expected: PASS.
- [ ] **Step 5: Commit** by pathspec.

### Task 2: Remove the handle route

**Files:**
- Modify: `src/server.rs` (the `worktree_activate_required` mint at the end of `dispatch_tool_call`), `src/tools/output_buffer.rs` only if the mint was its sole caller of a helper
- Delete: `src/server/worktree_ack_tests.rs` and its `mod` line
- Test: `src/server/read_only_ack_tests.rs` (the read-only handle stays)

**Interfaces:**
- Consumes: Task 1 (no worktree refusal exists to mint from).

- [ ] **Step 1: Delete** the mint branch and the test file; confirm with `grep -rn worktree_ack src` that nothing refers to it.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- ack_tests exit_rows_tests` Expected: PASS.
- [ ] **Step 3: Commit** by pathspec.

### Task 3: Docs, probe note, dead-code sweep

**Files:**
- Modify: `docs/manual/src/` pages that name the worktree write refusal (grep), `src/prompts/guides/*workspace-state*` if it prescribes the refusal path, `docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py` docstring (the `worktree` gate is history on binaries with this commit), `docs/PROBES.md` row if it lists the gate as live.

- [ ] **Step 1: Grep** `has not been called|worktree_activate_required|Write blocked: git worktrees` in `docs`, `src/prompts`, `.codescout/system-prompt.md`; rewrite each live statement to the current situation (an unpinned write lands in the active project; pin or activate to write elsewhere).
- [ ] **Step 2: Remove** `is_project_chosen_this_session` and `activate_main_repo_call` only if `grep` shows no other user; otherwise leave.
- [ ] **Step 3: Run** `cargo test --lib prompts` for the prompt-surface tests and `python3 -m pytest tests/test_probe_ack_gates.py -q`. Expected: PASS.
- [ ] **Step 4: Commit** by pathspec.
