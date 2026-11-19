---
id: '501f07659df39cee'
kind: bug
status: open
title: 'BUG: doc(delete) dry run calls a missing, never-tracked file committed_clean and git-restorable'
tags:
- cluster/unclassified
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
Not done. Make the function ask whether the path is tracked (for example `git ls-files --error-unmatch`, or an existence check before the status call) and return a state that says nothing is restorable for a missing, untracked path (`not_committed`, or a new `missing`). Add a test with a path that does not exist.

## Tests added
N/A: not fixed.

## Workarounds
Before a forced delete, check `git ls-files -- <path>` and `ls <path>` yourself.

## Resume
Add the missing-path case to `file_git_state_separates_untracked_committed_and_dirty` first and see it fail, then fix.

## References
- `src/librarian/tools/delete.rs:255-282` and the test at about line 655
- `docs/issues/archive/2026-09-21-the-delete-preview-calls-an-untracked-file-git-restorable.md`
