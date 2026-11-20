---
id: '4bcafbfad7931cf5'
kind: bug
status: fixed
title: lifecycle::scan lists too few files when GIT_LITERAL_PATHSPECS, GIT_NOGLOB_PATHSPECS or GIT_GLOB_PATHSPECS is exported, so the create key check passes a duplicate
tags:
- cluster/repro-env-diverges-from-gate-env
closed: 2026-11-20
opened: 2026-11-20
---

## Summary

`lifecycle::scan::git` removed three variables (`GIT_DIR`, `GIT_INDEX_FILE`, `GIT_WORK_TREE`) before it ran `git ls-files ... -- ':(icase)*.md' docs/trackers`. Three pathspec variables and `GIT_COMMON_DIR` were not removed. With one of them exported, git lists fewer files. The scan gives no error.

## Class fit

The tests build git through `hermetic`, which shuts out the machine's git configuration. Production runs the same code in a process whose environment the tests never set, so a variable that changes how git reads a pathspec reaches the scan only in production.

## Symptom (Effect)

`list_checkout_paths` returns only the files under `docs/trackers`. `check_key` in `src/librarian/tools/create_lifecycle.rs` compares the key of a new document with the keys of the listed paths. A duplicate key outside `docs/trackers`, or an existing path, is not seen. `doc(action="create")` then accepts the document.

## Reproduction

Measured with git 2.56.1 on `ls-files -z --cached --others --exclude-standard -- ':(icase)*.md' docs/trackers` in a repository that holds `a.md`, `B.MD`, `sub/s.md` and `docs/trackers/t.md`:

- `GIT_LITERAL_PATHSPECS=1`: only `docs/trackers/t.md` is listed.
- `GIT_NOGLOB_PATHSPECS=1`: only `docs/trackers/t.md` is listed.
- `GIT_GLOB_PATHSPECS=1`: the files in subfolders are not listed.
- `GIT_COMMON_DIR=<other repo>/.git`, where that repo's `.git/info/exclude` holds `*.md`: the UNTRACKED Markdown files vanish; tracked files stay. The first measurement of this bug used a fixture with only committed files and reported "no change" for `GIT_COMMON_DIR`; that fixture could not show the effect, because an exclude file applies only to untracked files (`--others`). Found by the Opus review of the fix and re-measured by the controller.
- `GIT_OBJECT_DIRECTORY=/nonexistent`: exit 128, `fatal: not a git repository` (loud, not silent).
- `GIT_ICASE_PATHSPECS=1`, `GIT_PREFIX=sub/`, a valid other `GIT_OBJECT_DIRECTORY`: no change on that committed-only fixture.

A pre-commit hook run under `git --literal-pathspecs commit -- <paths>` receives `GIT_LITERAL_PATHSPECS=1`. Not established: whether any process of this repository that reaches the scan runs with one of these variables exported.

## Environment

git 2.56.1, Linux. Measurement script: not committed.

## Root cause

The removal list in `scan::git` held three of the six names of `GIT_REDIRECTING_ENV` (`src/util/git_env.rs`). `GIT_COMMON_DIR` moves where git reads `info/exclude` and `core.excludesFile` from, so untracked files vanish from the listing. A pathspec variable changes how git parses the pathspec that `list_paths` passes.

## Evidence

Measured exit codes and listings above. `src/util/git_env.rs` states that `scan::git` keeps its own list "on purpose" and records no reason.

## Hypotheses tried

None needed: the effect is measured per variable.

## Fix

`scan::git` removes all six names of `GIT_REDIRECTING_ENV` and the three pathspec names (`GIT_LITERAL_PATHSPECS`, `GIT_NOGLOB_PATHSPECS`, `GIT_GLOB_PATHSPECS`). `GIT_ICASE_PATHSPECS` is not removed: `:(icase)` is already set on the Markdown pathspec.

## Fix provenance

- **SHA:** `b58f2e837b67` (`experiments`)
- **patch-id:** `96a3dfe2cd15`
- **SHA:** `cdc6bfe9b552` (`experiments`)
- **patch-id:** `a3bdc5bc384a`
- **SHA:** `970e47d479c9` (`experiments`)
- **patch-id:** `d1c6a0aa6163`

Fast-forward merge, no merge commit. Gate green on the tree before the last rebase (rebase over docs and prompt commits only, no overlap in `src/librarian` or `src/util`); the targeted tests (68) ran green after it.

## Tests added

In `src/librarian/lifecycle/scan.rs`: `the_git_builder_removes_the_variables_that_change_what_git_lists_or_where_it_looks` (nine names), and the unix-only child-process tests `exported_literal_pathspecs_do_not_change_the_scan`, `exported_noglob_pathspecs_do_not_change_the_scan`, `exported_glob_pathspecs_do_not_change_the_scan` and `exported_common_dir_does_not_change_the_scan`. Mutation: dropping `GIT_COMMON_DIR`, `GIT_LITERAL_PATHSPECS`, `GIT_NOGLOB_PATHSPECS` or `GIT_GLOB_PATHSPECS` from the removal turns the builder test and the matching child test red.

## Workarounds

Do not export `GIT_LITERAL_PATHSPECS`, `GIT_NOGLOB_PATHSPECS` or `GIT_GLOB_PATHSPECS` in a process that runs `doc(action="create")`.

## Resume

Done. Worktree and branch removed. Open point: whether any real process of this repository exports one of these variables is not established.

## References

- `docs/issues/2026-11-14-lifecycle-create-checks-key-uniqueness-then-writes-so-parallel-creates-can-share-a-key.md`
- `src/util/git_env.rs`
