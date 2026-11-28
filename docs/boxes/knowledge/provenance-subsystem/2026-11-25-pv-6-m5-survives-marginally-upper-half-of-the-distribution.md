---
kind: entry
status: open
title: 'PV-6: M5 survives marginally — upper half of the distribution is at the failure line'
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-6]]
**Type:** finding
**Status:** open
**Priority:** med
**Title:** M5 survives marginally — upper half of the distribution is at the failure line
**Detail:** Median 7 clusters per patch after 3.0x locality collapse (median 21 sources). But p75 = 11 and p90 = 13, both at or past the pre-registered threshold of 10. Half of all patches are near or beyond the point where the presentation model was declared to fail. Any presentation design needs a hard cap or progressive disclosure.
**Evidence:** RESULTS.md 2 (M5)
**Gated on:** -
