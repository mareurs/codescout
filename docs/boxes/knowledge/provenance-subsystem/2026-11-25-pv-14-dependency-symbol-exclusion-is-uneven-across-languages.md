---
kind: entry
status: open
title: 'PV-14: Dependency-symbol exclusion is uneven across languages'
created: 2026-11-25
entry_kind: gap
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** [[provenance-subsystem-recovered-entries:PV-14]]
**Type:** gap
**Status:** open
**Priority:** low
**Title:** Dependency-symbol exclusion is uneven across languages
**Detail:** Two repos (one Kotlin, one Python) exposed dependency sources only as JAR-internal paths, yielding an empty exclusion set. Codebase-specific counts there may be slightly inflated; cross-repo and structural filters partially compensate. Affects per-repo comparability, not the headline verdicts.
**Evidence:** RESULTS.md 6; probe vocab build
**Gated on:** -
