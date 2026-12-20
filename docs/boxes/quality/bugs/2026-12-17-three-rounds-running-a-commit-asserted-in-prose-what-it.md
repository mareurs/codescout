---
kind: entry
status: superseded
title: Three rounds running, a commit asserted in prose what it measured otherwise in code — measured facts and derived claims have no connecting gate
closed: 2026-12-20
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-20 open -> superseded codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: med
status_since: 2026-12-20
---

## F-20 — Three rounds running, a commit asserted in prose what it measured otherwise in code — measured facts and derived claims have no connecting gate

**Valid:** dated 2026-08-26

**Observed:** 2026-08-26, diagnosed by the Task 2b implementer at the end of its second fix
round on the blast-radius eval, after the third consecutive review found the same shape.

**When:** Building a measurement instrument whose credibility rests on documented numbers —
calibration bars, worst-survivor tables, partition claims.

**The pattern, in its own words:** *"measured facts live in test output, derived claims live
in docstrings, nothing connects them."*

**Got — four instances, all in one task, none caught by a gate:**

1. `_is_leak`'s docstring said *"LIFT_BAR[3] sits ABOVE the lift ceiling of 34.33, so the
   k=3 clause cannot fire at all"* — in the documentation of the one function the entire
   guard turns on, after the task had moved the ceiling to 20.83 and the bar to 10.5. It
   told the next re-deriver the exact belief the task was commissioned to refute.
2. The generator's module docstring declared *"a MEASURED 2/2/2 partition"* while the test
   it named as its keeper asserted 4/4/4 — in a sentence whose own point was that a stale
   comment is what tests exist to prevent.
3. The liveness docstring argued for a `MAX_NEAR_DEGENERATE` population clause the same
   commit had deleted, contradicting an in-body comment forty lines below, so the function
   carried two mutually exclusive accounts of its own band.
4. The form-pair passage asserted *"every form-pair OR sits precisely ON the recall floor"*
   while the same commit's `EXCLUSIVE_AMONG_DEPENDENTS` comment, 150 lines away, recorded
   two forms at 9 of 12 and 6 of 12. Measured distribution over 15 pairs:
   `{4: 6, 6: 1, 7: 1, 8: 2, 9: 2, 10: 2, 12: 1}`. **This one originated in a controller
   ruling** — see the cost note below.

Also: five stale `n=6` prose sites survived a round *dedicated* to fixing seventeen of them,
two of which contradicted text that same commit had written; and `calls getattr` was
documented as "65 files, 4 of 6, the worst single predicate" when it was 86 files, 6 of 12,
and no longer the worst.

**Probable cause:** the numbers in these docstrings were true when written and are derived
from a tree that moves. This fixture's `.py` count went 188 → 206 → 250 across three tasks,
and every derived figure silently expired at each step. Nothing re-reads a docstring; the
tests that *could* falsify these claims compute their own values and never compare.

**Severity:** high — for an instrument, the documentation is part of the deliverable. Every
one of these told a future re-deriver something false about how the guard works, and the
one in `_is_leak` would have propagated the retired conclusion into the next calibration.
The reviews caught all four, but a review is a person reading, which is precisely the
enforcement model [[F-19]] shows is absent here.

**The controller-ruling instance is the sharpest.** Instance 4 entered the code because
*I* asserted it in a fix dispatch, confusing declared carriers with tree matches. The
implementer had no reason to re-measure a premise handed down as settled, so it wrote the
false claim into the instrument faithfully. **A controller ruling is a claim and needs the
same gate as code** — it should carry its measurement or be marked as unverified.

**Status:** open — the repair is proposed and deliberately deferred, not dropped.

**Fix idea / Pointer:** the implementer's own proposal, which it asked to have scoped
rather than bolted on: regex the survivor tables out of `_is_leak`'s and the family guard's
docstrings and compare them against a live sweep, the way `null-control-n12.txt` is now
parsed and compared against `NULL_P90` (that one *was* fixed this way and works). Deferred
in the SDD ledger to after the pilot, because the pilot may invalidate the design outright
— as round 7 did for the sibling eval — in which case those docstrings are rewritten
anyway. Pairs with [[F-19]]: this is the same enforcement gap one level down, where
[[F-19]] is *tests* nothing runs and this is *numbers* nothing checks.

**Index row:** | F-20 | Four times in one task, a commit asserted in prose what it measured otherwise in code — one of them from a controller ruling | open |

**Promoted from:** [[2026-08-26-three-rounds-running-a-commit-asserted-in-prose-what-it]]

## Closed

Moved on 2026-12-20 to the prompt-engineering repository, where the code it describes lives (the blast-radius eval's docstrings that assert measured numbers). Its quality/bugs box there holds the entry with the same text, severity and status notes, and from now on it is the entry to read and to update. This is not a defect of codescout code, so nothing is left to do here. The entry was promoted into this box on 2026-12-17 from a work-stream log of the prompt-surface measurement, which keeps its history.
