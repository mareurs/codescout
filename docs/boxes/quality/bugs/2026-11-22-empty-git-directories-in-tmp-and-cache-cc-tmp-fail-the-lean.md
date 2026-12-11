---
kind: entry
status: open
title: Empty `.git` directories in `/tmp` and `~/.cache/cc-tmp` fail the lean suite under the default `TMPDIR`
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'Not established: what created the two directories and whether it will do so again; the count of 42 failures in the full lean suite comes from the Task 5 report and was not re-run here (7 failures were measured in a filtered run of 274 tests, one test was run twice); hypothesis 1 compares the directories'' creation time with the branch''s first commit, which was read from `git log` dates and not re-checked for every commit; no fix exists, so no regression test.'
---

## Summary

Two empty directories named `.git` sit at the root of two temporary directories: `/tmp/.git` and `/home/marius/.cache/cc-tmp/.git`. The second is the `TMPDIR` of the Claude Code sessions on this machine. A test that makes a tempdir without a git repository, then walks up from it to find one, stops at the empty `.git` instead of finding none, and fails. With `TMPDIR` set to a clean directory the same test passes. Nothing in the repository creates these directories; the process that did is unknown.

## Symptom (Effect)

With the default `TMPDIR`, the lean suite fails tests that depend on "no git repository", with messages such as `the git repository cannot be opened` where `the project is not inside a git repository` is expected. Task 5 of the branch `feat/memory-intent-core-20261119` counted 42 failures in the full lean suite and tracked the cause to these directories (SDD report `task-5-report.md`, concern 4). A reader of a red run sees a code defect, not an environment one.

## Reproduction

Measured 2026-11-19, in the worktree `.worktrees/memory-intent-core-20261119`, branch `feat/memory-intent-core-20261119`, `TMPDIR=/home/marius/.cache/cc-tmp` as inherited.

1. The directories: `ls -la /tmp/.git /home/marius/.cache/cc-tmp/.git` shows both empty. Their modification time is identical to the nanosecond, `2026-11-19 10:17:20.126334563 +0200`, which points to one process that made both.
2. The memory tests with the default `TMPDIR`: `scripts/with-slot.sh cargo nextest run --workspace --no-default-features --no-fail-fast -E 'test(tools::memory)'` gave 147 run, 147 passed. No memory test fails, so the memory area is not affected.
3. A wider filter, default `TMPDIR`: `scripts/with-slot.sh cargo nextest run --workspace --no-default-features --no-fail-fast -E 'test(git) | test(symlink)'` gave 274 run, 267 passed, 7 failed: `librarian::current_project::tests::resolve_falls_back_to_abs_path_when_no_git`, `cli::trackers::tests::a_project_that_is_not_a_git_repository_exits_2`, `librarian::indexer::tests::a_symlink_resolving_inside_the_root_is_not_indexed_as_a_second_artifact`, `librarian::tools::link_dir_tests::force_include_does_not_catalog_files_behind_a_symlinked_anchor_that_leaves_the_repo`, `tools::grep::tests::widening_outside_a_git_repo_stays_bare`, `tools::grep::tests::a_gitignore_outside_a_git_repo_is_not_applied`, `tools::onboarding::tests::without_git_the_repo_name_lives_at_the_project_root`.
4. One failing test, run twice with the same command apart from `TMPDIR`:
   - `scripts/with-slot.sh cargo nextest run --workspace --no-default-features --no-fail-fast -E 'test(a_project_that_is_not_a_git_repository_exits_2)'` with the default `TMPDIR`: `cli::trackers::tests::a_project_that_is_not_a_git_repository_exits_2` FAILED at `src/cli/trackers/tests.rs:342`, `left: "the git repository cannot be opened"`, `right: "the project is not inside a git repository"`; 3 run, 2 passed, 1 failed.
   - `mkdir -p /var/tmp/t6-tmp-b && TMPDIR=/var/tmp/t6-tmp-b scripts/with-slot.sh cargo nextest run --workspace --no-default-features --no-fail-fast -E 'test(a_project_that_is_not_a_git_repository_exits_2)'`: 3 run, 3 passed.
   - `TMPDIR=/tmp` with the same filter: the same test FAILED with the same message (the `/tmp/.git` directory has the same effect).

## Environment

Linux 7.2.15-zen1, `/tmp` a tmpfs, `/home/marius/.cache/cc-tmp` on the home filesystem. The clean directory used for the pass was on `/var/tmp`. The leased `target/` came from `scripts/with-slot.sh`.

## Root cause

Read 2026-11-19:

- `lookup_git_root` (`src/librarian/current_project.rs:55`) walks up from a path and returns the first ancestor for which `cur.join(".git").exists()` is true. It tests existence, not that the directory is a repository.
- The CLI then calls `git2::Repository::open(&git_root)` (`src/cli/trackers.rs:215`, `src/cli/cutover.rs:146`), which fails on an empty `.git` and is mapped to `the git repository cannot be opened`.
- A test that wants "no repository" makes a tempdir under `TMPDIR`. The walk goes up to `$TMPDIR` and finds `$TMPDIR/.git`.

So the tests are right to expect no repository under a clean `TMPDIR`, and the gate's leased `TMPDIR` is clean. What makes the default `TMPDIR` unclean is outside the repository.

## Evidence

The measurements above; the code lines above. Not measured: what created the directories and when it will do so again (see `unverified`).

## Hypotheses tried

1. A test of the branch `feat/memory-intent-core-20261119` created them. Rejected: the directories carry the time `10:17:20` of 2026-11-19; the branch's base commit `44e6a37dd` is dated 16:02 and its first commit 16:12 the same day, and the task workspace was created at 15:59. The branch's own tests pass with a clean `TMPDIR`.
2. Only `/tmp/.git` matters. Rejected: both directories break the test, measured above.

## Fix

Not started. Two independent remedies: remove the two empty directories (the owner of the machine decides; they were not deleted here), and find the process that makes a `.git` at a temp root. A code remedy is also possible: `lookup_git_root` could require a repository (a `HEAD` file or a successful `git2::Repository::open`) before it stops, so that an empty `.git` is skipped. That changes the tool's behaviour for a user whose project sits under a directory with a broken `.git`, and is a decision, not a cleanup.

## Tests added

None. The bug is open.

## Workarounds

Run local tests with `TMPDIR` pointing at a fresh directory, for example `mkdir -p /var/tmp/<name> && TMPDIR=/var/tmp/<name> scripts/with-slot.sh cargo nextest run ...`. `/tmp` and `~/.cache/cc-tmp` stay affected until the empty directories are removed.

## Resume

Ask whoever runs sessions on this machine whether something creates `.git` at the root of a `TMPDIR` (a hook, a script that runs `git init` in the current directory when it is `/tmp`). Then decide between removing the directories and hardening `lookup_git_root`. A red test for the code remedy: a tempdir with an empty `.git` child, from which `lookup_git_root` must not return that tempdir.

## References

- SDD report `task-5-report.md`, concern 4, in the git-ignored workspace `.superpowers/sdd/2026-11-19-memory-intent-core-step-1/`
- `docs/trackers/issue-clusters/IC-5-repro-env-diverges-from-gate-env.md`
- Possible duplicate of `docs/issues/archive/2026-11-19-targeted-cargo-test-fails-under-the-ambient-tmpdir-that-the-gate-avoids.md` (a peer's file: the same ambient `TMPDIR`, with a `.git` directory at its root); not merged, since the peer's file says it did not tie every failing test to that directory.

## Now

The test wrappers now check both the path supplied for `TMPDIR` and its resolved physical path. A fixture used a symlink under an empty `.git` that pointed to a clean directory. Before the change, `with-slot.sh` forwarded that spelling and `gate.sh` started the Cargo lanes. The targeted wrapper now moves `TMPDIR` to a clean directory. The gate names the marked ancestor and returns 2 before a Cargo lane runs.

All five assertions for the symlink case failed before the change. Afterwards, `bash tests/gate-slot.sh` passed all 683 checks and `./scripts/gate.sh --check` passed. This covers the path-spelling gap recorded in [[2026-11-19-targeted-cargo-test-fails-under-the-ambient-tmpdir-that-the-gate-avoids]]. The ambient markers still exist and their origin remains unknown. Tests launched without the wrapper can still encounter them.

- **SHA:** `af18e975add28ef98a8faa8cede6d1bc22acb105` (`experiments`)
- **patch-id:** `464e6a221ab7b04f3d69f78b2ebce53e0c4df911`
