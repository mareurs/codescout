---
kind: entry
status: wontfix
title: 'A native Bash call with a timeout was answered ''This call is blocked because codescout offers a leaner path'', yet its command ran in the background: the run_command retry started the same command a second time, and both wrote one redirect target in place'
closed: 2026-12-20
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
- '2026-12-20 inbox -> wontfix codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 1c3ea741-8189-4fcc-a66e-2d73829848bf
severity: low
status_since: 2026-12-20
tool: run_command
---

No detail given.

## Closed

No detail: the body is 'No detail given'. The deny text comes from claude-plugins hooks/core/pre-tool.mjs:827, a pre-execution deny that cannot start the command; the likely owner is the client harness (a call already auto-backgrounded), unproven. Re-open with the raw denial and the client.
