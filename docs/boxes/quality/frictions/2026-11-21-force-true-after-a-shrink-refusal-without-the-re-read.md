---
kind: entry
status: not-a-friction
title: '`force=true` after a shrink refusal without the re-read'
closed: 2026-12-20
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
- '2026-12-20 inbox -> not-a-friction codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-12-20
tool: edit_code
---

**Observed:** 25 forced after a refusal; 3 verified with no re-read

**Why it waits:** Content restoration cannot be checked in `usage.db`.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Closed

By design (read at the bytes of HEAD 523642634, 2026-12-21): `edit_code` refuses a shrinking replace with the hint 'Re-read the complete declaration ... If the reduction is intentional, repeat ... force=true' (src/tools/symbol/edit_code.rs ~1819-1832), which is the override the guard offers; an obeyed gate teaches. The entry itself says that whether the agent restored the body cannot be measured in usage.db.
