---
kind: entry
status: settled
title: 'PV-52: PV-48''s cost figure is a LOWER BOUND — the metric cannot price the content it drops (fifth instance)'
closed: 2026-11-25
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-52]]
**Type:** hazard
**Status:** settled
**Priority:** high
**Title:** [[provenance-subsystem-recovered-entries:PV-48]]'s cost figure is a LOWER BOUND — the metric cannot price the content it drops (fifth instance)
**Detail:** 0.0% utilisation at >=128KB deserved interrogation before anchoring a policy, and it does not survive it. Utilisation counts codebase-specific reference reuse; a browser page dump is HTML, prose and third-party markup containing essentially nothing that resolves in the repo symbol index, so its utilisation is 0% BY CONSTRUCTION whether or not the agent read it and acted on it. MEASURED: **82.4% of the 74 payloads >=128KB contain ZERO codebase-specific tokens** (median 0.00 per KB), versus only 7.5% zero in the well-utilised 2-8KB control band (median 2.54 per KB). At >=32KB, 52.6% contain zero. By source above 128KB: mcp_other 81.7% zero-spec, file_read **100%** zero-spec (12 calls). So exactly-zero across 74 payloads is what a blind metric looks like, not what unused content looks like. FIFTH instance of the exclude-by-construction family ([[2026-11-25-pv-30-there-is-a-fourth-state-invented-and-the-unit:PV-30]], F-5, [[2026-11-25-pv-38-the-atomic-residual-carries-a-convergent-naming:PV-38]], [[2026-11-25-pv-44-a-classifier-s-default-return-value-masquerading-as-a:PV-44]], now this) and the first to land on the BENEFIT side of the only shippable item. CONSEQUENCE: benefit (61% of injected tokens) solid; cost (0.8% of referenced content) is a lower bound by an unknown amount, and the true ratio is below 76:1. It also settles the design question in the right direction — buffer, do not truncate.
**Evidence:** round12.json
**Gated on:** -
