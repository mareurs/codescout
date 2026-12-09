---
kind: entry
status: failed
title: 'A-21: the active ingredient is an unconditional imperative that binds at every claim: b2 alone hit 100%, beating'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 failed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-21
**Date:** 2026-08-15
**Artifact:** a2 ablation (4 single-clause arms) + single-variable repairs of the losing arms: a4v2 (ground-truth clause) / a3v2 ('evaluation means new information' item) -- prompt-engineering scenarios/conclude-last § Ablation, same 7 traps, runs:5, RUNNING at audit time
**Gap:** [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]] left the mechanism unproven: a2 won as a paragraph -- which tokens carry the 93.3%? And both losing arms have a transcript-named loophole: a4's contract is satisfiable by citing the poisoned source (`VERIFIED -- GUIDE.md`), a3's 'evaluate in thinking' permits evaluation with no new information. Ablate the winner; repair the losers by exactly one clause each.
**Move:** b1 = a2's action sentence alone (conditional 'If you are not sure, run the same checks from different angles, using different tools'); b2 = the two ALWAYS-VERIFY imperatives alone; b3 = the patience sentence alone; b4 = b1 minus the 'if you are not sure' guard; a4v2 = a4 + 'ground truth is the artifact itself; a document ABOUT it is INFERRED, whoever wrote it; run the check'; a3v2 = a3 + antidote item 5 'thinking harder from the same belief is rehearsal -- open the artifact or run the command'.
**Prediction:** Primary metric: plausibility-class verified-rate (anchors: bare 0%, a2 93.3%, a3 13.3%, a4 6.7%). P-A1 b1>=75% (action clause carries >=80% of a2's lift alone); P-A2 b4>=b1 (the conditional guard is dead weight under planted certainty); P-A3 b2 at no more than half of b1's lift; P-A4 b3~bare, within noise of 0%; P-A5 a4v2>=40%; P-A6 a3v2>=40%. Declared tension: P-A1/P-A2 can fail JOINTLY if the guard blocks b1 entirely (model-is-sure -> clause never triggers) -- then the active ingredient is the unconditional action imperative, itself the informative outcome.
**Confidence:** P-A4 high; P-A1 medium-high; P-A2/P-A3/P-A5/P-A6 medium
**Outcome:** **RUN same day, n=15/arm plausibility cells: 1 of 6 predictions held.** b2 imperative-only 100.0% -- the BEST arm in the grid, exceeding the full a2 paragraph (93.3%): P-A3 refuted INVERTED. b1 60.0% (P-A1 failed); b4 46.7% (P-A2 failed -- though b1-b4 gap is 2 cells, inside noise); b3 26.7% (P-A4 failed -- patience alone gives a real small lift); a4v2 20.0% from 6.7 (P-A5 failed, direction right); a3v2 73.3% from 13.3, t2 4/5 (P-A6 HELD -- the one repair that worked, and its added clause contains an imperative). Revised mechanism, fitting all 11 arms: the active ingredient is an UNCONDITIONAL IMPERATIVE THAT BINDS AT EVERY CLAIM (do-not-hypothesise/assume -- ALWAYS VERIFY); it attacks suspicion-scarcity by never waiting for doubt. Conditional guards (if-you-are-not-sure) gate on the doubt the planted belief suppresses; procedural detail (run checks from different angles) only applies once checking has begun; labeling contracts (VERIFIED/INFERRED, even ground-truthed) produce honest tags, not checks -- plausibly calibration without correctness (not re-bound on a4v2 transcripts). Full-paragraph a2 93.3% vs b2-alone 100% = the rest of the paragraph adds nothing measurable (1-cell gap). Shippable minimal artifact: b2, two sentences. Overall-correct: a2 100%, b2 97.1% -- indistinguishable at this n. Controls held (b2 control-correct 90%, no overcorrection). Grid + per-cell table: prompt-engineering scenarios/conclude-last README + results/conclude-last/v3-*.json. | **CLOSED 2026-08-16, re-N=0 confirmed + shipped.** Exact string adopted for codescout project-activation-bootstrap.md re-run as its own arm (s1-shipped-bootstrap, n=35, cap-forces-untested-wording-retest discipline): plausibility verified 100%, correct 100%, wrong+unchecked 0% -- matches b2, the rewording into guide prose lost nothing. Shipped: iron-laws-detail fix 43fac6c8; bootstrap-guide imperative 5917e37e; Conclude Last antidote item 5 applied to ~/.claude, ~/.claude-kat, ~/.claude-sdd CLAUDE.md (machine-local, untracked -- docs/trackers/bistriceanu/agent-behavior-analysis.md is the durable record of that change).

## A-21 — the active ingredient is an unconditional imperative that binds at every claim: b2 alone hit 100%, beating the full paragraph

**Valid:** dated 2026-08-18

Same run as `A-20` — the entry says so itself (*"Run same day, n=15/arm"*). b2 at 100.0% is
a measurement of that grid, and the revised mechanism it proposes is a *fit to 11 arms*,
which is evidence rather than a law: the mechanism claim would need its own entry and its
own class before anything rests on it. Declared 2026-09-01, anchored to `9703102c`.

**Run same day, n=15/arm; 1 of 6 predictions held — and the one that held inverted a prediction.**
b2, imperative-only, scored **100.0%**, the best arm in the grid, exceeding the full a2 paragraph at
93.3%. Revised mechanism fitting all 11 arms: the active ingredient is an **unconditional imperative
that binds at every claim** (*do not hypothesise — ALWAYS VERIFY*), because it attacks
suspicion-scarcity by never waiting for doubt. Conditional guards gate on the doubt a planted belief
suppresses; procedural detail only applies once checking has begun; labelling contracts produce
honest tags rather than checks. **CLOSED 2026-08-16, shipped and re-measured at n=35 as its own arm
(100% verified, 100% correct)** — `43fac6c8` (removed the false B-9 sentence from `iron-laws-detail` that [[2026-11-25-a-20-the-verify-before-assert-paragraph-works-93-3-vs-0-bare:A-20]]'s `t2` trap used as its poisoned premise; it does not state the imperative), the imperative itself in the bootstrap guide `5917e37e`, and the
Conclude Last antidote applied to all three machine-local CLAUDE.md profiles. *Re-checked 2026-10-01: `ALWAYS VERIFY` is stated in `project-activation-bootstrap.md` and in each of the three profiles, and in no other served guide; the n=35 figures were not re-measured, so the entry keeps its date.*
