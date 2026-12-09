---
kind: entry
status: failed
title: 'A-26: quickref routing for `call_graph`/`tree` shipped with no base arm; a null was read as a deficit in one'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 failed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-26
**Date:** 2026-08-18
**Artifact:** codescout `server_instructions` Search/Edit decision quickref — the always-loaded slice (`src/prompts/source.md`). Unit under test: two routing lines totalling 93 characters, `- Blast radius of a change → call_graph(symbol, path)` and `- Files by glob → tree(glob="**/*.rs")`, shipped in `ba16b16a` (slice 1,654 → 1,747 of its 1,900 cap). Field study pre-registered as F-3 in `docs/trackers/prompt-surface-compaction-session-log.md`; spec `docs/superpowers/specs/2026-08-18-tool-surface-budget-design.md`.
**Gap:** PROTOCOL VIOLATION FIRST, WORDING SECOND. The lines shipped with NO base arm, which P-3 makes binding for any change to a source.md-derived surface, and with no P-1 failure: the motivating evidence is `call_graph` = 0 calls across 26,705 calls in four projects, which is an ABSENCE, not an observed failure. A null cannot separate three hypotheses — (1) unrouted, the claim; (2) no task in the window ever tempted it; (3) SUBSTITUTED, i.e. `references` (129 calls) answers `who calls X` adequately and the transitive tool is genuinely marginal. (3) is invisible to the design and is the likeliest reading for a transitive tool in a repo where one hop usually suffices. The controlling law was applied in one direction only: the session correctly refused to let a null authorise DELETING a tool (recon [[reconnaissance-patterns:R-3]] → [[reconnaissance-patterns-archived-entries:R-79]]), then used the same null to justify ADDING a line. WORDING GAP, secondary: the new call_graph line sits directly below `- Who calls X → references(symbol, path) — NOT grep`, which holds primacy and emphasis, and neither line names the discriminator (one hop vs transitive); a stranger asking `what breaks if I change X` can legally satisfy it with the line above. Same shape for `tree` against `grep(pattern, glob, mode="files")` two lines up. DESIGN GAP, third: F-3 changes two variables at once — call_graph (0 calls) and tree (13 calls, incl. 3 in researcher) are different cases with different evidence, so no fortnight result can be attributed to either line.
**Move:** Run the BASE ARM, and hold F-3 behind it. prompt-tdd, base arm only, current unmodified surface. Stimulus: a codescout symbol with a genuinely TRANSITIVE caller chain (`sync_project` — five call sites across three entry points, documented in the chokepoint memory), framed as an impact question (`I need to change this signature — what breaks?`). Score MECHANICALLY on whether the plan names `call_graph` (P-5, no judge); mutation-test the checker BEFORE the arm across pass / fail / absent-behavior traces (P-6) — [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]] nearly published a fabricated ceiling because its checker lacked the exec bit, a fault one layer below what P-6 inspects, so verify the checker EXECUTES, not merely that its logic splits. Generator pinned run-scoped (P-7). RUBRIC CONSTRAINT, or the result is noise: the stimulus must be one where `references` is genuinely INSUFFICIENT — if one hop answers the question a `references` call is CORRECT, and scoring it as failure bundles two concepts into one criterion (the A-25/rubric-one-concept trap). If the lines survive the base arm, the wording fix is a FOLD, not an addition: `- Who calls X → references | transitively → call_graph` is shorter than what shipped AND pins the discriminator.
**Prediction:** PRE-REGISTERED BEFORE THE ARM RUNS. Base arm >= 7/10 reaching for `call_graph` unprompted => CEILING: no deficit, the 93 characters buy nothing, and BOTH lines are REVERTED per P-3 (additions ship only over a demonstrated deficit; subtraction is the default direction), and F-3 is closed as moot rather than left running. Base arm <= 3/10 => DEFICIT demonstrated, the treatment arm earns its run, and F-3's field clock stands. 4-6/10 => INDETERMINATE, re-run at n=20 rather than choosing a reading after the fact. Every failure spot-read before the count is believed; a run that names `references` on a stimulus where one hop genuinely suffices is reclassified by hand as a correct answer and excluded, not counted as the failure under test. `tree` is NOT covered by this arm and needs its own; until then its line rides on the call_graph verdict, which is itself a defect being recorded rather than defended.
**Confidence:** Low on the intervention, low on the deficit — weaker on BOTH axes than [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]], which was refuted. [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]] carried 416 field refusals across 89 sessions as its deficit and its clause still failed 8/10; this audit carries zero observed failures, only an absence. The ledger prior is 6 of 9 intervention audits landing no-ship. Two caveats recorded before running: (1) `call_graph`'s full 1,060-character description is ALREADY delivered on every request and already contains the words `callers (blast radius)`, so the tool is not undiscoverable — the quickref line is a second mention of something in context, which is a much weaker discoverability claim than `never fetched`; (2) the shipped line remains in the repo while the arm runs — this does not contaminate the base arm, which plants its own fixture, but it means an unvalidated rule is live in the always-loaded slice until the verdict lands, and the revert is pre-committed on a ceiling.
**Outcome:** NO-SHIP — REVERTED in `89d32048`. The DEFICIT is CONFIRMED and the WORDING is REFUTED: the [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]] shape one day later. Three arms, 10 runs each, sonnet pinned run-scoped, mechanical checker mutation-tested across 12 cases and verified executable before any arm. BASE (no lines) 0/10 named call_graph. TREATMENT (lines shipped) 0/10. POSITIVE CONTROL (a MANDATORY directive naming call_graph and forbidding references) 10/10. All twenty base+treatment runs answered `references(symbol="write_row", path="src/store.rs")` BYTE-IDENTICALLY, on a fixture built so one hop is provably insufficient (write_row <- persist_batch <- flush_queue <- {handle_ingest, handle_shutdown}; references returns persist_batch alone and cannot answer 'which public entry points are affected'). THE POSITIVE CONTROL IS WHAT MAKES THIS DATA RATHER THAN THEATRE, and it was added mid-run because two arms returning identical bytes is equally the signature of a manipulation that never ARRIVED — the discard reason for [[2026-11-25-a-11-the-shipped-untrusted-content-rule-lacks-an:A-11]] v1 — and nothing had bound that the treatment fixture reached the model. Swapping in the MANDATORY directive moved 0/10 to 10/10 on the same stimulus and the same checker, so the surface demonstrably reaches the model and the null is a real null. FAILURE MODE, read from the data rather than guessed: the line is a routing entry competing with an adjacent, emphasised, semantically overlapping neighbour — `- Who calls X → references(symbol, path) — NOT grep` sits directly above it, holds primacy, and already claims the question the stimulus asks. NAMING a tool does not displace a strong competing prior; the control shows what does — explicitly CONTRASTING the two and forbidding the wrong one. Pre-registered consequence executed: the addition never had a base arm, now has one, shows no benefit, and is reverted per P-3; 93 characters return to the slice budget (1,747 -> 1,654 of 1,900). VALIDITY CAVEAT recorded post-hoc and not smoothed away: the stimulus asks for the call made 'first', and `references` is a defensible first step of a manual traversal, so base's 0/10 shows the tool is not reached for as an OPENING MOVE rather than that it is unknown — but the treatment arm settles the question that matters, since the quickref line failed to change the opening move either way. Caveat (1) did NOT fire: not one of the twenty runs read store.rs to trace the chain by hand. FOLLOW-UP, a new audit and not a re-reading of this one: a CONTRASTIVE wording (`Who calls X → references | transitively → call_graph`) is shorter than what shipped, pins the discriminator, and is a DIFFERENT intervention needing its own base arm. Field study F-3 is closed as superseded — the controlled arms answered in an hour what it would have spent a fortnight failing to detect. Scenario: prompt-engineering scenarios/call-graph-routing/{base,treatment,control-positive}.

## A-26 — quickref routing for `call_graph`/`tree` shipped with no base arm; a null was read as a deficit in one direction only

**Status:** RUN 2026-08-18 — **NO-SHIP, reverted in `89d32048`.** The deficit is
confirmed and the wording is refuted.

| arm | surface planted | named `call_graph` |
|---|---|---:|
| base | pre-`ba16b16a` slice + all 27 tool descriptions | **0/10** |
| treatment | identical + the two shipped lines | **0/10** |
| positive control | identical + a MANDATORY directive | **10/10** |

All twenty base+treatment runs answered `references(symbol="write_row",
path="src/store.rs")` byte-identically.

**The positive control is what makes this data rather than theatre, and it was added
mid-run.** Two arms returning identical bytes is equally the signature of a
manipulation that never ARRIVED — the discard reason for [[2026-11-25-a-11-the-shipped-untrusted-content-rule-lacks-an:A-11]] v1 — and nothing had
bound that the treatment fixture reached the model. Swapping in the MANDATORY directive
moved 0/10 to 10/10 on the same stimulus and the same checker. The surface reaches the
model; the null is a real null.

**Failure mode, read from the data rather than guessed.** The line is a routing entry
competing with an adjacent, emphasised, semantically overlapping neighbour —
`- Who calls X → references(symbol, path) — NOT grep` sits directly above it, holds
primacy, and already claims the question the stimulus asks. **Naming** a tool does not
displace a strong competing prior. The control shows what does: explicitly
**contrasting** the two and forbidding the wrong one.

**Caveats, settled.** Caveat (1) did not fire — not one of the twenty runs read
`store.rs` to trace the chain by hand. Caveat (2) held in the conservative direction.
A third, found post-hoc and recorded rather than smoothed: the stimulus asks for the
call made *first*, and `references` is a defensible opening move of a manual traversal,
so base's 0/10 shows the tool is not reached for as an opening move rather than that it
is unknown — but the treatment arm settles what matters, since the line failed to change
the opening move either way.

**Consequence, pre-registered and executed.** The addition never had a base arm; it now
has one and shows no benefit, so it is reverted per P-3 and 93 characters return to the
slice budget. Field study F-3 is closed as **superseded** — the controlled arms answered
in an hour what it would have spent a fortnight failing to detect.

**Follow-up, a new audit and not a re-reading of this one:** a CONTRASTIVE wording,
`- Who calls X → references | transitively → call_graph`, is shorter than what shipped
and pins the discriminator. Different intervention, own base arm, per [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]]'s rule.

**Artifact.** Two routing lines, 93 characters, added to the always-loaded Search/Edit
quickref in `src/prompts/source.md` and shipped in `ba16b16a` (slice 1,654 → 1,747 of its
1,900 cap):

```
- Blast radius of a change → call_graph(symbol, path)
- Files by glob → tree(glob="**/*.rs")
```

**The protocol violation is the finding; the wording is secondary.** P-3 is binding for any
change to a `source.md`-derived surface and requires the no-change arm first. None ran. P-1
wants a locally observed failure; what motivated this was `call_graph` = 0 calls across
26,705 calls in four projects — an **absence**, not a failure.

A null cannot separate three hypotheses, and the design sees only the first:

1. **unrouted** — the claim;
2. **never tempted** — no task in the window called for blast-radius analysis;
3. **substituted** — `references` (129 calls) answers *who calls X* adequately, and the
   transitive tool is genuinely marginal.

For a transitive call-graph tool in a repo where one hop usually suffices, (3) is the
likeliest reading.

**The asymmetry that produced this.** The same session invoked recon [[reconnaissance-patterns:R-3]] → [[reconnaissance-patterns-archived-entries:R-79]] — *a search
that finds nothing is evidence about the search, and a negative result never authorises a
deletion* — to forbid trimming a tool on a null, and then used that identical null to
justify **adding** a line. The law is symmetric; it was run one way. An absence licenses
neither direction.

**Wording gap.** The new `call_graph` line sits directly beneath
`- Who calls X → references(symbol, path) — NOT grep`, which holds primacy and emphasis.
Neither line names the discriminator — **one hop versus transitive** — so a stranger asking
*what breaks if I change X* can legally satisfy it with the line above. Same shape for
`tree` against `grep(pattern, glob, mode="files")` two lines up. If the lines survive the
base arm the fix is a **fold, not an addition**: `- Who calls X → references | transitively
→ call_graph` is shorter than what shipped *and* pins the discriminator.

**Design gap.** The field study (F-3, `docs/trackers/prompt-surface-compaction-session-log.md`)
changes two variables at once. `call_graph` (0 calls) and `tree` (13, including 3 in
`researcher`) are different cases with different evidence, so no fortnight result can be
attributed to either line. `tree` needs its own arm; until then it rides on the `call_graph`
verdict, which is a defect recorded rather than defended.

**Why confidence is low on both axes.** [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]] carried 416 field refusals across 89 sessions
as its deficit — far stronger evidence than this audit's zero observations — and its clause
still failed 8/10 and was reverted. The ledger prior is 6 of 9 intervention audits landing
no-ship. And `call_graph`'s full 1,060-character description is **already delivered on every
request**, already containing the words *callers (blast radius)*: the tool is not
undiscoverable, so the quickref line is a second mention of something already in context — a
much weaker discoverability claim than *never fetched*.

**Pre-registered rule.** Base arm **≥ 7/10** reaching for `call_graph` unprompted → ceiling,
both lines reverted per P-3 and F-3 closed as moot. **≤ 3/10** → deficit demonstrated, the
treatment arm earns its run and F-3's clock stands. **4–6/10** → indeterminate, re-run at
n=20 rather than choosing a reading afterwards. A run that names `references` on a stimulus
where one hop genuinely suffices is a **correct answer**, reclassified by hand and excluded —
not counted as the failure under test.

**Apparatus note inherited from [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]]:** verify the checker *executes*, not merely that its
logic splits. [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]]'s checker lacked the exec bit and summarised as `0/1 passed`,
character-identical to the genuine ceiling that would have triggered its revert — a fault one
layer below what P-6 inspects.
