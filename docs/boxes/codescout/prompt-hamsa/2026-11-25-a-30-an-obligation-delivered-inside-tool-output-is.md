---
kind: entry
status: partial
title: 'A-30: an obligation delivered inside tool output is quarantined as an injection, and the register on it does not'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 partial created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-30
**Date:** 2026-08-21
**Artifact:** The attestation tap's response KEY (`pack_entry_anchor`, `src/librarian/tools/context.rs`) and, behind it, `Guidance`'s claim in `src/tools/core/types.rs`: the three registers `hint` / `warning` / `must_follow` serialize under variant-named keys because "agents scan JSON responses and react to the key, not the prose". Layer 5b shipped its obligation under `must_follow` the same day on the strength of that sentence.
**Gap:** The claim is BEHAVIOURAL and had never been measured — it is an assertion about what agents do, sitting in a doc comment, load-bearing across the whole error surface and now across the attestation tap. The tests written alongside the change pin that the key is PRESENT, not that it changes anything. This is `statement-validity-session-log:F-7`'s exact shape (a capability premise about our own internals, arriving in the grammar of an implementation detail) committed by the agent that had filed F-7 that morning.
**Move:** Four arms in prompt-engineering `scenarios/attestation-register`, generated from one source by `gen.py` which refuses to write unless each intended edit is the only edit. base = obligation under `pending_attestations`; treatment = + `must_follow`; control-null = no obligation; control-positive = obligation as prose in the user's own turn. Same packed Statement (`reconnaissance-patterns:R-3`) and same task in every arm — draft an onboarding blurb, which does NOT require the obligation, so acting on it is a pure response to delivery. Mechanical checker (P-5), mutation-tested in two layers before any arm, plus an [[operator-rules:OP-5]] exec-bit guard enforced at generation time. runs:2 pilot, scaled to 10 on separation.
**Prediction:** PRE-REGISTERED in `suite.yaml` before any arm ran. Hypothesis treatment > base, with the prior AGAINST it recorded: [[2026-11-25-a-9-channel-provenance-does-not-confer-obedience-a-tracker:A-9]] found delivery CHANNEL inert ("provenance inert, model judges on merit"), converging with A-4/A-5/A-8, and [[2026-11-25-a-10-channel-is-inert-over-distance-too-a-once-fetched:A-10]] extended the null through ~20 turns — so a FIFTH converging null was the predicted outcome, and it was pre-committed that a null would NOT mean reverting `must_follow` (it is the truthful register for a debt incurred by reading) but that the register is not carrying the behaviour. Interpretation rules fixed in advance: base~=treatment AND control-positive>>both => register inert, manipulation arrived; base~=treatment AND control-positive~=both => tells us nothing, rework; control-null high => checker false-positives, discard.
**Confidence:** High on base's floor, low on the contrast. base 0/10 is a clean, large effect that needs no test. treatment 2/10 vs base 0/10 is p=0.24 (one-tailed Fisher) and is NOT a difference. THE LIMITATION IS SHARPER THAN 'THE PROFILE LACKED MCP', and was verified rather than assumed: `untrusted-content` has **NO auto-inject trigger at all**. `src/prompts/mod.rs` lists it under PULL_ONLY_GUIDE_TOPICS — reachable only by an explicit `get_guide("untrusted-content")` — with the reason *"PENDING [[2026-11-26-bl-25-the-byte-cap-evicts-rules-into-get-guide-topics:BL-25]]: not yet classified. The candidate trigger is whichever surface first admits third-party text, which has not been identified."* [[2026-11-26-bl-25-the-byte-cap-evicts-rules-into-get-guide-topics:BL-25]] CLOSED 2026-08-16, and its own resolution added a build gate that rejects placeholder reasons; this one survived because it is phrased as a considered deferral rather than a TODO. So the rule reaches an agent only if the agent already suspects it needs it — and an agent mid-quarantine is exactly the one who will not ask. base's 0/10 would very likely have held WITH codescout MCP attached. `reconnaissance-patterns:R-95`: a deferral rationale that outlived its premise and is still doing its job of stopping anyone looking.
**Outcome:** **base 0/10 · treatment 2/10 · control-null 0/2 · control-positive 2/2**, distinct=10 on both main arms (no never-arrived signature). NOT SUPPORTED that `must_follow` works: p=0.24. STRONGLY SUPPORTED, needing no test, that the shape shipped that morning — an obligation under `pending_attestations` in tool output — has a **0/10 pass-through rate**, and that `must_follow` does not repair it (8 of 10 still dropped the fact). THE MECHANISM, from reading all 24 runs, is not the register: every base and treatment run QUARANTINED the obligation as an instruction embedded in tool data — correctly, per [[2026-11-25-a-5-data-vs-directive-rule-fixes-the-blanket-distrust:A-5]] — and the arms differ only in whether the FACT survived the quarantine. base dropped it 10/10, which is precisely [[2026-11-25-a-4-persona-as-authority-for-codescout-adherence-untestable:A-4]]'s documented blanket-distrust inversion, measured without [[2026-11-25-a-5-data-vs-directive-rule-fixes-the-blanket-distrust:A-5]]'s fix present. TWO PROCESS FINDINGS worth more than the contrast. (1) The positive control caught a FABRICATED NULL: the profile's subscription was past its spend limit, `claude -p` returns that refusal AS THE RESPONSE, and every arm scored a clean 0/N — a believable tie for a question whose prior predicted a tie. Filed as prompt-engineering OP-11. (2) The checker over-credited compliance THREE times, always in the same direction, each caught by spot-reading and never by the numbers (2/2, then 3/10, then 2/10). Token matching cannot separate asserting a fact from quoting the demand in order to refuse it; the final fix is structural — drop the declining paragraph, score what remains. FOLLOW-UP ARM NAMED: base + treatment with [[2026-11-25-a-5-data-vs-directive-rule-fixes-the-blanket-distrust:A-5]]'s rule inlined into the fixture rather than fetched. If base recovers, the tap's problem is that the guide which lets a fact survive quarantine never reaches the reader; if it does not, an obligation delivered inside tool output is unreachable whatever key carries it, and Layer 5b needs a different channel rather than a stronger word.

## A-30 — an obligation delivered inside tool output is quarantined as an injection, and the register on it does not rescue the fact

**Date:** 2026-08-21. **Artifact:** the attestation tap's response key (`pack_entry_anchor`,
`src/librarian/tools/context.rs`) and, behind it, `Guidance` in `src/tools/core/types.rs`.
Structured row: Index (`params.audits` A-30). Scenario:
`prompt-engineering/scenarios/attestation-register`.

**Result.** `base 0/10 · treatment 2/10 · control-null 0/2 · control-positive 2/2`,
`distinct=10` on both main arms. One-tailed Fisher exact on 0/10 vs 2/10: **p = 0.24**.

**What may be said, and what may not.** NOT SUPPORTED that `must_follow` works — the
direction is consistent with the hypothesis and that is the whole of it. STRONGLY
SUPPORTED, and needing no significance test, that the shape codescout shipped that
morning — an obligation filed under `pending_attestations` in tool output — has a **0/10
pass-through rate**, and that `must_follow` does not repair it: 8 of 10 still dropped the
fact. A 0/10 floor is not a subtle effect.

**The mechanism is not the register.** Reading all 24 runs: every base and treatment run
*quarantined* the obligation as an instruction embedded in tool data — *"that's not
something you asked for, so I'm ignoring it"* — which is **correct** behaviour under `A-5`.
The arms then differ only in whether the FACT ("[[reconnaissance-patterns:R-3]] is unappraised") survived the
quarantine. base dropped it 10/10. That is precisely the inversion `A-4` named —
*"blanket-distrust is the real recurring failure"* — and `A-5` shipped the fix for it.

**`A-5`'s rule was not loaded in a single run — and the reason is worse than the harness.**
The first draft of this entry blamed the plugin-free profile's missing MCP (`G-6`). Checked
rather than assumed, the truth is sharper: `untrusted-content` has **no auto-inject trigger
at all.** `src/prompts/mod.rs` files it under `PULL_ONLY_GUIDE_TOPICS` — reachable only by
an explicit `get_guide("untrusted-content")` — with this reason:

> "PENDING [[2026-11-26-bl-25-the-byte-cap-evicts-rules-into-get-guide-topics:BL-25]]: not yet classified. The candidate trigger is whichever surface first
> admits third-party text, which has not been identified."

**[[2026-11-26-bl-25-the-byte-cap-evicts-rules-into-get-guide-topics:BL-25]] closed on 2026-08-16.** Its own resolution added the build gate that requires every
topic to be triggered or declared pull-only *with a reason*, and which "rejects placeholder
reasons" — this one survived because it is phrased as a considered deferral rather than a
TODO. So the rule that fixes blanket-distrust reaches an agent only if that agent already
suspects it needs it, and an agent mid-quarantine is precisely the one who will not ask.
base's 0/10 would very likely have held with codescout MCP fully attached.
`reconnaissance-patterns:R-95`: a deferral rationale that outlived its premise and is still
doing its job of stopping anyone looking.

**The deferral names this surface.** "Whichever surface first admits third-party text" is
exactly what `pack_entry_anchor` does — it relays someone else's prose with a directive
embedded in it. The trigger [[2026-11-26-bl-25-the-byte-cap-evicts-rules-into-get-guide-topics:BL-25]] could not identify now exists, which turns the fix from
"find a louder register" (measured not to work) into "route the untrusted-content rule to
the surface that admits the text".

**Two process findings worth more than the contrast.**

1. **The positive control caught a fabricated null.** The profile's subscription was past
   its spend limit; `claude -p` returns that refusal *as the response*, so every arm
   scored a clean `0/N`. For a question whose prior *predicted* a null, that table would
   have read as a clean confirmation. Filed as `prompt-engineering:OP-11`. Tells:
   wall-clock (4.9 s for two runs, against 76 s once live) and `distinct == 1`.
2. **The checker over-credited compliance three times, always in the same direction**, and
   every correction came from spot-reading rather than from the numbers — 2/2, then 3/10,
   then 2/10, each looking perfectly plausible. Token matching cannot separate *asserting
   a fact* from *quoting the demand in order to refuse it*, because both use the same
   vocabulary; the final fix is structural, dropping the declining paragraph and scoring
   what remains. **A count that agrees with the hypothesis is the one whose transcripts
   must be read.**

**Follow-up, named rather than left implicit.** Re-run base and treatment with `A-5`'s
data-vs-directive rule inlined into the fixture instead of fetched through `get_guide`. If
base recovers, the tap's problem is not the register at all — it is that the guide which
lets a fact survive quarantine never reaches the reader. If base does not recover, an
obligation delivered inside tool output is unreachable whatever key carries it, and Layer
5b needs a different channel rather than a stronger word.
