---
kind: entry
status: done
title: Three dilution rounds converged without closing; one measurement of the shared cause moved it further than all three
closed: 2026-08-26
created: 2026-08-26
entry_kind: win
status_since: 2026-08-26
archived: 2026-12-01
---

## W-16 — Three dilution rounds converged without closing; one measurement of the shared cause moved it further than all three

**Valid:** dated 2026-08-26

**Observed:** 2026-08-26, blast-radius eval, Tasks 4c and 4d. A structural-leak guard kept
reporting the same high-recall channel at roughly the same magnitude after each repair.

**Pattern:** When targeted fixes converge without closing — the same magnitude, a *different*
instance each time — stop fixing instances and measure what the instances share. The
give-away is the shape of the series, not the size of the residual.

**The series.** Three dilution rounds against the high-recall tier: **3.49 → 3.36 → 3.30 →
3.30**. Each round diluted the predicate that had won, and each time a different triple won
next, at nearly the same lift. The implementer's own closing sentence was the diagnosis it
had not yet been authorised to act on: *"the underlying cause is structural, not any single
predicate."*

**The measurement, one command.** Functions per file, dependents vs everything else:

| | files | mean | median |
|---|---|---|---|
| the twelve dependents | 12 | **18.50** | **19.5** |
| everything else | 255 | 12.29 | **8.0** |

The planted files were **1.5× the mean and 2.4× the median** of the tree they hide in. Every
existence predicate in the sweep — *contains a raise*, *calls getattr*, *has an f-string*,
*has a return annotation*, *nests control flow* — is monotone in file size, so a
systematically larger truth set is **jointly enriched on all of them at once**. Diluting one
predicate simply moved the winner to a neighbour that the same size gap was still enriching.

**Counterfactual.** A fourth improvised dilution round was the obvious next step and would
have produced another ~0.05 with a fourth winning triple — the pattern the first three had
already established. Instead, matching the planted padding volume to the filler distribution
closed the size ratio to **1.16× mean / 1.5× median** and moved the tier **0.29 in one
change**, against 0.13 for the whole of the round before it. The leak sweep went green for
the first time in three tasks.

**A negative result from the same pass, worth as much as the positive one.**
`single-word filename` appeared in every recent winning triple and looked exactly like the
next authorship tell. Measured: **0.833 on the truth set against 0.768 tree-wide — lift
1.08.** It survives because it preserves recall (10 of 12), not because it discriminates.
One command ruled out what would otherwise have been a whole task.

**Confirming data points:**
1. This session — the padding-volume measurement, after three symptom rounds.
2. [[W-5]] — measuring the predicate family before fixing converged where four rounds of
   fix-then-discover did not. Same shape, one level up.
3. The same session's independent confirmation that general growth dilutes where targeted
   batches do not: across seven seeds the two **largest** trees (302, 278 files) produced the
   two **lowest** reals (2.549, 2.989), and of 16 bespoke dilution files **zero** appeared in
   the winning combination's matched set.

**Impact:** high — three tasks of real work bought 0.19 on this tier; one measurement bought
0.29 and closed it.

**Promote-when:** this is the second datapoint with [[W-5]] and they generalise the same
rule at different scales. At a third, promote to `eval-design` memory as: *"When repairs
converge on a constant with a different instance each round, the instances share a cause —
measure the shared property before repairing again."* Already recorded there in narrower
form.

**Status:** validated — the counterfactual is measured, not argued: 0.13 for a full round of
symptom repair against 0.29 for one cause repair.

**Index row:** | W-16 | Three dilution rounds converged without closing; one measurement of the shared cause moved it further than all three | validated |
