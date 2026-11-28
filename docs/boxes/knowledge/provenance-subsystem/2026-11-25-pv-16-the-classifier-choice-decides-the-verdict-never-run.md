---
kind: entry
status: settled
title: 'PV-16: The classifier choice decides the verdict — never run this without the symbol-index filter'
closed: 2026-11-25
created: 2026-11-25
entry_kind: finding
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-16]]
**Type:** finding
**Status:** settled
**Priority:** high
**Title:** The classifier choice decides the verdict — never run this without the symbol-index filter
**Detail:** Same 24 sessions: loose identifier-overlap proxy reports M1-line median 85.0%, tripping the >60% kill condition; the symbol-index-filtered classifier reports 46.7% and does not. 38-point gap spanning the threshold. Reference counts differ 4.6x (225.5 vs 49.0 per session). On a 57-token generic-word probe the loose classifier accepts 32/57, strict 0/57 while keeping 13/14 true positives.
**Evidence:** RESULTS.md 1; probe W-2
**Gated on:** -
