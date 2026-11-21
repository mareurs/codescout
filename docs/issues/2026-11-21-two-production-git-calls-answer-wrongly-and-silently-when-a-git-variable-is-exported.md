---
id: '08ee16941a0b5db2'
kind: bug
status: open
title: doc move's citation scan reports zero citers when GIT_DIR or GIT_COMMON_DIR is exported, and canonical_checkout returns another tree when GIT_WORK_TREE is exported
tags:
- cluster/repro-env-diverges-from-gate-env
opened: 2026-11-21
---

## Summary

Two production `git` calls remove no `GIT_*` variable from their environment. With a variable exported, each answers wrongly and with no error: `files_mentioning` in `src/librarian/tools/mv.rs` returns an empty list, and `canonical_checkout` in `src/tools/native_provenance_fence.rs` returns another directory.

## Class fit

The tests run both calls in a clean environment and the production process may export git variables, a hook or a parent git command for example. The answer therefore depends on an environment the tests never set, as in the scan bug of the same day.

## Symptom (Effect)

- `files_mentioning` runs `git -C <root> grep --untracked -l -F -e <stem>`. With `GIT_DIR` or `GIT_COMMON_DIR` pointing at another repository, git exits 1 with empty stdout and empty stderr. The function reads exit 1 as a real zero and returns `Some([])`. Its own comment says that returning an empty list on no evidence is the failure the field exists to prevent.
- `canonical_checkout` runs `git -C <dir> rev-parse --show-toplevel`. With `GIT_WORK_TREE` exported, it returns that work tree instead of the checkout of `<dir>`.

## Reproduction

Measured on git 2.56.1 (script `mv-fence-env-measure.sh`, not committed). Fixture: a repository with tracked `tracked.md` and `sub/s.md` and an untracked `untracked.md`, all containing `STEM`; a second repository whose `.git/info/exclude` holds `*.md`.

- no variable: grep lists `sub/s.md tracked.md untracked.md`; toplevel is the repository.
- `GIT_COMMON_DIR=<second>/.git`: grep exit 1, stdout and stderr empty. Toplevel unchanged.
- `GIT_DIR=<second>/.git`: grep exit 1, stdout and stderr empty. Toplevel unchanged.
- `GIT_WORK_TREE=<elsewhere>`: grep unchanged; toplevel is `<elsewhere>`.
- `GIT_PREFIX=sub/`, `GIT_OBJECT_DIRECTORY=<other objects dir>`, `GIT_LITERAL_PATHSPECS=1`, `GIT_INDEX_FILE=/nonexistent`: no change to either answer on this fixture.

Not established: whether any process that reaches these two calls runs with one of these variables exported. `doc(action="move")` runs in the MCP server or in `codescout call`; `canonical_checkout` runs where the native provenance fence runs.

## Environment

git 2.56.1, Linux.

## Root cause

Neither call removes the variables of `GIT_REDIRECTING_ENV` (`src/util/git_env.rs`). The citation scan also cannot tell exit 1 from "no match" from exit 1 from "git looked at another repository".

## Evidence

The measurement above; bodies of `files_mentioning` and `canonical_checkout` read in this session. The git spawn audit (71 sites, 7 production sites that scrub none) listed both.

## Hypotheses tried

None.

## Fix

Build both commands with the six names of `GIT_REDIRECTING_ENV` removed, as `scan::git` and `open::git_command` do. Tests: a child process with the variable exported, as in `exported_common_dir_does_not_change_the_scan` in `src/librarian/lifecycle/scan.rs`.

## Tests added

Unknown — under investigation.

## Workarounds

None needed when no process exports a `GIT_*` variable.

## Resume

Found by the git spawn audit and measured on 2026-11-21. Not fixed. The other production sites that scrub none (`key_gate.rs:131`, `commit.rs:62`, `trackers.rs:882`, `observe.rs:129`) are not measured here.

## References

- `docs/issues/archive/2026-11-20-lifecycle-scan-lists-no-files-when-a-pathspec-variable-is-exported.md`
- `docs/issues/2026-11-20-merge-worktree-rebase-check-reads-a-git-error-as-diverged.md`
