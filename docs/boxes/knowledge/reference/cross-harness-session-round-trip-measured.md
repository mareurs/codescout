---
kind: entry
status: dropped
title: 'Cross-harness session: Round trip (MEASURED)'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

A, from outside: `codex queue` woke idle Codex, which answered `ACK-A1`.
B: Codex ran a helper that posted to the Claude socket. Claude woke from idle, ran `codex queue`,
and Codex woke again and answered `ACK-B2`. Capped at one round trip.
Setup: private `tmux -L` server; throwaway `CLAUDE_CONFIG_DIR` and `CODEX_HOME`; Claude in `dontAsk`
mode with only `codex queue` allowed; Codex credentials by symlink. All of it was deleted afterwards.

**Part of:** [[cross-harness-session-messaging-and-wake-paths-measured-2026]]

## Closed

Archived 2026-12-14 at the operator's word. A part of the cross-harness messaging study of 2026-10-29 (Claude Code 2.1.284 to 2.1.311, Codex 0.165.0), whose parent entry is archived. The skill that came from it is shipped (claude-plugins:a4df207; docs/conventions/reaching-a-peer-session.md, line 53). Claude Code is now 2.1.346, so a measured detail may have changed.
