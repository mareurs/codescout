---
kind: entry
status: fixed-verified
title: 'doc find: a filter object with two fields is refused, though the text says "MongoDB-style" and MongoDB reads it as "and"'
closed: 2026-12-30
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:82e667fc-d86d-4a9f-a136-54b9d8fa74e9'
- '2026-12-30 inbox -> fixing codescout:82e667fc-d86d-4a9f-a136-54b9d8fa74e9'
- '2026-12-30 fixing -> fixed-verified codescout:82e667fc-d86d-4a9f-a136-54b9d8fa74e9'
session: 82e667fc-d86d-4a9f-a136-54b9d8fa74e9
severity: low
status_since: 2026-12-30
tool: doc
---

**Seen:** the first `filter` call of 2 of the 17 agents that used it from 2026-11-08 to 2026-12-30 was refused for this (2026-12-03 and 2026-12-20). Reproduced on 2026-12-31:

```
codescout call doc '{"action":"find","kind":"bug","limit":1,"filter":{"status":{"eq":"fixed"},"title":{"contains":"filter"}}}'
-> leaf must have exactly one field, got 2
```

The same query with `{"and":[{...},{...}]}` works.

**Worse case, found on 2026-12-31:** `and`, `or` or `not` beside a field dropped the field in silence. `{"and":[{"kind":{"eq":"bug"}}],"status":{"eq":"fixed"}}` gave 380 `fixed` of 500 rows, with `wontfix` and `mitigated` among the rest; the wrapped form gives 500 of 500.

**A review found more:** both real calls also wrote a plain value (`"severity":"high"`, `eq` in MongoDB) and asked for a field of a box entry, which `doc find` does not have. And `eq` on `tags` compared the whole list, so it found nothing in silence.

**Fix:** `15c940fb2` and `a710d9eb6` (plain value, `{}`, `eq` on a list, the unknown-field text names `codescout box <key> list`), merged into `experiments` on 2026-12-31.

**Why agents write it:** the text of `filter` says "MongoDB-style filter without `$`". In MongoDB, several fields in one object mean "and". The text does not say that this part is missing, so the name promises more than the filter does.

**Cost:** one extra turn; the hint names the fix.

**Fix idea:** read an object with several fields as "and" of its leaves (IRON LAW F, Lenient). `compile_leaf` and `eval_leaf` in `src/librarian/filter.rs` both hold the check. If it stays refused, say in the text of `filter` that one object holds one field (IRON LAW G, "state only where codescout differs").

**Near it:** [[2026-08-18-entry-filter-is-rejected-instead-of-meaning-every-entry]] (box codescout/pika): the same check refuses `{}`. One change can settle both: no field means every entry, several fields mean "and".

## Closed

15c940fb2 and a710d9eb6: the failing query gives only the rows it asks for; 4,228 librarian tests pass after the rebase; three independent review passes
