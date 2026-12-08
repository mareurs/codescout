---
kind: entry
status: open
title: cli_box two_skeleton_calls_at_once_leave_one_valid_skeleton failed once under full-suite load
anchors:
- tests/cli_box.rs sha256:56e63684031a4085af9b72f1b058e1cf52f2708dc06d4ac45d76665a802880bb
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: low
status_since: 2026-11-26
---

## Summary
The test `two_skeleton_calls_at_once_leave_one_valid_skeleton` in `tests/cli_box.rs` failed in one full-suite run of E7c-1 Task 7 and passed alone and in 10 of 10 repeats. The Opus review of that task read the diff and found that it touches neither the skeleton path nor the stub-writing code, so the flake predates the task. Not reproduced; cause unknown.

## Symptom
Not recorded verbatim. The implementer's report names the test and says the failure showed only in a full run under load.

## Reproduction
Not reproduced. Run `cargo test --test cli_box` as part of the full integration set under load (`cargo test --no-fail-fast --test '*'`).

## Root cause
Unknown. The test starts two `box` skeleton calls at once, so a timing race between the two processes is the first suspect, but nothing measured it.

## Evidence
Seen in E7c-1 Task 7 (branch `feat/e7b2-params-refusal-20261125`, 2026-11-26). A sibling flake of the same suite, `a_root_verb_runs_through_py_with_the_project_and_no_box_variables` ("Text file busy"), already has bug `2026-11-22-a-cli-boxes-run-verb-test-failed-twice-in-about-30-runs`.

## Fix
None.

## Tests added
None.

## Resume
Capture the failure text on the next occurrence and set `last_observed`; if it stays unseen for a month, close it `zombie` per the readme.
