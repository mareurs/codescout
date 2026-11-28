---
kind: entry
status: settled
title: 'PV-44: A classifier''s DEFAULT return value masquerading as a category'
closed: 2026-11-25
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-44
**Type:** hazard
**Status:** settled
**Priority:** high
**Title:** A classifier's DEFAULT return value masquerading as a category — fourth eligibility failure
**Detail:** `tool_source_type(name)` ends with `return "tool_output"`, so every unrecognised tool silently joined a bucket whose NAME implied shell/command output. Every per-source-type number reported for `tool_output` across rounds 1-8 was therefore shell PLUS all third-party MCP servers, and in the largest sessions it was 95.6% browser automation and 3.2% shell. The bucket label was doing analytical work the classifier never authorised. This is the fourth member of the family that has cost this programme most ([[2026-11-25-pv-30-there-is-a-fourth-state-invented-and-the-unit:PV-30]] unit excluded a state; F-5 filter conflated centrality with genericity; [[2026-11-25-pv-38-the-atomic-residual-carries-a-convergent-naming:PV-38]] loose bound admitted ordinary vocabulary; now a catch-all default read as a class) — in every case the MEASUREMENT was sound and the POPULATION or LABEL was wrong. RULE: a fallback branch must never share a name with a real category. Give defaults an explicitly null name (`other_untyped`) so that a large share in the default bucket reads as an unanswered question rather than a finding. SECOND HALF OF THE RULE (from review): naming is necessary but not sufficient — a well-named default nobody reads is still invisible; `other_untyped` at 75% only alarms if someone looks. Any classifier used in measurement must REPORT ITS UNCLASSIFIED FRACTION alongside every result, the way a survey reports non-response rate. Naming makes the residual legible; reporting makes it unavoidable. This is [[reconnaissance-patterns:R-51]] one category over: [[reconnaissance-patterns:R-51]] governs what a pipeline wrongly ADMITS, PV-44 what it fails to CLASSIFY; both were caught by a number failing to reconcile during unrelated work, and both are fixed by mandatory reporting of the quantity nobody thinks to look at. Second instance of 'report the residual', which makes it a stronger rule than either alone.
**Evidence:** round10.json; [[reconnaissance-patterns:R-51]]
**Gated on:** -

#### PV-44 — A classifier's DEFAULT return value masquerading as a category
`hazard` · **settled** · the fourth eligibility failure found in this programme
