---
kind: entry
status: open
title: 'BL-95: commit of a shared tracker file carries a peer''s edits: decide the route'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 3. **Bug:** [[2026-11-24-a-commit-of-a-shared-tracker-file-carries-another-session-s]]

**Next:** Decide the route: a cached or incremental provenance index, a cheap commit-time signal, or the rule "commit by explicit hunk".

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: No provenance check in the pre-commit gate: the hits in scripts/pre-commit-ledger-counts.py (lines 1020, 1429, 1499) are message text naming `file-provenance.py`, not a call; `file-provenance.py` measured 32 s per path (2026-12-17).
