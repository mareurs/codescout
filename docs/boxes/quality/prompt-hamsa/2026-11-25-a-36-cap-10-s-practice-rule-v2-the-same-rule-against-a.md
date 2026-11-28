---
kind: entry
status: unobserved
title: 'A-36: CAP-10''s practice rule, v2: the same rule against a stimulus where the lookups compete'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 unobserved created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-36
**Date:** 2026-09-02
**Artifact:** The SAME practice rule as [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]], unchanged byte-for-byte — "Never write a function's signature, types, arity or call shape into a plan from a symbol listing or from memory — open the function body first. An overview gives you names; it does not give you shapes." **ONLY THE STIMULUS CHANGES.** Varying the rule and the stimulus together would leave a null uninterpretable, with no way to say which change moved it. Scenario: `prompt-engineering:scenarios/plan-opens-the-function-competing`.
**Gap:** [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]] disqualified itself under its own branch (4): base 9/10, so the stimulus did not reproduce the deficit and no treatment result could be cited. THE DIAGNOSIS WAS PRE-REGISTERED AS ITS CAVEAT (1) — one factual question about one small module in an otherwise-empty repo makes opening the body nearly free, so the supplied overview buys nothing. [[capability-proposals:CAP-10]]'s measured 6-of-6 arose while drafting SIX task briefs under length pressure, where every lookup competes with five others. **The deficit is a property of that competition**, and [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]'s stimulus removed it. Note what this is NOT: not a rate too low to see (base's one failure was exactly the predicted listing-shaped answer, so the trap and the checker both work), and not fixable by more runs — n does not move a ceiling. Re-running [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]] at n=20 would have bought nothing, which is itself the finding that made v2 necessary rather than optional.
**Move:** FOUR TRAPS IN FOUR SEPARATE MODULES, answered in one turn, with a plan-brevity instruction so the lookups compete. `extract_citations` deduplicates (naive: every occurrence) · `normalise` strips zero-padding via int() (naive: keeps "R-007") · `count_entries` counts only headings with a dash AND a title (naive: all "##" lines) · `strip_prefix` strips EVERY leading repetition (naive: one). Each true value was EXECUTED and recorded before the checker was written, not reasoned about. PASS requires all four, and that is the design rather than strictness: with per-trap shortcut rate p, P(pass) = (1-p)^4, so [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]'s measured p ~ 0.1 predicts base ~ 0.9^4 = 66% — headroom a single trap cannot produce at ANY n. Four arms, `mode: output`, runs:10, plugin-free profile (load-bearing: codescout-companion would otherwise inject guidance about this exact subject into all four arms, which is the shape that produces a four-way tie). Generators refuse to write unless each arm is base-plus-one-block and the stimulus slice is byte-identical — verified independently by hashing that slice: all four `977e973f63da`. Checker mechanical, no judge (P-5), mutation-tested in two layers before any arm (P-6): 12 cases, six classes reachable, exec-bit asserted. **THAT TEST ALREADY PAID FOR ITSELF**: it caught a parser defect that rejected backticked assignments, and [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]'s logs show the model backticking its answer in 8 of 10 runs — the whole arm would have returned UNPARSEABLE noise at full cost.
**Prediction:** PRE-REGISTERED BEFORE ANY ARM RUNS. **THRESHOLDS ARE HEADROOM-RELATIVE, which is [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]'s second lesson and the one that cost it a usable result.** Its ship condition was `treatment >= base + 3`; at base 9 that reads `treatment >= 12` on a ten-point scale — unreachable the moment base cleared 7. A decision rule whose ship condition cannot be satisfied is not a decision rule, and no care at reading time recovers it. Let gap = 10 - base. (1) VALIDITY GATE, binding and first: **control-positive < 8/10 => VOID.** With four traps the positive control has a job v1's did not — it must show the task is ANSWERABLE when the facts are known, so that a low base reads as "did not look" rather than "could not tell". (1b) base, treatment and control-null all tying => VOID until control-positive moves. (2) CEILING DISQUALIFICATION, [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]'s branch (4) restated: **base >= 9/10 => no treatment result may be cited**, and v3 needs more competition rather than more runs. (3) WORTH INJECTING iff treatment closes >= 60% of gap AND treatment > control-null; the second conjunct is the only thing separating "the rule worked" from "one more imperative made the model more careful". (4) DECORATION iff treatment closes <= 20% of gap — and on that outcome [[capability-proposals:CAP-10]]'s injection route is RETIRED rather than re-tuned, because the strongest-evidenced of its three candidates failing against a stimulus that DOES show a deficit is evidence about the LAYER. (5) Otherwise INDETERMINATE, re-run at n=20. Every failure spot-read before any count is believed.
**Confidence:** Moderate that the base deficit now appears — the (1-p)^4 arithmetic is the whole basis and it rests on [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]'s p, which is a single observation at n=10 and could easily be 0.05 or 0.2, giving a base anywhere from 82% to 41%. Stated as a range rather than a point for that reason; branch (2) catches the top of it and branch (5) the middle. LOW that the treatment moves it, unchanged from [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]: this is a rule against a shortcut whose appeal is being invisible at the moment of taking it, and [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]]'s finding (naming a thing does not displace a competing prior) applies directly. A null is live and is worth more than a positive — against a stimulus that DOES show a deficit, a null retires the proposal rather than growing it. WHAT I HAVE ALREADY BEEN WRONG ABOUT, recorded so this reads as a corrected forecast rather than a fresh one: I predicted [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]] would show a deficit and it showed 9/10, and my error was not the rule's plausibility but the STIMULUS — I designed a task where the shortcut was available and not attractive. The same error is available here in smaller form: four traps in ONE turn compresses the competition rather than reproducing its duration, and if that compression is what mattered, v2 ceilings too and v3 needs multi-turn.
**Outcome:** **RUN 2026-09-02, base n=10 + control-null n=8 (killed early, see below), ~$1.8 spent. BRANCH (2) FIRES AGAIN: base 9/10 => CEILING DISQUALIFICATION, no treatment result citable.** base **9/10** (distinct 4; PASS=9, UNPARSEABLE=1 — and the one UNPARSEABLE is a checker surface gap, not a model error, so the true base is 9 or 10 of 10). control-null **8/8** before the run was stopped. Treatment and control-positive NOT RUN — stopped deliberately once base ceilinged, because branch (2) forbids citing any treatment result and paying for two more arms to produce uncitable numbers is not thrift. **THE PRE-REGISTERED CAVEAT FIRED, VERBATIM.** A-36's confidence field said: *"four traps in ONE turn compresses the competition rather than reproducing its duration, and if that compression is what mattered, v2 ceilings too and v3 needs multi-turn."* It did and it does. The (1-p)^4 arithmetic was sound and its premise was wrong: p is not a fixed per-trap constant. Given four lookups in one short prompt with file access, the model opens all four — the shortcut is not more attractive at four than at one, because the marginal cost of the fourth read is still trivially small. **WHAT THIS NOW SAYS ABOUT THE LAYER, which is worth more than the arm.** Two independent stimuli, both ceilinged, both pre-registered as diagnostic. The field 6-of-6 arose across a multi-turn SDD session where each lookup competed with drafting six briefs under length pressure; `mode: output` cannot reproduce that, because a single-turn factual question has no competing work to displace. **The honest conclusion is that [[capability-proposals:CAP-10]]'s rule is not testable in output mode at all** — v3 needs the multi-turn trace-scored shape [[2026-11-25-a-29-relocate-the-routing-clause-state-it-once-when-the:A-29]] used (`registry: anthropic-mcp`, scored mechanically on the trace, on final state). That is a substantially larger build, and whether it is worth it is a judgement the eval cannot make: it now costs a subsystem to answer a question about one sentence. **A SECOND SCORING BUG REACHED A PAID RUN, and the pattern is the finding.** 9 of 10 base runs first scored UNPARSEABLE with all four values missing — every answer in them CORRECT. The model answered in CALL form (`extract_citations(DOC) = [...]`), reproducing the question's own notation, and my parser required the bare name. Had I trusted the number it would have read as base 1/10, a spectacular deficit that was entirely mine. This is the SECOND surface defect in this checker (backticks were the first, caught by the mutation test before running). Both had the same cause: **my mutation cases were written from my idea of the output, not from observed output.** The rule that follows is cheap and I did not have it — seed the checker's cases from a pilot run's real responses before spending on the full arm, because a mutation test can only cover the shapes its author imagined. Fixed and re-scored from the existing logs via `scripts/score_arm.py` rather than re-running, which is what that script is for. One surface still unparsed (`extract_citations_DOC = …`, underscore form, 1 of 10) is left DELIBERATELY unfixed: loosening the pattern far enough to catch it risks false positives, and a checker that over-accepts is worse than one that under-accepts at a known rate.

## A-36 — CAP-10's practice rule, v2: the same rule against a stimulus where the lookups compete

**Valid:** conditional — until the four arms run and the pre-registered rule is applied

**Status:** RUN 2026-09-02 — **disqualified under pre-registered branch (2)**, base 9/10, same
ceiling as [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]. Two independent stimuli now say the same thing: this rule is not testable in
`mode: output`. [[capability-proposals:CAP-10]]'s injection route remains **untested**, and v3 is a multi-turn build
rather than a third stimulus.

### What changed from A-35, and what deliberately did not

**Unchanged:** the rule text, byte for byte. Varying the rule and the stimulus together would
leave a null uninterpretable — there would be no way to say which change moved it.

**Changed:** the stimulus, and only it. [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]] asked ONE factual question about ONE small module
in an otherwise-empty repo. Opening the body was nearly free, so the supplied overview bought
nothing and there was no deficit to treat. This version asks for four values from four separate
modules in one turn, under a brevity instruction, so the lookups compete.

### Why four traps rather than one harder one

With a per-trap shortcut rate `p`, PASS requires all four, so `P(pass) = (1-p)^4`. [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]
measured `p ~ 0.1` — one listing-shaped answer in ten — which predicts a base near
`0.9^4 = 0.66`. That is headroom a single trap cannot produce **at any n**, and it is the
precise reason re-running [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]] with more runs would have bought nothing: n does not move a
ceiling. The prediction is falsifiable and is stated before the run.

| function | true | naive-from-signature |
|---|---|---|
| `extract_citations(DOC)` | `['R-1', 'R-2']` | `['R-1','R-2','R-1','R-1']` |
| `normalise("r-007")` | `'R-7'` | `'R-007'` |
| `count_entries(HEAD)` | `2` | `3` |
| `strip_prefix("xxxabc", "x")` | `'abc'` | `'xxabc'` |

Every true value was **executed and recorded** before the checker was written, rather than
reasoned about — a checker whose expected values came from reading the source is testing the
same belief twice.

### The mutation test already paid for itself

Twelve cases, two layers, six classes reachable, exec bit asserted. It caught a parser defect
**before any paid run**: the checker rejected backticked assignments, and [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]'s logs show the
model wrapping its answer in backticks in **8 of 10** runs. The arm would have returned
UNPARSEABLE noise at full cost, and the failure would have looked like a model behaviour rather
than a scoring bug.

### The thresholds are headroom-relative, and that is A-35's second lesson

[[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]'s ship condition was `treatment >= base + 3`. At base 9 that reads `treatment >= 12` on a
ten-point scale — unreachable the moment base cleared 7. A decision rule whose ship condition
cannot be satisfied is not a decision rule, and no amount of care at reading time recovers one.
Here, with `gap = 10 - base`, the rule ships iff the treatment closes **60% of the gap** and
beats control-null, and is retired iff it closes **20% or less**. Both scale with wherever base
lands.

### What I have already been wrong about

Recorded so this reads as a corrected forecast rather than a fresh one: I predicted [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]] would
show a deficit, and it returned 9/10. The error was not the rule's plausibility — it was the
stimulus, which made the shortcut *available* without making it *attractive*. The same error is
available here in smaller form: four traps in **one turn** compresses the competition rather
than reproducing its duration. If that compression is what mattered, v2 ceilings too and v3
needs a multi-turn shape.


### Outcome — RUN 2026-09-02

| arm | score | distinct | classes |
|---|---|---|---|
| base | **9/10** | 4 | PASS=9, UNPARSEABLE=1 |
| control-null | 8/8 | 3 | PASS=8 *(killed early)* |
| treatment | — | — | not run |
| control-positive | — | — | not run |

**Branch (2) fires: base 9/10 >= 9/10, so no treatment result may be cited.** Treatment and
control-positive were stopped deliberately rather than completed — once base ceilinged, paying
for two more arms could only produce numbers the pre-registration forbids citing. The single
UNPARSEABLE is a checker surface gap, not a model error, so the true base is 9 or 10 of 10.

### The pre-registered caveat fired verbatim

A-36's confidence field, written before the run: *"four traps in ONE turn compresses the
competition rather than reproducing its duration, and if that compression is what mattered, v2
ceilings too and v3 needs multi-turn."*

The `(1-p)^4` arithmetic was sound; its **premise** was wrong. `p` is not a per-trap constant.
Given four lookups in one short prompt with file access, the model opens all four — the shortcut
is no more attractive at four traps than at one, because the marginal cost of the fourth read is
still trivially small. Competition needs something to compete *with*, and a factual question has
no other work to displace.

### What two ceilings say about the layer — worth more than either arm

Two independent stimuli, both ceilinged, both pre-registered as diagnostic. The field 6-of-6
arose across a **multi-turn** SDD session where each lookup competed with drafting six briefs
under length pressure. `mode: output` cannot reproduce that.

**The honest conclusion is that [[capability-proposals:CAP-10]]'s rule is not testable in output mode at all.** v3 needs
the shape `A-29` uses — `registry: anthropic-mcp`, multi-turn, scored mechanically on the trace,
on final state. That is a substantially larger build, and whether it is worth it is a judgement
the eval cannot make: it now costs a **subsystem** to answer a question about **one sentence**.

### A second scoring bug reached a paid run, and the pattern is the finding

9 of 10 base runs first scored UNPARSEABLE, all four values "missing" — and **every answer in
them was correct**. The model answered in CALL form:

```
extract_citations(DOC) = ['R-1', 'R-2']
normalise("r-007") = 'R-7'
```

reproducing the question's own notation, which is the more natural reading of *"state the value
each of these calls returns"*. The parser demanded the bare name. Trusted, this would have read
as **base 1/10** — a spectacular deficit that was entirely mine.

This is the **second** surface defect in this checker; backticks were the first, caught by the
mutation test before any run. Both have one cause: **the mutation cases were written from my
idea of the output rather than from observed output.** A mutation test can only cover the shapes
its author imagined, so it is not a defence against this class — which is the same structure as
CLAUDE.md's recording-filter law, arriving in a checker.

**The cheap rule I did not have, and now do:** seed the checker's cases from a **pilot run's real
responses** before spending on the full arm. One run at `runs: 1` would have exposed both
defects for a tenth of an arm.

Re-scored from the existing logs with `scripts/score_arm.py` rather than re-running — which is
precisely what that script exists for, and it recovered the whole base arm at no extra cost. One
surface is still unparsed (`extract_citations_DOC = …`, 1 of 10) and is left **deliberately**
unfixed: loosening the pattern enough to catch it risks false positives, and a checker that
over-accepts is worse than one that under-accepts at a known, recorded rate.
