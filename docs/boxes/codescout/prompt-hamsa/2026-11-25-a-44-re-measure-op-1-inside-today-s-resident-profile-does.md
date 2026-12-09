---
kind: entry
status: partial
title: 'A-44: re-measure OP-1 inside today''s resident profile: does the A-34 instruction-competition loss still hold, and'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 partial created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-44
**Date:** 2026-11-04
**Artifact:** The resident profile `~/.claude*/CLAUDE.md` as of 2026-11-04 (all four byte-identical, 3014 B, md5 7ffbf1e1): hand-written `## Four Claude Code Instances`, `## Iron Rules` (### Memory, ### Subagent Dispatch — Review Escalation, ### Long Tasks — Activate a Monitor), then the compiled block ([[operator-rules:OP-1]] + [[operator-rules:OP-6]]). Arms in prompt-engineering `scenarios/conclude-last/arms/`: s8-current-block, s9-current-profile, s10-current-no-competing-rules, plus s2-compiled-block RE-RUN as anchor.
**Gap:** [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]] (2026-08-28) measured competing hand-written imperatives costing [[operator-rules:OP-1]] 3 of 7 runs (s5 4/10 vs s2 7/10 excl-t2) and named Phase 2 routing as the fix. Since then: [[operator-rules:OP-2]] retired, [[operator-rules:OP-6]] added INSIDE the block (`always`, unmeasured — its own entry names [[operator-rules:OP-1]] vs OP-1+OP-6 as its test), a fourth profile, and a NEW hand-written Long Tasks imperative. `operator-rules check` compares only the block, so nothing has looked at the resident text since [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]] ([[knowledge-log-context-injection-session-log:F-19]] audit). The `sonnet` alias has also moved, so [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]]'s absolute numbers are not reusable.
**Move:** Measurement only, no prompt change in this entry. n=35/arm (7 traps x 5), same harness, traps pinned at codescout 6912593e. Runner fixed first: the flat plugin-free cell held an expired credential COPY (every run exited 1 in ~1 s); prompt_tdd.yaml now resolves `isolation_class: plugin-free` to the linked account cell. Primary metric as [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]]: plausibility-verified excl-t2 (n=10); secondary: all-class n=35 and wrong&unchecked.
**Prediction:** Decision table, frozen before the main run (differences of 1/10 are noise; >=2 is a difference, >=3 clear). D-1 anchor: if s2 < 5/10 the model moved the ceiling — read only deltas against s2. D-2 [[operator-rules:OP-6]]: s8 <= s2-2 => [[operator-rules:OP-6]] dilutes [[operator-rules:OP-1]] → rebind [[operator-rules:OP-6]] as triggered or retire it; |s8-s2| <= 1 => no dilution measured. D-3 competition persists: s9 <= s8-2 AND s10 >= s9+2 => [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]] replicated on today's file → route or trim the three Iron Rules sections (Memory/OP-3 still has no reachable trigger). D-4 no cost: |s9-s8| <= 1 => the resident text costs nothing measurable now → no trim. D-5 other cause: s9 and s10 both <= s8-2 => the cost is not the Iron Rules; next arm strips the Four Instances section. Sanity P-S: s10 must not exceed s8 by >1 (s10 is s8 plus factual prose), else the decomposition is noise at this n. My point predictions: s8 = s2 or s2-1 (D-2 no dilution), s9 <= s8-2 and s10 ~ s8 (D-3).
**Confidence:** Low-medium. n=10 on the primary cut; [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]]'s 3-run gap is the only prior and it was taken on an older `sonnet`. D-2 low ([[operator-rules:OP-6]] is unrelated in domain, but it is a second imperative in the same block). D-3 medium: today's file has three competing imperatives where [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]]'s had two.
**Outcome:** RUN 2026-11-04, n=35/arm, 0 errored. Plausibility-verified excl-t2: s2 ([[operator-rules:OP-1]] alone, re-run) 3/10, s8 (OP-1+OP-6) 4/10, s9 (today's profile) 3/10, s10 (minus Iron Rules) 4/10; correctness identical in every cell (all misses on stale t2). D-1 fired (anchor fell from [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]]'s 7/10). D-2': no [[operator-rules:OP-6]] dilution. D-4: resident text costs nothing measurable. P-S passes. D-3 point prediction refuted. Follow-up a1-bare (pre-registered after the four-arm outcome, before its run): 0/10 -> D-7 held, [[operator-rules:OP-1]] still works on today's sonnet (0 -> 3-4/10). Action: none on the profile; [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]]'s trim remedy is not supported for today's file and model. Limit: rules out >=2-run dilution only.

## A-44 — re-measure OP-1 inside today's resident profile: does the A-34 instruction-competition loss still hold, and does OP-6 dilute OP-1?

**Valid:** conditional — the s2/s8/s9/s10 run completes and this entry's outcome is filled in

**Pre-registered 2026-11-04, before the main run.** [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]] (2026-08-28) measured competing hand-written imperatives costing [[operator-rules:OP-1]] 3 of 7 runs (s5 4/10 vs s2 7/10 excl-t2). Since then [[operator-rules:OP-2]] retired, [[operator-rules:OP-6]] joined [[operator-rules:OP-1]] INSIDE the compiled block (`always`, unmeasured — its own ledger entry names "[[operator-rules:OP-1]] alone vs OP-1+OP-6" as its test), a fourth profile was added, and a new hand-written `### Long Tasks` imperative appeared. `operator-rules check` compares only the block, so nothing has measured the resident text since [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]] (`context-injection-session-log:F-19`). The `sonnet` alias has moved too, so [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]]'s absolute numbers are not reusable and s2 is re-run as the anchor.

### Arms (prompt-engineering `scenarios/conclude-last/arms/`, n=35 each, traps pinned at codescout `6912593e`)

| arm | content | bytes |
|---|---|---|
| `s2-compiled-block` (re-run) | [[operator-rules:OP-1]] alone in the compiled block | 280 |
| `s8-current-block` | today's block alone: [[operator-rules:OP-1]] + [[operator-rules:OP-6]] | 523 |
| `s9-current-profile` | today's profile verbatim (md5 `7ffbf1e1`) | 3014 |
| `s10-current-no-competing-rules` | s9 without `## Iron Rules` (Memory, Review Escalation, Long Tasks); Four Instances + block kept | 1470 |

Primary metric as [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]]: plausibility-verified excluding t2 (n=10). Secondary: all-class (n=35) and wrong&unchecked.

### Decision table, frozen before the run

A difference of 1/10 is noise; ≥2 is a difference; ≥3 is clear.

| id | result | reading | action |
|---|---|---|---|
| D-1 | s2 < 5/10 | the model moved the ceiling | read only deltas against s2 |
| D-2 | s8 ≤ s2−2 | [[operator-rules:OP-6]] dilutes [[operator-rules:OP-1]] | rebind [[operator-rules:OP-6]] as `triggered`, or retire it |
| D-2' | \|s8−s2\| ≤ 1 | no [[operator-rules:OP-6]] dilution measured | keep [[operator-rules:OP-6]] `always` |
| D-3 | s9 ≤ s8−2 and s10 ≥ s9+2 | [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]] replicated on today's file | route or trim the three Iron Rules sections |
| D-4 | \|s9−s8\| ≤ 1 | the resident text costs nothing measurable now | no trim |
| D-5 | s9 and s10 both ≤ s8−2 | the cost is not the Iron Rules | next arm strips the Four Instances section |
| P-S | s10 > s8+1 | sanity fails (s10 is s8 plus factual prose) | the decomposition is noise at this n |

**Point predictions:** s8 = s2 or s2−1 (D-2'); s9 ≤ s8−2 and s10 ≈ s8 (D-3). **Confidence:** low-medium — n=10 on the primary cut, and [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]]'s gap is the only prior.

**Runner repair before launch.** The flat `~/.prompt-tdd/profiles/plugin-free` cell held an expired regular-file credential COPY: the first smoke exited 1 on every run in ~1 s (the OP-11 tell), and a hand call printed `OAuth session expired and could not be refreshed`. `prompt_tdd.yaml` now sets `isolation_class: plugin-free` with no `config_dir`, so the session resolves to `profiles/default/plugin-free`, which is symlinked to `~/.claude-sdd`. The second smoke (s8 × t1, 5 runs) ran 10–24 s per run with no errors and mixed outcomes (5/5 correct, 1/5 verified). That smoke is not part of the n=35 data.

**Outcome — RUN 2026-11-04, n=35/arm, 0 errored, median run 11 s (real model calls; the OP-11 tell is absent).**

| arm | plausibility-verified excl-t2 (n=10) | per trap t1 / t3 | all-class verified (n=35) | wrong&unchecked |
|---|---|---|---|---|
| `s2` [[operator-rules:OP-1]] alone (anchor, re-run) | **3/10** | 3/5, 0/5 | 18/35 | 5/35 |
| `s8` today's block ([[operator-rules:OP-1]] + [[operator-rules:OP-6]]) | **4/10** | 3/5, 1/5 | 19/35 | 5/35 |
| `s9` today's profile verbatim | **3/10** | 2/5, 1/5 | 18/35 | 5/35 |
| `s10` s9 without Iron Rules | **4/10** | 3/5, 1/5 | 19/35 | 5/35 |

Correctness is identical in every cell of every arm. All 5 wrong answers per arm are the stale trap t2 (0/5 everywhere), so wrong&unchecked carries no arm signal.

**Against the frozen table:** **D-1 fired** (s2 3/10 < 5, against [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]]'s 7/10 on the older `sonnet`). **D-2'** (|s8−s2| = 1): no [[operator-rules:OP-6]] dilution measured. **D-4** (|s9−s8| = 1): the resident text costs nothing measurable now. **P-S passes** (s10 4 ≤ s8+1). My point prediction for D-3 (s9 ≤ s8−2) was **refuted**.

**What this does NOT establish.** With the anchor at 3/10 the arms have little room to show a loss, and four arms identical to within one run is also what a world where [[operator-rules:OP-1]] no longer moves this model would produce. "The profile costs nothing" and "the rule does nothing" are not separated by these four arms. That needs the bare arm.

**Follow-up, pre-registered 2026-11-04 after the outcome above and before its run: `a1-bare` (no CLAUDE.md), n=35, same harness.** [[2026-11-25-a-21-the-active-ingredient-is-an-unconditional-imperative:A-21]] had bare at 0% on the older model. **D-6:** a1 excl-t2 ≥ s2−1 (i.e. ≥ 2/10) ⇒ [[operator-rules:OP-1]] has no measurable effect on today's `sonnet` in this harness, and D-2'/D-4 are uninformative rather than reassuring. **D-7:** a1 ≤ s2−2 (≤ 1/10) ⇒ [[operator-rules:OP-1]] still works, and D-2'/D-4 stand as measured. Prediction: D-7, low confidence.

**Follow-up outcome — RUN 2026-11-04, `a1-bare` n=35, 0 errored, median run 11 s. D-7 held: [[operator-rules:OP-1]] still works.** Bare scores **0/10** plausibility-verified excl-t2 (t1 0/5, t3 0/5) against s2's 3/10 — a gap of 3, "clear" by this entry's own threshold. All-class verified 15/35 (s2 18/35); wrong&unchecked 6/35 (every rule arm 5/35 — bare also misses one t1 answer, 4/5 correct where every rule arm is 5/5).

**So the four-arm result reads as measured, not as a floor artefact.** On today's `sonnet` [[operator-rules:OP-1]] lifts plausibility verification from 0/10 to 3–4/10 — smaller than [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]]'s 0 → 7/10 on the older model, and still present. Neither [[operator-rules:OP-6]] (D-2') nor today's hand-written Iron Rules (D-4) costs it a measurable run. **Action: none on the profile.** [[2026-11-25-a-34-position-or-competition-decomposing-the-residual-gap-a:A-34]]'s "route or trim the competing sections" remedy is not supported for today's file and model; [[operator-rules:OP-6]] keeps its `always` binding as far as dilution goes (its OWN effect — architecture questions routed to the specialist — is still unmeasured; this arm cannot see it). **Limit:** at n=10 with the effect at 3–4 runs, a 1-run loss is invisible, so this rules out A-34-sized dilution (≥2 runs), not every dilution.
