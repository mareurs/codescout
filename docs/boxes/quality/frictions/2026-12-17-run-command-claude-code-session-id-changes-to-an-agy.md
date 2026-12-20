---
kind: entry
status: duplicate
title: 'run_command: CLAUDE_CODE_SESSION_ID changes to an agy conversation id after an agy run, and box writes take the wrong session'
closed: 2026-12-20
created: 2026-12-17
entry_kind: friction
friction_kind: silent-failure
log:
- '2026-12-17 inbox created codescout:78097162-73de-476e-a755-9f9701f3d706'
- '2026-12-20 inbox -> duplicate codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 78097162-73de-476e-a755-9f9701f3d706
severity: med
status_since: 2026-12-20
tool: run_command
---

**What happened:** in a Claude Code session (id 78097162-73de-476e-a755-9f9701f3d706) I ran `agy` through `run_command` (agy conversation 494bede3-3fcf-4e22-be72-d71f3b6eaece). After that run, every later `run_command` shell had `CLAUDE_CODE_SESSION_ID=494bede3…`, while `.buddy/.current_session_id` still named 78097162…. The box verbs read the env var, so `codescout box scratch add` made a scratch box for the agy id, and 16 box entries I filed in the next hour carry `codescout:494bede3…` in their `log:` lines. No call refused or warned.

**Cause (not verified):** agy may run the same companion hooks and report its own id to the resident server, which then re-exports it into the shell of `run_command`. I did not read the hook or the server code.

**Reproduced 2026-12-18:** `agy-proxy -p` run from `run_command` (cwd a scratch folder) took 9 s. Right after it, `echo $CLAUDE_CODE_SESSION_ID` printed 01047be9-f972-4b8c-b238-56376f121069, the same id as the Langfuse trace session of that agy run (trace 333b2703), while `.buddy/.current_session_id` still named the Claude session 78097162…. So the variable follows the last agent CLI that ran, on every run, not once.

**Workaround:** `echo $CLAUDE_CODE_SESSION_ID` before a box write after another agent CLI ran; export the id inline with the write. I corrected the 16 entries by hand (llm-proxy 40792a7).

**Wanted:** the session id of a box write should come from the harness, not from a variable that a child process can change; or `box` should warn when the id differs from `.buddy/.current_session_id`.

## Closed

Duplicate of the bug [[2026-12-18-after-an-agy-run-run-command-in-the-outer-claude-session]] (open; it links this friction). Cause held (read at the bytes of HEAD 523642634, 2026-12-21): claude-plugins codescout-companion/hooks/session-start.mjs:150 stops its ancestry walk only at a claude or codex process. Residual wish not covered by the bug: box warns when the id differs from .buddy/.current_session_id.
