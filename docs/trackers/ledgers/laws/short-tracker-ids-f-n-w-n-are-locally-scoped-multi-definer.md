---
kind: entry
status: in-force
title: Short Tracker IDs (F-N/W-N) Are Locally-Scoped — Multi-Definer Is Expected
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
revisit_by: 2027-02-21
status_since: 2026-11-23
---

- Nearly every `docs/trackers/*session-log.md` runs its own `F-1`, `F-2`, `W-1`... counter.
- `link_scan` reports a short token (e.g. `F-8`, `W-2`) cited without a tracker name as `ambiguous` when 2 or more trackers define it. This is correct, not a bug: it declines to guess.
- Confirmed 2026-07-05: most of a 213-entry ambiguous sample was this pattern, concentrated in `prompt-hamsa-audit-log.md`.
