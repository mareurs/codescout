---
kind: entry
status: recorded
title: 'T-21: The docs demonstrated the dangerous path for the narrow task'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-21
**Tool:** artifact
**Verdict:** legitimate
**Summary:** Flipping one row's status on a 24-row tracker required re-sending all 24 rows through patch={params:...}, whose RFC 7396 array semantics *replace* the collection — the same call had already taken this queue from 19 rows to 1 earlier in the same session. artifact(action='update_entry', entry_id=..., fields=...) now patches one row in place (three rows flipped, entries_total 24 before and 24 after), and artifact(update) reports entries_before/entries_after on every params write, so a mistaken replace is visible in the response that performed it. NOTE: no **Verdict:** line in the section.
**Prompt gap:** The prompt-side half is the sharper finding: CLAUDE.md's own worked example for this tracker was the read-then-write that causes the loss (params={observations: [...existing..., new]}), and its step 2 used edit_markdown on a managed file, which is refused. Both corrected, along with two librarian-guide sections that recommended artifact_augment(merge=true) for adding rows. General shape: when a tool has a safe narrow path and a dangerous general one, the docs must not demonstrate the general one for a narrow task.

### T-21 — The docs demonstrated the dangerous path for the narrow task

Flipping one row's status on a 24-row tracker required re-sending all 24 rows through
`patch={params:…}`, whose RFC 7396 array semantics **replace** the collection. That call
had already taken this queue from 19 rows to 1 earlier in the same session.

`artifact(action="update_entry", entry_id=…, fields=…)` now patches one row in place —
three rows flipped, `entries_total` 24 before and 24 after — and `artifact(update)`
reports `entries_before`/`entries_after` on *every* params write, so a mistaken replace
is visible in the response that performed it.

The prompt-side half is the sharper finding: **CLAUDE.md's own worked example for this
tracker was the read-then-write that causes the loss** (`params={observations:
[...existing..., new]}`), and its step 2 used `edit_markdown` on a managed file, which is
refused. Both corrected, with two librarian-guide sections that recommended
`artifact_augment(merge=true)` for adding rows.

General shape worth carrying: when a tool has a safe narrow path and a dangerous general
one, the docs must not demonstrate the general one for a narrow task.
