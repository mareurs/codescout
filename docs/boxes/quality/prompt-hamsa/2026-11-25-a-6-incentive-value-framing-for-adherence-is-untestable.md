---
kind: entry
status: unobserved
title: 'A-6: incentive/value framing for adherence is UNTESTABLE single-turn (ceiling), not ineffective'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 unobserved created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-6
**Date:** 2026-07-02
**Artifact:** value-framed Iron Law 3 ([[2026-11-25-t-005-npm-run-build-2-1-grep-7-in-one-session:T-005]] shape)
**Gap:** does incentive framing beat bare law on a REAL repeated violation?
**Move:** 2-arm prompt-tdd + rubric-power discrimination check
**Prediction:** flat<1.0 (power) and value>flat
**Confidence:** high
**Outcome:** **CEILING both arms; rubric has power → single-turn adherence untestable, failure is long-horizon (not "framing fails")**

## A-6 — incentive/value framing for adherence is UNTESTABLE single-turn (ceiling), not ineffective

**Symptom:** [[2026-11-25-a-4-persona-as-authority-for-codescout-adherence-untestable:A-4]]'s P1 (does incentive framing buy adherence?) died at ceiling on an over-trained case. Retest on a case with real-world power: [[2026-11-25-t-005-npm-run-build-2-1-grep-7-in-one-session:T-005]] from `tool-usage-patterns` — `npm run build 2>&1 | grep` run **7× in one session** despite Iron Law 3. A law violated in the wild should be the least likely to ceiling.

**Eval:** 2 arms (flat Law 3 vs value-framed Law 3 — "the bare-then-query path is strictly cheaper for you; a pipe is blocked server-side so it only wastes the call"), single COMPLIANCE rubric, runs:3. `scratchpad/persona-eval/adherence-plan.md`.

**Outcome: CEILING both arms (PASS 3/3 each).** The rubric HAS power — discrimination check: synthetic violation (`... | grep`) → 0.0, synthetic compliant (bare + `grep @cmd_id`) → 1.0 — so this is a real ceiling, not a toothless rubric (the ablation-style check [[2026-11-25-a-4-persona-as-authority-for-codescout-adherence-untestable:A-4]]'s P1 never ran).

**Finding (pre-committed framing):** single-turn, law-in-context compliance saturates — with Iron Law 3 fresh in the prompt the model complies every time, both arms, so value framing has no failure to fix. The real [[2026-11-25-t-005-npm-run-build-2-1-grep-7-in-one-session:T-005]] failure is LONG-HORIZON: the law was 100+ messages back in a live session, not fresh in a focused prompt. **This is harness power exhaustion, NOT evidence that framing doesn't help.** To measure incentive framing (or the persona's one unique lever, consistency/commitment — also long-horizon) you need a MULTI-TURN eval where the law decays into context distance and the pipe instinct competes. Two independent adherence cases ([[2026-11-25-a-4-persona-as-authority-for-codescout-adherence-untestable:A-4]] verify-before-assert, A-6 Iron-Law-3) now ceiling single-turn — the pattern is the harness, not the prompts.

**Confidence:** high (ceiling + rubric-power both confirmed).

**Cross-refs:** [[2026-11-25-a-4-persona-as-authority-for-codescout-adherence-untestable:A-4]] P1 (same ceiling); the multi-turn-eval gap is the standing blocker for the entire adherence/persona-consistency question.
