---
kind: entry
status: inbox
title: Codex drops the result of a foreground run_command after 300 seconds despite a longer timeout_secs
created: 2026-12-15
entry_kind: friction
friction_kind: latency
log:
- '2026-12-15 inbox created codescout:anonymous'
severity: low
status_since: 2026-12-15
tool: run_command
---

A worktree test run passed timeout_secs=650 to run_command. Codex returned "timed out awaiting tools/call after 300s", with no exit code or output handle. The Rust test executable had already started. A focused invocation of that executable returned its result, and the longer verification was restarted in background mode to retain its output. The command deadline and the client transport deadline are separate here.
