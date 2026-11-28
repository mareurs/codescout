---
kind: entry
status: settled
title: 'PV-26: Closed as a class: measured on the corrected target and found to be opportunity, not signal'
closed: 2026-11-25
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-26
**Type:** task
**Status:** settled
**Priority:** -
**Title:** CLOSED AS A CLASS — measured on the corrected target and found to be opportunity, not signal
**Detail:** Round 3 refuted the 2.15x using a null that assumed a 54.4% artifact rate. Round 5 re-ran it on the CORRECTED target, which needs no such assumption: assume every reference is independently unsourced at one global rate (q=0.0760, fitted from the data) with NO per-patch signal, then target_i = Binomial(n_refs_i, q) >= 1. Base rate 24.3%. Observed lift 2.092 vs null median 1.999 [p5 1.894, p95 2.100] — inside the null interval, though in its upper tail (~94th percentile), so no per-patch signal is detectable at the 5% level. This is the difference between 'closed pending a better trigger' and 'measured and found to be noise': reference-count correlation as a trigger CLASS is closed, not awaiting a variant. Reopening requires a trigger uncorrelated with reference count AND a rate-based target. CLOSURE RESTATED ON DECISION-RELEVANCE (stronger than significance, and it avoids a 1,922-session power study): the observed excess over the null median is 0.093, about 4.7% of the opportunity effect. Resolve the power question maximally in the gate's favour — grant that the entire excess is real signal — and it still cannot be tuned, because every adjustment to the threshold moves the opportunity term with it. An effect that small cannot have a gate specified around it. SEPARATELY, the cost model was optimistic in a CORRELATED direction ([[provenance-subsystem-recovered-entries:PV-37]]): firing patches carry 1.87x the candidate set of quiet ones, so the flat-5 charge understated Tier 2's input cost precisely on the patches the gate selects.
**Evidence:** round5.json; round6.json; round3_gate.json
**Gated on:** -

#### PV-26 — Closed as a class: measured on the corrected target and found to be opportunity, not signal
`task` · **settled**
