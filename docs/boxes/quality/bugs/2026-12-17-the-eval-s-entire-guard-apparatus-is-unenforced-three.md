---
kind: entry
status: superseded
title: The eval's entire guard apparatus is unenforced — three independent facts compound so that no gate can ever be attached
closed: 2026-12-20
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-20 open -> superseded codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: high
status_since: 2026-12-20
---

## F-19 — The eval's entire guard apparatus is unenforced — three independent facts compound so that no gate can ever be attached

**Valid:** dated 2026-08-26

**Observed:** 2026-08-26, out-of-scope observation from the opus re-review of Task 2's fix
round 1 on the blast-radius eval. Surfaced while verifying that the round's new guards
could actually fail.

**When:** After a round whose entire deliverable was falsifiability — pinning every
calibration bar and giving the leak sweep a positive control.

**Expected:** That a suite of guards, once written and green, protects the fixture against
regression the way any test suite does.

**Got (three facts that compound, each measured):**

1. `prompt-engineering:pyproject.toml:36` sets `testpaths = ["tests"]`, so a bare `pytest`
   collects **zero** scenario tests — 408 of 408 node ids under `tests/`
   ([[F-13]], measured 2026-08-25).
2. The repo has **no `.github/` directory**, so nothing runs `scenarios/` in CI at all.
3. `scenarios/blast-radius/` deliberately carries a **permanently-failing** test
   (`test_every_dependent_changes_when_the_defect_is_fixed`, awaiting Task 3's `golden.py`;
   a second, `test_no_bar_sits_above_the_lift_ceiling`, was also red for a round). So even
   if someone attached a gate, **green is never the expected state** and the gate could not
   be written as "exit 0".

And separately, running the two scenario suites together fails: `pytest scenarios/` yields
**21 failures** — the whole of `blast-radius/test_fixture.py` — because
`gen_fixture` / `test_fixture` / `null_control` are ambiguous module names and each
scenario's `conftest.py` puts its own directory on `sys.path`. Measured 2026-08-26:
`21 failed, 301 passed in 16.74s`. Collection itself is clean (353 collected), so this is a
runtime resolution failure, not a collection error.

**Probable cause:** the scenario directories were built as *instruments run by hand during
an eval*, not as a test suite. Every convention that makes a suite enforceable — a
collectable path, a CI job, an all-green invariant, unambiguous module names — was
therefore never established, and each subsequent scenario inherited the gap.

**The shape worth naming:** the re-review put it precisely — *"every guard this round added
is enforced only when a human explicitly targets the directory and reads which tests are
red — the same 'a print no test reads' shape that I1 was filed against, one level up."*
Finding I1 was that `null_control.py` printed a drift detector no test consumed. The repair
was to make tests consume it. But the tests themselves are consumed by nobody.

**Severity:** high — not because anything is broken today, but because the entire
investment in this eval's trustworthiness is uncollected. The fixture's anti-oracle
guarantees, the 4/4/4 partition, the re-derived calibration and the falsifiability layer
are all real and all verified once, at the moment they were written. Nothing re-checks them
when the tree changes — and the tree has already changed three times under them
(188 → 206 → 250 `.py` files), each time silently invalidating any bar that was not
re-derived.

**Status:** open — deliberately not fixed inside the SDD run. It is repo-level work, and
folding it into a task whose acceptance criterion is a red test would have been incoherent.

**Fix idea / Pointer:** three separable pieces, in dependency order. (1) Disambiguate the
module names or load scenario modules by path rather than by `sys.path` insertion — this
one is a genuine bug and blocks the other two. (2) Replace the permanent-red convention
with a marker (`@pytest.mark.awaiting_task3`) and a deselect, so "all green" becomes
expressible. (3) Add a CI job over `scenarios/` once (1) and (2) hold. Pairs with [[F-13]],
which found the collection half of the same gap; this entry is what makes it consequential
rather than merely inconvenient.

**Index row:** | F-19 | The eval's guard apparatus is unenforced — no collection, no CI, and a permanent red makes "all green" inexpressible | open |

## Now

Re-measured 2026-12-17 in prompt-engineering (b5b0456):
- Fact 1 holds: pyproject.toml `testpaths = ["tests"]`, so a bare `pytest` collects no scenario test.
- Fact 2 holds: the repo has no `.github/` directory, so no CI runs `scenarios/`.
- Fact 3 is gone: `golden.py` exists, and `pytest scenarios/blast-radius` gives 462 passed, `pytest scenarios/hidden-info` gives 307 passed. Green is expressible again, one scenario at a time.
- The combined run changed shape: `pytest scenarios/` now aborts with INTERNALERROR, because `scenarios/ab-laws-a70/test_check_ab.py` calls `sys.exit(0)` at import (line 65). The old 21 failures from ambiguous module names were not reached, so piece (1) is unproven, not fixed.
- Open: piece (3), a CI job, and a collectable path for `scenarios/`.

**Promoted from:** [[2026-08-26-the-eval-s-entire-guard-apparatus-is-unenforced-three]]

## Closed

Moved on 2026-12-20 to the prompt-engineering repository, where the code it describes lives (the eval's guard apparatus (collection, CI and gates over scenarios/)). Its quality/bugs box there holds the entry with the same text, severity and status notes, and from now on it is the entry to read and to update. This is not a defect of codescout code, so nothing is left to do here. The entry was promoted into this box on 2026-12-17 from a work-stream log of the prompt-surface measurement, which keeps its history.
