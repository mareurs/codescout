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

**Measured again 2026-11-23** (`codescout box frictions check`, exit 1): four entries are `fixed-verified` with no FR-N, not one (`2026-11-23-no-verb-of-the-adr-box-changes-a-field-of-an-entry-edit`, `2026-11-21-the-ledger-recipe-gate-reports-a-prose-quote-of-the-append`, `2026-11-21-memory-box-frictions-refuses-every-action-a-vanished-catalog`, `2026-11-21-codescout-box-key-verb-help-prints-the-help-of-box-and-a`), and two tags (`edit-tools`, `usage-db`) are used once and are not in Known tags.

The remedy named above does not fit: by its help text `admit` takes an entry whose status is `inbox` and whose body holds the four evidence parts, and these four are past that status. Not run on them, because a run that did not refuse would write into entries of other sessions. What would close it: the operator picks one of (a) give each of the four an `fr` field by hand, with the next free numbers, (b) change the rule of `.codescout/scripts/frictions/check.py` so an entry that never went through `admit` is not asked for an FR-N, (c) move the four to a status that needs none. The two tags go into the Known tags of `docs/trackers/frictions/entry-template.md` or are merged into a known tag.
