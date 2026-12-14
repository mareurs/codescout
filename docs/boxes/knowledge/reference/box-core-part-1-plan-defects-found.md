---
kind: entry
status: dropped
title: 'Box core part 1: Plan defects found'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

- The plan says a core-named script is never run, while `check.py` runs by design (the loop test excludes `check`, the `cli_box` tests run `check.py`). Ruled: `check.py` is the one exception.
- Task 7 Step 3: `ls | grep -v readme.md | wc -l` is a substring filter and drops entries with `readme.md` in their names (horizon: 15 against 16). `grep -v -x readme.md` is exact.
- The one-line refusal constraint and the card-first rule collide on the first call of a session; the card wins.

**Part of:** [[box-core-part-1-what-was-deferred-what-costs-what-2026-11-21]]

## Closed

Archived 2026-12-14 at the operator's word. Defects of a plan that is finished; box core part 2 is shipped.
