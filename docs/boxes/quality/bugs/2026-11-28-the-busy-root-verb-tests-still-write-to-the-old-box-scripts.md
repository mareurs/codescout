---
kind: entry
status: fixed
title: The busy root-verb tests still write to the old box scripts directory
anchors:
- src/cli/boxes/run_verb.rs sha256:bf0d6553e28438a9bdba32311fb6cf0629304457bd84345d7a0037ef9c57d5a5
closed: 2026-11-28
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
- '2026-11-28 open -> landed codescout:anonymous'
- '2026-11-28 landed -> fixed codescout:anonymous'
status_since: 2026-11-28
---

## Summary

The two root-verb spawn retry tests fail before reaching the retry code, leaving the gate red on a fresh checkout after the box script migration.

## Symptom

Both tests panic at the fixture write with `Os { code: 2, kind: NotFound, message: "No such file or directory" }`.

## Reproduction

Run the lean lane of `./scripts/gate.sh --check` on the candidate a775b0363be372805a9f4adfd89a64734fe5071e, based on e5ca4843df990bda5c9b9128495ab2d7a4ee7f08. The entire fixture source has identical bytes in that base and candidate. It is exercised by tests `a_script_still_open_for_writing_is_run_once_it_is_closed` and `a_script_that_stays_busy_is_reported_as_not_runnable`.

## Root cause

`busy_stub` writes `.codescout/box/scripts/top.py` without creating the directory. The migrated root-verb dispatcher resolves `docs/boxes/scripts/top.py`; the working sibling fixtures create that parent before writing.

## Evidence

The lean lane ran 14,570 tests and failed only these two at `src/cli/boxes/run_verb.rs:1255`; no busy-process assertion was reached.

## Fix

Create the migrated root-verb directory in `busy_stub` and write the fixture there. Keep both existing retry assertions.

## Tests added

Existing retry tests cover both success after a writer closes and the bounded busy error.

## Resume

Run the two fixture consumers and rerun the full gate before fast-forward.

## Fix provenance

- **SHA:** `c1c85439094fdd92bc269199db2e62170aa612ae` (`experiments`)
- **patch-id:** `8c340d948b84da898f7db3c9dc282c57f8b7d981`

## Closed

The shared fixture creates the root scripts directory and writes its test verb in the location used by the migrated dispatcher. Both retry tests passed in the targeted run and in both Rust lanes of the full integration gate. Fast-forwarded into experiments at c1c85439094fdd92bc269199db2e62170aa612ae.
