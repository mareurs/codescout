---
id: '171ecb0b8c6ffdf8'
kind: bug
status: investigating
title: 'BUG: targeted cargo test fails under the ambient TMPDIR (a .git directory sits at its root), tests the gate runs green with its own TMPDIR'
tags:
- cluster/unclassified
opened: 2026-11-19
severity: low
unverified: The cause is shown for one test (the artifact link test) by an A/B on the presence of an empty `.git` at the temp root. The other 12 failures of the earlier A/B and the creator of `/home/marius/.cache/cc-tmp/.git` are not established.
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

Established for one test, not for the other twelve (2026-11-19). `lookup_git_root` (`src/librarian/current_project.rs:55-63`) walks up the ancestors and returns the first one where `.git` `exists()`, an empty directory included. `plan_relation_line` (`src/librarian/tools/link.rs`, near the call to `lookup_git_root`) skips the relation line when no git root is found, and otherwise reads the source document. The test `a_link_names_the_row_whose_file_it_wrote_for_each_rel_in_and_out_of_a_worktree` (`src/librarian/tools/artifact.rs:782`) never creates its source file `docs/trackers/t.md`, so it passes only when no `.git` lies above its tempdir. Under the ambient `TMPDIR`, `/home/marius/.cache/cc-tmp/.git` (an empty directory, so `git` does not call it a repository but `exists()` does) is found, the source is read and `cannot read [[t]]: No such file or directory` follows. Who creates that `.git` is not known.

## Evidence

- 2026-11-19, a controlled A/B (session `9ba5c9a4`): `scripts/with-slot.sh cargo nextest run --no-fail-fast -p codescout --lib -E 'test(/^librarian::tools/) | test(/^server::schema_reads/)'`. With the ambient `TMPDIR`: 13 of 1902 tests failed (the artifact link test, three in `event_create`, six in `link_dir_tests` including `door_layout_table_round6`, `link::a_supersedes_link_reports_a_skipped_twin_too`, `reindex_response_reports_reclaimed_and_kept_escaping_rows`, `read_door_site_table`); the same 13 failed on `experiments` alone (`a16ba1442`, 13 of 1900). With `TMPDIR=/dev/shm/rq-tmp-delete` (an empty directory): 1902 of 1902 passed. Same code, same command, only `TMPDIR` changed. This does not say which test reads the `.git` at the temp root.

- The three failure texts above.
- `ls -ld /home/marius/.cache/cc-tmp/.git` and `git -C` output of 2026-11-19.
- The same tests green in `./scripts/gate.sh` (own `TMPDIR`), 2026-11-18 and 2026-11-19.

## Hypotheses tried

A/B on one variable, 2026-11-19 (session `9ba5c9a4`), same command and code: `TMPDIR=/dev/shm/gitab-clean scripts/with-slot.sh cargo test -p codescout --lib -- a_link_names_the_row_whose_file_it_wrote` gave 1 passed; the same command with `TMPDIR=/dev/shm/gitab-marked`, a directory that holds an empty `.git`, gave 1 failed with the error above. The ambient `TMPDIR` gave the same failure. This ties the failure of that one test to the `.git` at the temp root. It does not show that the other 12 failures of the earlier A/B have this cause.

## Fix

Open. Options: make the tests build their own root (a tempdir that holds its own `.git` marker or none) instead of reading the ambient one; make `scripts/with-slot.sh` set a clean `TMPDIR` as the gate does, so a targeted run matches the gate; or both.

## Tests added

N/A: not fixed.

## Workarounds

Run targeted tests with a clean `TMPDIR`: `TMPDIR=/dev/shm/<dir> scripts/with-slot.sh cargo test --lib -- <filter>`. Treat a red targeted run as unproven until it also fails there or in the gate.

## Resume

Decide the fix with the operator. Options: (a) the test creates its source file, or the tests that need "no git repository" put a `.git`-free root under their own control; (b) `scripts/with-slot.sh` sets a clean `TMPDIR` as `scripts/gate.sh` does, which fixes every test of this kind at once and makes a targeted run match the gate. Before fixing, run the other 12 failing tests of the earlier A/B under `gitab-marked` to see if they have the same cause. Who creates `/home/marius/.cache/cc-tmp/.git` is still open (`inotifywait` on it).

## References

- Memory `albert-feedback-state` (item 5 of "How to continue", item 4 of the 2026-11-18 note).
- `scripts/gate.sh` (sets its own `TMPDIR`).
