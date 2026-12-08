---
kind: entry
status: not-a-friction
title: '`at_line` misses on `remove`'
closed: 2026-12-08
created: 2026-11-21
entry_kind: friction
friction_kind: other
log:
- '2026-11-21 inbox created codescout:764cde1f-06d2-45be-896e-ee2492e75b2e'
- '2026-12-08 inbox -> not-a-friction codescout:f1253ca4-b7e4-4b78-b7ce-04f6573549b6'
session: 764cde1f-06d2-45be-896e-ee2492e75b2e
severity: low
status_since: 2026-12-08
tool: edit_code
---

**Observed:** 5 rows (for example 192677)

**Why it waits:** May be the open bug `docs/boxes/quality/bugs/2026-11-22-symbols-returns-stale-ranges-and-mismatched-bodies-after.md`; unverified.

Source: the Watchlist of the frictions ledger, moved on 2026-11-21.

## Closed

Not shown to be a friction, 2026-12-08. The sampled row 192677 is gone (usage.db starts at row 280078). Of 17 `edit_code` errors that name `at_line`, the `remove` ones (for example row 398305: `at_line 279` against spans 263-268 and 272-277) are refused correctly and the reply lists the spans and the fix (`Pass a line inside one of the spans listed above`). The other kind, `expected near line N but that line is unrelated code — LSP positions are likely stale`, already says to refresh with `symbols(path)`. Whether an `at_line` goes stale after an earlier edit of the same file stays with the zombie bug `2026-11-22-symbols-returns-stale-ranges-and-mismatched-bodies-after`. Limit: I did not reproduce a stale line live. Reopen with a row where `at_line` names a line inside a span printed by `symbols()` just before.
