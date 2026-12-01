---
id: '8d8fdf59c300277d'
kind: bug
status: fixed
title: merge_worktree's rebase check reads any git failure as not-an-ancestor, so an unknown branch or a bad GIT_DIR gives a false diverged refusal
tags:
- cluster/unclassified
closed: 2026-11-21
opened: 2026-11-20
unverified: 'The GIT_DIR trigger is handled but pinned by no test: the function inherits the process environment and does not scrub GIT_*, so a test would need a child process or env handling inside the function. The review probed it by hand with GIT_DIR=/nonexistent exported and the fixed function skipped.'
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

`is_ancestor` maps exit 0 to `Some(true)`, exit 1 to `Some(false)` and every other outcome (another exit code, death by signal, spawn failure) to `None`, which both `match` arms already skip. The error text, the hint and the signature are unchanged.

## Fix provenance

- **SHA:** `8ba525857f60` (`experiments`)
- **patch-id:** `cf383f8e29ce`

Fast-forward merge, no merge commit. Full gate green on the tree rebased onto `995959a32`; `experiments` then moved by six documents that no test names, and the branch was rebased again before the merge.

## Tests added

Five tests in the inline `tests` module of `src/librarian/tools/merge_worktree.rs`: the recorded branch does not exist (`Ok`; fails before the fix), the branch is merged into HEAD (`Ok`), the branch is ahead of HEAD (`Ok`), the branch has diverged (`Err` naming `has diverged`; control) and no branch is recorded (`Ok`). Mutation: `s.success()` again turns the missing-branch test red; exit 1 mapped to `None` turns the diverged test red. Not pinned: the `GIT_DIR` trigger.

## Workarounds

None needed when the branch exists and the process exports no `GIT_*` variable.

## Resume

Fixed. Open point: `check_rebase_invariant` does not scrub `GIT_*` from its two git calls, so a hook-exported variable decides what it asks. Whether any real caller runs with one exported is not established.

## References

- `docs/issues/archive/2026-11-20-lifecycle-scan-lists-no-files-when-a-pathspec-variable-is-exported.md`
