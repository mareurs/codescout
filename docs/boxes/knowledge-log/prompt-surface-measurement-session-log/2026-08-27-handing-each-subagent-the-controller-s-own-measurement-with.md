---
kind: entry
status: done
title: Handing each subagent the controller's own measurement, with a loud-fail gate, made three controller defects surface downstream
closed: 2026-08-27
created: 2026-08-27
entry_kind: win
status_since: 2026-08-27
archived: 2026-12-01
---

## W-25 — Handing each subagent the controller's own measurement, with a loud-fail gate, made three controller defects surface downstream

**Observed:** 2026-08-27, guide-injection use study. 10 subagents, one transcript
each, all executing one shared rubric
(`docs/evals/data/2026-08-27-guide-injection/rubric-BRIEF.md`).

**Pattern:** When fanning out a measurement across N agents, give each agent **the
controller's own independently-measured value for its slice**, and instruct it to
**STOP and report `calibration: FAIL`** on any mismatch rather than adjust its
parser. Pair it with explicit permission to return nothing: *"If your transcript
shows 0% utilisation across every injection, that IS the finding. Do not hunt for a
nicer number."*

Two properties, and the second is the one that is easy to miss:

1. It makes the results **addable**. 10 of 10 passed calibration, so the 81
   injections aggregate into one number instead of ten incomparable ones.
2. It inverts the error-flow. **Three of this study's four instrument defects were
   caught by subagents, not by the controller** — the degenerate `LATE` verdict
   (`F-34`, OPUS-4), today's-bytes-on-historical-injections (`F-35`, OPUS-5 and
   SONNET-1 independently), and an injection channel the rubric could not see
   (`queue-operation` lines, SONNET-2). A fourth refinement — that a prescribed
   shape which is the tool's *default value* is not evidence of use — came from
   OPUS-4 arguing **against its own positive result**.

**Counterfactual:** Without the calibration gate, a diverging parser produces a
plausible number and nothing contradicts it — the failure is silent and arrives as
data. Concretely, three defects would have shipped: every byte figure inflated
1.17×, a timing verdict reading 100% `LATE` including the earliest arrival
physically possible, and no route by which any agent could tell me the rubric was
wrong. The controller would have had ten confirmations and zero contradictions,
which is exactly the shape of a measurement that cannot fail.

**Confirming data points:**
1. This study — 10/10 calibration PASS; 3 controller defects surfaced downstream;
   1 agent argued down its own U2 credit.
2. Pending: any future fan-out measurement using the same gate.

**Impact:** high — the gate is cheap (one extra line per dispatch prompt, computed
from work the controller has already done) and it is the only mechanism in the
design by which a subagent can contradict the controller.

**Promote-when:** A second fan-out measurement where the calibration gate catches a
controller-side defect. At 2 datapoints, promote to the reconnaissance skill's
dispatch guidance as: *"When fanning out a measurement, hand each agent your own
value for its slice and require a loud FAIL on mismatch — a subagent that cannot
contradict you can only confirm you."* Route as craft-shaped: it needs no codescout
dialect and holds for any multi-agent measurement.

**Status:** validated — single study, three caught defects, awaiting the promotion
criterion.

**Valid:** dated 2026-08-27

One study; the promote-when threshold of 2 is not yet reached.

**Rests on:** the controller having an independent measurement of each slice
*before* dispatch — which is what makes the gate a real check rather than the
agents' own work reflected back at them.

**Kin:** `F-34`, `F-35` (this log) — the two defects this gate surfaced.
`reconnaissance-patterns:R-5` — a check computed from the thing it judges cannot
fail; the calibration value is sourced independently precisely to avoid that.

**Index row:** | W-25 | Handing each subagent the controller's own measurement, with a loud-fail gate, made three controller defects surface downstream | validated |
