---
kind: entry
status: settled
title: 'PV-28: M3 rises with context size for REAL — symbol-driven, not a path artifact'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-28]]
**Type:** finding
**Status:** settled
**Priority:** med
**Title:** M3 rises with context size for REAL — symbol-driven, not a path artifact
**Detail:** Challenged as possibly an artifact: larger contexts might carry more path-shaped references, and paths are where exact matching fails. Round 4 tested it. The proposed mechanism is ABSENT — path fraction does not trend with context size (13.0/20.0/30.1/19.9/22.8% across the five bands, no monotone). After composition-aware correction M3 still rises 2.7% -> 21.6% (was 11.0% -> 31.5% uncorrected), and the rise is carried by SYMBOL-shaped references (3.6% -> 23.8%) while path-unsourced stays at 0.0% through the first three bands. So the trend is real. Two concessions to the challenge: the corrected large-band figure is 21.6%, not 31.5%, so 'approaches the 40% threshold' was overstated; and the artifact rate is NOT stable across bands — recovery runs 20-44% and path-unsourced climbs to 5.9% then 13.3% in the top two bands, so composition-aware matching itself starts degrading in the very largest contexts.
**Evidence:** round4.json
**Gated on:** -
