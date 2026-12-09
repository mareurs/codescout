---
kind: entry
status: promoted
title: A subagent's combination search found what the controller's 27-predicate sweep declared clean
closed: 2026-08-24
created: 2026-08-24
entry_kind: win
status_since: 2026-08-24
archived: 2026-12-01
---

## W-6 — A subagent's combination search found what the controller's 27-predicate sweep declared clean

**Valid:** dated 2026-08-24

**Observed:** 2026-08-24, verifying round 4 of the hidden-info fixture. I swept 27
structural predicates individually — ten of them invented for the check, precisely to test
whether the fixture had been tuned to its own guard list — and reported the fixture "at the
null floor": worst concentration lift **1.6** against a base rate of 7.1%.

**Pattern:** **A predicate sweep that evaluates predicates singly cannot see conjunctions,
and conjunctions are where the leak lives.** Any guard over a family of filters must search
combinations (pure ANDs and ORs to at least k=3), because a filter that is harmless alone is
potent when intersected with anything that removes the other population.

**Counterfactual:** the implementer's own combination search — which I had asked for in the
same brief — immediately found twelve leaking combinations that my sweep was structurally
blind to, including `length ≤30 AND leading-token-rarity` at 11 of 12 truth sites, and
`leading-token AND no-float AND cross-file-called` at 5 files / 5 of 12 / **zero false
positives** / lift 14.1. Had I acted on my own "null floor" verdict, the fixture would have
shipped with a three-predicate filter handing over 42% of the answer set at perfect
precision.

**The statistic I was reading was the wrong one.** The token predicate sat at lift 1.6 — so
it cleared every threshold — while capturing **11 of 12 truth sites**. High-recall,
low-precision filters are exactly the dangerous conjunction ingredients: they already contain
the answer, so ANDing them with anything that drops filler concentrates immediately.
Precision was never the risk; recall was, and no single-predicate bar looks at it.

**Confirming data points:**
1. This instance — 27 singles clean, 12 combinations leaking.
2. Round 6's null control, over 140,675 swept candidates, is a combination search by
   construction; the guard's own `_is_leak` gate now applies at k=1, 2 and 3.

**Impact:** high — the controller's verification would have certified a leaking fixture.

**Promote-when:** promoted 2026-08-24 to codescout memory `eval-design` ("searched over
**combinations** … three individually-clean predicates reached 10-of-12 sites").

**Status:** promoted-to-permanent-docs

**Promoted to:** codescout memory `eval-design`

**Index row:** | W-6 | A subagent's combination search found what a 27-predicate single sweep declared clean | promoted-to-permanent-docs |
