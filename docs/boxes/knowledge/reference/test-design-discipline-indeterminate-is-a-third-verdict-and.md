---
kind: entry
status: in-force
title: 'Test-Design Discipline: indeterminate is a third verdict, and you need it'
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-14
---

Pass/fail forces a broken instrument to emit one of two answers, and both are lies. A
result whose *instrument* failed must be structurally distinct from a result that measured
something. quorum composes `indeterminate` whenever the assertions that ran do not match
the committed manifest of assertions expected — and carries it first-class through
aggregation rather than collapsing it into fail.

Our own instance: a checker missing its exec bit reports a clean `0/N`, character-identical
to a genuine floor (prompt-tdd OP-5). No amount of care at the reading end recovers that;
only a third verdict does.

### Corollary: never read a number off a working tree that has a live mutation in it

Ran the suite mid-fix-round, read a predicate at 11-of-12 truth sites, and built a whole
brief on it. The implementer's `TEMP-MUTATION-6` was applied at the time; on the real
generator that predicate is 1-of-12 at lift 0.22. Ask for a clean-tree run, or apply the
mutation yourself — a mid-round suite reads whatever the implementer currently has staged.

**Part of:** [[test-design-discipline-review-lenses]]
