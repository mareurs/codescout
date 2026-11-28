---
kind: entry
status: open
title: 'PV-55: Pre-registration needs three lines: unit per metric, what it cannot see, shared domain'
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-55
**Type:** hazard
**Status:** open
**Priority:** high
**Title:** Pre-registration needs THREE lines: unit per metric, what it cannot see, and shared domain
**Detail:** Naming a good check does not make it get run — [[2026-11-25-pv-53-the-check-what-would-be-invisible-to-this-metric-even:PV-53]] was never run first in thirteen rounds, and [[2026-11-25-pv-25-metric-granularity-is-a-free-parameter-so-pre-register:PV-25]] (pin the unit before the threshold) was learned only after M1 spanned 2.5x across three defensible readings. Both are properties of the INSTRUMENT rather than the subject, both are answerable before any data exists, and both were learned expensively. They belong in the measurement-plan template as two lines: **before measuring, state the unit for each metric, and state what each metric cannot see even if it were happening constantly.** Asked of M3 at the outset the second yields [[2026-11-25-pv-30-there-is-a-fourth-state-invented-and-the-unit:PV-30]] for free; asked of utilisation it yields [[provenance-subsystem-recovered-entries:PV-52]]. The reason neither was asked is that an instrument feels like infrastructure rather than a claim — which is exactly the intuition the checklist exists to override. THIRD LINE ([[2026-11-25-pv-58-the-domain-test-can-the-things-compared-even-have-the:PV-58]]): state whether the things being compared share a domain. All three are properties of the instrument rather than the subject, all three are answerable before any data exists, and all three were learned expensively here.
**Evidence:** [[2026-11-25-pv-53-the-check-what-would-be-invisible-to-this-metric-even:PV-53]]; [[2026-11-25-pv-25-metric-granularity-is-a-free-parameter-so-pre-register:PV-25]]; [[2026-11-25-pv-58-the-domain-test-can-the-things-compared-even-have-the:PV-58]]; [[2026-11-25-pv-30-there-is-a-fourth-state-invented-and-the-unit:PV-30]]; [[provenance-subsystem-recovered-entries:PV-52]]
**Gated on:** -

#### PV-55 — Pre-registration needs three lines: unit per metric, what it cannot see, shared domain
`hazard` · **open**
