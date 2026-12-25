---
kind: entry
status: inbox
title: codescout start does not exit on SIGTERM in a Codex sandbox while its stdin is open
created: 2026-12-25
entry_kind: friction
friction_kind: other
log:
- '2026-12-25 inbox created codescout:6b6d7124-550c-42fd-97c6-a5dd6b059877'
session: 6b6d7124-550c-42fd-97c6-a5dd6b059877
severity: low
status_since: 2026-12-25
tool: start
---

Seen 2026-12-25 with a test client that spawns `codescout start` over stdio, sends `initialize`, reads the answer and then sends SIGTERM (Node `child.kill()`).

- Inside `codex sandbox` (workspace-write, codex-cli 0.179.0): the process is still alive 5 s later and the client waits for ever.
- Closing the child's stdin first, then SIGTERM: it exits (code 1).
- On the host the same client ends, so SIGTERM alone is enough there.

Cause not investigated. Workaround: close stdin before the signal.
