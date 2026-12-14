---
kind: entry
status: dropped
title: 'Cross-harness session: Summary table'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

| Harness | Push into an idle session | How | Evidence |
|---|---|---|---|
| Claude Code | yes | line on the session inbox socket; or `asyncRewake` hook (exit 2) | MEASURED, DOCS |
| Codex | yes | `codex queue --thread <uuid\|name> --message <text>` | MEASURED |
| Pi | not established | RPC `steer` / `follow_up` serve the launcher only | REPORT |

**Part of:** [[cross-harness-session-messaging-and-wake-paths-measured-2026]]

## Closed

Archived 2026-12-14 at the operator's word. A part of the cross-harness messaging study of 2026-10-29 (Claude Code 2.1.284 to 2.1.311, Codex 0.165.0), whose parent entry is archived. The skill that came from it is shipped (claude-plugins:a4df207; docs/conventions/reaching-a-peer-session.md, line 53). Claude Code is now 2.1.346, so a measured detail may have changed.
