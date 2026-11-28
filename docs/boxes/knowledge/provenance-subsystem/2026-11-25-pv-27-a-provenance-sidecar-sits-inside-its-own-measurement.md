---
kind: entry
status: open
title: 'PV-27: A provenance sidecar sits inside its own measurement domain permanently and by design'
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-27
**Type:** hazard
**Status:** open
**Priority:** high
**Title:** A provenance sidecar sits inside its own measurement domain permanently and by design
**Detail:** Upgrade of [[provenance-subsystem-recovered-entries:PV-23]] from probe hygiene to a standing design constraint. The sidecar consumes the session tool-call log and writes attribution records plus `Derived-From:` commit trailers. Those records then become part of subsequent sessions' context and subsequent commits' history — so the instrument is inside its own corpus permanently, not accidentally as in the probe. Two concrete requirements: (a) exclusion asserted AND logged at pipeline entry, every run; (b) a staleness check reading git history must not treat its own trailers as derived-from evidence, or provenance becomes self-confirming.
**Evidence:** [[provenance-subsystem-recovered-entries:PV-23]]; [[reconnaissance-patterns:R-51]]
**Gated on:** -

#### PV-27 — A provenance sidecar sits inside its own measurement domain permanently and by design
`hazard` · **open**
