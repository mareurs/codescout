---
kind: entry
status: inbox
title: Stopping every codescout server cuts the agent off from codescout, and Bash is blocked, so nothing can read the result
tags:
- trackers
created: 2026-11-27
entry_kind: friction
friction_kind: other
log:
- '2026-11-27 inbox created codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
session: beaa3221-07bf-4eb9-b2b0-bced02a5f63c
severity: low
status_since: 2026-11-27
tool: run_command
---

To run trackers apply I had to stop all servers including this session's own. After that run_command is gone and the PreToolUse hook blocks native Bash with a hint that suggests run_command, so the agent cannot read the run log until the user reconnects (/mcp) or types ! <command>. The detached script and a result file worked, but only because I had written them before. Wanted: a documented recipe for 'a job that must outlive this session's server' (detached script, result file, read after /mcp), or a hook that lets Bash through when no codescout tool is present.
