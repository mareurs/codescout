---
kind: entry
status: done
title: The plan put the leak sweep in the wrong file, so following it literally would have deleted the anti-oracle guard and reported green
closed: 2026-08-25
created: 2026-08-25
entry_kind: friction
status_since: 2026-08-25
archived: 2026-12-01
---

## F-16 — The plan put the leak sweep in the wrong file, so following it literally would have deleted the anti-oracle guard and reported green

**Valid:** dated 2026-08-25

**Observed:** 2026-08-25, pre-dispatch reconnaissance for Task 1 of
`docs/superpowers/plans/2026-08-25-unanchored-blast-radius-eval.md`
(subagent-driven execution, before any subagent ran).

**When:** Reading Task 2 Step 5 while composing the Task 1 dispatch.

**Expected (plan):** Task 2 Step 5 — *"The copied `gen_fixture.py` already carries the
75-predicate / 140,675-combination sweep. Add six predicates naming the new forms."*
Task 2 Step 6 then runs `pytest scenarios/blast-radius/test_fixture.py -k leak -v -s`
and expects the worst surviving combination to print.

**Got (scouted reality):** none of the sweep is in `gen_fixture.py`. In
`prompt-engineering`, `STRUCTURAL_PREDICATES` is `scenarios/hidden-info/test_fixture.py:1028`;
`_score` is `:1311`, `_is_leak` `:1329`, `test_every_structural_predicate_is_a_live_instrument`
`:1382`, `test_no_structural_predicate_isolates_the_planted_set` `:1409`, and
`test_null_control_detects_an_injected_channel` `:1553`. Every one of them is in the
**test** file. `gen_fixture.py` mentions lift only in prose comments.

The compounding half: Task 1 Step 2 **creates** `scenarios/blast-radius/test_fixture.py`
from scratch (it is not a copy of the 1619-line hidden-info original). So the sweep, the
null control, the live-instrument guard and the site/filler disjointness check would all
have been absent from the new scenario entirely — and `-k leak` would have selected zero
tests and exited 0.

**Probable cause:** the plan was written from the spec plus a memory of where the sweep
"lives", never from the file. The two files sit next to each other and are named for the
same fixture, which is exactly the pairing that makes a location slip invisible on re-read.

**Workaround / ruling:** Task 2's scope grows explicitly — port the sweep machinery from
`hidden-info/test_fixture.py` into `blast-radius/test_fixture.py` and **retarget its truth
set** from the 12 tax sites to `gen_fixture.DEPENDENTS` (six). The retarget is real work,
not a copy: `_score`'s `n_sites`, the base rate, and the `LIFT_BAR` / `RECALL_FLOOR`
calibration are all keyed to the old truth-set size.

**Severity:** high — the failure mode is the silent-zero shape this very plan warns about
in three separate places (the missing exec bit reporting a clean `0/N`; `count: 0` against
233 files; `prompt-surface-measurement-session-log:F-13`'s bare-`pytest`-collects-nothing).
A green `-k leak` with zero tests selected is character-identical to a clean sweep, and the
anti-oracle guard is the single thing standing between this eval and a fixture where one
`grep getattr(` is the whole answer.

**Status:** fixed-verified — ruled and carried into the ledger before Task 1 was dispatched;
Task 2's dispatch will carry the retarget as a requirement.

**Fix idea / Pointer:** SDD ledger
`.superpowers/sdd/2026-08-25-unanchored-blast-radius-eval/progress.md`, pre-flight row 1,
`Ruling: GAP-A`. Pairs with [[F-17]] and [[F-18]] — same scout, same root cause.

**Index row:** | F-16 | The plan put the leak sweep in the wrong file; following it would have dropped the anti-oracle guard and reported green | fixed-verified |
