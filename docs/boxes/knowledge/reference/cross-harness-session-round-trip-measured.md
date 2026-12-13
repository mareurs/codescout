---
kind: entry
status: in-force
title: 'Cross-harness session: Round trip (MEASURED)'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

A, from outside: `codex queue` woke idle Codex, which answered `ACK-A1`.
B: Codex ran a helper that posted to the Claude socket. Claude woke from idle, ran `codex queue`,
and Codex woke again and answered `ACK-B2`. Capped at one round trip.
Setup: private `tmux -L` server; throwaway `CLAUDE_CONFIG_DIR` and `CODEX_HOME`; Claude in `dontAsk`
mode with only `codex queue` allowed; Codex credentials by symlink. All of it was deleted afterwards.

**Part of:** [[cross-harness-session-messaging-and-wake-paths-measured-2026]]
