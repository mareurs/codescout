---
kind: entry
status: open
title: 'PV-41: Tier 3''s cost exemption depends on HOW Tier 2 narrows — pin it in the spec'
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-41]]
**Type:** hazard
**Status:** open
**Priority:** med
**Title:** Tier 3's cost exemption depends on HOW Tier 2 narrows — pin it in the spec
**Detail:** [[provenance-subsystem-recovered-entries:PV-37]] established that Tier 2's input cost is 1.87x understated on firing patches. The claim that Tier 3 is exempt carries an unstated assumption of exactly the shape [[provenance-subsystem-recovered-entries:PV-37]] just caught — a flat constant that may not be one. If Tier 2 narrows by TOP-K, survivor count is fixed and the exemption holds exactly. If it narrows by a SIMILARITY or SCORE THRESHOLD, survivor count scales with input and the 1.87x propagates straight into the ablation stage, which is the expensive one since each survivor costs a generation. One line in the Tier 2 spec settles it. Pin it now rather than rediscovering it: the last two cost assumptions in this programme were both flat constants that were not.
**Evidence:** [[provenance-subsystem-recovered-entries:PV-37]]; design review
**Gated on:** -
