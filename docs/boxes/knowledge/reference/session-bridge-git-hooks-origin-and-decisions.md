---
kind: entry
status: in-force
title: 'session-bridge git hooks: Origin and decisions'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

Albert's batch `albert-feedback-2026-11-part1` (zip `~/Downloads/albert-feedback-2026-11-part1.zip`) was read and filed as the ledger `docs/boxes/quality/albert-feedback/` (collection key `albert-feedback`, 5 files, committed `a66ee6aec`). Operator decisions: generalize the Session-Id hooks in the claude-plugins `session-bridge` plugin with settings as env vars with defaults; codescout is the first consumer; hold is READ-only in v1 (no setter); codescout takes the core as a vendored byte-copy with a drift test; order = trailer hook first, then `pre-push` parity in pieces (operator said "ok, go" to: option 2 then option 1).

**Part of:** [[session-bridge-git-hooks-generic-core-state-todo-updated]]
