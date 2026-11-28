---
kind: entry
status: settled
title: 'PV-23: The instrument must not write into the corpus it measures'
closed: 2026-11-25
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-23]]
**Type:** hazard
**Status:** settled
**Priority:** med
**Title:** The instrument must not write into the corpus it measures
**Detail:** Probe-discovered. The probe wrote sessions.json and vocab/*.json into the repo whose symbol vocabulary it was building; document frequency inflated 6.2x (35,496 -> 221,214) with no error raised, caught only by an incidental ratio check. Not statically scoutable — the overlap is created by RUNNING the pipeline. Assert the exclusion in the walker and log the excluded-path count every run.
**Evidence:** [[reconnaissance-patterns:R-51]]; probe F-2
**Gated on:** -
