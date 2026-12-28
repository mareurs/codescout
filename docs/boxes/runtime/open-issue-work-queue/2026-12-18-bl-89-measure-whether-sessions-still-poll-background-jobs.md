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

**Next:** The operator decides on the fallback, a line from the hook at the start of a job. The measurement is done (below) and the close rule is not met for the latest window. The rule was: 200 or more paired starts, clean wake flow above 72%, early reads below 47 per 523 starts.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: A rate, not a code defect; the fix shipped 2026-11-10 (22cc87a0f) and its effect is unmeasured.

**2026-12-28:** the bug holds a re-measurement of 2026-12-20 that met its close rule. Later journals show polls with `sleep` and `@bg_` rising from 2.3 to 9.7 per 100 background starts (Dec 14..19 against 21..26): [[2026-11-22-guide-topics-are-atomic-nodes-in-a-graph-nobody-modelled-63]], "Re-check run, 2026-12-28". This is a journal count, not the transcript mining that this task names.

**2026-12-28, transcript mining done:** `docs/evals/2026-12-28-bl-89-wake-flow.md`. Main sessions of this repository, Europe/Bucharest days, original measure. Dec 14..19: 727 paired starts, clean flow 89.3%, first reads within 3 calls 22.3 per 523 starts; the rule is met. Dec 21..26: 208 paired starts, clean flow 61.1%, first reads 52.8 per 523; the rule is not met. With the wakes counted that the old scripts miss, Dec 21..26 gives 69.2% and 40.2, still not above 72%. In the narrower scope of the old scripts it has 186 starts, 65.6% and 45.0. No cause is shown. Before a start-time line is built, weigh two facts: 207 of 208 jobs did get a wake, and most jobs with a wait had one that named no handle (34 of 43).
