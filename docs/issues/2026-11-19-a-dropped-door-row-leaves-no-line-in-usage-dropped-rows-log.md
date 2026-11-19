---
kind: bug
status: open
title: A dropped door row leaves no line in usage-dropped-rows.log
tags:
- cluster/selector-narrower-than-its-population
opened: 2026-11-19
severity: medium
unverified: Not fixed and no test exists; the loss rate at a 250 ms busy timeout was measured with a lock holder in a harness, not in daily use.
---

# BUG: A dropped door row leaves no line in usage-dropped-rows.log

## Summary

When the MCP server's recorder cannot write a row, it appends one tab-separated line to `<home project>/.codescout/usage-dropped-rows.log`. When `codescout call` cannot write its row it prints one `WARN` line on stderr and nothing else, and `codescout py` discards stderr when the script succeeds. A door drop therefore leaves no trace that a probe reading the log can count, and drops happen whenever a writer holds the lock for more than 250 ms (the door's busy timeout).

## Class fit

The cluster `selector-narrower-than-its-population` is a selector that names a population wider than the set it picks. The drop log is the selector for "usage rows that were lost": its name and its doc say so, and its readers (the probe that counts drops) treat it as the whole population. Since the door became a second writer the population holds server drops and door drops, and the log picks only the first. It differs from the class's other members in that the narrowing is not in a query: it is in which writer calls the function that appends to the file.

## Symptom (Effect)

A door call that finds the write lock held for more than 250 ms returns an `Err` from `record_call`; `call_tool` (`src/cli/call.rs`) logs `tracing::warn!("the usage record of this call was not written: ...")` and the call answers as usual. No line reaches `usage-dropped-rows.log`. A probe that counts that file reports no drops while rows are being lost.

## Reproduction

Measured in the Task 4 wave 3 harness (`docs/research/2026-11-19-door-usage-measurement-3-the-lean-write-and-the-bounded-log.md`), not re-run for this file. To reproduce: in a project with an existing `.codescout/usage.db`, hold the write lock from another connection (`BEGIN IMMEDIATE;`) for longer than 250 ms, run `codescout call doc '{"action":"find","kind":"spec"}'`, then look for `.codescout/usage-dropped-rows.log`: it has no line for that call, and stderr carries the warning.

## Environment

Branch `feat/door-usage-20261118`. The server's writer is `UsageRecorder::note_dropped_row` in `src/usage/mod.rs`; the door's is `src/usage/door.rs::record_call`, called from `src/cli/call.rs::call_tool`.

## Root cause

`note_dropped_row` is a method of the server's `UsageRecorder` and runs only on the server's write path (it needs `self.agent.project_root()`). The door has no recorder and no agent, and its error path only logs. Nothing in the door builds or appends the log line.

## Evidence

Task 4 wave 3 (`docs/research/2026-11-19-door-usage-measurement-3-the-lean-write-and-the-bounded-log.md`), lean door under a lock holder, 250 ms busy timeout: a 1 s hold left 10 of 20 and 11 of 20 calls with no row (each reported as a warning on stderr), a 5 s hold left 5 of 10, and a 0.2 s hold left none (the door waited and wrote). Rows written plus rows lost equalled the calls in every series, so the loss is visible on stderr only. The second whole-branch review recorded the missing log line.

## Hypotheses tried

N/A. The gap follows from where `note_dropped_row` lives.

## Fix

Append the same tab-separated line from the door when `record_call` returns an `Err`, only when `<db root>/.codescout/` already exists (the door never creates a directory). Share the line builder with `note_dropped_row` so the two writers cannot drift: a free function that takes `started_at`, tool, pin, the error chain, the pid, the build and `wait_ms` and returns the line. The door's tool name carries the `call:` prefix, which tells a reader which writer dropped the row.

Not fixed yet; no fix commit.

## Tests added

None yet. A fix needs a test that holds the lock beyond 250 ms, runs a door call and asserts that one line with the `call:` tool name lands in `usage-dropped-rows.log`, and a second that asserts no `.codescout/` is created in a project that has none.

## Workarounds

Count the `WARN ... was not written` lines on stderr of the door call, which `codescout py` discards on success; run the call with `codescout call` directly when drops matter.

## Resume

Start at `src/usage/mod.rs` (`note_dropped_row`, the line format), factor out the builder, then call it from `call_tool`'s `Err` branch in `src/cli/call.rs` or from `record_call`. Run `cargo test --lib usage::` and `cargo test --test cli_call`.

## References

- `docs/research/2026-11-19-door-usage-measurement-3-the-lean-write-and-the-bounded-log.md` (lock holder series)
- `docs/issues/2026-11-09-concurrent-pinned-calls-leave-no-usage-row.md` (the server's log line)
- `src/usage/mod.rs` (`note_dropped_row`), `src/usage/door.rs`, `src/cli/call.rs`
