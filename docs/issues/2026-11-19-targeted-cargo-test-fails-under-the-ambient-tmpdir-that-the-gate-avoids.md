---
id: '171ecb0b8c6ffdf8'
kind: bug
status: investigating
title: 'BUG: targeted cargo test fails under the ambient TMPDIR (a .git directory sits at its root), tests the gate runs green with its own TMPDIR'
tags:
- cluster/unclassified
opened: 2026-11-19
severity: low
unverified: The cause is shown at the level of the variable (an empty `.git` at the temp root reproduces the same 13 failures; none without it) and in code for one test. The mechanism of the other 12 tests and the creator of `/home/marius/.cache/cc-tmp/.git` are not established.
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

A second A/B, 2026-11-19 (session `9ba5c9a4`): `TMPDIR=/dev/shm/gitab-marked scripts/with-slot.sh cargo nextest run --no-fail-fast -p codescout --lib -E 'test(/^librarian::tools/) | test(/^server::schema_reads/)'`, a directory whose only content is an empty `.git`, gave 1891 passed and 13 failed of 1904. The 13 names equal the 13 of the ambient-`TMPDIR` run (artifact link test; 3 in `event_create`; 6 in `link_dir_tests`; `link::a_supersedes_link_reports_a_skipped_twin_too`; `reindex_response_reports_reclaimed_and_kept_escaping_rows`; `read_door_site_table`), and the earlier clean-`TMPDIR` run gave 1902 of 1902. So the one variable that separates a pass from 13 failures is an empty `.git` at the temp root. Only the artifact link test was read to find its mechanism; for the other 12 the shared variable is shown, their own code path is not.

The first A/B (one test): `TMPDIR=/dev/shm/gitab-clean` gave 1 passed; `TMPDIR=/dev/shm/gitab-marked` gave 1 failed with `cannot read [[t]]`.

## Fix

Open. Options: make the tests build their own root (a tempdir that holds its own `.git` marker or none) instead of reading the ambient one; make `scripts/with-slot.sh` set a clean `TMPDIR` as the gate does, so a targeted run matches the gate; or both.

## Tests added

N/A: not fixed.

## Workarounds

Run targeted tests with a clean `TMPDIR`: `TMPDIR=/dev/shm/<dir> scripts/with-slot.sh cargo test --lib -- <filter>`. Treat a red targeted run as unproven until it also fails there or in the gate.

## Resume

Decide the fix with the operator; the evidence favours (b). (a) Fix the 13 tests one by one so that none depends on a `.git` above its tempdir (each needs its mechanism read first). (b) `scripts/with-slot.sh` sets a clean `TMPDIR` as `scripts/gate.sh` does, so a targeted run matches the gate. Option (b) does not make the tests robust: the gate stays green only because its `TMPDIR` has no `.git`. Also open: who creates `/home/marius/.cache/cc-tmp/.git` (`inotifywait` on it).

## References

- Memory `albert-feedback-state` (item 5 of "How to continue", item 4 of the 2026-11-18 note).
- `scripts/gate.sh` (sets its own `TMPDIR`).
