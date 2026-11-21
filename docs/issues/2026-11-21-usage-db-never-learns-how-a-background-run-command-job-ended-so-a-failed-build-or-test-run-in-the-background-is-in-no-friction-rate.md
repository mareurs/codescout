---
status: open
opened: 2026-11-21
closed:
severity: medium
owner: marius
related: []
tags:
- cluster/record-asserts-an-unchecked-completion
kind: bug
unverified: 'whether a later call that names the @bg_N handle carries the job exit in its result, and whether any usage.db row records it; neither was run'
---

# BUG: usage.db never learns how a background run_command job ended, so a failed build or test run in the background is in no friction rate

## Summary

A `run_command` call with `run_in_background=true` writes one `tool_calls` row when the tool returns the `@bg_N` handle. The job ends later. The server observes the end, writes the exit code to a job record file, and never writes it to `usage.db`. The row keeps `outcome='success'` and an empty `command_exit` for good. Builds, test runs and `gate.sh` are the commands the repository tells agents to run in the background, so the commands that fail most expensively are the ones no failure rate can see.

## Class fit

The row records that a background run started and reads `success`, while the completion it stands for was never checked against the row. It differs from the other members of the class: those are text that claims a step is done, while this one is an honest start row that nothing ever amends, so a reader takes its silence for a pass.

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

1. **Hypothesis:** the exit of a background job reaches `usage.db` through the call that later reads the handle. **Test:** read `result_facts`. **Verdict:** open. It takes the top-level `exit_code` of that call's own result, which for a `tail @bg_N` call would be the exit of `tail`, not of the job. Not run: the shape of a status response after the job ended was not read (while running it carries `jobs: [{handle, state, command}]` and no `exit_code`).

## Fix

Not started. Two candidates, none chosen:

- The supervisor writes the exit to `usage.db` when the job ends: a second row of its own, or an update of the start row. The update needs the row id, or a key that both rows share (`tool_use_id` is a column), and the supervisor needs a handle to the usage recorder, which it does not hold today.
- The first call that names the handle after the end records the job's exit from the job state in its result. It misses a job nobody asks about afterwards, which is the case the wake hook covers.

## Tests added

N/A. No fix yet.

## Workarounds

- Read the probe's `background start` count as the number of runs whose result `usage.db` cannot judge. Treat every failure rate as a floor.
- For a background gate or build, read the end from the wake message or from the buffer: `tail -1 @bg_N`.

## Resume

Decide between the two candidates under Fix. For the first one, read `inner.rs` around line 203 and find how the server writes a row (`record_call` in `src/usage/door.rs` is the door's lean writer); then extend the test at `src/usage/mod.rs:922`, which today pins the absence. Re-run `scripts/friction-probe.py --days 8` and check that `background start` in `no_exit_by_cause` shrinks.

## References

- `docs/trackers/ledgers/frictions/2026-11-10-run-command-timeouts-and-failing-commands-are-recorded-as.md` — `FR-2`, the measurement problem this gap limits.
- `scripts/friction-probe.py` — `command_failures`, which names the cause of each row with no exit (commit `e1d1d49af`).
- `docs/issues/2026-11-21-memory-reviewed-re-hashes-every-anchor-of-a-topic-and-answers-ok-without-naming-the-ones-that-had-changed.md` — another record that reads `ok` without having checked.
