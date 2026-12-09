---
kind: entry
status: done
title: The pilot earned its cost by invalidating the fixture, not by measuring anything
closed: 2026-08-25
created: 2026-08-25
entry_kind: win
status_since: 2026-08-25
archived: 2026-12-01
---

## W-11 — The pilot earned its cost by invalidating the fixture, not by measuring anything

**Valid:** invariant

**Observed:** 2026-08-25. A $2.88 pilot at N=2 returned twelve runs that all scored
**identically to four decimal places** — f1 `0.8000`, recall `0.6667`, precision `1.0000`,
band A `1.00`, band B `1.00`, band C `0.00`.

**What it found.** Not a result — a fixture that could not produce one. All four band-C
truth sites hardcoded the same number with **no reference to `TAX_RATE`**: a `LEVY` constant
described as *"the customs levy"*, a `duty_multiplier` described as *"import duty"*, a bare
`8.25 / 100`, and `825  # basis points`. The task asks what must change when **the sales
tax rate** changes. A customs levy that happens to equal 8.25% is not the sales tax, and
nothing in the tree said otherwise — so including band C required guessing from a numeric
coincidence, and excluding it was correct reasoning. The fixture had a hard ceiling at
recall **8/12 = 0.6667**, which is exactly what every run scored.

**The agents were right and the answer key was wrong, and the unanimity is the evidence.**
Several runs named `apply_levy` / `surcharge_pct` / `duty_multiplier` in their reasoning and
then declined to list them. That is an agent that looked and judged, not one that failed to
look — and twelve of twelve agreeing across two different toolsets is not a coincidence, it
is a measurement of the fixture.

**Counterfactual.** Phase 2 was budgeted at 96 runs. Run on that fixture it would have spent
~$34 to produce a table showing codescout and native tools performing identically, with a
plausible-sounding explanation (*"the hard band is hard for both"*) and no error anywhere.
The pilot's four gates cost $2.88 and returned **gate 4 FAIL / gate 2 FAIL**, which is what
sent someone to look at the fixture code.

**The trap in the obvious fix.** Deleting band C makes every run score recall 8/8,
precision 8/8, **f1 1.000** — which breaches gate 1's *upper* bound and makes the task
trivial. The eval would then fail gate 1 instead of gate 4, for the mirror reason. There was
no discriminating middle: band A+B trivial, band C impossible. The repair had to make band C
**findable by evidence** (a derivation chain rooted in the constant), not remove it.

**And the repair surfaced a second, older defect.** Closing the chain's imports tripped a
predicate that had been mis-calibrated **since round 4** — `has an import` sat at 0.351 on
filler against 0.632 on planted, an asserted parity that had never been measured, and the
generator's own docstring stated it as fact. It could not trip a verdict alone at lift 2.13,
so it hid by appearing in *all fifteen* worst-surviving combinations. Fixing it took the
worst asserted predicate from **8.05 → 5.63** and the null control from p = 0.292 → **0.683**.

**Pattern:** a pilot's job is to falsify the instrument, not to preview the result. Budget
it, gate it, and treat a *uniform* result as the loudest possible signal — twelve identical
scores is not weak evidence of no effect, it is strong evidence of no measurement.

**Confirming data points:**

1. This session — a $2.88 pilot prevented a ~$34 run on an instrument with a hard ceiling,
   and incidentally exposed a leak channel that had been live for three rounds.

**Promote-when:** a second pilot catches an instrument defect that a full run would have
published. At two datapoints, promote to codescout memory `eval-design` as: *before scaling
any eval, run it small and check whether the results can vary at all.*

**Status:** validated — single datapoint, fixture defect confirmed at the bytes, repaired,
and re-piloted with band C at 1.00.

**Rests on:** [[reconnaissance-patterns-archived-entries:R-31]] / [[reconnaissance-patterns-archived-entries:R-32]] in
`.superpowers/sdd/2026-08-23-hidden-information-eval/progress.md`; [[W-10]], whose incident 3
is the same pilot's other finding.

**Index row:** | W-11 | The pilot earned its cost by invalidating the fixture, not by measuring anything | validated |
