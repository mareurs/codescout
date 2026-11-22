---
kind: collection
title: Horizon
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
---

# Horizon

The direction of the box and ledger system: where it could go next, the ideas we have not started, the experiments we run to judge them, the open questions, and the calls we made. The stream `residuals` looks back: it records what a finished step left open. This ledger looks forward: it records what has not started. It never ends. A direction changes, and an entry closes when it is adopted or dropped.

Open this box when you need the whole picture: `codescout box horizon` prints this text and the entries that need attention.

## The picture

- A box is a folder that teaches its own use: a collection, its schema, its verbs and its state. Nothing in that contract names code, so a box can hold any subject.
- Five lines of work meet at one write door, `codescout.doc.*`: identity (committed files are the only store, the catalog is a derived index), collections, code mode, boxes, and the memory-and-surface work. A verb is a rule of its box. The store behind the door can change and no verb changes.
- The next level: boxes cite each other, and a mechanism creates a box and ends it. Each claim of that level is a `direction` entry of this ledger.

This section holds only what stays true while the entries change. Change it when a direction is adopted or dropped, not when an idea is added.

## What goes in an entry

One entry per claim. The entry kind says what it is:

- **direction**: a claim about where the system goes. Say what it rests on (what was read or measured, with the date), what it costs, and what would show that it is wrong.
- **idea**: something we could build. Say what exists today and what is missing. An idea without that check is not ready.
- **experiment**: a test or a measurement that judges a direction or an idea. Name the question, the instrument and what the instrument cannot see. When it has run, add the command and the result.
- **question**: a decision that belongs to the operator. Say what each answer costs.
- **decision**: a call that was made, with the reason, and whether it can be reversed.

## Relations

An entry names what it depends on with a labelled line in its body, for example `**Rests on:** [[key]]`. When that target closes, the dependent entry is due for a new look. A direction that changes gets a new entry with `**Supersedes:** [[old-key]]`; the old claim is not rewritten. An idea that becomes a spec or a plan gets the status `adopted` and a line `**Promoted to:** [[key]]`.

## Fields

- `when`: `now`, `next` or `later`. It is an order of attention, not a date.
- `source`: where the entry came from: a document, a session or a dated conversation.

## Statuses

- `open`: stated, and nobody works on it. Open entries show in the session-start hot view.
- `exploring`: someone works on it or tests it.
- `parked`: put aside on purpose. Needs a `revisit_by` date; the entry returns to the hot view on that date.
- `adopted`: it became a spec, a plan or a rule. The entry names it. Terminal.
- `dropped`: decided against. The entry says why. Terminal.

## Verbs

- `add`: a core verb. It files one entry, commits it as `commit: new-entries` says, and refuses a live entry with the same title. `codescout box horizon add '{"entry_kind":"idea","title":"…","fields":{"when":"next"}}' --text body - <<'EOF'` … `EOF` (the body goes raw; `when` and `source` go inside `fields`). JSON made by a script: `codescout box horizon add --encoded < entry.json`.

## Rules

- Write in English.
- File with `codescout box horizon add`, so the new entry is committed by the box and nothing else is.
- Annotate an entry with `doc(update)` on that entry. The `log` in its frontmatter keeps the status history.
- Scope: the box and ledger system only. A capability of codescout outside that system goes to `docs/trackers/capability-proposals.md`. What a finished step left open goes to the stream `residuals`.
