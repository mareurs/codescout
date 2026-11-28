---
kind: entry
status: settled
title: 'PV-35: Retrieval precision and recall degrade TOGETHER as context grows — the product argument'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-35]]
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** Retrieval precision and recall degrade TOGETHER as context grows — the product argument
**Detail:** Synthesis of two measurements built for different purposes (contributed by design review). As context grows, M1-line falls 38.1% -> 6.6% while symbol-unsourced rises 3.6% -> 23.8%. More of what is injected goes untouched, AND more of what gets used was never injected. [[2026-11-25-pv-7-the-one-robust-result-is-about-retrieval-shape-not:PV-7]] alone measures waste; the pair measures waste and failure moving in opposite directions simultaneously, which is a materially stronger argument for granularity-aware retrieval than either half. Confounds stated: M3's population admits instrumentation gaps and convention-inference, and the band-dependent artifact rate makes 23.8% an upper bound. Direction holds, and direction is what the product argument needs.
**Evidence:** [[2026-11-25-pv-7-the-one-robust-result-is-about-retrieval-shape-not:PV-7]]; [[provenance-subsystem-recovered-entries:PV-28]]; [[provenance-subsystem-recovered-entries:PV-32]]; round4.json
**Gated on:** -
