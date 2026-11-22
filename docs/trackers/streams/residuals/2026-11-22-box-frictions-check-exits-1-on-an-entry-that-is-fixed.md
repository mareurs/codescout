---
kind: entry
status: open
title: box frictions check exits 1 on an entry that is fixed-verified with no FR-N
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: integration of the box timeline, 2026-11-22
status_since: 2026-11-22
---

**Open.** `codescout box frictions check` runs `.codescout/scripts/frictions/check.py`, which exits 1 on entry `2026-11-21-codescout-box-key-verb-help-prints-the-help-of-box-and-a`: its status is `fixed-verified` and it has no `fr` field. The entry and the script are byte-identical on `experiments` at `9cea3aba5`, so the finding is not from the timeline work. The same finding was recorded at the rename of `promote` to `admit` (commit 8f9748106).

What would close it: give the entry an FR-N through `admit`, or change its status.
