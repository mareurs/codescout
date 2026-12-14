---
kind: entry
status: dropped
title: 'Cross-harness session: Design reading'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

Keep one harness-neutral message record in codescout and one small delivery adapter per harness.
Claude Code and Codex now each have a measured wake path, so two concrete adapters exist. Pi has none
yet. Promise reliable delivery everywhere and an idle wake only where the harness supports it.
Label every injected message with an honest sender name, because Codex shows queued text as user input.

**Part of:** [[cross-harness-session-messaging-and-wake-paths-measured-2026]]

## Closed

Archived 2026-12-14 at the operator's word. A part of the cross-harness messaging study of 2026-10-29 (Claude Code 2.1.284 to 2.1.311, Codex 0.165.0), whose parent entry is archived. The skill that came from it is shipped (claude-plugins:a4df207; docs/conventions/reaching-a-peer-session.md, line 53). Claude Code is now 2.1.346, so a measured detail may have changed.
