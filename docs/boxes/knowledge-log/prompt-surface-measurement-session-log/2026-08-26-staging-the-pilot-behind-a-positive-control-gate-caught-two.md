---
kind: entry
status: done
title: Staging the pilot behind a positive-control gate caught two result-fabricating defects mid-spend, for $1
closed: 2026-08-26
created: 2026-08-26
entry_kind: win
status_since: 2026-08-26
archived: 2026-12-01
---

## W-19 — Staging the pilot behind a positive-control gate caught two result-fabricating defects mid-spend, for $1

**Valid:** dated 2026-08-26

**Observed:** 2026-08-26, blast-radius Task 9. The plan staged the pilot as: positive controls
first, 2 runs, **hard stop** unless both hinted arms reach `asked=1` and `l2 >= 5`; main arms
only after. Total spend to a complete answer: **$2.61**.

**Pattern:** run the *controls* before the *arms*, with a numeric stop-criterion written down
in advance, and treat a control failure as an instrument question before an arm question.

**Counterfactual, and it is not hypothetical — both defects fired.**

1. **[[knowledge-log-prompt-surface-measurement-session-log:F-26]].** The first control round stopped at the gate: `blast-pos-cs` l2 2.0 against a
   required ≥5, one run at zero. Root cause was that L2 read tool **args** only, so
   query-addressed tools scored ~nothing while path-addressed ones scored per file opened —
   close to an *inverse* proxy for the capability under test. Without the staging, Step 4
   would have run first and produced a clean, fully-scored, entirely plausible **"codescout
   reaches fewer dependents"** headline. Nothing in any verdict would have flagged it: all
   four runs scored PASS.
2. **[[knowledge-log-prompt-surface-measurement-session-log:F-27]].** The post-fix round surfaced `FAIL(native-tool-used)` on a cs run. That verdict is
   on `COUNTABLE_VERDICTS` and lands in every rate. The transcript showed the call was
   **refused** — `<tool_use_error>` — so an intact arm was being penalised for its own
   deny-list working.

**Two properties made the staging work, and both are copyable:**

- **The criterion was numeric and written before the spend.** "Both hinted arms reach
  `asked=1` and `l2 >= 5`" is falsifiable at a glance. A prose criterion ("check the controls
  look sensible") would have accommodated l2 = 2.0, because 2.0 is not obviously wrong.
- **The controls are the arm that MUST succeed.** The hinted prompt says "enumerate what
  depends on it". An arm that is *told* to do the thing and still scores near zero is an
  instrument failure with very high prior — which is what turned a disappointing number into
  a source read rather than a finding written up.

**And the staging paid a third time, in the other direction.** Step 4's main arms came back
*uniform* — l2x exactly 1.0 in all four runs, span 0.0000 — which is the same shape as a
broken detector. The same reflex applied (`distinct == 2`, transcripts read, tool mixes
inspected, `_native_executed` empty) confirmed the floor was **real**: the cs runs called
`references` and `symbols` zero times. Without the habit already established, that genuine
finding would have been indistinguishable from the two artifacts that preceded it.

**Confirming data points:** [[knowledge-log-prompt-surface-measurement-session-log:F-26]] and [[knowledge-log-prompt-surface-measurement-session-log:F-27]] (this session); [[knowledge-log-prompt-surface-measurement-session-log:W-18]]'s three pre-spend defects, same
work stream. Four instrument failures in one eval, every one of which would have surfaced as a
number rather than an error.

**Impact:** high — the difference between publishing a measurement and publishing an artifact
of one's own tooling, at a cost of roughly $1 and one extra control round.

**Promote-when:** a second work stream stages a paid measurement behind a written numeric
control gate and catches an instrument failure with it. At two datapoints, promote to
CLAUDE.md / `eval-design` as: *"Never run the treatment arms first. Run the arm that must
succeed, with a numeric stop-criterion written down before spending, and read a control
shortfall as an instrument fault until the source says otherwise."*

**Status:** validated — two independent catches within one work stream, both traced to source
and fixed, with the third (uniform-result) application confirming a true negative.

**Index row:** | W-19 | Staging the pilot behind a positive-control gate caught two result-fabricating defects mid-spend, for $1 | validated |
