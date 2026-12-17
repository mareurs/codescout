---
kind: entry
status: taken
title: cli_box two_skeleton_calls_at_once_leave_one_valid_skeleton failed once under full-suite load
anchors:
- tests/cli_box.rs sha256:56e63684031a4085af9b72f1b058e1cf52f2708dc06d4ac45d76665a802880bb
claimed_by: claude-session-2026-12-17-triage
created: 2026-11-26
entry_kind: bug
last_observed: 2026-12-14
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-14 edited:last_observed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-17 open -> taken codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
- '2026-12-17 edited:claimed_by codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
---

## Summary
The test `two_skeleton_calls_at_once_leave_one_valid_skeleton` in `tests/cli_box.rs` failed in one full-suite run of E7c-1 Task 7 and passed alone and in 10 of 10 repeats. The Opus review of that task read the diff and found that it touches neither the skeleton path nor the stub-writing code, so the flake predates the task. Not reproduced; cause unknown.

## Symptom
Seen again 2026-12-14 in the first `cargo nextest` lane of a gate on `dfaf20e05` (14050 tests, one failed; the second lane, 14163 tests, passed). Verbatim, `tests/cli_box.rs:12871`: `the loser says nothing about a refusal:` followed by the output of ONE call, whose last three lines are `skeleton: made .codescout/harness.md`, `skeleton: git add .codescout/harness.md`, `skeleton: the root ledger was not made: write lock held by codescout-cli call doc.create`.

## Reproduction
Not reproduced by repetition: 150 runs of the one test, each under 64 busy `yes` processes (CPU load, 64 cores), gave 150 passes (2026-12-14, `1f0d5553e`). CPU load alone is not the trigger. Both failures came in a full nextest run, where other tests run at the same time.

## Root cause
Probable, from the code and the verbatim text; not proven by instrumentation. In `src/cli/boxes/skeleton.rs` (the match around line 185), a refused root-ledger make is read as "the other call made it" only when `root_ledger_is_missing` is false. If the other call holds the project write lock and has not yet written the ledger, the ledger is still missing, so this call prints `the root ledger was not made: write lock held by …` although the other call is about to make it. The unit test next to it covers only the case in which the ledger already exists when the refusal is read. The window is the time between the lock and the write, so a slow machine or a busy full run widens it.

## Evidence
Seen in E7c-1 Task 7 (branch `feat/e7b2-params-refusal-20261125`, 2026-11-26). A sibling flake of the same suite, `a_root_verb_runs_through_py_with_the_project_and_no_box_variables` ("Text file busy"), already has bug `2026-11-22-a-cli-boxes-run-verb-test-failed-twice-in-about-30-runs`.

## Fix
None. Options, not chosen: wait for the lock, then read the ledger again before the refusal is printed; or read "write lock held" as "another call is making it" and print no line; or let the test accept the line when the final `check` has no findings. The first two change what an agent reads, so they need the owner of `skeleton.rs`.

## Tests added
None.

## Resume
Capture the failure text on the next occurrence and set `last_observed`; if it stays unseen for a month, close it `zombie` per the readme.
