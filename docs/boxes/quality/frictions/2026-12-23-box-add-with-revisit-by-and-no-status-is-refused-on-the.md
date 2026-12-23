---
kind: entry
status: inbox
title: box add with revisit_by and no --status is refused on the default status open, though only blocked takes a date there
created: 2026-12-23
entry_kind: friction
friction_kind: other
log:
- '2026-12-23 inbox created codescout:64c1a07b-5fc9-4a4c-ac1f-7aab0395b0e4'
session: 64c1a07b-5fc9-4a4c-ac1f-7aab0395b0e4
severity: low
status_since: 2026-12-23
tool: box add
---

**What happened (2026-12-23 10:07 UTC, session 64c1a07b):** `codescout box runtime/residuals add --kind residual --title "..." --text body - '{"revisit_by":"2026-12-30"}'` exited 2 and wrote nothing:

`NOT DONE — the entry cannot be created: status "open" takes no revisit_by date or revisit_when event, remove it, or give the entry a status that takes one: blocked; fix each problem named`

The call named no status; `open` is the default of the collection. The second call, with `--status blocked` added, passed 8 seconds later.

**Cost:** one extra call, with the whole body sent twice. The refusal names the fix, so the cost is the retry, not the search.

**Why it may be worth a change:** the readme of `runtime/residuals` declares one status that takes a date, so the call has one meaning. CLAUDE.md, IRON LAW F: do what the agent meant and say it in one line. The same call already moves `revisit_by` under `fields` with a note.

**Idea, not decided:** when `add` gets `revisit_by` or `revisit_when`, no status, and the collection has exactly one status that takes one, use that status and print a note. Keep the refusal for a status the caller wrote, and when two or more statuses fit.

**Not measured:** how often other sessions hit this refusal.

**Related:** [[2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals]] (refusals of `add` for the grammar of its arguments).
