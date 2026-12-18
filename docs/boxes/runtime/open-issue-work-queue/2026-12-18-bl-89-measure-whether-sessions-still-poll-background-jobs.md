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
