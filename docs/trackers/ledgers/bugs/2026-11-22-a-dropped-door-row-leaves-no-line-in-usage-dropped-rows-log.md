---
kind: entry
status: fixed
title: A dropped door row leaves no line in usage-dropped-rows.log
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: medium
status_since: 2026-11-22
unverified: 'RESOLVED: the loss was reproduced by a test that holds the lock past the busy timeout. Not re-measured: the loss rate in daily use.'
---

## Summary

When the MCP server's recorder cannot write a row, it appends one tab-separated line to `<home project>/.codescout/usage-dropped-rows.log`. When `codescout call` cannot write its row it prints one `WARN` line on stderr and nothing else, and `codescout py` discards stderr when the script succeeds. A door drop therefore leaves no trace that a probe reading the log can count, and drops happen whenever a writer holds the lock for more than 250 ms (the door's busy timeout).

## Symptom (Effect)

A door call that finds the write lock held for more than 250 ms returns an `Err` from `record_call`; `call_tool` (`src/cli/call.rs`) logs `tracing::warn!("the usage record of this call was not written: ...")` and the call answers as usual. No line reaches `usage-dropped-rows.log`. A probe that counts that file reports no drops while rows are being lost.

## Reproduction

Measured in the Task 4 wave 3 harness (`docs/research/2026-11-19-door-usage-measurement-3-the-lean-write-and-the-bounded-log.md`), not re-run for this file. To reproduce: in a project with an existing `.codescout/usage.db`, hold the write lock from another connection (`BEGIN IMMEDIATE;`) for longer than 250 ms, run `codescout call doc '{"action":"find","kind":"spec"}'`, then look for `.codescout/usage-dropped-rows.log`: it has no line for that call, and stderr carries the warning.

## Environment

Branch `feat/door-usage-20261118`. The server's writer is `UsageRecorder::note_dropped_row` in `src/usage/mod.rs`; the door's is `src/usage/door.rs::record_call`, called from `src/cli/call.rs::call_tool`.

## Root cause

`note_dropped_row` is a method of the server recorder and runs only on the server write path. The door (`record_call` in `src/usage/door.rs`) had no recorder, and its callers only printed a `WARN`. Measured by a test that held the lock for longer than 250 ms: `record_call` returned an `Err` and `usage-dropped-rows.log` had 0 lines.

## Evidence

Task 4 wave 3 (`docs/research/2026-11-19-door-usage-measurement-3-the-lean-write-and-the-bounded-log.md`), lean door under a lock holder, 250 ms busy timeout: a 1 s hold left 10 of 20 and 11 of 20 calls with no row (each reported as a warning on stderr), a 5 s hold left 5 of 10, and a 0.2 s hold left none (the door waited and wrote). Rows written plus rows lost equalled the calls in every series, so the loss is visible on stderr only. The second whole-branch review recorded the missing log line.

## Hypotheses tried

N/A. The gap follows from where `note_dropped_row` lives.

## Fix

`record_call` writes one line through `note_dropped_door_row` when its write returns an `Err`. `record_run` calls `record_call`, so `codescout py` and `box` get it too. The server and the door build the line with one function, `dropped_row_line` (`src/usage/mod.rs`), and the build with `build_label`. The door appends only to a `.codescout/` folder that exists, which it does when `usage.db` is there. The tool name carries the `call:` prefix. `record_call`'s body moved into a closure, so the diff is mostly reindentation.

## Tests added

`a_dropped_door_row_leaves_one_line_in_the_dropped_rows_log` in `src/usage/door.rs`: a lock held past 250 ms, one line with seven fields from `record_call` and one with `call:box` from `record_run`. A mutation that drops the call fails it. The existing `no_database_means_no_row_and_no_file` and `record_run_without_a_database_writes_nothing_and_creates_nothing` cover the no-directory rule.

## Workarounds

Count the `WARN ... was not written` lines on stderr of the door call, which `codescout py` discards on success; run the call with `codescout call` directly when drops matter.

## Resume

none. The `WARN` on stderr stays as the other sink.

## References

- `docs/research/2026-11-19-door-usage-measurement-3-the-lean-write-and-the-bounded-log.md` (lock holder series)
- `docs/trackers/ledgers/bugs/2026-11-22-concurrent-calls-that-carry-a-workspace-pin-leave-no-usage.md` (the server's log line)
- `src/usage/mod.rs` (`note_dropped_row`), `src/usage/door.rs`, `src/cli/call.rs`

## Fix provenance

- **SHA:** `1a17588e1` (`experiments`)
- **patch-id:** `6e0db039250d9842c7f53bfacd8b60520bfabfd0`
