---
kind: entry
status: unobserved
title: 'A-19: resolved by routing rather than by eval: the seam-classes moved to on-demand entries, 0 of 3 enriched hunks'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 unobserved created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-19
**Date:** 2026-07-19
**Artifact:** reconnaissance SKILL.md -- 3 uncommitted hunks (C14 over-scout hard-SKIP; NA schema-migration seam class; NB writer/reader seam class) on claude-plugins main
**Gap:** One paired-eval verdict (<=+0.33, not validated) was inherited as a single skill-level judgment; the three hunks have three different evidence states. Incident-grounding (this session's Stage-2 defects) justifies the seam CLASS existing, not the added prose changing agent behavior ([[operator-rules:OP-3]]). Eval split: C14 treatment inert (agent still scouted the typo); NA directional FAIL->PASS attributable to the edit but within n=3 noise; NB uneval-able (judge scored 0.00 vs its own PASS reasoning = L-16, plus a cargo-build failure in the scenario).
**Move:** Separate, do not lump. (1) Drop C14 -- no-ship, ineffective addition; the over-scout deficit is real but needs a structural stop-gate, not a negation. (2) NB -- fix the scenario (cargo-build + L-16 judge drift) in prompt-tdd, then re-judge; leave uncommitted meanwhile. (3) NA -- run higher-n paired; ship iff delta>=0.5, else keep as a documented-but-unshipped seam class.
**Prediction:** At n>=6 paired: NA clears delta>=0.5 and ships; C14 stays ~0 (no-ship); NB becomes evaluable only after its scenario is repaired. Net <=1 of 3 hunks ships -- consistent with the ledger 6-of-9 no-ship rate (H12).
**Confidence:** high (hunks 1 and 3 -- eval evidence unambiguous: inert / broken); medium (hunk 2 -- directional but inside the n=3 noise band)
**Outcome:** **resolved — architectural routing (Snow Lion); eval-path mooted.** Did not run the higher-n paired eval. Instead promoted the two seam-classes to ledger entries R-41/R-42 (codescout@8efb91f1) — their designed on-demand home — and collapsed the SKILL.md Phase-1 bullets to diagnostic + pointer, matching R-3/R-9 (claude-plugins@42a5d11, bumped 1.16.2). C14 hard-SKIP reverted to soft (dropped, per the inert eval). Hunk outcome: NA/NB promoted-not-shipped-as-resident-prose; C14 dropped — 0 of 3 enriched hunks kept as resident additions, consistent with the H12 no-ship prior. NB scenario fix + higher-n confirmation remain optional harness follow-ups, off the critical path.

## A-19 — resolved by routing rather than by eval: the seam-classes moved to on-demand entries, 0 of 3 enriched hunks kept resident

**Resolved architecturally; the eval path was mooted rather than run.** The two seam-classes were
promoted to ledger entries R-41/R-42 — their designed on-demand home — and the SKILL.md Phase-1
bullets collapsed to a diagnostic plus a pointer. The C14 hard-SKIP was reverted to soft and then
dropped. Net: 0 of 3 enriched hunks kept as resident prose, consistent with the H12 no-ship prior.
