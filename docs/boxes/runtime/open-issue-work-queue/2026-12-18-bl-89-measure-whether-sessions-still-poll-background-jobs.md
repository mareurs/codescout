---
kind: entry
status: open
title: 'BL-89: measure whether sessions still poll background jobs after the wake-hook promotion'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 3. **Bug:** [[2026-12-01-sessions-poll-background-jobs-although-a-wake-hook-exists]]

**Next:** Re-run the transcript mining on 200 or more paired starts; close as fixed if the clean wake flow is above 72% and early reads below 47, else add a spawn-time hook line.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: A rate, not a code defect; the fix shipped 2026-11-10 (22cc87a0f) and its effect is unmeasured.

**2026-12-28:** the bug holds a re-measurement of 2026-12-20 that met its close rule. Later journals show polls with `sleep` and `@bg_` rising from 2.3 to 9.7 per 100 background starts (Dec 14..19 against 21..26): [[2026-11-22-guide-topics-are-atomic-nodes-in-a-graph-nobody-modelled-63]], "Re-check run, 2026-12-28". This is a journal count, not the transcript mining that this task names.
