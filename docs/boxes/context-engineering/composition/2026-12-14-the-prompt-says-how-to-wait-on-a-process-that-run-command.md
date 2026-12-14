---
kind: entry
status: current
title: the prompt says how to wait on a process that run_command did not start
created: 2026-12-14
entry_kind: feature
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
status_since: 2026-12-14
---

The prompt says to wait with `tail --pid=<pid> -f /dev/null`, not with a `pgrep -f` loop, and to find the pid with a bracket class.
