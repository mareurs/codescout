---
id: e6c0d9fc45658222
kind: bug
status: open
title: 'BUG: a box test fails when a junk GIT_INDEX_FILE is exported, because open_root and the test setup run git with the inherited environment'
tags:
- cluster/unclassified
opened: 2026-11-20
---

# BUG: a box test fails when a junk GIT_INDEX_FILE is exported, because its setup and `open_root` run git with the inherited environment

## Summary
`cli::boxes::tests::the_root_prints_the_index_the_state_lines_and_the_collections` fails when `GIT_INDEX_FILE` points at a file that is not this test's index. It prints `dirty paths: unknown` where it expects `dirty paths: 2`. Found by the final whole-branch reviewer of `feat/minors3-20261120` with one targeted run; not re-run by the filer.

## Class fit
`cluster/unclassified`: a test result that depends on a variable of the caller's environment. No closed-set class in `docs/trackers/issue-clusters/IC-*.md` was checked for this shape.

## Symptom (Effect)
With a junk `GIT_INDEX_FILE` exported and a clean `TMPDIR` on `/dev/shm`, `scripts/with-slot.sh cargo test -p codescout --lib -- librarian::tools::delete boxes::` gave 132 passed, 1 failed: the test above, with `dirty paths: unknown` instead of `dirty paths: 2`. With the variable unset the same filter passed (133 passed).

## Reproduction
1. `mkdir -p /dev/shm/<dir>` (a name without "delete" or "remove").
2. `GIT_INDEX_FILE=/nonexistent TMPDIR=/dev/shm/<dir> scripts/with-slot.sh cargo test -p codescout --lib -- boxes::`.
3. Result reported by the reviewer: the one failure above. Git exports `GIT_INDEX_FILE` to pre-commit hooks, and this repo has several pre-commit scripts that use it, so a test run started from a hook sees this environment.

## Environment
Linux, git 2.56.1, `experiments` at `475e7124e` plus the branch `feat/minors3-20261120`, 2026-11-20.

## Root cause
Read by the reviewer, not yet confirmed by an experiment of the filer: the setup of the test (`src/cli/boxes/mod.rs:167`) runs `git init` with the inherited environment, and the git calls of `open_root` that print the `dirty paths:` line (`src/cli/boxes/open.rs:320`) do too. With a redirected `GIT_INDEX_FILE` they read the wrong index and the line says `unknown`.

## Evidence
- The reviewer's targeted runs of 2026-11-20 (above).
- Precedents for the fix in this repo: `fn git(root)` in `src/librarian/lifecycle/scan.rs:46` and `GIT_ENV_TO_REMOVE` / `git_command` in `src/librarian/tools/delete.rs` remove the redirecting `GIT_*` variables.

## Hypotheses tried
None.

## Fix
None yet. Options: make `open_root`'s git calls and the test setup remove the redirecting variables, as the precedents do (production code and test), or only the test setup if `open_root` is meant to honour the caller's environment.

## Tests added
N/A: not fixed.

## Workarounds
Unset `GIT_INDEX_FILE`, `GIT_DIR` and `GIT_WORK_TREE` before a targeted run started from a hook.

## Resume
Reproduce with the command above; read `open_root`'s git calls (`open.rs` near line 320) and the setup at `mod.rs:167`; decide whether `open_root` should ignore the redirecting variables; then fix with a test shaped like `the_git_builder_removes_the_variables_that_redirect_git` (scan.rs:688).

## References
- `src/cli/boxes/mod.rs:167`, `src/cli/boxes/open.rs:320`
- `src/librarian/lifecycle/scan.rs:46`, `src/librarian/tools/delete.rs` (`git_command`)
- Plan `docs/superpowers/plans/2026-11-20-minors-3.md`
