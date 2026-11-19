---
id: '171ecb0b8c6ffdf8'
kind: bug
status: open
title: 'BUG: targeted cargo test fails under the ambient TMPDIR (a .git directory sits at its root), tests the gate runs green with its own TMPDIR'
tags:
- cluster/unclassified
opened: 2026-11-19
severity: low
unverified: 'Root cause not established: which tests read the `.git` at the temp root, and who creates it, were not measured. The 2026-11-19 failure (`a_link_names_the_row_whose_file_it_wrote_...`) was not tied to the `.git` directory.'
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

Not established. Observed: an empty `.git` directory at the root of the ambient `TMPDIR`, and a modification time of today, so something creates or touches it. A grep of `src`, `tests`, `scripts` and `crates` for a join of the temp directory with `.git` found nothing. For the 2026-11-19 test the failing step is a link-text read of `[[t]]`, which is not obviously about `.git`.

## Evidence

- 2026-11-19, a controlled A/B (session `9ba5c9a4`): `scripts/with-slot.sh cargo nextest run --no-fail-fast -p codescout --lib -E 'test(/^librarian::tools/) | test(/^server::schema_reads/)'`. With the ambient `TMPDIR`: 13 of 1902 tests failed (the artifact link test, three in `event_create`, six in `link_dir_tests` including `door_layout_table_round6`, `link::a_supersedes_link_reports_a_skipped_twin_too`, `reindex_response_reports_reclaimed_and_kept_escaping_rows`, `read_door_site_table`); the same 13 failed on `experiments` alone (`a16ba1442`, 13 of 1900). With `TMPDIR=/dev/shm/rq-tmp-delete` (an empty directory): 1902 of 1902 passed. Same code, same command, only `TMPDIR` changed. This does not say which test reads the `.git` at the temp root.

- The three failure texts above.
- `ls -ld /home/marius/.cache/cc-tmp/.git` and `git -C` output of 2026-11-19.
- The same tests green in `./scripts/gate.sh` (own `TMPDIR`), 2026-11-18 and 2026-11-19.

## Hypotheses tried

None beyond the grep above.

## Fix

Open. Options: make the tests build their own root (a tempdir that holds its own `.git` marker or none) instead of reading the ambient one; make `scripts/with-slot.sh` set a clean `TMPDIR` as the gate does, so a targeted run matches the gate; or both.

## Tests added

N/A: not fixed.

## Workarounds

Run targeted tests with a clean `TMPDIR`: `TMPDIR=/dev/shm/<dir> scripts/with-slot.sh cargo test --lib -- <filter>`. Treat a red targeted run as unproven until it also fails there or in the gate.

## Resume

Find who creates `/home/marius/.cache/cc-tmp/.git` (watch it with `inotifywait`, or bisect by running test groups and checking its mtime). Then decide between fixing the tests and giving `with-slot.sh` a clean `TMPDIR`. The same decision may cover the `tools::grep` "outside a git repo" tests.

## References

- Memory `albert-feedback-state` (item 5 of "How to continue", item 4 of the 2026-11-18 note).
- `scripts/gate.sh` (sets its own `TMPDIR`).
