---
kind: entry
status: fixed
title: usage.db never learns how a background run_command job ended, so a failed build or test run in the background is in no friction rate
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: medium
status_since: 2026-11-22
unverified: 'CLEARED: no later call that names the handle is needed. The supervisor reports the job end itself (src/usage/job_ends.rs), and no usage.db statement wrote an exit before this fix (the search for UPDATE tool_calls found two unrelated ones).'
---

## Summary

A `run_command` call with `run_in_background=true` writes one `tool_calls` row when the tool returns the `@bg_N` handle. The job ends later. The server observes the end, writes the exit code to a job record file, and never writes it to `usage.db`. The row keeps `outcome='success'` and an empty `command_exit` for good. Builds, test runs and `gate.sh` are the commands the repository tells agents to run in the background, so the commands that fail most expensively are the ones no failure rate can see.

## Symptom (Effect)

`scripts/friction-probe.py --days 8` on 2026-11-21, section "run_command failures recorded as success":

```
from the result-fact columns: recorded 16524 of 17394   failed: 1018 (6.2%)
rows with no exit, by cause: background start 626, pending_ack refusal 154,
  server without the columns (older build) 89, input or output not recorded 1
```

626 of the 17,394 success rows are background starts. In the same window no background-start row carries a `command_exit` (a query for `run_in_background=1` rows with `command_exit` not NULL, `claude-code` client, from 2026-11-13, returned 0). The 6.2% therefore describes foreground commands only.

## Reproduction

1. Run `run_command` with `run_in_background=true` and a command that exits non-zero, for example `sh -c 'exit 7'`.
2. Wait for the end. Read `usage.db`: the row of the call has `outcome='success'`, `command_exit` NULL, `command_timed_out` NULL.
3. Read the job record file named in the start result (`record` key): it holds `state` and `exit_code` 7.

Steps 1 to 3 were not run as one session. The start-row facts come from the probe query above; the record's fields come from the code read below.

## Environment

Branch `experiments`, HEAD `e1d1d49af`, 2026-11-21. Window of the probe run: the last 8 days of the shared checkout's `usage.db`.

## Root cause

The call returns before the command ends, so its row cannot hold the exit. `result_facts` (`src/usage/mod.rs`, the assignment at line 555) reads `exit_code` from the first text block of the call's result, and its doc comment says a background start leaves the field `None`. A test at `src/usage/mod.rs:922-926` pins `(command_exit, command_timed_out) == (None, None)` for a background start. The comment at `src/usage/db.rs:244` says the same of `observed_changed`.

The end is observed elsewhere. In `src/tools/run_command/inner.rs` a supervisor task is spawned with `tokio::spawn` and outlives the call. After `child.wait()` it calls `record.finish(&state)` (line 203), writes the final `JobRecord` and calls `buffer.set_job_state`. `JobRecord` (`src/tools/job_record.rs:78-97`) has `state`, `exit_code` and `finished_at`. Nothing in that task touches the usage recorder. A search of `src/` for `UPDATE tool_calls` finds two statements, a `project_root` backfill (`src/usage/db.rs:1452`) and an `err_family` fill (`src/usage/db.rs:1508`), and neither writes an exit.

The record does not last. `remove_if_delivered` (`src/tools/job_record.rs:248`) deletes it once its outcome has been delivered, and a finished record older than `RECORD_MAX_AGE`, seven days, is swept.

Code read 2026-11-21 at the lines cited. The start-row figures come from the probe run above.

## Evidence

The probe output above, the lines of `inner.rs`, `job_record.rs` and `usage/mod.rs` cited, and the search for `UPDATE tool_calls`. The friction entry `FR-2` (`docs/trackers/ledgers/frictions/2026-11-10-run-command-timeouts-and-failing-commands-are-recorded-as.md`) names the same gap in prose and calls its 6.2% a floor.

## Hypotheses tried

1. **Hypothesis:** the exit of a background job reaches `usage.db` through the call that later reads the handle. **Test:** read `result_facts` and the status response. **Verdict:** not the route. `result_facts` takes the top-level `exit_code` of that later call's own result, which for `tail @bg_N` is the exit of `tail`; and a job nobody asks about afterwards would stay unrecorded. The fix does not use it.
2. **Hypothesis:** an `UPDATE` of the start row by the supervisor is enough. **Test:** read the order of the two writes. **Verdict:** refuted: `sh -c 'exit 7'` ends in milliseconds, before the recorder has inserted the row, so the `UPDATE` would find no row. The fix lets the writer that comes second do the update.

## Fix

Committed in `2b9612324`. New module `src/usage/job_ends.rs`: one map, under one lock, keyed by the job record path that the start result names as `record`. The recorder (`write_content`) hands it the row id after it inserts the row of a background start (`result_facts` reads `command_job` from the result when `output_id` starts with `@bg_`). The supervisor task in `spawn_background_command` hands it the job's exit code when `child.wait()` returns, after `set_job_state`. Whichever writer comes second writes `command_exit` into the row, only where it is NULL; the supervisor opens the database as the door does (`open_db_door`), so a project without a `usage.db` gets none. A job killed by a signal has no exit code and writes nothing. The map holds at most 256 keys, oldest dropped first. A job that ends after the server has stopped is not recorded, and its row keeps `command_exit` NULL ("not recorded", never "passed").

## Tests added

- `usage::job_ends::tests`: an end that comes first is applied when the row arrives; a row that comes first is applied when the end arrives; a job without an exit code writes nothing in either order; keys do not cross; the map forgets its oldest key past the cap; the exit is written only into a row that has none.
- `usage::content_tests::a_background_starts_row_gets_the_exit_whichever_comes_first`: the recorder's half, both orders, through `record_content`.
- `usage::content_tests::result_facts_names_the_job_a_background_start_began`.
- `tools::run_command::tests::a_background_job_reports_its_end_to_the_usage_recorder_under_its_record_key`: the supervisor's half, with a real background job.

Four mutants each turned at least one test red: the supervisor's report removed, the recorder's hand-over removed, `AND command_exit IS NULL` removed, the end-first branch emptied. The full `--lib` suite passed (11,844), `clippy --lib -D warnings` was clean. Not run: a live check on a rebuilt server, and `./scripts/gate.sh`.

## Workarounds

- Read the probe's `background start` count as the number of runs whose result `usage.db` cannot judge. Treat every failure rate as a floor.
- For a background gate or build, read the end from the wake message or from the buffer: `tail -1 @bg_N`.

## Resume

Nothing open in the code. When a server runs build `2b9612324`, run `scripts/friction-probe.py --days 1` and check that `background start` in `no_exit_by_cause` shrinks and that a failed background `gate.sh` shows in the failure rate.

## References

- `docs/trackers/ledgers/frictions/2026-11-10-run-command-timeouts-and-failing-commands-are-recorded-as.md` — `FR-2`, the measurement problem this gap limits.
- `scripts/friction-probe.py` — `command_failures`, which names the cause of each row with no exit (commit `e1d1d49af`).
- `docs/trackers/ledgers/bugs/2026-11-22-memory-action-reviewed-re-hashes-every-anchor-of-a-topic-and.md` — another record that reads `ok` without having checked.

## Fix provenance

- **SHA:** `2b9612324ad46fe7b530a35de350f5816df890a0` (`experiments`)
- **patch-id:** `46171494e64c84058a6f9f76b3526f0d0c9d1129`
