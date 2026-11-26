---
kind: entry
status: settled
title: 'PV-31: A count-threshold target inflates any count-correlated trigger — confirmed, not hypothetical'
closed: 2026-11-25
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-31
**Type:** hazard
**Status:** settled
**Priority:** high
**Title:** A count-threshold target inflates any count-correlated trigger — CONFIRMED, not hypothetical
**Detail:** W-5 checked triggers for DEFINITIONAL subset relationships with the target and disqualified two. A third relationship is MECHANICAL: when the target is a count threshold ('>=1 X') and X carries per-item label noise, any trigger correlated with item count gains precision with no predictive content, because more items means more chances of >=1 false flag. Confirmed empirically in round 3, not merely argued: a null model that drops each unsourced flag at the measured 54.4% artifact rate produces lift median 2.468, and the observed 2.15x sits below its 5th percentile. RULE: when a target is a count threshold, check triggers for correlation with the count, not only for definitional overlap; prefer RATE-based targets for any gate evaluation. Kin: W-5 (definitional twin).
**Evidence:** round3_gate.json; W-5; W-3
**Gated on:** -

#### PV-31 — A count-threshold target inflates any count-correlated trigger — confirmed, not hypothetical
`hazard` · **settled**
