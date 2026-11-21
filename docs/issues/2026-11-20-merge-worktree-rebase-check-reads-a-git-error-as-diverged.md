---
id: '8d8fdf59c300277d'
kind: bug
status: open
title: merge_worktree's rebase check reads any git failure as not-an-ancestor, so an unknown branch or a bad GIT_DIR gives a false diverged refusal
tags:
- cluster/unclassified
opened: 2026-11-20
---

## Summary

`check_rebase_invariant` in `src/librarian/tools/merge_worktree.rs` runs `git merge-base --is-ancestor`. Its doc comment says it skips silently "whenever ... git itself errors". The code skips only when the git process cannot be spawned. A git run that exits 128 counts as "not an ancestor".

## Class fit

No reserved class names this mechanism: a non-zero exit that means "git could not answer" is read as the answer "no", and the doc comment promises the opposite. The nearest classes describe a guard narrower than its name or a documented claim the code no longer keeps, and neither states this exit-code reading.

## Symptom (Effect)

`merge_worktree` refuses with `worktree branch `<branch>` has diverged from `<main_root>`'s HEAD` when git could not answer at all: the recorded branch no longer exists, or the process exports `GIT_DIR` pointing at a non-repository.

## Reproduction

Measured on git 2.56.1 in a fresh repository with one commit:

- `git merge-base --is-ancestor no-such-branch HEAD`: exit 128, `fatal: Not a valid object name no-such-branch`.
- `git merge-base --is-ancestor HEAD HEAD`: exit 0.
- `GIT_DIR=/nonexistent git merge-base --is-ancestor HEAD HEAD`: exit 128, `fatal: not a git repository`.

Not run: the function itself. The reading of `Some(false)` for both calls comes from the code: `.status().ok().map(|s| s.success())` gives `Some(false)` for exit 128, the first match arm falls through, the second call also gives `Some(false)`, and the function returns the diverged error.

## Environment

git 2.56.1, Linux.

## Root cause

`is_ancestor` maps the exit status to a boolean with `s.success()`. `git merge-base --is-ancestor` exits 0 for yes, 1 for no and 128 for an error. The closure has no case for 128.

## Evidence

Exit codes above; `check_rebase_invariant` body read in this session (`src/librarian/tools/merge_worktree.rs:193-224`).

## Hypotheses tried

None.

## Fix

Treat any exit code other than 0 and 1 as `None` (skip), as the doc comment says. Add a test with a registration whose branch does not exist and assert `Ok`.

## Tests added

Unknown — under investigation.

## Workarounds

None needed when the branch exists and the process exports no `GIT_*` variable.

## Resume

Found during the audit of git spawn sites (2026-11-20). Not fixed.

## References

- `docs/issues/archive/2026-11-20-lifecycle-scan-lists-no-files-when-a-pathspec-variable-is-exported.md`
