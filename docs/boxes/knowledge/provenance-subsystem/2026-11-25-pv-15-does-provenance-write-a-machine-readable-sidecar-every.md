---
kind: entry
status: open
title: 'PV-15: Does /provenance write a machine-readable sidecar every run, or on request?'
created: 2026-11-25
entry_kind: decision
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-15]]
**Type:** decision
**Status:** open
**Priority:** med
**Title:** Does /provenance write a machine-readable sidecar every run, or on request?
**Detail:** Carried from the design exploration, undecided. Interacts with the out-of-band constraint: a sidecar every run is more useful for CI staleness checks but costs disk and write amplification on every session.
**Evidence:** design exploration
**Gated on:** -
