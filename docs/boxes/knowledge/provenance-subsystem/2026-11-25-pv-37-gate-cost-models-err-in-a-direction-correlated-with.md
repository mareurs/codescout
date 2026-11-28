---
kind: entry
status: settled
title: 'PV-37: Gate cost models err in a direction CORRELATED with the trigger, not randomly'
closed: 2026-11-25
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-37]]
**Type:** hazard
**Status:** settled
**Priority:** med
**Title:** Gate cost models err in a direction CORRELATED with the trigger, not randomly
**Detail:** [[2026-11-25-pv-26-closed-as-a-class-measured-on-the-corrected-target-and:PV-26]] charged Tier 2 a flat ~5 candidates per firing. But the gate selects on reference count and Tier 2's candidate set is generated FROM references, so firing patches carry larger candidate sets by construction. Measured: mean candidates 36.20 on firing patches (n_refs>=11) vs 19.40 on quiet ones — **1.87x**. The error does not average out; it concentrates exactly where the gate fires. Scope note: this understates Tier 2's INPUT cost (lexical+embedding over candidates); Tier 3's ablation cost is unaffected if the narrowing target stays fixed at ~5 survivors. RULE: when a gate and a downstream cost are both functions of the same quantity, cost must be measured conditional on firing, never as a corpus average.
**Evidence:** round6.json
**Gated on:** -
