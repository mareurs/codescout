---
kind: entry
status: open
title: 'PV-17: Is the default scope the working diff or the whole session/repo? — now decidable'
created: 2026-11-25
entry_kind: decision
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-17]]
**Type:** decision
**Status:** open
**Priority:** high
**Title:** Is the default scope the working diff or the whole session/repo? — now decidable
**Detail:** [[2026-11-25-pv-11-resolved-unrecorded-dominates-only-at-whole-repo-scope:PV-11]] makes this a real fork rather than a preference. Whole-repo scope: 72-99% of lines are `unrecorded`, which is exactly the 'trains people to ignore the marker' failure the three-states design was meant to avoid. Working-diff scope: unrecorded is 9-17% in the primary repos. Recommendation: default to the working diff. [[provenance-subsystem-recovered-entries:PV-6]] pushes the same way (whole-session scope multiplies cluster cardinality against an already-marginal M5).
**Evidence:** [[2026-11-25-pv-11-resolved-unrecorded-dominates-only-at-whole-repo-scope:PV-11]]; [[provenance-subsystem-recovered-entries:PV-6]]
**Gated on:** -
