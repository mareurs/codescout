---
kind: entry
status: open
title: 'PV-18: Do unsourced spans ever block, or only ever warn?'
created: 2026-11-25
entry_kind: decision
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-18]]
**Type:** decision
**Status:** open
**Priority:** high
**Title:** Do unsourced spans ever block, or only ever warn?
**Detail:** Carried from the design exploration. Note the standing caution: codescout-companion is already aggressive about redirecting Read/Grep — stacking more hard blocks risks people disabling the plugin. [[2026-11-25-pv-5-m3-passes-its-threshold-but-does-not-measure:PV-5]] sharpens this: since M3 does not actually detect confabulation, blocking on it would gate work on a metric that does not measure what the block implies.
**Evidence:** design exploration; [[2026-11-25-pv-5-m3-passes-its-threshold-but-does-not-measure:PV-5]]
**Gated on:** [[provenance-subsystem-recovered-entries:PV-12]]
