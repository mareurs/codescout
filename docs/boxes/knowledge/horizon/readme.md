---
kind: collection
title: Horizon
lifetime: ledger
commit: new-entries
entry_kinds:
- direction
- idea
- experiment
- question
- decision
fields:
  when:
    type: enum
    values:
    - now
    - next
    - later
  source:
    type: scalar
hot_cap: 12
initial_status: open
key_style: dated
owner: codescout maintainer
stale_after: 60d
statuses:
  open: open
  exploring: open
  parked: deferred
  adopted: terminal
  dropped: terminal
  superseded: terminal
  promoted: terminal
---

# Horizon

The direction of the box and ledger system: ideas not started, the experiments that judge them, open questions and the calls made. `residuals` looks back at what a finished step left open; this ledger looks forward. It never ends: an entry closes when it is adopted or dropped. A box is a folder that teaches its own use, and nothing in that contract names code; each claim about where the system goes is a `direction` entry, so change this text when a direction is adopted or dropped, not when an idea is added.

## What goes in an entry

- **direction**: where the system goes. Say what it rests on (dated), what it costs, and what would show it wrong.
- **idea**: something we could build. Say what exists today and what is missing; without that check it is not ready.
- **experiment**: a test that judges a direction or an idea. Name the question, the instrument and its blind spot; when run, add the command and result.
- **question**: a decision for the operator. Say what each answer costs.
- **decision**: a call made, with the reason and whether it can be reversed.

## Relations

`**Rests on:** [[key]]` names a dependency; when the target closes, the dependent gets a new look. `codescout box <key> supersede <old>` files a changed direction and closes the old decision as `superseded`. An idea that becomes a spec or plan is `adopted` with `**Promoted to:** [[key]]`.

## Fields and statuses

- `when` (`now`, `next`, `later`) is an order of attention, not a date. `source` is where the entry came from. Both go inside `fields` of the `add` JSON.
- `parked` needs a `revisit_by` date or a `revisit_when` event and returns to the hot view when it falls due. `adopted` names the spec, plan or rule it became. `promoted` (`codescout box knowledge/horizon promote <entry> --to-file docs/trackers/capability-proposals.md`) is an idea outside the scope below that moved to its CAP-N.

## Rules

- Write in English. Annotate with `doc(update)`; the entry's `log` keeps the status history.
- Scope: the box and ledger system only. A capability outside it goes to `docs/trackers/capability-proposals.md`; what a finished step left open goes to `residuals`.
