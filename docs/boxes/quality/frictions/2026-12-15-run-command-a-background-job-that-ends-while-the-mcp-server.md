---
kind: entry
status: inbox
title: 'run_command: a background job that ends while the MCP server restarts loses its handle and its exit code'
created: 2026-12-15
entry_kind: friction
friction_kind: other
log:
- '2026-12-15 inbox created codescout:0156d842-1900-4c26-aa21-990727c3e47e'
session: 0156d842-1900-4c26-aa21-990727c3e47e
severity: low
status_since: 2026-12-15
tool: run_command
---

**What happened:** I started `./scripts/gate.sh` with `run_in_background=true`. During the job the server restarted (`/reload-plugins`). `run_command("tail @bg_0000001c")` answered `background job ref not found`. The later wake said the handle "is no longer valid and may now name a different job" and "its exit code is unknown".

**What I did:** The job had redirected its output to a file in the scratchpad, so I read the gate summary from that file (`GATE EXITS -> FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0`). Without the redirect, the result of a 16-minute gate would have been lost and I would have run it again.

**Cost:** two calls to learn that the handle was gone, and one to find the file.

**Wanted:** the hint of the expired handle already names the pid and the log path. It should also say the exit code is in the log or record when the job finished, or record it at exit even when the server is gone.
