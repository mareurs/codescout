---
kind: entry
status: done
title: Scouting the runtime's capability surface before planning caught an unbuildable arm
closed: 2026-08-23
created: 2026-08-23
entry_kind: win
status_since: 2026-08-23
archived: 2026-12-01
---

## W-4 — Scouting the runtime's capability surface before planning caught an unbuildable arm

**Valid:** dated 2026-08-23
**Status:** validated

**Observed:** 2026-08-23, immediately after the hidden-information eval spec was
approved and committed (`f4d3d7b2`), before writing its implementation plan.

**Pattern:** when a spec's design names a *runtime behaviour* — "this arm runs with
X denied", "this run is capped at N turns", "this arm uses model Y" — scout whether
the harness can actually produce that behaviour, before the plan is written. Design
review checks whether the experiment answers the question. It does not check whether
the runtime can run the experiment, and those are different failures caught by
different readers.

The scout is cheap and mechanical: grep the runner for the knob, and read the
underlying CLI's flag list for the capability. Two calls found both the gap and its
fix.

**Counterfactual, concrete.** Without it, the implementation plan would have
specified `hidden-cs` as "native tools denied" and the implementer would have hit a
harness with no such field. The available precedent is prompt-instruction
enforcement — every existing `scenarios/surface-budget/` arm restricts tools by
asking ("Do not use Bash, Read, Grep, Glob, Edit or Write"), so following it is the
path of least resistance and looks correct.

The eval would then have run with an arm enforced only by request. Cost if that
reached phase 2: **32+ runs at $40–100**, producing a headline about whether
codescout helps that is partly an artifact of the model reaching for `Read` in the
arm where it was supposed to be unavailable — and none of the specified metrics
(recall, precision, F1, tokens) would have shown it, because none of them look at
which tools produced the answer. The failure would have been invisible in exactly
the way the four fabricating checkers ([[knowledge-log-prompt-surface-measurement-session-log:W-1]]) were: a clean number from a broken
setup.

**Confirming data points:**
1. [[knowledge-log-prompt-surface-measurement-session-log:W-1]] (this log) — adversarial verify caught four checkers producing clean numbers
   from broken processes. Same failure class, caught at a different stage.
2. [[knowledge-log-prompt-surface-measurement-session-log:F-7]] (this log) — this scout; the arm was unbuildable as specified and the
   fallback was silently wrong rather than loud.

**Impact:** high — prevented a contaminated arm in a $40–100 measurement whose
contamination would not have been detectable after the fact.

**Promote-when:** a second spec-stage scout catches a runtime-capability gap that
design review passed. At two datapoints, promote to the reconnaissance skill as a
craft-shaped rule — "a design that names runtime behaviour is a seam; scout the
runner before writing the plan" — since it is true of any harness in any language,
not just this one.

**Index row:** | W-4 | Scouting the runtime's capability surface before planning | validated |
