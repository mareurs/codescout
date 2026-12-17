---
kind: entry
status: fixed
title: Empty `.git` directories in `/tmp` and `~/.cache/cc-tmp` fail the lean suite under the default `TMPDIR`
closed: 2026-12-17
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-17 open -> landed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 edited:unverified codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 landed -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
unverified: 'Not established: what created the two directories on 2026-11-19 (they are gone). A plain cargo test outside with-slot.sh and gate.sh is not guarded.'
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

Checked 2026-12-17 at HEAD d2721c2ff. Both directories are gone (`/tmp/.git`, `~/.cache/cc-tmp/.git`: no such file), so the live cause cannot be seen; I made the condition instead: an empty `.git` in a scratch folder with `TMPDIR` below it.

Without the guard (`CODESCOUT_GATE_TMP_PREFLIGHT=off scripts/with-slot.sh cargo nextest run --lib --no-default-features -E <4 tests>`): 3 of 4 fail, `cli::trackers::tests::a_project_that_is_not_a_git_repository_exits_2` with `the git repository cannot be opened`, `librarian::current_project::tests::resolve_falls_back_to_abs_path_when_no_git` and `tools::grep::tests::widening_outside_a_git_repo_stays_bare`. With the guard (the default): 4 of 4 pass, and with-slot.sh prints a line naming the marker and the new TMPDIR. The guard is `19902746e` (`scripts/with-slot.sh`, same check in `scripts/gate.sh`).

Left: a plain `cargo test` outside with-slot and gate, with such a marker above its `TMPDIR`, still fails the same tests; what made the two directories on 2026-11-19 was never found.

## Fix provenance

- **SHA:** `19902746ef8ca3ea2bf3540a484cb0b594aa52e1` (`experiments`)
- **patch-id:** `d1473734b3cadf09208951edf17f7c1884f76b7b`

## Closed

Verified 2026-12-17: with an empty .git above TMPDIR, 3 of 4 tests fail without the guard and 4 of 4 pass with it (scripts/with-slot.sh, 19902746e); the gate has the same check. Not done: what made the directories; a run outside with-slot and the gate.
