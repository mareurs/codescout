---
id: 768aba4b6416840c
kind: bug
status: fixed
title: 'BUG: a box test fails when a junk GIT_INDEX_FILE is exported, because open_root and the test setup run git with the inherited environment'
tags:
- cluster/unclassified
closed: 2026-11-20
opened: 2026-11-20
---

# BUG: a box test fails when a junk GIT_INDEX_FILE is exported, because its setup and `open_root` run git with the inherited environment

## Summary

`cli::boxes::tests::the_root_prints_the_index_the_state_lines_and_the_collections` fails when `GIT_INDEX_FILE` points at a CORRUPT file. It prints `branch: unknown`, `head: unknown` and `dirty paths: unknown` where it expects `dirty paths: 2`. Found by the final whole-branch reviewer of `feat/minors3-20261120`; reproduced by the filer on 2026-11-20 (see `## Reproduction`). The first version of this bug said `GIT_INDEX_FILE=/nonexistent`; that value does NOT fail the test (git reads a missing index as empty).

## Class fit
`cluster/unclassified`: a test result that depends on a variable of the caller's environment. No closed-set class in `docs/trackers/issue-clusters/IC-*.md` was checked for this shape.

## Symptom (Effect)
With a junk `GIT_INDEX_FILE` exported and a clean `TMPDIR` on `/dev/shm`, `scripts/with-slot.sh cargo test -p codescout --lib -- librarian::tools::delete boxes::` gave 132 passed, 1 failed: the test above, with `dirty paths: unknown` instead of `dirty paths: 2`. With the variable unset the same filter passed (133 passed).

## Reproduction

Measured 2026-11-20 by the filer, on `experiments` at `8721a3df5`, one test at a time through `scripts/with-slot.sh` with `TMPDIR=/dev/shm/<dir>`:
- `GIT_INDEX_FILE=/nonexistent` and the test alone: 1 passed.
- `GIT_INDEX_FILE=/nonexistent` and the filter `librarian::tools::delete boxes::`: 133 passed, 0 failed.
- `head -c 200 /dev/urandom > <dir>/junk-index; GIT_INDEX_FILE=<dir>/junk-index` and the test alone: FAILED at `src/cli/boxes/mod.rs:400` with `branch: unknown`, `head: unknown`, `dirty paths: unknown`.
Git exports `GIT_INDEX_FILE` to pre-commit hooks (it points at git's own index file there, not a corrupt one), so a failure needs a corrupt or foreign index file; a hook's real value was NOT tried.

## Environment
Linux, git 2.56.1, `experiments` at `475e7124e` plus the branch `feat/minors3-20261120`, 2026-11-20.

## Root cause

Not established. Read: `fn git` in `src/cli/boxes/open.rs:121` runs `git --no-optional-locks -C <root> <args>` and its doc says: "`git` gets the environment of this process and nothing more", so inheriting the environment is a stated design of `open_root`, not an oversight. The `unknown` on `branch` and `head` too means the test's own setup (`Repo::new` in `src/cli/boxes/mod.rs`) also ran git under the corrupt index, so the repository it builds has no HEAD. A test cannot scrub the in-process environment safely (other tests run in threads), so a hermetic test needs either a seam in `git()` or a production decision to remove the redirecting variables.

## Evidence
- The reviewer's targeted runs of 2026-11-20 (above).
- Precedents for the fix in this repo: `fn git(root)` in `src/librarian/lifecycle/scan.rs:46` and `GIT_ENV_TO_REMOVE` / `git_command` in `src/librarian/tools/delete.rs` remove the redirecting `GIT_*` variables.

## Hypotheses tried
None.

## Fix

Fixed 2026-11-20 by the operator's decision (option B: `open_root`'s `git()` removes the variables that redirect git, so it reports the repository at `root`). `fn git` in `src/cli/boxes/open.rs` now builds its command in `git_command`, which removes the six variables of the new shared const `GIT_REDIRECTING_ENV` (`src/util/git_env.rs`: GIT_DIR, GIT_INDEX_FILE, GIT_WORK_TREE, GIT_PREFIX, GIT_COMMON_DIR, GIT_OBJECT_DIRECTORY); `delete.rs` now chains that const with its three pathspec names (the same nine removals as before). The test setups in `cli/boxes/mod.rs` and `check.rs` remove them too. A behavior change, display only: a user whose repository is reached through an exported GIT_DIR and GIT_WORK_TREE with no `.git` under the root (a bare-repo dotfiles layout) now sees `unknown` for branch, head and dirty paths; the reviewer measured this. The doc of `fn git` no longer says it inherits the environment. Review: Opus, Approved, no Critical or Important findings, two comment Minors fixed. Gate green on `d90d55ff4` plus this branch (2056 Python, 11875 and 11973 Rust); the rebase onto `693cf19ea` (one disjoint file, `graph.rs`) was tested with `boxes:: librarian::tools::delete librarian::tools::graph util::` (798 passed); the last advance of `experiments` was docs only.

## Fix provenance

- **SHA:** `43b535202` (`experiments`)
- **patch-id:** `ccaa2d3ce70c`
- **SHA:** `d49640db8` (`experiments`)
- **patch-id:** `0b0620ecf28f`

## Tests added

`cli::boxes::open::tests::the_git_builder_removes_the_variables_that_redirect_git` pins the built `Command` (args and removed envs) without touching the process environment. The existing `the_root_prints_the_index_the_state_lines_and_the_collections` is the regression test: it failed with a corrupt `GIT_INDEX_FILE` before and passes after (junk index, `/nonexistent`, another repo's index, and the variable unset). Mutants run for real: dropping `GIT_PREFIX` from the shared list fails the open.rs and delete.rs pin tests; removing the removal loop in `git_command` fails the junk-index test and the open.rs pin.

## Workarounds
Unset `GIT_INDEX_FILE`, `GIT_DIR` and `GIT_WORK_TREE` before a targeted run started from a hook.

## Resume

Closed. Residual, not part of this bug: the repair of the `run_verb` tests that write a stub script and exec it in a multi-threaded process (a suspected `Text file busy` race) is filed separately.

## References
- `src/cli/boxes/mod.rs:167`, `src/cli/boxes/open.rs:320`
- `src/librarian/lifecycle/scan.rs:46`, `src/librarian/tools/delete.rs` (`git_command`)
- Plan `docs/superpowers/plans/2026-11-20-minors-3.md`
