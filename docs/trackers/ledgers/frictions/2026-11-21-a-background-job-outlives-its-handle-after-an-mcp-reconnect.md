---
kind: entry
status: duplicate
title: 'A background job outlives its handle after an /mcp reconnect: the handle is not found, the job record still says running'
closed: 2026-11-21
created: 2026-11-21
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-21 inbox -> duplicate codescout:150acfa9-7af0-461a-b307-7948c276939a'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: med
status_since: 2026-11-21
tool: run_command
---

**Duplicate of** `2026-11-21-an-expired-bg-handle-says-re-run-the-original-command-but` (filed the same day by another session at 14:23: the job survived as an orphan process group, and the hint to re-run starts a second copy). It adds one fact: after the reconnect the job record file still holds `state: running`, the job pid and the log path, so the data that the hint should name is already on disk. A second occurrence the same day.

**Observed (session 150acfa9, 2026-11-21).** `./scripts/gate.sh` was started with `run_command(run_in_background=true)` and got the handle `@bg_00000034`. While it ran, the operator reconnected the MCP server with `/mcp`. After that `run_command("tail -20 @bg_00000034")` answered `background job ref not found: @bg_00000034` (the text says buffer refs expire when the session resets). The job itself was still running: its record file (in the `codescout-bg` folder of the cache dir) still held `state: running` and the job pid, and `ps` showed `gate.sh`, `cargo-nextest` and `pytest` alive. I ended the job myself with SIGTERM to the gate script and its children; the stop hook then said the job had ended with its exit code unknown.

**Not verified.** Whether a wake would have come when the job ended on its own. I stopped it before that, so I could not be sure a wake would come.

**Cost.** The job outlived its handle. I read the record JSON and `ps` by hand and could not read the gate's output buffer. The gate had run about 2 minutes when I stopped it, and its tree was going to change anyway, so almost no gate time was lost; the cost was reading the record and `ps` by hand. (An earlier version of this entry said 8 minutes: that was the length of the later run, not the lost time.)

**What would help.** After a restart, resolve a handle from its record file (it holds the pid and the log path), or end the job's process group together with the server, so that no job runs without a handle.
