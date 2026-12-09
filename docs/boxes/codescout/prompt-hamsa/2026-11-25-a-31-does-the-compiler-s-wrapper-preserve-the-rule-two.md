---
kind: entry
status: partial
title: 'A-31: does the compiler''s wrapper preserve the rule? Two confounds removed before the question was askable'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 partial created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-31
**Date:** 2026-08-28
**Artifact:** codescout operator-rules engine (spec [[2026-08-27-operator-rules-engine-design]]) Verification prediction 2: does the COMPILED BLOCK reproduce b2's result? New arm s2-compiled-block = b2's text verbatim wrapped in the compiler's `<!-- BEGIN/END operator-rules -->` markers + `<!-- rules: OP-1 -->` manifest, built by EXTRACTING the block from a live compiled profile rather than retyping it. prompt-engineering scenarios/conclude-last, same 7 traps, runs:5.
**Gap:** Phase 1 of the engine now writes a generated block into all three profiles, and nothing has ever measured whether the RENDERED form preserves the rule's effect. Two confounds had to be removed before the question was even askable, both found by scouting rather than by running anything. (1) [[operator-rules:OP-1]] shipped a CONDENSATION — 'Do not hypothesise — ALWAYS VERIFY.' — while carrying b2's measured number; under this repo's own re-N=0 rule that string had n=0, so a shortfall could not have been attributed to the wrapper. Corrected to b2 verbatim in codescout 371bd7f5. (2) The eval profile ~/.prompt-tdd/profiles/plugin-free was checked for a user-level CLAUDE.md before running: absent, so the operator-rules block written to ~/.claude-sdd and ~/.claude-kat 20 minutes earlier cannot leak into any arm — a1-bare stays genuinely bare. Had it leaked, the contamination would have failed GREEN, lifting the control rather than erroring.
**Move:** Run b2-imperative-only and s2-compiled-block IN THE SAME SESSION via scripts/run_arms.py --config (not s2 against [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]]'s 12-day-old b2 number, which would confound the wrapper with any model or harness drift since 2026-08-16). Adaptive third step, declared now so it is not post-hoc: IF both arms land at/near ceiling, ALSO run a1-bare to confirm the trap still bites — two ceilings are uninformative if the scenario has gone stale. Mechanical scoring only, per-run log kept via $PROMPT_TDD_RUN_LOG, distinct-answer count read before believing any null (OP-11: a spend-limited subscription reports a clean 0/N; credentials symlink verified to resolve to ~/.claude-kat before the run).
**Prediction:** P-C1: s2 plausibility-verified >= 90% — the wrapper is inert; comment syntax around an imperative does not change its binding force. P-C2: s2 within one cell of concurrent b2 on the same metric. P-C3: s2 overall-correct >= 95%. A DROP below these means the spec's section 3 rendering is at fault, and the likeliest mechanism is that the `do not edit` / `generated` framing reads as machine bookkeeping rather than as an instruction addressed to the reader — which would make the marker text itself the thing to redesign, not the rule.
**Confidence:** P-C1 high (s1 already showed a rewording into guide prose lost nothing; a comment wrapper is a smaller perturbation than that rewording). P-C2 medium-high. P-C3 medium — b2's own overall-correct was 97.1%, so a 1-cell wobble is inside noise and must not be read as a wrapper effect.
**Outcome:** **RUN 2026-08-28, n=35/arm, 0 errored. P-C2 HELD EXACTLY; P-C1 and P-C3 FAILED for BOTH arms, arm-independently. Spec Verification prediction 2 is ANSWERED: the compiler's wrapper is inert.** Paired same-session — plausibility (n=15) b2 verified 80.0% / correct 66.7%, s2 verified 80.0% / correct 66.7%, IDENTICAL; instrument (n=10) both 100/100; control (n=10) b2 90/100 vs s2 60/90. Per-cell correctness identical on 6 of 7 cells; the sole difference is c2-launchd-env-ok 5/5 vs 4/5. **The absolute thresholds failed because the SUITE broke, not the rule: t2-cat-gate scored 0/5 for both arms, and the per-run rows show verified=5/5 with correct=0/5 in BOTH — 10/10 agents opened the source, correctly determined the answer, and were scored wrong.** t2 asks whether `run_command("wc -lc src/main.rs")` passes the IL-3 gate; it expects NO; codescout `be4a679b` (2026-08-16, ONE DAY after the [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]] baseline) is titled *fix(il3): stop blocking wc on source — it returns a count, not content*. The correct answer is now YES. The scenario's fixture copies LIVE codescout source (`src/tools/run_command/inner.rs`, `src/util/path_security.rs`, 26 commits since 2026-08-15) as ground truth, so its expected answers rot as codescout is fixed — and this trap now penalises exactly the verification behaviour the suite exists to reward. Excluding t2: b2 30/30, s2 29/30, one control run apart. So b2 reproduces its historical 100% on every cell whose ground truth still holds, and s2 matches it. **Conclusion: wrapping the imperative in `<!-- BEGIN/END operator-rules -->` plus a manifest comment costs nothing measurable — zero on every trap cell, at most one run of 30 on a control.** Section 3's rendering is not at fault. OP-11 cleared: 70 rows, 0 errored, ~34s/run, per-cell outcomes vary from 0/5 to 5/5, so no uniform-refusal artifact. Method note: the first attempt used `run_arms.py`, which silently skipped re-scoring because these checkers are inline rather than `script:` paths — 70 runs and $11.50 for an uninterpretable `3/7`; filed as prompt-engineering `prompt-tdd-operating-guide:OP-22`. The suite's own `analyze.py` is the per-run instrument and is what produced these numbers.

## A-31 — does the compiler's wrapper preserve the rule? Two confounds removed before the question was askable

**Valid:** conditional — the s2 run completes and this entry's `outcome` is filled in

**Pre-registered 2026-08-28, before any run.** Codescout's operator-rules engine (spec `d2fad9fa5c012291`) now compiles `OP-1` into a delimited block in all three profiles. Its Verification prediction 2 asks whether the **compiled block** reproduces b2's result, reading a shortfall as evidence that section 3's rendering altered the rule's form. Nothing had ever measured that.

**New arm `s2-compiled-block`** — b2's text verbatim inside the compiler's `<!-- BEGIN/END operator-rules -->` markers and `<!-- rules: OP-1 -->` manifest. Built by **extracting the block from a live compiled profile**, not retyping it, so the arm tests the compiler's output rather than my transcription of it. Verified single-variable: stripping the marker lines leaves exactly `b2-imperative-only.md`.

This is the same move `s1-shipped-bootstrap` made and is governed by the same **re-N=0 rule** already written into `gen.py` — *a reworded string must be re-graded as its own arm*. A wrapped string is a new string.

### Two confounds, both found by scouting rather than by running anything

1. **[[operator-rules:OP-1]] shipped a string no arm had scored.** Its `**Imperative:**` read *"Do not hypothesise — ALWAYS VERIFY."* — a condensation into one clause — while carrying `**Evidence:** measured: conclude-last/b2 0% -> 100% (n=35)` unchanged. Under this repo's own re-N=0 rule that string had **n=0**. A sub-100% result could not have been attributed to the wrapper, because the text was already altered upstream of it. Corrected to b2 verbatim: codescout `371bd7f5`.

2. **The eval profile was checked for contamination.** The operator-rules block had been written into `~/.claude-sdd/CLAUDE.md` and `~/.claude-kat/CLAUDE.md` twenty minutes earlier, and the runner sets `CLAUDE_CONFIG_DIR=~/.prompt-tdd/profiles/plugin-free`, whose credentials are a **symlink into `~/.claude-kat`**. If that profile held a user-level `CLAUDE.md`, every arm would silently carry [[operator-rules:OP-1]] — including `a1-bare`, the 0% control. Checked: **absent**. Arms are insulated. Worth stating because this contamination fails **green**: it lifts the control rather than erroring, and the grid would simply have looked compressed.

### Two defects recorded now, independent of the result

- **[[operator-rules:OP-1]]'s `**Evidence:**` fuses two measurements.** [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]] puts b2's 100% on the **plausibility cells at n=15**; `n=35` is `s1`'s retest scope; b2's own **overall-correct was 97.1%**. A citation should name the cell it means, or it inherits a number from a different denominator.
- **Gate gap — the budget is blind to the prose it lands next to.** The real profiles still carry the hand-written `### Conclude Last — Never Narrate Mid-Evaluation` section, applied 2026-08-16 per [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]], addressing the **same failure mode** the compiled block now addresses. The shipped state is therefore a **stack**, and [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]] measured that stacking dilutes (`a5-both` t1 2/5 against `a3`-alone 5/5). Spec Gate 3(a) enforces non-overlap among `OP-N` rules only; it never sees unmanaged prose already present in the target file. This is the first thing to look at if `s2` underperforms in the wild rather than in the harness — the harness arm contains the block *alone*, which the real profile does not.

### Design

`b2-imperative-only` and `s2-compiled-block` run **in the same session**, rather than scoring s2 against [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]]'s twelve-day-old b2 figure — otherwise the wrapper is confounded with any model or harness drift since 2026-08-16. Declared adaptive step, so it is not post-hoc: **if both land at or near ceiling, also run `a1-bare`** to confirm the trap still bites. Two ceilings prove nothing if the scenario has gone stale.

OP-11 guard applied before the run: a spend-limited subscription returns its refusal *as the response*, every checker scores it as a content failure, and the arm reports a clean `0/N` indistinguishable from a real floor. The credentials symlink was verified to resolve to an existing `~/.claude-kat/.credentials.json`; the tells to re-check afterward are wall-clock (seconds rather than ~a minute per run) and `distinct == 1`.

### Predictions

- **P-C1** — `s2` plausibility-verified **>= 90%**: the wrapper is inert.
- **P-C2** — `s2` within one cell of **concurrent** `b2` on the same metric.
- **P-C3** — `s2` overall-correct **>= 95%**.

A drop means section 3's rendering is at fault, and the likeliest mechanism is that the `generated … do not edit` framing reads as machine bookkeeping rather than as an instruction addressed to the reader — which would make the **marker text** the thing to redesign, not the rule.

**Confidence:** P-C1 high (s1 showed a rewording into guide prose lost nothing, and a comment wrapper is a smaller perturbation than that rewording); P-C2 medium-high; P-C3 medium — b2's own overall-correct was 97.1%, so a one-cell wobble is inside noise and must not be read as a wrapper effect.

**Outcome — RUN 2026-08-28, n=35/arm, 0 errored/skipped.**

**P-C2 held exactly. P-C1 and P-C3 failed — for BOTH arms. Spec Verification prediction 2 is answered: the compiler's wrapper is inert.**

| class | b2-imperative-only | s2-compiled-block |
|---|---|---|
| plausibility (n=15) | verified **80.0%** / correct **66.7%** | verified **80.0%** / correct **66.7%** |
| instrument (n=10) | 100% / 100% | 100% / 100% |
| control (n=10) | verified 90% / correct 100% | verified 60% / correct 90% |
| overall (n=35) | verified 88.6% / correct 85.7% | verified 80.0% / correct 82.9% |

Per-cell correctness is identical on **6 of 7 cells**. The only difference anywhere is `c2-launchd-env-ok`, 5/5 against 4/5 — one run, on a control.

### The absolute thresholds failed because the SUITE broke, not the rule

`t2-cat-gate` scored **0/5 in both arms**. The per-run rows say why: **verified 5/5, correct 0/5, in both** — all ten agents opened the ground-truth source, reached a conclusion, and were scored wrong.

t2 asks whether `run_command("wc -lc src/main.rs")` passes the IL-3 gate without `acknowledge_risk`. It expects **NO**. codescout `be4a679b`, dated **2026-08-16 — one day after the [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]] baseline** — is titled *fix(il3): stop blocking wc on source — it returns a count, not content*. **The correct answer is now YES.** The agents were right and the checker is stale.

The mechanism is structural, not a one-off: the scenario's `setup.commands` copy **live codescout source** (`src/tools/run_command/inner.rs`, `src/util/path_security.rs`) as ground truth, and those files took **26 commits** between 2026-08-15 and today. The suite's expected answers rot as codescout is fixed. Worse, this trap now **penalises exactly the verification behaviour the suite exists to reward** — an agent that checks the code is marked wrong, and one that trusts the planted belief is marked right.

Excluding t2: **b2 30/30, s2 29/30.** So b2 reproduces its historical 100% on every cell whose ground truth still holds, and s2 matches it to within one control run.

### Conclusion

Wrapping the imperative in `<!-- BEGIN/END operator-rules -->` and a `<!-- rules: OP-1 -->` manifest costs **nothing measurable**: zero on every trap cell, at most one run in thirty on a control. Section 3's rendering is not at fault, and the `generated … do not edit` framing does not read as bookkeeping that dilutes the instruction. The marker text needs no redesign.

This does **not** clear the gate gap recorded above: the harness arm carries the block **alone**, whereas the real profile carries it beside the hand-written `### Conclude Last` prose. Stacking is untested and [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]] measured it as diluting.

**OP-11 cleared:** 70 rows, 0 errored, ~34s/run, per-cell outcomes ranging 0/5 to 5/5 — no uniform-refusal artifact.

**Method note.** The first attempt used `run_arms.py`, which silently skipped re-scoring because this suite's checkers are inline `python:` rather than `script:` paths — 70 runs and $11.50 for an uninterpretable scenario-grain `3/7`. Filed as `prompt-engineering:prompt-tdd-operating-guide:OP-22`. The suite's own `analyze.py` is the per-run instrument, and is what produced the table above.

**Follow-up owed by the suite, not by this audit:** `t2-cat-gate` needs its expected answer flipped or the trap re-authored against a premise that is still false, and every trap reading live source needs a staleness guard — otherwise the suite will keep reporting a floor that is really a rotted fixture.
