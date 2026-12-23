---
kind: entry
status: wontfix
title: box add with revisit_by and no --status is refused on the default status open, though only blocked takes a date there
closed: 2026-12-23
created: 2026-12-23
entry_kind: friction
friction_kind: other
log:
- '2026-12-23 inbox created codescout:64c1a07b-5fc9-4a4c-ac1f-7aab0395b0e4'
- '2026-12-23 inbox -> wontfix codescout:64c1a07b-5fc9-4a4c-ac1f-7aab0395b0e4'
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

**Measured 2026-12-23:** once in 30 days. Method: every `call:box` row with verb `add` in the 15 `usage.db` files of this machine that hold such rows, 2026-11-23 to 2026-12-23: 8,672 `add` calls, 425 failed. The refusal "takes no revisit_by" on an `add` with no status: this call only. The one other session with such a failure was a deliberate probe (b813118c, 2026-12-17). Counted over `add` and `edit`, the refusal text came 6 times outside the probe, in 5 sessions; the other 5 are 4 `edit` calls and one `add` that named its status `waiting`, so the idea above would not have helped them. Blind spots: other machines, rows before 2026-11-23, and an agent that left the date out to avoid the refusal.

**Related:** [[2026-12-18-box-verbs-do-not-share-one-vocabulary-292-grammar-refusals]] (refusals of `add` for the grammar of its arguments).

## Closed

Measured once in 30 days over 8,672 `add` calls, and the refusal already names the status to use. A rule that picks the status would cost more than one repeated call a month. Reopen if the refusal comes back in other sessions.
