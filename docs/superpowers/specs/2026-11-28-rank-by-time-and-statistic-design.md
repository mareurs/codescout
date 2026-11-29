---
anchors:
- src/librarian/lifecycle/ranking.rs#rank_key sha256:1c3e51e34410012217568d60e0f439b0ffdf5382d99ceff7ff9a4ee2e92dcadc
- src/librarian/lifecycle/ranking.rs#rank_values sha256:02647a3ac001ca2fb6d1d0426119e8c1bcd8ab8b935e0311f4e3756cdebabfab
- src/librarian/lifecycle/schema.rs#parse_ranking sha256:21577b9fcfefba29a1715bd7896ac98293426f4ad783233ef81062f271e59b4a
- src/librarian/lifecycle/schema.rs#FieldType sha256:9ea758ab735ea443dddf6ddbb68d0635ee8af44f76b37e488474984b653c1ac2
- src/librarian/lifecycle/entry.rs#fits sha256:3b0bf83f81884e55cdb4854fd67f6e59c5a09a860951fcbca8f8a57b1fb3cd16
---

# Ordering by time and by a statistic: `rank:` takes dates and numbers

Date: 2026-11-28. Status: draft for approval. Part 3a of the self-contained box work (it was parked,
and the operator reopened it on 2026-11-28: "I would like to do the sort now").
Parent: `2026-11-27-self-contained-box-design.md`. Horizon entry:
`2026-11-28-number-and-date-field-types-arrive-with-the-first-sort-or`.

## Intent

A box orders its entries by the readme key `rank:`. Today `rank:` names enum fields only. The
operator wants the order of `list` and of the hot view to follow time (decisions, frictions) or a
statistic (the `statistics` collection of the eval-harness box). Both consumers already read `rank`:
`list` through `rank_key` (`src/cli/boxes/read.rs`), the hot view through `rank_key` and
`rank_values` (`src/librarian/lifecycle/hot_view.rs`).

## Goals

- `rank:` accepts, besides enum fields: the entry's time fields `created`, `status_since`,
  `revisit_by`, `closed`, and declared fields of the new types `number` and `date`.
- A `-` prefix on a name means newest or largest first. Without it the order is ascending: oldest
  or smallest first. For an enum field, ascending is the declared order, as today; `-` reverses it.
- `list` and the hot view follow the new `rank` with no new flag and no change in their code paths
  beyond the comparator.
- The field types `number` and `date` exist, opt-in: `fields: {n_cases: {type: number}, run_on:
  {type: date}}`. A wrong value is refused at write time and flagged by `check`, through the
  existing field-type problem.

## Non-goals

- A `list --sort <key>` flag. It reuses the same comparator and is a later, small change.
- Sorting `find` results, filter operators on fields (`gt`/`lt`), sorting by title or tags.
- Converting a numeric string to a number. A wrong type is refused; leniency can reuse the
  `understood` path of part 3b later.

## Anti-goals

- A box with no `rank:` changes order. A box whose `rank:` lists enum fields only keeps exactly
  its order.
- A second ordering concept (an `order:` key beside `rank:`).

## Approaches

| | What | Cost |
|---|---|---|
| A | `list --sort <field>` flag only | The hot view is not reached. |
| B (chosen) | Extend `rank:`. One comparator for `list` and the hot view. | Types and the comparator change together. |
| C | A new key `order:` beside `rank:` | Two orderings per box, with a precedence question. |

B costs the iron-law rule 1 (simplicity) nothing: it widens one existing key. It costs a little of
rule 2 (natural for an agent): `-` for descending is the known `sort` / Mongo `{created: -1}`
pattern (rule 7).

## The types

`FieldType::Number` and `FieldType::Date` join `Scalar`, `Enum`, `List`, `Ref` in
`src/librarian/lifecycle/schema.rs`. `Display` prints `number` and `date (YYYY-MM-DD)`; the
unknown-type message lists them. `fits` (`src/librarian/lifecycle/entry.rs`): a `number` accepts a
JSON number only; a `date` accepts a string that is a real calendar date as `YYYY-MM-DD`
(`2026-02-30`, `2026-11-28T10:00:00Z` and `"last week"` do not fit; `null` is skipped as today).
Values stay native, so no data migration.

## The rank terms

`rank:` is a list of names, each with an optional `-` prefix. A name is valid when it is: a
declared `enum`, `number` or `date` field, or one of `created`, `status_since`, `revisit_by`,
`closed`. `parse_ranking` (schema.rs) refuses any other name, a scalar, list or ref field, and a
name listed twice, one message each, naming the key `rank`. A `-` on a name is read as the
direction; a field name that begins with `-` cannot exist (field names are keys).

The comparison (`src/librarian/lifecycle/ranking.rs`, `rank_key`):

- A missing value sorts last, whatever the direction. This holds today for an enum field.
- A number compares by `f64::total_cmp`; a date by its calendar value; an enum by its declared
  position (today's rule). A built-in time field with no value (`revisit_by` absent) is missing.
- The terms are applied in listed order; the existing tie-breaks of `list` (newest `created`
  first) and of the hot view (`status_since` newest first, then key) stay behind them.
- `rank_key` needs the entry's own time fields, which are not in `fields`: the builder decides how
  `rank_key` receives them (for example one small struct of the four optional dates), and
  updates its callers (`read.rs`, `hot_view.rs`, `suspect_entry`).
- `rank_values` (the `rank` column of `list`, and `HotEntry.rank`) prints the value of each term
  as a string. It keeps today's rule for an enum field.

## Documentation

`.codescout/harness.md` (the `rank` line), and every place that says `rank` names enum fields
(the comment of `KEY_RANK` in schema.rs, the `list` help in `src/cli/boxes/core.rs`, and the box
readme docs the builder finds by grep). `CARD` in core.rs stays within its cap of 1150 bytes.

## Constraints

- Existing readmes parse and order as before. Prompt-surface rules of `CLAUDE.md` apply if a tool
  description changes (the `list` help text lives in `core.rs`).
- Agent-facing text states the current situation only.

## What is left to the builder

- The shape of the `rank` term in code (`RankTerm { name, descending }` or similar) and the struct
  that carries the time fields.
- Test layout; at least: enum order unchanged with and without `-`; a date term ascending,
  descending, missing last; a number term with negative, zero and float values; each built-in
  time field; two terms with a tie; parse refusals; the hot view orders by a time term; `list`
  orders by it; a real-binary test of `list` on a readme with `rank: [-status_since]`.
