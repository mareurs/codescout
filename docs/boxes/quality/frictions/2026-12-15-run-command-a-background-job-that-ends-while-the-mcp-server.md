---
kind: entry
status: fixed-verified
title: 'run_command: a background job that ends while the MCP server restarts loses its handle and its exit code'
closed: 2026-12-25
created: 2026-12-15
entry_kind: friction
friction_kind: other
log:
- '2026-12-15 inbox created codescout:0156d842-1900-4c26-aa21-990727c3e47e'
- '2026-12-20 inbox -> fixing codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
- '2026-12-25 fixing -> fixed-verified codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
session: 0156d842-1900-4c26-aa21-990727c3e47e
severity: low
status_since: 2026-12-25
tool: run_command
---

**What happened:** I started `./scripts/gate.sh` with `run_in_background=true`. During the job the server restarted (`/reload-plugins`). `run_command("tail @bg_0000001c")` answered `background job ref not found`. The later wake said the handle "is no longer valid and may now name a different job" and "its exit code is unknown".

**What I did:** The job had redirected its output to a file in the scratchpad, so I read the gate summary from that file (`GATE EXITS -> FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0`). Without the redirect, the result of a 16-minute gate would have been lost and I would have run it again.

**Cost:** two calls to learn that the handle was gone, and one to find the file.

**Wanted:** the hint of the expired handle already names the pid and the log path. It should also say the exit code is in the log or record when the job finished, or record it at exit even when the server is gone.

## Now

Seen again 2026-12-20, after a reboot and restore of the machine: the gate job `@bg_0000001a` (about 12 minutes in) was gone, and `run_command("tail @bg_0000001a")` answered `background job ref not found` with the plain hint ("Buffer refs expire when the session resets. Re-run the original command"). The hint named no pid and no log. Before the reboot the record of that job was `/home/marius/.cache/cc-tmp/codescout-bg/490315-10906c7d-bg_0000001a.json`; after it, that directory does not exist and the new server writes its records under `/tmp/codescout-bg/`. I re-ran the job.

Read from the code, 2026-12-20 (HEAD `e2068db13`):
- `expired_background_hint` (`src/tools/output_buffer.rs`) names a job only when `orphaned_running_jobs` (`src/tools/job_record.rs:192`) returns it. That function lists a record only when its state is `running`, its server is gone **and its job pid is alive**.
- `JobRecord::finish` (line 142) is the one place that writes `exited`, and it runs inside the server. A job that ends while no server runs keeps the state `running` with a dead pid. The test `orphaned_running_jobs_lists_only_a_running_job_of_a_dead_server` pins this as intended ("a dead job is dead", record `e`).
- `sweep_stale` (line 358) then removes that record and unlinks its log once the record is older than `max_age`.

So the gap this entry names is real: the case the hint covers is "the job still runs". The case "the job ended while the server was gone" gets the plain hint, though the log still holds the output. The change that fits: list a `running` record of a dead server whose job pid is dead too, with its log path and the line "ended while no server ran; the output is in the log, the exit code was not recorded". It needs one new test beside the one above. Not done: `scripts/with-slot.sh` refused to build (disk pool 65536M over a 21536M limit) at the time of writing.

Fixed in `80c3f003d` (merged into `experiments` 2026-12-20, not pushed). `ended_unrecorded_jobs` (`src/tools/job_record.rs`) lists a `running` record of a dead server whose job pid is dead too, and `expired_background_hint` names it: "A job under this handle ended while no server ran, so its exit code was not recorded:" with the log path, and "Read its log for the output; re-run the command only if the job did not finish." A job that still runs keeps the old hint. Pinned by four new tests in `job_record.rs` and `output_buffer.rs`; the full cargo gate (both lanes, doc-tests, fmt, clippy) passed on the pre-rebase tip. Status stays `inbox` until a real expired handle shows the new hint.

## Closed

Replayed 2026-12-25 on the installed build d1ecb398c (holds 80c3f003d): one server started `sleep 4; echo job-done` with `run_in_background`, then its stdin was closed. A second server, 6 s later, ran `tail @bg_00000001`. The answer: `A job under this handle ended while no server ran, so its exit code was not recorded`, with the pid, the start time, the log path and the command. A handle that never existed still gets the plain hint. The exit code is still not recorded, and the answer says so.
