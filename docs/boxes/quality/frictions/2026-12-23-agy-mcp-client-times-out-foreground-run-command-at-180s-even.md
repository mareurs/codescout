---
kind: entry
status: fixed-verified
title: AGY MCP client times out foreground run_command at 180s even when timeout_secs=240 (schema warns at ~250s/300s)
closed: 2026-12-25
created: 2026-12-23
entry_kind: friction
friction_kind: other
log:
- '2026-12-23 inbox created codescout:44a1b50e-5682-4681-a977-79c1a33126e5'
- '2026-12-25 inbox -> fixing codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
- '2026-12-25 fixing -> fixed-verified codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
severity: low
status_since: 2026-12-25
tool: run_command
---

No detail given.

## Now

Confirmed in the client's transcripts, 2026-12-25: "MCP tool call to server "codescout" timed out after 3m0s: context deadline exceeded", many times since 2026-12-23. The rows of `usage.db` that were read before do not show it: their 170, 175 and 180 s are the `timeout_secs` of the calls.

Fixed by 9691b0ec1 and 04479db8b, merged in d99256c1e, not in the installed build yet: a foreground call from agy with `timeout_secs` over 170 is refused at once with the background advice, as one from Codex over 250 is, and the schema names both limits.

**Close when:** on the installed build, an agy call with `timeout_secs=240` is refused at once.

## Closed

Verified on the installed build 0f203b22a, 2026-12-25, over the wire with `clientInfo.name` `antigravity-client`: `timeout_secs=240` is refused at once with the background advice, `timeout_secs=170` runs, and `claude-code` with 240 runs. 4b84adbdf ran the 240 s call.
