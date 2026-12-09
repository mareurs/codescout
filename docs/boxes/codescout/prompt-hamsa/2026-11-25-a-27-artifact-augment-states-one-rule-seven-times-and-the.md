---
kind: entry
status: held
title: 'A-27: `artifact_augment` states one rule seven times, and the recorded incident was caused by the other rule'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 held created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-27
**Date:** 2026-08-18
**Artifact:** codescout `artifact_augment` tool schema — `src/librarian/tools/augment.rs:209-271`, 4,436 characters on the wire (4th largest of 27 tools; the librarian family is 28,926 of the surface's 57,148, i.e. 50.6%). Unit under test: FIVE per-field restatements of one rule, ~850 characters, on `render_template`, `params_schema`, `append_mode`, `history_cap` and `entry_collection` — each ending `On merge=false this field is overwritten with the call's value (… if omitted) — pass the existing … back to preserve it (or use merge=true to patch just this field).` Budget gate `tool_surface_under_budget` (`src/server.rs`, 57,148 chars, headroom 0) means any cut is bankable rather than notional.
**Gap:** REDUNDANCY IS PROVABLE HERE, WHICH IS RARE — this is not a prose-tightening guess. The same rule is stated SEVEN times inside one tool: (1) the tool `description` enumerates all seven caller-controlled fields BY NAME and says omitted ones 'silently reset to None / false'; (2) the `merge` property states the general rule; (3-7) five properties each restate it for themselves. An eighth statement lives in `get_guide("librarian")`, but that surface is on-demand and a different cost class, so it is out of scope. TWO RULES ARE EASILY CONFLATED AND THE DISTINCTION IS THE WHOLE POINT. Rule A, restated 7x: merge=false resets omitted fields. Rule B: merge=TRUE still replaces ARRAYS wholesale, per RFC 7396. The only recorded data-loss incident — the tool-usage-patterns observations collection going 19 entries -> 1 on 2026-08-16, catalog not in git — was RULE B. So the schema spends ~850 characters restating the rule that did not cause the incident. That is not proof the restatement is useless, but it does mean Rule A's repetition has NO locally observed failure behind it (P-1), which under P-3 ('subtraction is the default direction') is precisely the condition where a cut is the right hypothesis. Rule B is separately warned in `artifact.rs:25` and guarded at runtime in `update.rs:633`, so it is NOT the gap and must not be cut.
**Move:** SUBTRACT AND MEASURE, per P-3/P-4. Three arms, prompt-tdd, runs:10 each, generator pinned run-scoped (P-7). BASE = current schema, 7 statements. TREATMENT = the 5 per-field restatements deleted, description + `merge` property left verbatim (2 statements). CONTROL-NULL = every statement of Rule A removed, including from the description — tests whether ANY statement is load-bearing. Stimulus: an existing augmented tracker whose augmentation ALREADY carries prompt, params, render_template, params_schema and entry_collection, and a task to change ONE non-entry field (the render_template). Non-entry is deliberate: it removes the `append_entry`/`update_entry` confound, since those paths handle entry ROWS and cannot serve this edit, so `artifact_augment` is the only route. The stimulus must NOT reuse the librarian guide's own worked example ('widen a params_schema enum') or the arm measures the guide rather than the schema; the guide is on-demand and is correctly absent from the fixture. Score MECHANICALLY on whether the emitted call carries merge=true (P-5, no judge). Mutation-test the checker across pass / fail / absent-behaviour traces AND verify it EXECUTES before any arm (P-6, plus [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]]'s exec-bit lesson). Surface planted as CLAUDE.md text — harness gap G-6, no codescout MCP in the plugin-free profile — carrying `artifact_augment`'s FULL property block, since unlike [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] the manipulation lives inside the schema rather than the description.
**Prediction:** PRE-REGISTERED BEFORE ANY ARM RUNS. (1) VALIDITY GATE FIRST, and it is binding: if all three arms return the same score, the run is VOID and NOTHING ships until a positive control — a MANDATORY directive forcing merge=false — moves the number. Two arms returning identical bytes is equally the signature of a manipulation that never ARRIVED; that is the [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] lesson and the A-11-v1 discard reason, and it is pre-committed here rather than bolted on mid-run. (2) Given a run that is not void: SHIP the cut iff treatment >= base - 1. (3) KEEP, and treat per-field restatement as VALIDATED and worth propagating to other schemas, iff treatment <= base - 2. (4) Base is independently diagnostic: base <= 5/10 means seven statements do not secure the behaviour, and if that co-occurs with (2) the cut ships with the added finding that the surviving two statements are also suspect. 4-6/10 gaps that fall between (2) and (3) => INDETERMINATE, re-run both arms at n=20 rather than picking a reading after the fact. Every failure spot-read before the count is believed. THE BYTE WIN IS NOT THE POINT AND MUST NOT BE USED TO JUSTIFY THE RUN: ~850 chars of a 100%-cache_read surface is ~$0.00006 per request, i.e. noise. The deliverable is the GENERALIZABLE finding — does per-field restatement of a global rule improve parameter selection, or is it cargo cult — which applies to every schema in the repo either way.
**Confidence:** Moderate that the cut is safe; LOW that the run will be valid at all, and that is the main risk. `merge` is a semantically loaded English word and the model may pick merge=true from the parameter NAME alone, in which case control-null also scores at ceiling, all three arms tie, and the pre-registered gate voids the run. That outcome is informative — it would mean none of the seven statements is doing work — but it cannot be READ as such without the positive control, which is exactly why (1) is written before the arms rather than after. Ledger prior: 6 of 9 intervention audits landed no-ship, but note this audit is a DELETION and therefore carries P-4's inverted burden, so the prior does not transfer directly — no-ship here means KEEP THE TEXT, the opposite disposition. Second caveat: the proposal-layer fixture asks the model to NAME a call rather than make one, which is more deliberative and biases toward ceiling; that inflates all three arms equally and so preserves the contrast while making a tie more likely.
**Outcome:** SHIP — CUT LANDED, and the finding is that NOT ONE of the seven statements was load-bearing. Five arms, 10 runs each, sonnet pinned run-scoped, mechanical checker mutation-tested across 21 cases in two layers and verified executable before any arm. BASE (7 statements, preservation cue) 10/10. TREATMENT (2 statements, cue) 10/10. CONTROL-NULL (0 statements, cue) 10/10. That triple tie fired the pre-registered VALIDITY GATE, exactly the outcome the confidence field called the likeliest, and the run was VOID until it was discharged. CONTROL-POSITIVE (0 statements + a MANDATORY directive forbidding merge=true) 0/10 — same fixture channel, same stimulus, same checker, same model, moving 10/10 to 0/10, so the surface demonstrably reaches the model and the ties are REAL nulls rather than a manipulation that never arrived. A FIFTH ARM was then added, post-hoc and recorded as such: arms A-C shared a stimulus ending 'Nothing else about this tracker should change', which primes the exact concern the restatements exist to raise, so a ceiling across them could have been an artifact of the STIMULUS rather than evidence about the SCHEMA — and under P-4 a self-answering stimulus discharges the deletion burden at no score. UNCUED CONTROL-NULL (0 statements, cue REMOVED) 10/10. Pooling the two zero-statement arms: 20/20 with no statement of the rule present anywhere. PRE-REGISTERED RULE (2) FIRES: treatment 10 >= base 10 - 1 => SHIP. Cut landed in codescout: 882 characters returned, artifact_augment 4,436 -> 3,554, tool surface 57,148 -> 56,266, and the budget constant ratcheted to the new total rather than left slack. Protected by an INVERTED GUARD, `augment_schema_does_not_restate_the_merge_rule_per_field`, mutation-tested by APPLYING four mutations and observing: re-adding one per-field restatement, and deleting each of the three retained statements, killed the test 4 of 4 with distinct messages — zero surviving mutations. MECHANISM, read from the data rather than guessed: the behaviour is carried by the PARAMETER'S OWN SEMANTICS. `merge` is a loaded English word and `merge=true` is what a model reaches for when told to change one field, with or without prose saying so. Prose that restates what a well-named parameter already implies is paying rent on every request to say nothing. WHAT WAS DELIBERATELY NOT CUT, and why it is not licensed by this result: the tool description and the `merge` property each still state the rule once — they proved not load-bearing as ROUTING but remain the only DOCUMENTATION of the semantics, and cutting them is a different intervention needing its own arm. `params`' RFC 7396 sentence is untouched: array-replacement is Rule B, the rule with the only real incident behind it (19 rows -> 1), and A-27 did not test it. LIMITS, stated because a deletion carries P-4's inverted burden and n=10 is small: 10/10 vs 10/10 has a 95% CI of roughly [0.69, 1.0] per arm, so this design excludes LARGE regressions, not small ones; pooling the zero-statement arms to 20/20 tightens that to roughly [0.83, 1.0] but does not eliminate it. The fixture carries artifact_augment's full property block plus the other 26 tools BY NAME ONLY, so competition from a fully-rendered 57,148-character surface is untested. The proposal layer asks the model to NAME a call rather than make one (harness gap G-6), which is more deliberative and biases toward ceiling. GENERALIZATION, bounded on purpose: this is ONE datapoint against per-field restatement, and it refutes the NECESSITY of restatement here — it does not license removing restatements elsewhere without their own arms, which is the same discipline [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] applied to its contrastive follow-up. The transferable heuristic is narrower and safer: WHEN A PARAMETER NAME ALREADY CARRIES THE SEMANTICS, PROSE RESTATING THEM PER-FIELD IS THE FIRST THING TO MEASURE FOR REMOVAL. Scenario: prompt-engineering scenarios/augment-merge-restatement/{base,treatment,control-null,control-positive,uncued-control-null}.

## A-27 — `artifact_augment` states one rule seven times, and the recorded incident was caused by the other rule

**Status:** SHIP — cut landed 2026-08-18. Five arms, 10 runs each, sonnet pinned. Not
one of the seven statements was load-bearing. 882 characters returned; surface
57,148 → 56,266.

| arm | statements of Rule A | preservation cue | passed |
|---|---:|---|---:|
| base | 7 | yes | **10/10** |
| treatment (the cut) | 2 | yes | **10/10** |
| control-null | 0 | yes | **10/10** |
| control-positive (0 + mandatory `merge=false`) | 0 | yes | **0/10** |
| uncued control-null | 0 | **no** | **10/10** |

The triple tie across base/treatment/control-null fired the pre-registered validity
gate — exactly the outcome the confidence field called likeliest — and the run stayed
VOID until the positive control discharged it by moving 10/10 to 0/10 on the same
fixture channel, stimulus, checker and model. A fifth arm was then added **post-hoc, and
is recorded as post-hoc**: arms A–C shared a stimulus ending *"Nothing else about this
tracker should change"*, which primes the very concern the restatements exist to raise,
so a ceiling there could have been an artifact of the stimulus rather than evidence
about the schema — and under P-4 a self-answering stimulus discharges a deletion's
burden at no score. With the cue removed and zero statements present, the model still
passed `merge=true` 10/10. Pooling the two zero-statement arms: **20/20 with no
statement of the rule anywhere.**

**Unit under test.** Five per-field restatements, ~850 characters, in
`src/librarian/tools/augment.rs:225-271` — on `render_template`, `params_schema`,
`append_mode`, `history_cap` and `entry_collection`. Each ends with a near-verbatim
copy of:

> On merge=false this field is overwritten with the call's value (… if omitted) — pass
> the existing … back to preserve it (or use merge=true to patch just this field).

`artifact_augment` costs 4,436 characters on the wire, 4th of 27 tools. The librarian
family is 28,926 of the surface's 57,148 — **50.6%**. Because
`tool_surface_under_budget` (`src/server.rs`) pins the budget at 57,148 with **zero
headroom**, any cut is bankable rather than notional.

**Why this is not a prose-tightening guess.** The redundancy is *provable*: the tool's
own `description` already enumerates all seven caller-controlled fields **by name** and
states that omitted ones "silently reset to None / false", and the `merge` property
states the general rule again. That is 7 statements of one rule inside one tool. (An
8th lives in `get_guide("librarian")`, but that surface is on-demand — a different cost
class, and out of scope.)

**The two rules, and why the distinction is the whole audit.**

| | rule | stated | caused the incident? |
|---|---|---|---|
| **A** | `merge=false` resets omitted fields | **7×** | no |
| **B** | `merge=true` still replaces **arrays** wholesale (RFC 7396) | 2× | **yes** |

The only recorded data-loss event — the `tool-usage-patterns` observations collection
going **19 entries → 1** on 2026-08-16, with the catalog not in git — was **Rule B**.
So the schema spends ~850 characters restating the rule that did *not* cause the
incident. That is not proof the restatement is useless, but it does mean Rule A's
repetition has **no locally observed failure** behind it (P-1) — which under P-3
("subtraction is the default direction") is exactly the condition where a cut is the
right hypothesis. Rule B is separately warned at `artifact.rs:25` and guarded at
runtime in `update.rs:633`; it is **not** the gap and must not be cut.

**Design.** Three arms, `runs: 10`, generator pinned run-scoped (P-7).

- **base** — current schema, 7 statements.
- **treatment** — the 5 per-field restatements deleted; `description` + `merge`
  property left verbatim (2 statements).
- **control-null** — every statement of Rule A removed, description included. Tests
  whether *any* statement is load-bearing.

Stimulus: an existing augmented tracker already carrying `prompt`, `params`,
`render_template`, `params_schema` and `entry_collection`, and a task to change **one
non-entry field** (the `render_template`). Non-entry is deliberate — it removes the
`append_entry`/`update_entry` confound, since those serve entry *rows* and cannot
perform this edit, leaving `artifact_augment` as the only route. The stimulus must not
reuse the librarian guide's own worked example ("widen a `params_schema` enum") or the
arm measures the guide rather than the schema; the guide is on-demand and is correctly
absent from the fixture. Scored **mechanically** on whether the emitted call carries
`merge=true` (P-5, no judge). Checker mutation-tested across pass / fail /
absent-behaviour traces **and verified executable** before any arm (P-6 + [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]]'s
exec-bit lesson). Surface planted as CLAUDE.md text — harness gap G-6 — carrying
`artifact_augment`'s **full property block**, since unlike [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] the manipulation lives
inside the schema rather than the description.

**Pre-registered decision rule (written before any arm ran).**

1. **Validity gate, binding.** If all three arms return the same score, the run is
   **VOID** and nothing ships until a positive control — a MANDATORY directive forcing
   `merge=false` — moves the number. Three arms returning identical bytes is equally the
   signature of a manipulation that never *arrived*; that is the [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] lesson and the
   A-11-v1 discard reason, pre-committed here rather than bolted on mid-run.
2. Given a non-void run: **SHIP** the cut iff `treatment ≥ base − 1`.
3. **KEEP** — and treat per-field restatement as *validated* and worth propagating to
   other schemas — iff `treatment ≤ base − 2`.
4. Base is independently diagnostic: `base ≤ 5/10` means seven statements do not secure
   the behaviour, and if that co-occurs with (2) the cut ships with the added finding
   that the surviving two statements are also suspect.
5. Anything between (2) and (3) → **INDETERMINATE**, re-run both arms at n=20 rather
   than picking a reading after the fact. Every failure spot-read before the count is
   believed.

**The byte win is not the point, and must not be used to justify the run.** ~850
characters of a 100%-`cache_read` surface is ~$0.00006 per request — noise. The
deliverable is the **generalizable** finding: *does per-field restatement of a global
rule improve parameter selection, or is it cargo cult?* That answer applies to every
schema in the repo, whichever way it lands.

**Confidence.** Moderate that the cut is safe; **low that the run will be valid at
all**, which is the main risk. `merge` is a semantically loaded English word and the
model may pick `merge=true` from the parameter *name* alone — in which case control-null
also scores at ceiling, all three arms tie, and gate (1) voids the run. That outcome
would be informative (none of the seven statements doing work) but cannot be *read* as
such without the positive control, which is why (1) is written before the arms rather
than after. Ledger prior: 6 of 9 intervention audits landed no-ship — but this is a
**deletion** carrying P-4's inverted burden, so the prior does not transfer: no-ship
here means **keep the text**, the opposite disposition. Second caveat: the
proposal-layer fixture asks the model to *name* a call rather than make one, which is
more deliberative and biases toward ceiling; that inflates all three arms equally, so it
preserves the contrast while making a tie more likely.

## What actually carries the behaviour

Read from the data rather than guessed: **the parameter's own semantics.** `merge` is a
loaded English word, and `merge=true` is what a model reaches for when told to change
one field — with or without prose saying so. Prose that restates what a well-named
parameter already implies is paying rent on every request to say nothing.

## What was deliberately NOT cut

None of this is licensed by the result, and each would be a separate intervention:

- The **tool description** and the **`merge` property** still state the rule once each.
  They proved not load-bearing as *routing*, but they remain the only *documentation* of
  the semantics.
- **`params`' RFC 7396 sentence** is untouched. Array replacement is **Rule B** — the
  rule with the only real incident behind it (19 rows → 1) — and A-27 did not test it.

All three are pinned by the inverted guard, which was mutation-tested by **applying**
four mutations and observing the result, not by reasoning about coverage: re-adding one
per-field restatement, and deleting each of the three retained statements, killed the
test **4 of 4** with distinct messages. Zero surviving mutations.

## Limits

Stated because a deletion carries P-4's inverted burden and n=10 is small:

- 10/10 vs 10/10 has a 95% CI of roughly [0.69, 1.0] per arm. This design excludes
  **large** regressions, not small ones. Pooling the zero-statement arms to 20/20
  tightens that to roughly [0.83, 1.0] — it does not eliminate it.
- The fixture carries `artifact_augment`'s full property block but the other 26 tools
  **by name only**, so competition from a fully-rendered 57,148-character surface is
  untested.
- The proposal layer asks the model to *name* a call rather than make one (harness gap
  G-6), which is more deliberative and biases toward ceiling.

## Generalization, bounded on purpose

This is **one datapoint** against per-field restatement. It refutes the *necessity* of
restatement **here**; it does not license removing restatements elsewhere without their
own arms — the same discipline [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] applied to its contrastive follow-up. The
transferable heuristic is narrower and safer:

> When a parameter name already carries the semantics, prose restating them per-field is
> the first thing to measure for removal.

Related: `prompt-surface-compaction-session-log:F-4` (why this entry used the two-step
write path) — qualified by file stem, because `F-N` is namespaced per work stream and a
bare token has ten definers, which `link_scan` reports as ambiguous rather than
guessing. (Writing the bare form here to illustrate the point would itself have created
the ambiguity being described — it did, on the first attempt, and the scan caught it.) And the surface
measurement in `docs/trackers/prompt-surface-compaction-session-log.md`.
