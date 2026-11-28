---
kind: entry
status: settled
title: 'PV-30: There is a FOURTH state, `invented`, and the unit definition excludes it by construction'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-30
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** There is a FOURTH state — `invented` — and the unit definition excludes it by construction
**Detail:** The standing design says 'three states, never two': attributed / unsourced / unrecorded. It is incomplete. A confabulated symbol resolves nowhere, so the codebase-specific-reference unit filters it out of the population before it can be counted — `invented` is a distinct state that the instrument cannot represent, and it was collapsed into `unsourced` without anyone checking whether the two were separable. The deeper lesson: ONE unit was defined and applied across all four metrics. That unit is correct for M1 and M2 and disqualifying for M3. A metric suite needs its unit validated per metric, not once at the top. Corollary for the architecture: confabulation detection must NOT return as a tier, because as a tier it inherits the unit definition that made it unmeasurable — it is a separate project with a separate unit.
**Evidence:** [[2026-11-25-pv-5-m3-passes-its-threshold-but-does-not-measure:PV-5]]; [[provenance-subsystem-recovered-entries:PV-12]]; design review 2026-08-04
**Gated on:** -

#### PV-30 — There is a FOURTH state, `invented`, and the unit definition excludes it by construction
`finding` · **settled**
