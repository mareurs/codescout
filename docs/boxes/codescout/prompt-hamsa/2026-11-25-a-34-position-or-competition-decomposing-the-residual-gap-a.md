---
kind: entry
status: held
title: 'A-34: position or competition? Decomposing the residual gap A-33 left'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 held created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-34
**Date:** 2026-08-28
**Artifact:** Position vs instruction-competition, decomposing [[2026-11-25-a-33-did-deleting-the-prose-recover-the-rule-the-confirming:A-33]]'s residual gap. Two new arms in prompt-engineering scenarios/conclude-last, same 7 traps, runs:5, forming a 2x2 with the existing s5 and s2. s6-block-at-top = s5's content with the compiled block moved to the TOP (varies POSITION only; +1 blank line from reconstruction, otherwise an identical multiset of lines). s7-no-competing-rules = block still at the END with the two competing instruction sections (Memory, Subagent Dispatch) removed and the factual Three Instances retained (varies INSTRUCTION COMPETITION only; 1190 bytes against s5's 3845).
**Gap:** [[2026-11-25-a-33-did-deleting-the-prose-recover-the-rule-the-confirming:A-33]] settled that the Conclude Last prose was not load-bearing (deletion kept, [[operator-rules:OP-5]] stays retired) but left the LARGER effect unexplained: with the prose gone, the real profile still scores 4/10 plausibility-verified excluding t2, against 7/10 for the block delivered alone. Something about the profile as a document — not the retired rule — costs [[operator-rules:OP-1]] roughly half its effect. Two candidate mechanisms have different remedies and are not distinguishable from the arms run so far: POSITION (the block sits at the end of a 3.8 KB file, far from the question) versus INSTRUCTION COMPETITION (two unrelated imperative sections compete for the same attention). Position is fixable in the compiler — splice at the top instead of appending. Competition is fixable only by trimming the operator's own rules, which is a different and more expensive decision.
**Move:** Run s6 and s7 in parallel, same session, comparing against s5 (4/10) and s2 (7/10) from earlier the same day on the same codescout tree. Primary metric remains plausibility-class VERIFIED excluding t2-cat-gate, per A-32/A-33. Per-run rows via analyze.py, never run_arms.py (OP-22). Re-check ground-truth mtimes for read_file.rs, grep.rs and file_group.rs across the run window, since a peer modified path_security.rs two minutes into the previous run.
**Prediction:** **Decision table, frozen before the run, so no result can be narrated as the expected one afterwards.** Anchors: s2 7/10 (ceiling), s5 4/10 (current). P-P1 — s6 high (>=6/10) AND s7 low (~4/10): POSITION is the mechanism; remedy is to splice the block at the top of the profile rather than appending it, a compiler change with no cost to the operator. P-P2 — s6 low AND s7 high: INSTRUCTION COMPETITION is the mechanism; remedy is trimming the operator's other rules, or accepting the cost. P-P3 — BOTH high: both contribute and the fixes are additive. P-P4 — BOTH low (~4/10): neither mechanism explains it, the cause is something else about the document — the H1 framing, or simply that any surrounding text costs — and the next arm should strip content rather than reorder it. P-P5 — whatever the split, s7 should not EXCEED s2, since s7 is s2 plus 900 bytes of factual prose; if it does, the effect is noise at this n and the whole decomposition is unsupported.
**Confidence:** P-P1/P-P2 low individually — this is a genuine fork and I do not have a strong prior on which arm wins; that is why both are run. P-P4 medium-high. The decision table is the pre-registration's real content, so that no outcome can be narrated as the expected one after the fact.
**Outcome:** **RUN 2026-08-28, n=35/arm, 0 errored. P-P2 HELD — the mechanism is INSTRUCTION COMPETITION, not position. P-P5 held, so the decomposition is supported.** Primary metric, plausibility verified excluding t2 (n=10): s2 (block alone) 7/10, s5 (real profile) 4/10, **s6 (block moved to TOP) 5/10**, **s7 (competing rules removed) 7/10**. s7 lands EXACTLY on s2's ceiling with the block still at the END and ~900 bytes of factual prose retained; s6 gains one run over s5, inside noise, and made wrong&unchecked WORSE (3/35 against s5's 1/35). Three independent cuts agree on the ordering — excl-t2 n=10 (7/4/5/7), all-plausibility n=15 (12/6/7/11), all-class n=35 (28/21/22/26) — which is materially better powered than [[2026-11-25-a-33-did-deleting-the-prose-recover-the-rule-the-confirming:A-33]]'s two-run result. **The remedy is not available to the compiler.** Splicing the block at the top buys ~1 run; removing the two competing imperative sections buys all 3. **And the two sections removed are `### Memory` and `### Subagent Dispatch`, which are [[operator-rules:OP-3]] and [[operator-rules:OP-2]] in the ledger — both already classified `triggered`. The section RETAINED, `## Three Claude Code Instances`, is [[operator-rules:OP-4]], also `triggered`, and cost nothing.** So the effect is not bulk and not triggered-ness: it is specifically COMPETING IMPERATIVES resident in the same file. Phase 2 routing moves exactly those two out of the resident profile and delivers them on their selectors, so **Phase 2 is the measured fix for a 3-of-7 loss in the deployed rule's effect** — which overturns the earlier recommendation to sequence Phase 3 ahead of it on the grounds that routing had an empty population. The population is not empty; it is resident and costing ~43% of [[operator-rules:OP-1]]'s effect. Contamination guard clean: path_security.rs last moved 08:45:38, before this run's 09:07:08 start, and read_file.rs / grep.rs / file_group.rs were unchanged across the window. Interim remedy available today without Phase 2: delete or shorten `### Memory` and `### Subagent Dispatch` in the three profiles — but unlike the Conclude Last deletion those rules have no measured replacement, so retiring them into the ledger as OP-2/OP-3 already are and accepting they go undelivered until Phase 2 is a real cost, not a free win.

## A-34 — position or competition? Decomposing the residual gap A-33 left

**Valid:** conditional — the s6/s7 run completes and this entry's outcome is filled in

**Pre-registered 2026-08-28, run launched 09:07:08.** [[2026-11-25-a-33-did-deleting-the-prose-recover-the-rule-the-confirming:A-33]] settled that the Conclude Last prose was not load-bearing — the deletion stands and `OP-5` stays retired — but left the **larger** effect unexplained. With the prose gone, the real profile still scores **4/10** plausibility-verified excluding t2, against **7/10** for the block delivered alone. Something about the profile *as a document* costs `OP-1` roughly half its effect.

### Two mechanisms, different remedies

| mechanism | what it means | remedy |
|---|---|---|
| **Position** | the block sits at the end of a 3.8 KB file, far from the question | splice at the **top** instead of appending — a compiler change, free to the operator |
| **Instruction competition** | two unrelated imperative sections compete for the same attention | trim the operator's own rules — a different and more expensive decision |

The arms run so far cannot distinguish them. These two can.

### The 2×2

- **`s6-block-at-top`** — s5's content with the block moved to the **top**. Varies **position** only: an identical multiset of lines apart from one blank line introduced by the reconstruction.
- **`s7-no-competing-rules`** — block still at the **end**, with the two competing instruction sections (Memory, Subagent Dispatch) removed and the *factual* Three Instances retained. Varies **instruction competition** only. 1190 bytes against s5's 3845.

Against the existing anchors: **s2 7/10** (ceiling), **s5 4/10** (current).

### Decision table, frozen before the run

Stated as a table so that no outcome can be narrated afterwards as the one expected.

| result | mechanism | remedy |
|---|---|---|
| **P-P1** s6 high (≥6/10), s7 low (~4/10) | position | compile the block to the top |
| **P-P2** s6 low, s7 high | instruction competition | trim the other rules, or accept the cost |
| **P-P3** both high | both contribute | fixes are additive |
| **P-P4** both low (~4/10) | neither | cause is something else about the document — the H1 framing, or that *any* surrounding text costs. Next arm strips content rather than reordering it |

**P-P5** — whatever the split, s7 should **not exceed** s2, since s7 is s2 plus ~900 bytes of factual prose. If it does, the effect is noise at this n and the whole decomposition is unsupported.

**Confidence:** P-P1/P-P2 **low individually** — this is a genuine fork and I hold no strong prior on which wins, which is exactly why both are run. P-P4 medium-high. The decision table, not any single prediction, is this pre-registration's real content.

### Contamination guard

Ground-truth mtimes for the primary-metric cells, captured **before** launch: `read_file.rs` 2026-08-27 15:32, `grep.rs` 2026-08-27 17:10, `file_group.rs` 2026-05-24 21:07. To be re-checked after the run — a peer modified `path_security.rs` two minutes into the previous one.

**Outcome — RUN 2026-08-28, n=35/arm, 0 errored. P-P2 held: the mechanism is INSTRUCTION COMPETITION, not position. P-P5 held, so the decomposition is supported.**

| arm | excl-t2 (n=10) | all plausibility (n=15) | all-class (n=35) | wrong&unchecked |
|---|---|---|---|---|
| `s2` block alone | **7/10** | 12/15 | 28/35 | 0/35 |
| `s5` real profile | 4/10 | 6/15 | 21/35 | 1/35 |
| `s6` block at top | **5/10** | 7/15 | 22/35 | **3/35** |
| `s7` competing rules removed | **7/10** | 11/15 | 26/35 | 1/35 |

`s7` lands **exactly on `s2`'s ceiling** — with the block still at the **end**, and ~900 bytes of factual prose retained. `s6` gains one run over `s5`, inside noise, and made `wrong&unchecked` **worse**.

Three independent cuts agree on the ordering, which is materially better powered than [[2026-11-25-a-33-did-deleting-the-prose-recover-the-rule-the-confirming:A-33]]'s two-run result.

### The remedy is not available to the compiler

Splicing the block at the top buys ~1 run. Removing the two competing imperative sections buys all 3.

**And the two sections removed are `### Memory` and `### Subagent Dispatch` — `OP-3` and `OP-2` in the ledger, both already classified `triggered`.** The section *retained*, `## Three Claude Code Instances`, is `OP-4`, also `triggered`, and cost nothing.

So the effect is **not bulk** and **not triggered-ness**. It is specifically **competing imperatives resident in the same file**.

Phase 2 routing moves exactly those two out of the resident profile and delivers them on their selectors. **Phase 2 is therefore the measured fix for a 3-of-7 loss in the deployed rule's effect** — overturning the earlier recommendation to sequence Phase 3 ahead of it because routing had "an empty population". The population is not empty. It is resident, and it is costing `OP-1` roughly 43% of its effect.

### Interim remedy, and its honest cost

Deleting or shortening `### Memory` and `### Subagent Dispatch` in the three profiles would recover the effect today, without Phase 2. But unlike the Conclude Last deletion, **those rules have no measured replacement**: retiring them into the ledger (where `OP-2`/`OP-3` already sit) means they go undelivered until routing exists. That is a real trade, not a free win — `OP-1`'s reliability against two operator rules being silent.

### Contamination guard — clean

`path_security.rs` last moved 08:45:38, **before** this run's 09:07:08 start; `read_file.rs`, `grep.rs` and `file_group.rs` unchanged across the window. The primary metric is uncontaminated.
