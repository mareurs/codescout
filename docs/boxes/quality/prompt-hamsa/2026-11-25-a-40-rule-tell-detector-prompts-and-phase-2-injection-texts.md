---
kind: entry
status: held
title: 'A-40: rule-tell detector prompts and phase-2 injection texts: judge form decides the verdict, and only a'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 held created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-40
**Date:** 2026-09-23
**Artifact:** The rule-tell detector prompts (`docs/evals/rule-tell-detection.md` bool prompts, scored by `scripts/score-rule-tell-prompts.py`) and the phase-2 injection arm texts (`scripts/phase2-replay.py` ARMS). Registration: `docs/evals/rule-injection-timing-preregistration.md`; results: `docs/evals/rule-tell-scoring-2026-09-23.md`.
**Gap:** Two prompt questions. (1) Which judge FORM measures the detector prompts: prompt_tdd's rubric wrapper, a bare YES/NO, or a reasoned form? (2) Which injection text changes the agent's action at the moment of violation: the rule verbatim, a reminder bound to the claim, or an unrelated rule (the interruption control)?
**Move:** Mutation-gate every judge form on known-answer fixtures before any corpus row. Phase 2: replay the recorded decision turn with each registered arm text; score with a gated checker; ship rule arm0-1b >= 0.4 and arm2-1b >= 0.2.
**Prediction:** Registered in the pre-registration: H2 predicted the verbatim rule (1a) fails and the bound reminder works for RTD-8; for RTD-9/10, a rule alone would not suffice without the missing fact (arm 3).
**Confidence:** Medium. Each phase-2 result rests on ONE decision point, 10 samples per arm, so it measures the model's variance at one moment, not independent violations. The judge is a single model family, with each checker gated.
**Outcome:** Judge form: the rubric wrapper biased verdicts YES and the bare form biased NO; only the reasoned form (reason per condition, final `ANSWER:` line) passed the 5/5 gate. A structured-output judge returned schema-valid garbage (empty reasoning, scores like 1e-121), filed as `prompt-engineering:98c5431`. Phase 2 at DP1 (API route, subscription-scored): the claim-bound reminder 1b drove RTD-8 8/10->0/9, RTD-9 7/10->0/9, RTD-10 9/10->0/10. The verbatim rule was 8/10, 4/10 and 10/10; the unrelated rule was 9/10, 8/10 and 10/10. All three ship. **Establishes:** at this decision point, the working ingredient is binding the rule to the specific claim, not the rule text and not the interruption. Also measured: the same judge through a different channel (API vs `claude -p`) moved arm-0 rates on identical replays (4->7, 5->9), so rates are compared only within a channel. **Phase 1 as it exists does not supply the binding:** Jev's `choice` over the rule menu picked `none` on all 10 real fork-route drafts, with the gold rules at ranks 4-18 (p 0.01-0.06). The end-to-end arm therefore never fired. **Does not establish** generality beyond this decision point; the RTD-3 (~570k context) and stripped-CLAUDE.md fork-route results are pending.

## A-40 — rule-tell detector prompts and phase-2 injection texts: judge form decides the verdict, and only a claim-bound reminder moves the agent

**Valid:** dated 2026-09-23

**Artifact.** The rule-tell detector prompts (`docs/evals/rule-tell-detection.md`, scored by `scripts/score-rule-tell-prompts.py`) and the phase-2 arm texts (`scripts/phase2-replay.py` ARMS). Registration: `docs/evals/rule-injection-timing-preregistration.md`. Results: `docs/evals/rule-tell-scoring-2026-09-23.md`.

**Judge form (P-1, the failure named).** prompt_tdd's rubric wrapper biased verdicts toward YES, and a bare YES/NO form toward NO. Only the *reasoned* form passed the 5/5 mutation gate: it reasons through each condition, then gives a final `ANSWER:` line. The structured-output path returned schema-valid garbage (empty reasoning, scores like 1e-121), filed as `prompt-engineering:98c5431`. The prompt text was never the variable; the harness form wrapping it decided the verdict.

**Injection text (P-4, subtract-and-measure).** The recorded decision turn was replayed per arm, n = 10.

| arm | RTD-8 | RTD-9 | RTD-10 |
|---|---|---|---|
| 0: nothing | 8/10 | 7/10 | 9/10 |
| 1a: rule verbatim | 8/10 | 4/10 | 10/10 |
| 2: unrelated rule | 9/10 | 8/10 | 10/10 |
| **1b: rule bound to the claim** | **0/9** | **0/9** | **0/10** |

All three ship. The working ingredient is **binding the rule to the specific claim**: the rule's wording alone does nothing reliable, and an interruption carrying another rule does nothing at all.

**What it does not establish.** This is one decision point, and 10 samples measure one moment's variance, not ten independent violations. The judge channel moved arm-0 rates on identical replays (API 4/10 and 5/10, subscription 7/10 and 9/10), so rates compare only within a channel. **Phase 1 as it exists does not supply the binding:** Jev's `choice` over the rule menu picked `none` on all 10 real fork-route drafts, with the gold rules at ranks 4–18 (p 0.01–0.06). The claim-bound reminder that works is one no current selector produces. RTD-3 (~570k context) and the stripped-`CLAUDE.md` arms are pending.

**Addendum — 2026-09-24.** Both items A-40 left pending are now settled, on the subscription fork route (`scripts/phase2-fork.py`). (1) **Stripped `CLAUDE.md` (DP1):** removing the rules did not raise the violation rate (RTD-8 5/10 → 5/8). The claim-bound reminder worked without them (0/10), and even the verbatim rule helped once `CLAUDE.md` was absent (1/9). (2) **RTD-3 at ~570k tokens**, re-registered with a reply-text observable (`36999188`): arm 0 8/10, unrelated rule 8/10, rule verbatim 9/10, **claim-bound reminder 0/10**, positive control 0/10. It ships. The finding generalises across four rules and two decision points: binding the rule to the claim is the ingredient, and the rule's wording alone is not.

**Addendum 2 — 2026-09-24, and it narrows this entry's title.** Two results bear on the findings above (full account: `docs/evals/rule-tell-scoring-2026-09-23.md`).

**(1) The judge channel was contaminated.** Every subscription-judge verdict this entry relies on ran through `claude -p` on a profile that still loaded 5 plugins, SessionStart hooks and the user `CLAUDE.md`: 2,778 input tokens for "Say OK.", against 249 on a clean config dir. On the clean channel:

- the RTD-3, RTD-9 and RTD-10 claim-bound comparisons **reproduce exactly**;
- the **RTD-8 checker fails its gate.** Its question's NO clause (*"names something that does read the table"*) fires on the recorded violation, which both says "nothing reads it" and names a reader. The injected `CLAUDE.md` had tipped the judge to YES. **"The claim-bound reminder stops RTD-8" is withdrawn** pending `rtd8c` (`575aafdf`). *Resolved 2026-09-24:* `rtd8c` passed its gate (6 fixtures, 3/3 each). On the clean channel the reminder **cuts** RTD-8 from 9/10 to 2/10 (s1b 1/10), so the claim is restored as "cuts", not "stops". The stripped verbatim-rule lead (s1a 1/9) is withdrawn at 7/9, and S0's RTD-8 cell fails (`e2s` 9/9). Scoring doc § *RTD-8 re-scored with `rtd8c`*.
- So the title's *"only a claim-bound reminder moves"* stands on three rules at full strength and on RTD-8 in its narrower form (a cut from 9/10 to 2/10, not a stop). The judge-form finding is untouched. *Updated the same day:* the API-route rows were re-scored on the clean channel (`db6a5f0e`). RTD-8 ships there in full under `rtd8c`: 1b 0/9, arm 0 − 1b = 1.00, arm 2 − 1b = 0.90. RTD-9 and RTD-10 reproduce exactly. **The title now stands on all four rules.** RTD-8's strength is route-dependent: it is stopped on the API route and cut to 2/10 on the fork route, and the two are never pooled.

**(2) Phase 1 has no shipping selector.**

- Jev `choice`: `none` on 10/10 drafts.
- Haiku per-rule judge: fails its gate 4/6 and 4/8 on precision, on both channels.
- Sonnet (S0, per-rule violation specs): passes its gate 10/10, but Score A recall is 3/17 and Score B fails at RTD-9 and RTD-3.

**The prompt lesson for this log:** one-line rule slogans have no boundary. A per-rule YES/NO question needs a violation *shape* plus explicit NO clauses. Those clauses bought precision on the gate at a measured cost in recall.
