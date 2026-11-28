---
kind: entry
status: adopted
title: Number and date field types arrive with the first sort or typed filter on a field
closed: 2026-11-28
created: 2026-11-28
entry_kind: direction
log:
- '2026-11-28 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
- '2026-11-28 open -> adopted codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
status_since: 2026-11-28
---

**Claim:** a readme gets `type: number` and `type: date`, and they are built together with the first request to sort `box list` by a field or to compare a field in a `find` filter. They are not built before it.

**Why not now:** today `fits` (`src/librarian/lifecycle/entry.rs`) already accepts a JSON number in a scalar field, so a number can be stored. Typing the field would only refuse a wrong value at write time. The eval-harness peer asked for sorting over time; the operator decided on 2026-11-28 that sorting is not needed now. A typed field with no sort or filter adds two type names for a small gain (iron law 1, simplicity).

**What it would be:** `FieldType::Number` and `FieldType::Date`, opt-in in `fields:`. A number accepts a JSON number; a date accepts a real calendar date as `YYYY-MM-DD`. Values stay native (a JSON number, an ISO date string), so a later sort or filter needs no data migration. `[[key]]`-style leniency (a numeric string read as a number, with a line that says so) can reuse the `understood` path built for `ref` in part 3b.

**Rests on:** the part 3b design `docs/superpowers/specs/2026-11-28-ref-field-type-design.md`; the peer's need in `extraction-eval` (`statistics`).

**What would show it is wrong:** the sort or filter request comes with a field that cannot be typed as one number or one date, or agents write wrong numbers and dates often enough to justify the refusal alone.

**Not checked:** how the `doc find` filter ops `gt`/`lt`/`gte`/`lte` compare a field value (as a number or as text). Check this first when the entry is picked up.

**The commit-order bug of `box new`** that was grouped with this work is already fixed (`5ae388cfc`).

## Closed

Adopted: the `number` and `date` field types and `rank:` by time and by a statistic landed on experiments (caea5ad52..d73d26d1d). A typed filter on a field is still open.
