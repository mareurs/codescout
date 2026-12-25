---
kind: entry
status: inbox
title: AGY MCP client times out foreground run_command at 180s even when timeout_secs=240 (schema warns at ~250s/300s)
created: 2026-12-23
entry_kind: friction
friction_kind: other
log:
- '2026-12-23 inbox created codescout:44a1b50e-5682-4681-a977-79c1a33126e5'
severity: low
status_since: 2026-12-23
tool: run_command
---

No detail given.

## Now

Field rows, `.codescout/usage.db`, read 2026-12-25: 3 of 1,272 calls of `antigravity-client` since 2026-12-20 ran 175 s or more, all `run_command` with a cargo test, at 175,045, 175,068 and 180,012 ms, and none ran longer. That fits a client limit of about 180 s; the client's own error text was not read. The schema of `timeout_secs` names only the 300 s limit of Codex and "over ~250 s use run_in_background". Fix to weigh: say 170 s there.
