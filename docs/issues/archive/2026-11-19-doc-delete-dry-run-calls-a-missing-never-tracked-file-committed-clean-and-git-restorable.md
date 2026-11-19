---
id: 0b6d427de1b5bd48
kind: bug
status: fixed
title: 'BUG: doc(delete) dry run calls a missing, never-tracked file committed_clean and git-restorable'
tags:
- cluster/unclassified
closed: 2026-11-19
opened: 2026-11-19
owner: marius
severity: medium
---

# BUG: doc(delete) dry run calls a missing, never-tracked file committed_clean and git-restorable

## Summary
`file_git_state` in `src/librarian/tools/delete.rs` returns `committed_clean` for a path that does not exist on disk and that git has never tracked. The dry run then says "the file is committed and git can restore it exactly". Both statements are false. An operator who relies on that sentence can force-delete a catalog row believing git holds a copy.

## Class fit
The function reads an empty answer from `git status --porcelain --ignored -- <name>` as "the path is tracked and identical to HEAD". Git also prints nothing for a path that does not exist and is not tracked. An answer that has two causes is read as one of them. No class in the roster states that trait, so this bug takes the sanctioned `cluster/unclassified` slug rather than a forced fit; it is a second case of the family of the archived bug `docs/issues/archive/2026-09-21-the-delete-preview-calls-an-untracked-file-git-restorable.md`.

## Symptom (Effect)
On 2026-11-19, `doc(action="delete", id="4939230c66390c0b")` without `force` returned `"file_git_state": "committed_clean"` and `"recoverable": "the file is committed and git can restore it exactly; ..."` for `docs/trackers/passover-first-tracker-migration-2026-11-17.md`. That file was not on disk, was not in `git ls-files`, and had no commit in `git log --all`.

## Reproduction
Observed once, on the live case above. Checked afterwards in the same checkout:
1. `git -C docs/trackers status --porcelain=v1 --ignored -- passover-first-tracker-migration-2026-11-17.md` printed nothing and exited 0.
2. `git -C docs/trackers ls-files --error-unmatch -- passover-first-tracker-migration-2026-11-17.md` exited 1 with `did not match any file(s) known to git`.
3. `ls` of the path: `No such file or directory`.
Not reproduced with a fresh scratch file; the test below does not cover a missing path.

## Environment
codescout on `experiments`, 2026-11-19, Linux. The row was a catalog row whose file had vanished (a `vanished_kept` row of `librarian(action="reindex")`).

## Root cause
`file_git_state` (`src/librarian/tools/delete.rs:255-282`) returns `committed_clean` when the first line of the status output is empty (`let Some(xy) = ... else { return "committed_clean" }`, with the comment "the path is tracked and identical to HEAD"). That holds only for a tracked file. The function never checks that the path exists or is tracked. The existing test `file_git_state_separates_untracked_committed_and_dirty` covers `untracked`, `staged`, `clean`, `dirty` and a file outside a repository, and no missing path.

## Evidence
- Output of the dry run, quoted in the Symptom.
- The three commands in Reproduction.
- The code and the test named in Root cause, read 2026-11-19.

## Hypotheses tried
None needed: the code path is read, and the empty status output was observed for the live path.

## Fix

`file_git_state` (`src/librarian/tools/delete.rs`) now returns `missing` when the status output is empty and `git ls-files --error-unmatch` says the path is untracked and the path does not exist on disk (`symlink_metadata` fails). An untracked path that exists returns `not_committed` even when `status.showUntrackedFiles=no` hides it from `git status`. A tracked clean file still returns `committed_clean`. The dry run prints for `missing`: `there is no file at this path (it is not on disk and git does not track it): this delete drops only the catalog row, and git cannot restore anything`. The sentence moved to `file_half(state)` so a test can read it.

## Tests added

In `src/librarian/tools/delete.rs`: the cases `missing` and `untracked_hidden` in `file_git_state_separates_untracked_committed_and_dirty`, `dry_run_sentence_for_a_missing_file_says_there_is_nothing_to_restore`, and `a_tracked_file_deleted_from_the_working_tree_is_not_missing` (pins the value `committed_with_uncommitted_edits`). The first two failed before the fix (`left: "committed_clean" right: "missing"`, then `left: "missing" right: "not_committed"`).

## Workarounds
Before a forced delete, check `git ls-files -- <path>` and `ls <path>` yourself.

## Resume

Fixed on `experiments` (merged by fast-forward as `08ff31308`); gate green on the branch before the merge of `experiments`, targeted tests after it (`librarian::tools::delete`, `cli::doc`, 54 passed). Deferred, from the reviews: a `ls-files` exit code other than 1 (for example 128) should give `unknown`, not `missing`; glob characters in a file name are read as a pattern by both git calls (use `--literal-pathspecs`; a missing `foo*.md` with a tracked `foo1.md` still says `committed_clean`); no test calls `delete::call` with a missing path and reads `recoverable`; no test pins a tracked clean file under `status.showUntrackedFiles=no`.

## Fix provenance

- **SHA:** `60d387733` (`experiments`)
- **patch-id:** `c7a2c5e5fbc1`
- **SHA:** `b74a55898` (`experiments`)
- **patch-id:** `c70a89398675`

The second commit adds the existence check for the `status.showUntrackedFiles=no` case. Both reached `experiments` by fast-forward in `08ff31308`.

## References
- `src/librarian/tools/delete.rs:255-282` and the test at about line 655
- `docs/issues/archive/2026-09-21-the-delete-preview-calls-an-untracked-file-git-restorable.md`
