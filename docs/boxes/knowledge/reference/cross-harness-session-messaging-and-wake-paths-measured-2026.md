---
kind: entry
status: dropped
title: Cross-harness session messaging and wake paths (measured 2026-10-29)
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

**Moved from the topic `research/cross-harness-session-messaging` on 2026-12-14.**

Question: how can codescout (or a companion hook) push a message into a running coding-agent
session and wake it when idle, for Claude Code, Codex and Pi? Context: the open bug
`docs/issues/2026-10-29-codescout-has-no-background-wait-and-notify-mechanism-and-claude-code-monitor-is-removed-by-the-bash-deny.md`
and the peer session's design `docs/superpowers/specs/2026-10-29-background-job-wake-design.md`
(approach A: completion record plus `asyncRewake` hook).

Versions: Claude Code 2.1.312, Codex CLI 0.165.0. Pi not measured. One run per case, small models.
Evidence tags: MEASURED (run here), DOCS (first-party page read), REPORT (research worker, weak).

## Parts

- [[cross-harness-session-summary-table]] Cross-harness session: Summary table
- [[cross-harness-session-claude-code-inbox-socket-measured]] Cross-harness session: Claude Code: inbox socket (MEASURED)
- [[cross-harness-session-codex-codex-queue-measured]] Cross-harness session: Codex: codex queue (MEASURED)
- [[cross-harness-session-round-trip-measured]] Cross-harness session: Round trip (MEASURED)
- [[cross-harness-session-channels-claude-code-not-the]] Cross-harness session: Channels (Claude Code) — not the recommended path
- [[cross-harness-session-hooks-under-the-bash-deny-measured]] Cross-harness session: Hooks under the Bash deny (MEASURED)
- [[cross-harness-session-standards-report-weak]] Cross-harness session: Standards (REPORT, weak)
- [[cross-harness-session-design-reading]] Cross-harness session: Design reading
- [[cross-harness-session-outcome-the-reaching-peer-sessions]] Cross-harness session: Outcome: the reaching-peer-sessions skill (2026-10-29)
- [[cross-harness-session-open-items]] Cross-harness session: Open items

## Closed

Archived 2026-12-14 at the operator's word. Measurements of messaging and wake paths on 2026-10-29 (Codex 0.165.0 and Claude Code of that date); they age with those versions.
