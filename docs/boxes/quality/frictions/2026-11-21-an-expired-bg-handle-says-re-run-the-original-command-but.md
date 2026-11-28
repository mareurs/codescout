---
kind: entry
status: fixed-verified
title: An expired `@bg_` handle says "re-run the original command", but the background job may still be running after an `/mcp` reconnect
closed: 2026-11-28
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:9052a7f8-b1d8-425a-ab8b-066e65511c27'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 9052a7f8-b1d8-425a-ab8b-066e65511c27
severity: med
status_since: 2026-11-28
tool: run_command
---

**What happened:** A background `run_command` (the full gate, about 40 minutes) returned a handle `@bg_00000053`. The operator ran `/mcp` to reconnect the server. The next call that used the handle failed with `background job ref not found: @bg_00000053` and the hint `Buffer refs expire when the session resets. Re-run the original command to get a fresh handle.` The job itself had not stopped. Its process group survived as an orphan, still wrote its log file and still held its leased `target/` slot.

**Why it matters:** Following the hint starts a second copy of a long job next to the first. For the gate that means two leased slots and two full builds. The hint is right about the handle and wrong about the job.

**Expected:** The refusal should say that the job may still run, and name where its log is (or give the process id), so the caller can wait for the old job or stop it before a re-run.

**Fixed 2026-11-22** in `52225ebe4` (patch-id `6602977fa4dbd8ae5e6110faa51aad6f8a53089e`): the refusal now lists up to three jobs of that handle whose server is gone and which still run (pid, start time, log, command cut to 100 characters), read from the job records, and says to wait for the job or stop it before a re-run. A record of a live server is another session's and is not listed; the record directory is read only when it is owner-only. With no such job the hint is the plain advice. Checked by tests and four mutants, not on a live `/mcp` reconnect.\n\n**What I did:** Found the orphan by its working directory and its log file under the cache directory, then waited on its process id. No second gate was started.

**Second finding, same call:** Filing this very note failed once. The shell command line held the literal handle text, and the gate that scans for `@bg_` handles ran before the shell and refused the call with the same expired-handle error. The hint does offer a quoted heredoc, which is what this note uses. A note about a handle cannot be written with `--body` on the command line.

**Repro:** Start `run_command` with `run_in_background=true` on a long command, run `/mcp`, call `run_command` with the old handle.

## Evidence (auto)

- row 393492 · run_command · buffer_ref_expired · 2026-11-21 14:23:50.596 · background job ref not found: @bg_00000053 — hint: Buffer refs expire when the session resets. Re-run the original command to get a fresh handle. To MENTION @bg_00000053 literally instead of resolving
- row 393481 · grep · param_not_applied · 2026-11-21 14:23:31.821 · 'output_mode' is not a parameter of grep — 'files' was not applied — hint: grep's own spelling is mode="files" (ranked files + per-file counts, no line content); the default mode="lines" returns the m
- row 393480 · grep · param_not_applied · 2026-11-21 14:23:31.287 · 'output_mode' is not a parameter of grep — 'files' was not applied — hint: grep's own spelling is mode="files" (ranked files + per-file counts, no line content); the default mode="lines" returns the m
- row 393473 · read_file · il1_read_overlaps_symbol · 2026-11-21 14:22:55.559 · source range overlaps named symbol(s): 'list' — hint: Use symbols(name='list', include_body=true) to read the body directly. Pass force=true to read the raw line range anyway.
- row 393326 · memory · - · 2026-11-21 14:16:54.274 · box `frictions` has no live entry titled `2026-11-21-codescout-box-key-verb-help-prints-the-help-of-box-and-a`; nearest live titles: 106 of 254 unrecovered failure windows in 3 days start with a nativ

## Closed

Fixed in 52225ebe4 (ancestor of HEAD): output_buffer.rs:2157-2164 builds the hint from job_record::orphaned_running_jobs (job_record.rs:181) through expired_background_hint, which lists pid, log and command of a still-running job of a dead server and says to wait or stop it before re-running. Tests at job_record.rs:737 and 814 and output_buffer.rs:4271 cover it.
