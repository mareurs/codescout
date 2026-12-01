---
id: '171ecb0b8c6ffdf8'
kind: bug
status: mitigated
title: 'BUG: targeted cargo test fails under the ambient TMPDIR (a .git directory sits at its root), tests the gate runs green with its own TMPDIR'
tags:
- cluster/unclassified
closed: 2026-11-20
opened: 2026-11-19
severity: low
unverified: Targeted runs through with-slot.sh are protected and tested; the creator of the .git at the temp root, the code path of 12 of the 13 failing tests, and the three deferred review Minors are not established or not done.
---

# BUG: targeted cargo test fails under the ambient TMPDIR (a .git directory sits at its root), tests the gate runs green with its own TMPDIR

## Summary

A targeted `scripts/with-slot.sh cargo test --lib -- <filter>` uses the ambient `TMPDIR` of the shell, `/home/marius/.cache/cc-tmp`. Some tests fail there and pass under a clean `TMPDIR`. `./scripts/gate.sh` sets its own `TMPDIR` (a tmpfs directory) and is green on the same code. A red targeted run therefore says nothing about the code until the `TMPDIR` is ruled out. This has happened twice in two days and cost a diagnosis each time.

## Class fit

No class in the roster fits without forcing it. The nearest is a result whose meaning depends on an environment the reader cannot see, but here the tests do run and fail, and the failure names the files, not the environment. Filed `cluster/unclassified` until the root cause shows which class applies.

## Symptom (Effect)

- 2026-11-18: `cargo test --lib librarian` gave 23 failures in tests about symlinks, paths outside the root and "no git repository". A peer's `.git` at the temp root was the suspected cause. The same tests are green in the gate.
- 2026-11-18 (earlier note in memory `albert-feedback-state`): three `tools::grep` "outside a git repo" tests panic on their precondition under the ambient `TMPDIR`.
- 2026-11-19: `librarian::tools::artifact::tests::a_link_names_the_row_whose_file_it_wrote_for_each_rel_in_and_out_of_a_worktree` failed with `doc(link): cannot read `[[t]]`, so no link was recorded: `[[t]]`: No such file or directory (os error 2)`. Run again with `TMPDIR=/dev/shm/rq-tmp`, the same test and two new ones passed (3 of 3).

## Reproduction

Run any of the tests above with `scripts/with-slot.sh cargo test --lib -- <name>` from a shell whose `TMPDIR` is `/home/marius/.cache/cc-tmp`, then again with `TMPDIR=/dev/shm/rq-tmp` (create the directory first). The second run passes. Seen 3 times on 2026-11-18 and 2026-11-19, not run as a controlled A/B for the 23-test case.

## Environment

Linux, `TMPDIR=/home/marius/.cache/cc-tmp` (set for the Claude Code session), a directory with about 48,000 entries, many of them left-over test directories. `/home/marius/.cache/cc-tmp/.git` is an empty directory, modified 2026-11-19 10:17:20. `git -C /home/marius/.cache/cc-tmp rev-parse --show-toplevel` answers "not a git repository", so code that tests only whether `.git` exists takes it for a root and `git` does not.

## Root cause

Shown at the level of the variable, not of each test: an empty `.git` directory at the root of `TMPDIR` makes exactly the same 13 tests fail that fail under the ambient `TMPDIR`; without it all pass. For the artifact link test the mechanism is read in code (`lookup_git_root` in `src/librarian/current_project.rs:55-63` takes any ancestor whose `.git` `exists()`; `plan_relation_line` in `src/librarian/tools/link.rs` then reads a source file that the test never creates). The mechanism of the other 12 was not read. Who creates `/home/marius/.cache/cc-tmp/.git` is not known.

## Evidence

- 2026-11-19, a controlled A/B (session `9ba5c9a4`): `scripts/with-slot.sh cargo nextest run --no-fail-fast -p codescout --lib -E 'test(/^librarian::tools/) | test(/^server::schema_reads/)'`. With the ambient `TMPDIR`: 13 of 1902 tests failed (the artifact link test, three in `event_create`, six in `link_dir_tests` including `door_layout_table_round6`, `link::a_supersedes_link_reports_a_skipped_twin_too`, `reindex_response_reports_reclaimed_and_kept_escaping_rows`, `read_door_site_table`); the same 13 failed on `experiments` alone (`a16ba1442`, 13 of 1900). With `TMPDIR=/dev/shm/rq-tmp-delete` (an empty directory): 1902 of 1902 passed. Same code, same command, only `TMPDIR` changed. This does not say which test reads the `.git` at the temp root.

- The three failure texts above.
- `ls -ld /home/marius/.cache/cc-tmp/.git` and `git -C` output of 2026-11-19.
- The same tests green in `./scripts/gate.sh` (own `TMPDIR`), 2026-11-18 and 2026-11-19.

## Hypotheses tried

A second A/B, 2026-11-19 (session `9ba5c9a4`): `TMPDIR=/dev/shm/gitab-marked scripts/with-slot.sh cargo nextest run --no-fail-fast -p codescout --lib -E 'test(/^librarian::tools/) | test(/^server::schema_reads/)'`, a directory whose only content is an empty `.git`, gave 1891 passed and 13 failed of 1904. The 13 names equal the 13 of the ambient-`TMPDIR` run (artifact link test; 3 in `event_create`; 6 in `link_dir_tests`; `link::a_supersedes_link_reports_a_skipped_twin_too`; `reindex_response_reports_reclaimed_and_kept_escaping_rows`; `read_door_site_table`), and the earlier clean-`TMPDIR` run gave 1902 of 1902. So the one variable that separates a pass from 13 failures is an empty `.git` at the temp root. Only the artifact link test was read to find its mechanism; for the other 12 the shared variable is shown, their own code path is not. 2026-11-20 (session 22ef6ed8, from [[bug-fix-session-log:F-250]] of `bug-fix-session-log`): a 14th test, `cli::trackers::tests::a_project_that_is_not_a_git_repository_exits_2`, fails the same way, and its path is read: `project_roots` (`src/cli/trackers.rs`) calls `lookup_git_root`, which returns the directory holding the empty `.git`, and `git2::Repository::open` then fails with "the git repository cannot be opened" where the test expects "the project is not inside a git repository". A/B on the filter `a_project_that_is_not_a_git_repository_exits_2` with the `with-slot.sh` preflight off: a clean `TMPDIR` gave 3 of 3 passed; a directory holding only an empty `.git` gave 2 of 3, the failure being this test with that text (the two `hot_view` tests of the same name pass).

The first A/B (one test): `TMPDIR=/dev/shm/gitab-clean` gave 1 passed; `TMPDIR=/dev/shm/gitab-marked` gave 1 failed with `cannot read [[t]]`.

## Fix

Mitigated for targeted runs (2026-11-20), root cause not addressed. `scripts/with-slot.sh` now walks from the effective `${TMPDIR:-/tmp}` up to `/` as `scripts/gate.sh` does; when a `.git` or `.jj` is found it exports `TMPDIR=<base>/codescout-targeted-tmp-<uid>` (base `CODESCOUT_WITH_SLOT_TMP_BASE`, default `/dev/shm`) and prints one stderr line, then runs the command by `exec` as before. The directory is created `mkdir -m 700`; an existing one that is not mode 700, is a symlink, is not a directory or is not ours, an absent or unwritable base, a relative base, and a base that has a marker above it only warn and leave `TMPDIR` alone. `CODESCOUT_GATE_TMP_PREFLIGHT=off` skips it. `tests/gate-slot.sh` went from 481 to 535 cases, all passing; the mutants that drop `-m 700`, the `.jj` half, the absolute-path guard or invert the off switch are caught; the one that drops the symlink refusal is caught by its reason text only (the mode check refuses a link too). Review: Opus, Approved three times, one Important (relative base) fixed. `./scripts/gate.sh` green at `911cd9e92`; the later commit changes comments only.

Still open: the 13 tests stay fragile (each fails if a `.git` lies above its tempdir; only the artifact link test was read in code), the creator of `/home/marius/.cache/cc-tmp/.git` is unknown, and these review Minors were deferred: no free-space check on the `/dev/shm` base (a small `/dev/shm` could give ENOSPC), the directory is never swept so test leftovers build up in RAM, and the marker walk uses the physical path while `lookup_git_root` uses the logical one (`gate.sh` has the same gap).

## Fix provenance

- **SHA:** `19902746e` (`experiments`)
- **patch-id:** `d1473734b3ca`
- **SHA:** `f8080641c` (`experiments`)
- **patch-id:** `e6dbc9568f1e`
- **SHA:** `911cd9e92` (`experiments`)
- **patch-id:** `b2b25bf9fe5f`
- **SHA:** `3ce7b088f` (`experiments`)
- **patch-id:** `edaa5d415168`

## Tests added

None added in Rust. `tests/gate-slot.sh` gained 54 cases (481 to 535) for `with-slot.sh`; see `## Fix`.

## Workarounds

Targeted runs through `scripts/with-slot.sh` are covered. A test run that does not use it (a bare `cargo test`) still sees the ambient `TMPDIR`: set `TMPDIR=/dev/shm/<dir>` by hand.

## Resume

Open parts: (1) find who creates `/home/marius/.cache/cc-tmp/.git`: on 2026-11-20 08:50:53 (session 22ef6ed8) the empty directory was removed with `rmdir` and a polling watcher (0.25 s, up to 58 minutes, from 08:51) records the moment and the 60 newest processes if it returns; `inotifywait` is not installed and inotify gives no PID, so it names a moment, not a creator (it did not return in 58 min 20 s, 08:50:59 to 09:49:19, which does not show that nothing creates it); with the directory gone, `cli::trackers::tests::a_project_that_is_not_a_git_repository_exits_2` passes under the ambient `TMPDIR`; (2) read the other 12 tests' code paths, then decide whether to make them independent of a `.git` above their tempdir; (3) the three deferred Minors in `## Fix`. Same hazard as bug `3c5fa35d9d2754a7`, whose `unverified: STANDING` note named the `with-slot.sh` gap that this fix closes.

## References

- Memory `albert-feedback-state` (item 5 of "How to continue", item 4 of the 2026-11-18 note).
- `scripts/gate.sh` (sets its own `TMPDIR`).
