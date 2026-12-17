---
lifetime: ledger
singleton: false
summary: operator rulings adopted from session reviews, with scope and evidence
box: knowledge
collection: mining/rulings
version: 1
entry_kinds:
- decision
statuses:
  adopted: open
  superseded: terminal
  dropped: terminal
initial_status: adopted
key_style: dated
commit: new-entries
hot_cap: 12
---

# {title}

Operator rulings adopted from session reviews. Each entry records one settled rule, the scope it covers, and the evidence it rests on.

## What goes in

- A ruling settled after reviewing session outcomes or recurring deviations. One ruling per entry.
- Not here: an unreviewed draft, a bug report, or a one-off task note.

## How an entry lives

The verbs below follow `codescout box <key>`.

- `add --title "..."` files an entry as `adopted`.
- Replaced by a newer ruling: `close <entry> superseded --text reason -`.
- No longer applies: `close <entry> dropped --text reason -`.
- A premise that is another entry is a `**Rests on:** [[key]]` line.

## Entry template

**Ruling:** one sentence stating the rule.

**Scope:** what it covers, and what it does not.

**Evidence:** the session review, measurement, or example it rests on.
