---
kind: entry
status: done
title: 'BL-95: commit of a shared tracker file carries a peer''s edits: decide the route'
closed: 2026-12-18
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-18 open -> done codescout:9d56d5a3-7ff3-49d2-aed8-b677b149a1e1'
status_since: 2026-12-18
---

**Phase:** 3. **Bug:** [[2026-11-24-a-commit-of-a-shared-tracker-file-carries-another-session-s]]

**Next:** Decide the route: a cached or incremental provenance index, a cheap commit-time signal, or the rule "commit by explicit hunk".

**Measured 2026-12-18 (operator: measure the exposure first):** proxy = one file committed by two different sessions (Session-Id trailer) within 60 minutes, per ISO week, on this repository since 2026-10-01 (`files/<this key>/exposure.py <repo> <since> [class]`). Flat trackers (`docs/trackers/`): 21 pairs in W47, 28 in W48, 0 in every week from W49 on (the move to one file per box entry). Box entries: 0 before W48, then 5, 1, 19 (W50), 14 (W51); read one by one, most look like hand-offs (one session files, another triages or fixes, 4 to 57 min later), which git alone cannot tell from a capture. Code: 43 pairs in W51. So the route this bug names (an append-shaped shared tracker) is closed by the box migration; what is left is a box entry or a code file edited by two live sessions, the same mechanism on another path class. Not measured: how many of those pairs held uncommitted peer content (needs transcripts).

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: No provenance check in the pre-commit gate: the hits in scripts/pre-commit-ledger-counts.py (lines 1020, 1429, 1499) are message text naming `file-provenance.py`, not a call; `file-provenance.py` measured 32 s per path (2026-12-17).

## Closed

Decided (operator, 2026-12-18): the tracker half is mitigated by the box migration (exposure measured above); the bug is closed mitigated, and the residual exposure of box entries and code is its own low bug [[2026-12-18-a-box-entry-or-code-file-edited-by-two-live-sessions-can]].
