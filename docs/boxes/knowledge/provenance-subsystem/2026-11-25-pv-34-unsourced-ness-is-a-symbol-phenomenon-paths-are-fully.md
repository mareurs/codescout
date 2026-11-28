---
kind: entry
status: settled
title: 'PV-34: Unsourced-ness is a SYMBOL phenomenon — paths are ~fully resolvable once matching is composition-aware'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-34]]
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** Unsourced-ness is a SYMBOL phenomenon — paths are ~fully resolvable once matching is composition-aware
**Detail:** With composition-aware matching, per-session median path-unsourced rate is 0.0% (p75 3.8%, p90 11.6%) against symbol-unsourced 8.6% (p75 18.8%, p90 33.3%), and path-shaped references are 26% of all references. This closes the loop on the 577-reference audit, which predicted it from the opposite direction (2.2% vs 83.4% residual-unexplained). CONSEQUENCE FOR ANY FUTURE DESIGN: attribution for path references is a solved bookkeeping problem and needs no model; attribution for symbol references is the only part that is actually hard. A system that treats both alike will spend its budget on the easy half. Caveat: path-unsourced rises to 5.9% and 13.3% in the top two Langfuse bands, so composition-aware matching degrades in very large contexts ([[provenance-subsystem-recovered-entries:PV-28]]).
**Evidence:** round4.json; RESULTS.md 2
**Gated on:** -
