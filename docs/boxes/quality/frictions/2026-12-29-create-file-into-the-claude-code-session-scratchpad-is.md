---
kind: entry
status: duplicate
title: create_file into the Claude Code session scratchpad is refused until an ack
closed: 2026-12-30
created: 2026-12-29
entry_kind: friction
friction_kind: other
log:
- '2026-12-29 inbox created codescout:272998ed-db43-4127-baae-e9e439a9071e'
- '2026-12-30 inbox -> duplicate codescout:272998ed-db43-4127-baae-e9e439a9071e'
session: 272998ed-db43-4127-baae-e9e439a9071e
severity: low
status_since: 2026-12-30
tool: create_file
---

Claude Code names a session scratchpad folder as the place for temporary files. create_file with a path in it answers pending_ack ('outside the project root'), so the first write of a session costs one more call. Seen 2026-12-29, one time. The gate is by design; a possible change is to treat the harness scratchpad as writable.

## Closed

Decided already in tool-usage-patterns T-45 (2026-11-27): the write-outside-root hold stays; the operator widens it with extra_write_roots.
