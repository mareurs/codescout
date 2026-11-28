---
kind: entry
status: open
title: Concurrent doc CLI reads can return DatabaseBusy opening the derived index
anchors:
- tests/cli_call.rs sha256:cf666b4290b8d62932e5645f776fc7e669daa215ac19c6bfd03afeb762d73538
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
status_since: 2026-11-28
---

## Summary

Eight simultaneous `codescout call doc get` processes can return exit 1 even though the derived catalog was populated before the reads. The failure is in opening the derived index, before the usage-row assertion.

## Symptom

The failed child prints JSON with `"ok": false` and `"the derived index of this checkout cannot be opened: .codescout/derived.db cannot be opened: DatabaseBusy"`. Its stderr was empty.

## Reproduction

The full gate on 1004c8e674591f89970f78d180cd1ae60619db14, based on 9f912bdd9d85c228715f2dbbf46a39fe5d538ae1, failed the default lane's `eight_doors_at_once_answer_and_every_row_is_written_or_reported`. An earlier full gate also failed the same test. To see the text, temporarily print failed child stdout/stderr at the status assertion, then run `cargo nextest run --test cli_call --stress-count 30 --no-fail-fast -E 'test(eight_doors_at_once_answer_and_every_row_is_written_or_reported)'` in a leased build slot.

## Root cause

Observed: the derived index open returned `DatabaseBusy`. The competing operation and whether the open path should retry are unverified. The worktree changes do not touch the tested doc CLI or derived index code.

## Evidence

The diagnostic stress run completed 30 iterations, with 29 passes and one failure at iteration 13. The temporary diagnostic assertion was removed after collection.

## Resume

Trace the concurrent derived-index open path and determine which initialization or refresh operation owns the lock.
