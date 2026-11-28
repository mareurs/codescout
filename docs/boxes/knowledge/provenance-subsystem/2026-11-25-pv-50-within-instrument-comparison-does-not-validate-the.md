---
kind: entry
status: settled
title: 'PV-50: Within-instrument comparison does NOT validate the instrument''s classification'
closed: 2026-11-25
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-50]]
**Type:** hazard
**Status:** settled
**Priority:** med
**Title:** Within-instrument comparison does NOT validate the instrument's classification
**Detail:** W-4's rule ('compare regimes within one instrument, never across two') removes the cross-instrument confound. It does NOT validate the instrument's categories — a monotonic trend inside a mislabelled bucket is still monotonic, which is exactly how [[provenance-subsystem-recovered-entries:PV-42]] survived a round. The missing follow-through: when two taxonomies differ, the difference lands in whichever bucket is the RESIDUAL, so the first check on any cross-instrument share discrepancy is whether the growing category is a catch-all — BEFORE reasoning about what the growth means. Both sides of this exchange had the discrepancy in hand, named it correctly as cross-instrument, and then did not ask where a definitional difference would go.
**Evidence:** [[provenance-subsystem-recovered-entries:PV-42]]; [[2026-11-25-pv-44-a-classifier-s-default-return-value-masquerading-as-a:PV-44]]; W-4
**Gated on:** -
