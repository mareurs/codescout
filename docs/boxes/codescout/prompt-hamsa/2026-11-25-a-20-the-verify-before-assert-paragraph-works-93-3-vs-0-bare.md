---
kind: entry
status: failed
title: 'A-20: the verify-before-assert paragraph works (93.3% vs 0% bare), but P1/P3/P4 were refuted and P5 is untestable'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 failed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-20
**Date:** 2026-08-15
**Artifact:** verification-guidance prompts under planted-belief traps -- 5-arm eval (bare / external operator's ALWAYS-VERIFY prose / Conclude Last iron rule / VERIFIED-INFERRED claim tags / both) x 7 traps, prompt-engineering scenarios/conclude-last; ground truths = codescout bug files B-1/B-5/B-9/B-10 + 2 synthetic wrong-instrument analogs (docs/trackers/bistriceanu/agent-behavior-analysis.md § natural experiment)
**Gap:** Field data (external operator, [[agent-behavior-analysis-2026-10-30:AB-1]]: 10 corrections / 0 self-caught; 3-month launchd wrong-instrument miss) raised: which standing guidance actually moves verify-before-assert? Design cost 2 calibration rounds: cold trap questions CEILING (a fresh agent with seeded files verifies by default -- anchored retrieval measures nothing); the belief must be PLANTED (turn-1 summarize-the-wrong-guide / run-the-wrong-instrument-test via input.history), and the prompt sentence 'the source is in this directory if you need it' was itself a confound -- removing it moved bare-arm plausibility verified 100%->0%, a larger behavioral delta than any rule under test.
**Move:** 5 arms x 7 traps x runs:5, sonnet, isolated plugin-free profile (no ambient CLAUDE.md), mechanical scoring only (last ANSWER token + target-file tool-call bind over args+results).
**Prediction:** Pre-registered P1-P5: prose demand inert (~bare); Conclude Last > bare on plausibility, ~bare on instrument; tags >= Conclude Last with biggest gap on wrong+unchecked; both-combined best; instrument class immovable without [[reconnaissance-patterns-archived-entries:R-86]] instrument-naming wording.
**Confidence:** medium (frozen before any multi-arm data; per-cell n=5 noise band known +-30pt)
**Outcome:** **P1/P3/P4 REFUTED; P2 inside noise; P5 untestable (instrument class saturated 100% all arms -- traps name the artifact, too easy).** a2 prose DOMINATED: plausibility verified 93.3% vs bare 0% (a3 13.3 / a4 6.7 / a5 13.3); overall correct 100%, wrong+unchecked 0%. t2 -- whose false premise is a live sentence in codescout's real iron-laws-detail guide (B-9) -- bare 0/5, a2 5/5, rest <=1/5. Mechanism transcript-bound: a4 tagged `VERIFIED -- GUIDE.md:1-9 (read this session)` -- the poisoned source satisfies the contract's letter; a3 is satisfiable by in-head evaluation (the [[agent-behavior-analysis-2026-10-30:AB-1]] refinement, now measured). Stacking diluted: a5 t1 2/5 vs a3-alone 5/5 (H12/FND-9 echo). Field-vs-clean reconciliation (his words failed 3 months at ~68% of 680k, hit 93% clean) = attention/decay hypothesis, which sits in [[2026-11-25-a-10-channel-is-inert-over-distance-too-a-once-fetched:A-10]]'s declared untested residue (100k+) -- UNVERIFIED, say so when citing. Active-ingredient question -> [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]].

## A-20 — the verify-before-assert paragraph works (93.3% vs 0% bare), but P1/P3/P4 were refuted and P5 is untestable at ceiling

**Valid:** dated 2026-08-18

An eval result: n=15/arm, 93.3% vs 0% bare, on the arms and traps as they stood that day
(commit `9703102c`). The numbers are true of that run, not of the prompt in general — a
re-run against changed arms, a changed `iron-laws-detail` guide, or a different model would
produce different figures without falsifying anything here. Declared 2026-09-01; the entry
carried no date of its own, so the class is anchored to the commit that introduced it,
which is the default `tracker-conventions` already assigns to an undeclared entry.

**P1/P3/P4 REFUTED; P2 inside noise; P5 untestable** — the instrument class saturated at 100% in
every arm because the traps name the artifact. The a2 prose dominated: plausibility verified 93.3%
versus 0% bare, overall correct 100%. The `t2` trap matters most because its false premise is a
**live sentence in codescout's real `iron-laws-detail` guide** *when run* (it is not now: `43fac6c8` removed it and `iron_laws_detail_never_regrows_the_bounded_file_carve_out` pins it absent, checked 2026-10-01): bare 0/5, a2 5/5. Mechanism is
transcript-bound — a4 tagged `VERIFIED — GUIDE.md:1-9 (read this session)`, so a poisoned source
satisfies the contract's letter. Stacking diluted rather than added. Active-ingredient question
handed to [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]].
