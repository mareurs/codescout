---
id: '4bcafbfad7931cf5'
kind: bug
status: open
title: lifecycle::scan lists too few files when GIT_LITERAL_PATHSPECS, GIT_NOGLOB_PATHSPECS or GIT_GLOB_PATHSPECS is exported, so the create key check passes a duplicate
tags:
- cluster/repro-env-diverges-from-gate-env
opened: 2026-11-20
---

## Summary

`lifecycle::scan::git` removes three variables (`GIT_DIR`, `GIT_INDEX_FILE`, `GIT_WORK_TREE`) before it runs `git ls-files ... -- ':(icase)*.md' docs/trackers`. Three pathspec variables are not removed. With one of them exported, git reads the pathspec differently and lists fewer files. The scan gives no error.

## Class fit

The tests build git through `hermetic`, which shuts out the machine's git configuration. Production runs the same code in a process whose environment the tests never set, so a variable that changes how git reads a pathspec reaches the scan only in production.

## Symptom (Effect)

`list_checkout_paths` returns only the files under `docs/trackers`. `check_key` in `src/librarian/tools/create_lifecycle.rs` compares the key of a new document with the keys of the listed paths. A duplicate key outside `docs/trackers`, or an existing path, is not seen. `doc(action="create")` then accepts the document.

## Reproduction

Measured with git 2.56.1 on `ls-files -z --cached --others --exclude-standard -- ':(icase)*.md' docs/trackers` in a repository that holds `a.md`, `B.MD`, `sub/s.md` and `docs/trackers/t.md`:

- `GIT_LITERAL_PATHSPECS=1`: only `docs/trackers/t.md` is listed.
- `GIT_NOGLOB_PATHSPECS=1`: only `docs/trackers/t.md` is listed.
- `GIT_GLOB_PATHSPECS=1`: the files in subfolders are not listed.
- `GIT_ICASE_PATHSPECS=1`, `GIT_PREFIX`, `GIT_COMMON_DIR`, `GIT_OBJECT_DIRECTORY`: no change.

A pre-commit hook run under `git --literal-pathspecs commit -- <paths>` receives `GIT_LITERAL_PATHSPECS=1`. Not established: whether any process of this repository that reaches the scan runs with one of these variables exported.

## Environment

git 2.56.1, Linux. Measurement script: not committed.

## Root cause

The removal list in `git` (`src/librarian/lifecycle/scan.rs:46-53`) was written for the variables that redirect git to another repository. A pathspec variable does not redirect git. It changes how git parses the pathspec that `list_paths` passes.

## Evidence

Measured exit codes and listings above. `src/util/git_env.rs` states that `scan::git` keeps its own list "on purpose" and records no reason.

## Hypotheses tried

None needed: the effect is measured per variable.

## Fix

Remove the three pathspec variables in `scan::git`. Test: for each variable, export it and assert the scan lists the same paths as without it.

## Tests added

Unknown — under investigation.

## Workarounds

Do not export `GIT_LITERAL_PATHSPECS`, `GIT_NOGLOB_PATHSPECS` or `GIT_GLOB_PATHSPECS` in a process that runs `doc(action="create")`.

## Resume

Worktree `.worktrees/scan-git-env-20261120`, branch `fix/scan-git-env-20261120`.

## References

- `docs/issues/2026-11-14-lifecycle-create-checks-key-uniqueness-then-writes-so-parallel-creates-can-share-a-key.md`
- `src/util/git_env.rs`
