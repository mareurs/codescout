---
kind: entry
status: failed
title: 'A-32: stacking dilutes: the shipped profile gets 3.5× less verification than the block alone'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 failed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-32
**Date:** 2026-08-28
**Artifact:** Stacking test for codescout's operator-rules deployment — spec Gate 3(a)'s blind spot. Two new arms in prompt-engineering scenarios/conclude-last, same 7 traps, runs:5. s3-prose-plus-block = the real profile's `### Conclude Last` section + the compiled block, isolating the stack. s4-real-profile = ~/.claude/CLAUDE.md VERBATIM, testing what actually ships. Reference arm is s2-compiled-block (block alone), measured the same day in [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]].
**Gap:** [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]] showed the compiler's wrapper is inert when the block is delivered ALONE. The real profile does not deliver it alone. Spec Gate 3(a) enforces non-overlap only among OP-N rules; it is blind to unmanaged prose already present in the file the block is spliced into — and ~/.claude/CLAUDE.md carries a hand-written `### Conclude Last` section addressing the SAME failure mode. [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]] measured stacking two arms at one behaviour as diluting rather than adding (a5-both t1 2/5 against a3-alone 5/5), so the shipped configuration is the one shape that measurement warns about, and nothing has tested it. SEPARATE FINDING, recorded here because it sets the prediction: the profile's Conclude Last prose is BYTE-IDENTICAL to arms/a3-conclude-last.md, the 13.3% arm — diff shows only a heading line and trailing whitespace. [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]]'s closing note claims 'Conclude Last antidote item 5 applied to ~/.claude, ~/.claude-kat, ~/.claude-sdd CLAUDE.md'; a3v2 carries that fifth item and the profile does not. The claim is false — never applied or since reverted — and nothing caught it because those files are untracked. So what ships is a3 (13.3%) stacked with b2-in-a-wrapper (100%), which is exactly a5-both's shape.
**Move:** Run s3 and s4 in parallel, same session, and compare against s2 from [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]] (same day, same codescout tree, same t2 breakage, so the comparison is fair). Primary metric: plausibility-class correct EXCLUDING t2-cat-gate, since [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]] established t2's expected answer inverted at codescout be4a679b and it scores 0/5 for every arm regardless of prompt. Per-run rows via scenarios/conclude-last/analyze.py, not run_arms.py (see OP-22).
**Prediction:** P-S1: s3 < s2 on plausibility-class correct excluding t2 — stacking dilutes, so adding the weaker a3 prose beside the block costs accuracy rather than adding to it. P-S2: s4 <= s3 — the real profile contains the same stack plus ~3.5 KB of unrelated instruction. P-S3: if EITHER drops below s2, the deployment is wrong as shipped and the remedy is to delete the hand-written Conclude Last section, not to change the block — the block is the measured artifact and the prose is the 13.3% one. P-S4: t2-cat-gate scores 0/5 in both new arms, confirming the inversion is arm-independent. A NULL result (s3 ~= s4 ~= s2) is equally informative and the more convenient outcome: it would mean Gate 3(a)'s blind spot is real but empty in this instance, and the deployment stands as-is.
**Confidence:** P-S1 medium-high ([[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]]'s dilution finding is one datapoint on a different pair, and the noise band at n=15 is wide). P-S2 medium. P-S3 low-medium — s4 adds ~3.5 KB of unrelated instruction, so if it drops further than s3 the cause is ambiguous between stacking and bulk. P-S4 high (t2 is broken identically for every arm).
**Outcome:** **RUN 2026-08-28, n=35/arm, 0 errored. STACKING DILUTES — and the shipped configuration is the worst of the four. P-S2 and P-S4 failed; P-S1 was mis-specified.** Plausibility-class VERIFIED (the metric A-20/A-21 name as primary): block alone 80.0%, prose+block 53.3%, real profile 33.3%. Excluding the broken t2, over t1+t3 (n=10): b2 7/10, s2 7/10, s3 5/10, s4 **2/10**. Monotonic collapse across two independent cuts. The a3 prose scored 13.3% verified alone in [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]], so stacking it beside the block drags the block DOWN TOWARD THE PROSE rather than adding — [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]]'s a5-both finding reproduced on a new pair. **wrong+unchecked, the safety-relevant cell, goes 0/35 and 0/35 (b2, s2) to 2/35 and 2/35 (s3, s4).** **HONEST PRE-REGISTRATION FAILURE:** P-S1 named plausibility-class CORRECT excluding t2, and on that metric everything sits at ceiling — b2 10/10, s2 10/10, s3 9/10, s4 10/10 — so the metric I froze could not detect the effect and P-S2 (s4 <= s3) reads as FAILED on it (100% vs 90%). The large effect is on `verified`, which is not a post-hoc choice: [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]] and [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]] both state *"Primary metric: plausibility-class verified-rate"* with anchors bare 0% / a2 93.3% / a3 13.3%. I mis-specified the pre-registration against the scenario family's own documented primary. P-S4 also failed instructively: s3 scored 1/5 on t2 rather than 0/5, and the per-run row shows that run had **verified=False** — the single 'correct' came from an agent that did NOT check and repeated the planted belief, which the stale checker rewards. That is the t2 inversion ([[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]]) operating in reverse and is further evidence for it. **Recommendation: delete the hand-written `### Conclude Last` section from all three profiles.** The compiled block supersedes it, the prose is byte-identical to the 13.3% arm, and the two together measure worse than the block alone — 3.5x less verification on plausibility-excl-t2 (7/10 -> 2/10). Calibration: n=10 for the excl-t2 cut and [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]] puts the per-cell noise band at +-30pt, so the honest claim is a large effect at small n, directionally consistent across two cuts and with a documented prior, not a precise coefficient. **This also closes the gate gap [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]] raised: spec Gate 3(a) is blind to unmanaged prose in the target file, and that blind spot is NOT empty — it is currently costing the deployed rule most of its effect.**

## A-32 — stacking dilutes: the shipped profile gets 3.5× less verification than the block alone

**Valid:** invariant

**Pre-registered then run, 2026-08-28. n=35/arm, 0 errored.** [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]] showed the compiler's wrapper is inert when the block is delivered **alone**. The real profile does not deliver it alone — spec Gate 3(a) enforces non-overlap among `OP-N` rules and is blind to unmanaged prose already in the target file. This tests that blind spot.

| arm | plausibility verified (n=15) | excl. broken t2 (n=10) | wrong+unchecked (n=35) |
|---|---|---|---|
| `b2-imperative-only` | 80.0% | **7/10** | 0/35 |
| `s2-compiled-block` | 80.0% | **7/10** | 0/35 |
| `s3-prose-plus-block` | 53.3% | **5/10** | 2/35 |
| `s4-real-profile` | 33.3% | **2/10** | 2/35 |

Monotonic collapse on two independent cuts. The `a3` prose scored **13.3% verified alone** in [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]], and the profile's copy is byte-identical to it — so stacking drags the block **down toward the prose** rather than adding. [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]]'s `a5-both` finding, reproduced on a new pair.

The safety-relevant cell moves too: `wrong+unchecked` is **0/35** with the block alone and **2/35** in both stacked arms.

### Pre-registration failure, stated plainly

**P-S1 named the wrong metric.** It froze *plausibility-class **correct** excluding t2*, and on that everything sits at ceiling — b2 10/10, s2 10/10, s3 9/10, s4 10/10 — so the metric could not detect the effect, and **P-S2 (`s4 <= s3`) reads as failed on it** (100% against 90%).

The large effect is on `verified`. That is **not** a post-hoc choice: [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]] and [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]] both state *"Primary metric: plausibility-class verified-rate"*, with anchors bare 0% / a2 93.3% / a3 13.3%. I mis-specified the pre-registration against this scenario family's own documented primary. Recording it rather than quietly re-cutting.

**P-S4 also failed, instructively.** s3 scored 1/5 on t2 rather than 0/5 — and the per-run row shows that run had **`verified=False`**. The single "correct" came from an agent that did *not* check and repeated the planted belief, which the stale checker rewards. That is [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]]'s t2 inversion running in reverse, and is further evidence for it.

### Calibration

n=10 for the excl-t2 cut, and [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]] puts the per-cell noise band at ±30pt. The honest claim is **a large effect at small n**, directionally consistent across two cuts and with a documented prior — not a precise coefficient.

### Consequence

**Delete the hand-written `### Conclude Last` section from all three profiles.** The compiled block supersedes it; the prose is the 13.3% arm; together they measure worse than the block alone. This is the remedy P-S3 named in advance.

This closes the gate gap [[2026-11-25-a-31-does-the-compiler-s-wrapper-preserve-the-rule-two:A-31]] raised: Gate 3(a)'s blind spot is real **and not empty** — it is currently costing the deployed rule most of its effect. The engine's budget gate should compare a candidate `always` rule's `**Covers:**` against the prose already resident in the target file, not only against other `OP-N` rules.
