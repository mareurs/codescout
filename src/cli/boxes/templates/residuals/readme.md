---
lifetime: ledger
singleton: false
summary: work that a finished step or plan leaves undone
box: runtime
collection: residuals
version: 1
type: task
commit: new-entries
hot_cap: 12
---

# {title}

Work that a finished step or plan leaves undone.

## What goes in

- One piece of work per entry: what is left, why it was left and the first action to take.
- Name the files, and the step or plan it comes from.
- Not here: a bug, a decision, a rule.

## How an entry lives

The verbs below follow `codescout box <key>`.

- `add --title "..."` files it `open`.
- `take <entry>`: you work on it. `block <entry> '{"fields":{"revisit_when":"<the event>"}}'` (or `revisit_by`, a date): it waits; with no date it falls due after `stale_after`, else 90 days.
- `done <entry> --text reason -`: finished; the reason names the commit. `drop <entry> --text reason -`: it will not be done.
- Another entry covers it: `close <entry> superseded`.

## Entry template

**Left:** what is not done, and why it was left.

**From:** the step or plan, and the files.

**Next:** the first action to take.
