---
lifetime: ledger
singleton: false
summary: decisions about the system, with their alternatives and what they cost
box: knowledge
collection: adr
version: 1
type: decision
commit: new-entries
hot_cap: 12
---

# {title}

Decisions about the system, with their alternatives and what they cost.

## What goes in

- A choice that later work must respect. One decision per entry.
- Not here: a working rule or a trap, a bug, an idea that nobody proposes to decide.

## How an entry lives

The verbs below follow `codescout box <key>`.

- `add --title "..."` files it `accepted`. A proposal: add `--status proposed --revisit_when "<what decides it>"` (or `--revisit_by YYYY-MM-DD`), later `accept <entry>`.
- `adopt <entry> --text reason -`: carried into another entry; the reason is `**Adopted as:** [[key]]`. `drop <entry> --text reason -`: withdrawn.
- A decision that replaces one: `supersede <old> --title "..."`.
- Anchor a decision that code implements: `--anchor <path>` or `<path>#<symbol>`. After you checked that it still holds: `reaffirm <entry>`.
- A premise that is an entry is a `**Rests on:** [[key]]` line.
- Your change conflicts with an accepted entry: do not pick a side. Propose to keep it and change the work, amend it or supersede it, and show the user before you edit either.

## Entry template

**Decision:** one sentence.

**Scope:** what it covers, and what it does not.

**Context:** the constraints and drivers, dated.

**Alternatives considered:** each, with why it lost.

**Consequences:** now easier; now harder.

**Change scenarios absorbed:** the named future changes it protects against.

**Revisit-when:** the trigger.

**Evidence:** the path:line or symbol that implements it.
