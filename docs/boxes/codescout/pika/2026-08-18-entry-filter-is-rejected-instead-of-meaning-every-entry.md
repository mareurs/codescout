---
kind: entry
status: landed
title: '`entry_filter={}` is rejected instead of meaning "every entry"'
closed: 2026-12-30
created: 2026-08-18
entry_kind: friction
log:
- '2026-12-30 open -> landed codescout:82e667fc-d86d-4a9f-a136-54b9d8fa74e9'
status_since: 2026-12-30
---

### U-49 — `entry_filter={}` is rejected instead of meaning "every entry"

**Observed:** 2026-08-18, trying to read all entries of a params ledger to backfill headings.

```
artifact(action="get", id="52451519052d207c", entry_filter={})
→ leaf must have exactly one field, got 0
  hint: Each leaf has shape `{field: {op: value}}`. Wrap multiple fields with `and`/`or`.
```

**Got:** an error whose hint is about leaf *shape*, which is not the mistake. The intent — "no constraint, return everything" — is the obvious reading of an empty filter and the natural way to ask for a whole collection.

**Workaround found:** `entry_filter={"id": {"contains": "<PREFIX>-"}}`, which matches every row because every id carries its prefix. It works, and it is a tautology dressed as a filter — the sign of a missing affordance rather than a real constraint.

**Cost:** small per instance, paid four times in one session (once per ledger backfilled), each time re-deriving the same tautology. The `get` response already carries `entry_total` alongside `entries`, so "all rows" is clearly an expected shape.

**Fix idea:** treat `{}` as the identity filter and return the whole collection, or refuse it with a hint that names the tautology workaround. The first is better: an empty AST node has one sensible meaning, and the filter engine already reports `entry_total` for the unfiltered set.

**Fix (2026-12-31):** `{}` matches every entry: `a710d9eb6`, merged into `experiments`.

**Status:** open.

---

### Closed

a710d9eb6: an empty entry_filter gives all 45 entries of codescout-pika
