---
kind: entry
status: open
title: 'A recycling system for staging boxes: when a stream or scratch box ends, its entries are distilled or recycled, not only closed or promoted one by one'
created: 2026-12-08
entry_kind: idea
log:
- '2026-12-08 open created codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
status_since: 2026-12-08
when: next
---

**Valid:** dated 2026-12-08

## The use I want

A staging box (a sprint stream, a session log, `scratch`) holds entries that matter in the context of that box: notes, temporary decisions, lessons, residuals. When the box ends, today each entry is closed `done`/`dropped` or moved one by one with `promote` (the sprint template's `sweep` prints one command per entry). What the box learned as a whole is lost or copied by hand.

The operator (2026-12-08, during the Box v2 design): staging decisions are temporary in the context of their box "and then they disappear, or they are distilled or recycled. We must take this into account." A recycling step at the end of a staging box would, for example:
- condense several notes or findings into one lesson or law in a ledger, citing every source entry;
- keep the rule a temporary decision taught after the decision itself leaves force;
- merge near-duplicate residuals into one task in `runtime/residuals`;
- drop what nobody will act on, with one line why, in one batch.

## What exists today

- `promote` moves one entry to one target (`codescout box help promote`).
- `sweep` (sprint template verb) prints, per open entry, the command that places it.
- `end` refuses a stream with an entry that is not closed.
- No verb takes several sources into one target, and no record says that an entry was distilled from others (only `**Promoted from:**` for one source).

## Open questions

- Is recycling a verb (`promote` with several sources), a step of `end`, or an agent-run review (like the hygiene sweep) that the operator approves?
- What does a distilled entry cite: every source key, or a pointer to the ended box?
- Can it run before the box ends, for a long stream?

## Context

Box v2 design: `docs/superpowers/specs/2026-12-08-box-v2-types-and-roles-design.md` (staging collections, `promote` kept as the one routing verb; recycling is a non-goal there that the design must not block). Decision: carbon-migration `2026-12-08-box-v2-partition-entry-types-are-named-once-a-small-core-set`.
