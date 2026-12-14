---
kind: entry
status: in-force
title: 'Cross-harness session: Summary table'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

| Harness | Push into an idle session | How | Evidence |
|---|---|---|---|
| Claude Code | yes | line on the session inbox socket; or `asyncRewake` hook (exit 2) | MEASURED, DOCS |
| Codex | yes | `codex queue --thread <uuid\|name> --message <text>` | MEASURED |
| Pi | not established | RPC `steer` / `follow_up` serve the launcher only | REPORT |

**Part of:** [[cross-harness-session-messaging-and-wake-paths-measured-2026]]
