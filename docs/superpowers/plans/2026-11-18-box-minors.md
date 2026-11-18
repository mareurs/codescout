# Box command minors Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Close the small defects the review of plan "box residuals" left open in the commit step's messages and its shared-index sync.

**Architecture:** No redesign, one task, one file pair: `src/cli/boxes/commit.rs` (functions `commit_with`, `not_undone`, `finish_by_hand`, doc comments, tests) and `src/cli/boxes/run_verb.rs` (one doc comment). Reuse `held_in_head` and `quote_path`, which exist.

**Tech Stack:** Rust (`anyhow`, `tempfile`), the module `src/cli/boxes/`.

**Spec:** `docs/superpowers/specs/2026-11-17-box-pattern-design.md` (section 6).

## Global Constraints

- The commit protocol of `commit_with` does not change (pinned base, private index, nonce trailer, CAS undo, hooks run, never `--no-verify`, never push). Existing tests stay green; edit one only where a step names it.
- Exit codes do not change.
- Every `git` run goes through `Git::run` or `Git::succeeds`.
- Docs and comments state current behaviour only (no history words).
- Paths in a command printed for a person are single-quoted with `quote_path`.
- Targeted tests: `scripts/with-slot.sh cargo test -p codescout --lib boxes::`; also `--test cli_box`. The controller runs the gate.

## Review Focus

- A path with a space or quote in the `finish_by_hand` warning must still run when pasted into a shell.
- A peer that deletes our entry between our commit and the shared-index sync must not cause that entry to be staged.
- An empty peer commit on top of ours must not produce the "could not be listed" text.
- Each new test must be able to fail: prove it with a mutation you run.

### Task 1: Quote, filter, distinguish, document

**Files:**
- Modify: `src/cli/boxes/commit.rs`
- Modify: `src/cli/boxes/run_verb.rs` (doc comment of `run_and_commit` only)

**Interfaces:**
- Consumes: `held_in_head(git: &Git, paths: &[String]) -> Vec<String>`, `quote_path(p: &str) -> String`, `not_undone(git, base, parent, sha, undo_said) -> String`, `finish_by_hand(sha: &str, why: &str, paths: &[String]) -> String`, `sync_shared_index(git: &Git, paths: &[String], sha: Option<&str>) -> bool`.
- Produces: no signature changes.

- [ ] **Step 1: Failing tests first, run them red.**
  1. Edit the existing test `the_warning_names_the_command_that_finishes_the_job`: call `finish_by_hand` with a path `my dir/it's.md` besides `d/a.md`; assert the text contains `git update-index --add -- 'd/a.md' 'my dir/it'\''s.md'`.
  2. New test `the_success_path_does_not_stage_an_entry_a_peer_deleted_before_the_sync`: the clean-commit case plus an `inject` on `log` that lands a peer commit deleting the entry from the tip (`git rm -q --cached` then `git commit -q -m ...`; see the test `a_stand_whose_path_is_gone_from_head_lists_it_nowhere` for the pattern). Assert the outcome is `Committed` and `git ls-files -- <entry>` prints nothing.
  3. New test for the repair text when the peer's commits only delete paths: the output contains `git rm -q --ignore-unmatch -- ` and ends with `; then commit`, and does not contain `git restore`.
  4. New test for an empty peer commit on top of ours (`git commit --allow-empty`) in the NOT-undone case: the reason does not contain `could not be listed`, and contains `changed no path`.
  Items 1, 2 and 4 must fail before the code change; item 3 pins existing behaviour (prove it can fail by running a mutation, for example make the `git rm` step print `git restore`).

- [ ] **Step 2: Implement.**
  - `finish_by_hand`: quote every path with `quote_path`, joined by one space.
  - `commit_with` success path: `let held = held_in_head(git, &paths); sync_shared_index(git, &held, Some(&sha));` (the outcome still carries all `paths`).
  - `not_undone`: when the diff command ran and succeeded but listed no path, the text reads `NOT undone (<git's message>); commit <sha> sits on top of <peer commits>, which changed no path, so it reverts nothing; then commit is not needed` — use exactly the words `changed no path`. When the diff failed or could not start, keep today's `could not be listed` text.
  - In the restore step of the repair text add the words `(this replaces your working-tree copy of those paths with the peer's)` right after the quoted restore paths, before the `;`.
  - `run_and_commit` doc in `run_verb.rs`: say the return value is also 1 when the commit stands but a later step failed.

- [ ] **Step 3: Run the module tests, `--test cli_box`, clippy `-D warnings`, `rustfmt --check` on the two files; all green.** Paste mutation runs and red output for items 1, 2, 3 and 4 in the report.

- [ ] **Step 4: Commit** `fix(box): quote the finish-by-hand paths, sync only HEAD-held paths on success, name an empty peer commit, say the restore overwrites (plan: box minors)`. Pathspec commit of the two files.
