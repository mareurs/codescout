---
kind: entry
status: settled
title: 'PV-11: RESOLVED — `unrecorded` dominates only at whole-repo scope, NOT at working-diff scope'
closed: 2026-11-25
created: 2026-11-25
entry_kind: gap
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-11
**Type:** gap
**Status:** settled
**Priority:** -
**Title:** RESOLVED — `unrecorded` dominates only at whole-repo scope, NOT at working-diff scope
**Detail:** The design assumption 'unrecorded will dominate early' is TRUE for all-history (72-99% of lines unrecorded across 8 repos) and FALSE for the agent era: unrecorded lines are 17.1% / 8.9% / 14.5% / 0.1% / 0.1% for the five primary repos, 28.7-64.4% for three smaller ones. Method: a commit is session-covered if its timestamp falls inside a logged session window for that repo (+/-15min pad). This is an UPPER bound on recorded — a human commit landing during a session window counts as covered. Decides [[provenance-subsystem-recovered-entries:PV-17]]: at diff scope the third state is a minor annotation; at repo scope it swamps everything.
**Evidence:** round2_git.json
**Gated on:** -

#### PV-11 — RESOLVED — `unrecorded` dominates only at whole-repo scope, NOT at working-diff scope
`gap` · **settled** · resolves to [[provenance-subsystem-recovered-entries:PV-17]] · heading added 2026-08-28; title RECOVERED-VERBATIM 2026-08-31 from the pre-integration catalog snapshot, replacing a 2026-08-28 authored approximation that matched the canonical claim in substance but not in text (missing `RESOLVED — ` prefix, `NOT` lowercased)
