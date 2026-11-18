# Box command residuals Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Pin the behaviour of the box commit step that plan 2 left unpinned, correct two wrong doc comments, make `the commit holds:` truthful, and rewrite the "NOT undone" repair text so that it works.

**Architecture:** No redesign. `commit_with` keeps its protocol. One new helper in `commit.rs` (`held_in_head`), one new function in `run_verb.rs` (`run_and_commit_to`, `run_and_commit` calls it with stderr), one new integration test. The change is one task: all edits are in three files that one implementer holds in mind at once.

**Tech Stack:** Rust (`anyhow`, `tempfile`), the `codescout box` module `src/cli/boxes/`, `tests/cli_box.rs` (spawns the binary).

**Spec:** `docs/superpowers/specs/2026-11-17-box-pattern-design.md` (§ 6 the commit step).

## Global Constraints

- The commit protocol of `commit_with` does not change: pinned base, private index, nonce trailer, CAS undo, hooks run, never `--no-verify`, never push. Existing tests stay green and unedited, except where a step below names an edit.
- Exit codes do not change: `CommitStands` and `Failed` exit 1.
- Every `git` run goes through `Git::run` or `Git::succeeds`, so the test hook `before` sees it.
- Rust comments and docs state the current behaviour only (no history words).
- Targeted tests: `scripts/with-slot.sh cargo test -p codescout --lib boxes::` and `scripts/with-slot.sh cargo test -p codescout --test cli_box`. The gate is run by the controller, not by you.
- Paths in a repair command are single-quoted for a POSIX shell (`'` inside a path becomes `'\''`).

## Review Focus

- A path with a space or a quote in a repair command breaks the command unless quoted.
- A peer that deleted a path our commit re-added: `git restore --source <parent>` fails on that path.
- A stand where HEAD holds none of the paths: `the commit holds:` must not list paths that are not in HEAD.
- A test that asserts a substring that the code also prints in an unrelated arm (a pin that cannot fail).
- `box --help` text that wraps at another terminal width.

### Task 1: Pin and repair the commit step's messages

**Files:**
- Modify: `src/cli/boxes/commit.rs` (docs of `CommitOutcome::Committed`; `commit_with` stand closure and NOT-undone text; new `held_in_head`; `sync_shared_index`; tests)
- Modify: `src/cli/boxes/run_verb.rs` (`run_and_commit`, new `run_and_commit_to`, `conclude` doc and `CommitStands` arm; tests)
- Modify: `tests/cli_box.rs` (one new test)

**Interfaces:**
- Consumes: `CommitOutcome` (variants unchanged), `Git`, `VerbRun`.
- Produces:
  - `fn held_in_head(git: &Git, paths: &[String]) -> Vec<String>` in `commit.rs`: the paths for which `git cat-file -e HEAD:./<path>` succeeds; a `git` that cannot answer keeps the path (the same rule `sync_shared_index` uses today).
  - `fn quote_path(p: &str) -> String` in `commit.rs`: `'` + p with each `'` replaced by `'\''` + `'`.
  - `pub(super) fn run_and_commit_to(exe: &Path, root: &Path, key: &str, verb: &str, args: &[String], out: &mut dyn std::io::Write) -> Result<i32>` in `run_verb.rs`: today's `run_and_commit` body, with `out` in place of `std::io::stderr()` for both `say_failed_verb` and `conclude`. `run_and_commit` keeps its signature and calls it with `&mut std::io::stderr()`.

- [ ] **Step 1: Doc fixes (no behaviour).**
  - `CommitOutcome::Committed`: the doc says the entries are in `HEAD` (commit `sha`); the shared index holds them, or, when the retry ran out, a warning on stderr names the command that does it; the working tree is as the verb left it.
  - `conclude` doc: name the stand case: the return value is the verb's own code, or 1 when a commit was attempted and failed, or when the commit stands but a later step failed, or when the step could not run.

- [ ] **Step 2: Write the failing tests, then see them fail.**
  1. `run_verb.rs`, in the existing test `a_refused_commit_and_a_step_that_could_not_run_exit_1_and_name_the_files`: assert the whole `Failed` print equals `"not committed: git commit refused: nope\n  d/a.md (left in the working tree)\n"`, and that the `CommitStands` print contains the line `the commit holds:` followed by `  d/a.md`.
  2. `run_verb.rs`: new test `a_failing_verb_that_created_files_prints_through_run_and_commit`: a stub verb (a variant of `stub` that appends one repo-relative path to the file named by `CODESCOUT_BOX_CREATED` before exiting 3) run through `run_and_commit_to` with a `Vec<u8>` writer; assert the writer holds `not committed: the verb exited 3` and the path, and the return value is `3`. Look at how `stub` and the existing channel-file tests write the created path; reuse that form.
  3. `run_verb.rs`: a `CommitStands` with an empty `paths` prints `the commit holds none of the files the verb created` and no path lines (new assertion in the same test as item 1 or a new test).
  4. `commit.rs`: new test `a_stand_whose_path_is_gone_from_head_lists_it_nowhere`: the stand case of `a_hook_that_rewrites_the_message_makes_the_commit_unidentifiable_and_it_stays`, plus an `inject` on `log` that lands a peer commit deleting the entry (`git rm -q --cached` then `git commit -q -m ... -- <entry>`). Assert: the outcome is `CommitStands` with `paths` empty, `git ls-files -- <entry>` prints nothing (the shared index was not made to stage a file nobody committed), and the file is still in the working tree.
  5. `commit.rs`: extend `the_undo_is_a_compare_and_swap_and_does_not_rewind_a_later_peer_commit` (or add a sibling test) to assert the new repair text: it contains `git restore --source <parent> --staged --worktree -- 'peer.txt'` where `<parent>` is the full sha of the peer's first commit, contains the peer's short sha from `git log --format=%h <base>..<parent>`, and does not contain `git checkout`.
  6. `commit.rs`: new test `the_repair_text_quotes_paths_and_says_what_to_do_about_a_deleted_one`: the same injection, with a peer file named `my peer's file.txt` (space and quote) and a second peer commit step that deletes a tracked file; assert the quoted forms `'my peer'\''s file.txt'` and `git rm -- '<deleted path>'` appear in the reason. If the injection cannot delete in the same peer commit, use one peer commit that adds the odd name and deletes a tracked file `old.txt` (created and committed in the test setup before the run).
  7. `tests/cli_box.rs`: new test `box_help_states_the_safety_rules`: run `codescout box --help`, normalise the stdout with `split_whitespace().collect::<Vec<_>>().join(" ")`, assert it contains `A verb runs with your full rights.`, `A permission rule that allows every `codescout box` call allows every script in the repository.`, and `git config codescout.boxCommit false` (copy the exact words from `src/main.rs`, the doc comment of `Commands::Box`; backticks included).
  Items 3, 4, 5 and 6 fail before the code change: run them and say so in your report. Items 1, 2 and 7 pin behaviour that exists today, so they pass at once: prove each can fail by RUNNING a mutation (change the printed wording, or remove the `say_failed_verb` call in `run_and_commit_to`, or drop one sentence from the help text), run the test, see it red, and revert the mutation. Report the commands and the red output; a claim you only reasoned is not a result.

- [ ] **Step 3: Implement `held_in_head`, `quote_path`, `run_and_commit_to`** as in Interfaces. Replace the inline filter of `sync_shared_index` with `held_in_head` when `check_head` is true.

- [ ] **Step 4: `stands` closure of `commit_with`.** Compute `held = held_in_head(git, &paths)`; call `sync_shared_index(git, &held, None, false)`; return `CommitStands { reason, paths: held }`. If `check_head == true` is then used by no caller, remove the `check_head` parameter and fix the call on the success path.

- [ ] **Step 5: `conclude`, `CommitStands` arm.** When `paths` is empty print `the commit holds none of the files the verb created` instead of `the commit holds:`; otherwise as today.

- [ ] **Step 6: NOT-undone text.** Run `git log --format=%h <base>..<parent>` for the peer commits (a failure falls back to the short `<parent>`), `git diff --name-only --relative <base> <parent>` for the paths (as today), and `cat-file -e <parent>:./<path>` per path to split them into `present` and `deleted`. The reason reads: `NOT undone (<git's message>); commit <sha> reverts the changes of <peer commits, space-separated> on the tip. Repair: git restore --source <parent> --staged --worktree -- <present, quoted>, then commit` and, when `deleted` is not empty, `; and git rm -- <deleted, quoted> (the peer deleted them)`. When `present` is empty omit the restore command; when both are empty (the diff failed) say `the paths of that commit could not be listed: run git diff --name-only <base> <parent>`.

- [ ] **Step 7: Run the new and the existing tests of the two modules and `cli_box`; all pass.** Run `cargo fmt` for the three files only (`./scripts/fmt-mine.sh` is part of the gate; running `rustfmt --edition 2021 <files>` on the files you edited is enough here).

- [ ] **Step 8: Commit** with the message `fix(box): pin the commit step's messages, make the commit-holds list truthful, repair text that works (plan: box residuals)`. Commit by pathspec of the three files; the repository's hooks run.
