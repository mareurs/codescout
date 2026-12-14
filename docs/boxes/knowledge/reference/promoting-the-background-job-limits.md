---
kind: entry
status: in-force
title: 'Promoting the background-job: Limits'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- No control group exists. A before/after comparison cannot separate the hint from a change in the kind of work in the window.
- An early read can be a legitimate progress check (a "tail -n 6 @bg" after 285 s), not a poll. The scripts do not separate them.
- The 83 main-session starts with no wake in a session that got other wakes were not explained. Candidates not checked: a read that disarmed the hook, a missing record, a restarted server.
- Subagents get no wake by design, so the subagent numbers measure only whether the new subagent line is obeyed.
- The Codex side was not touched: Codex has no wake from this hook and its users approve plugin hooks per content hash.

**Part of:** [[promoting-the-background-job-wake-hook-and-how-to-measure-it]]
