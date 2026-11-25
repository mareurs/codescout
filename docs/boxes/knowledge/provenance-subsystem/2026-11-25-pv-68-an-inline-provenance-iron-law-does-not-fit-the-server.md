---
kind: entry
status: open
title: 'PV-68: An inline provenance Iron Law does not fit the server_instructions slice cap'
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-68
**Type:** hazard
**Status:** open
**Priority:** med
**Title:** An inline provenance Iron Law does not fit the 2200-byte server_instructions slice cap
**Detail:** Rehomed by the tracker-hygiene sweep 2026-08-16 from tracker-as-skill-session-log F-1 (now archived at docs/trackers/archive/tracker-as-skill-session-log.md). The friction: any provenance rule stated inline in the server_instructions surface collides with the 2200-byte slice cap that `prompts::redesign_invariants::source_md_under_cap` enforces — the surface has no room for a new Iron Law without evicting an existing one. Consequence for the programme: provenance guidance must either ride an on-demand get_guide topic rather than the auto-injected slice, or displace something already there, and that trade has never been made explicitly. Related: the shared-branch hazard (concurrent commits grow the slice under you) documented in src/prompts/README.md via 92eb2a3c.
**Evidence:** tracker-as-skill-session-log F-1; src/prompts/mod.rs source_md_under_cap; docs/issues/archive/2026-05-31-prompt-slice-over-cap-concurrent-commit.md
**Gated on:** -

#### PV-68 — An inline provenance Iron Law does not fit the server_instructions slice cap
`hazard` · **open**
