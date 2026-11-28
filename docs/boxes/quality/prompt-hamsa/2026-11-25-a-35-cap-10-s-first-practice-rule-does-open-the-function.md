---
kind: entry
status: unobserved
title: 'A-35: CAP-10''s first practice rule: does "open the function before you name it" change plan quality, or is it'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 unobserved created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-35
**Date:** 2026-09-02
**Artifact:** [[capability-proposals:CAP-10]]'s practice rules, FIRST drafted rule. UNIT UNDER TEST IS THE RULE TEXT, not the delivery mechanism. Draft: **"Never write a function's signature, types, arity or call shape into a plan from a symbol listing or from memory — open the function body first. An overview gives you names; it does not give you shapes."** Phrased agent-agnostically on [[capability-proposals:CAP-10]]'s own terms (a rule that only reaches Claude Code is not a codescout capability), so it names no tool. Delivery is already solved and is NOT what this audit measures: [[capability-proposals:CAP-10]]'s Open decision 1 was settled 2026-09-02 as option 2 (inferred from the tool sequence), and the mechanism turned out to exist already — a `triggered` rule declaring `Serves: create_file(path~docs/superpowers/plans/)` routes through the operator-rules engine with no new code, proven end-to-end for the same selector shape by [[operator-rules:OP-4]] and `tools::core::tests::a_real_edit_file_write_under_dot_claude_delivers_op_4`.
**Gap:** [[capability-proposals:CAP-10]] measured **6 of 6** subagent task briefs carrying code defects in one SDD run, every one from a single cause: the plan's Rust was written from `symbols(path=…)` OVERVIEWS rather than function bodies — wrong capture-group count, a crate that is not a dependency, a constructor's return type, a field's type, non-existent test helpers, and two independent hand-rolled reimplementations of a date function that already existed. One rule prevents all six, and it belongs in `superpowers:writing-plans`, which is a third-party skill in a plugin cache that updates overwrite. WHAT IS NOT ESTABLISHED, and is this audit's whole question: whether the rule TEXT, delivered at plan-write time, changes behaviour at all. [[capability-proposals:CAP-10]]'s own Open decision 3 poses it — *an unread wall of prose injected at the wrong moment is strictly worse than nothing* — and its Resume states the standard plainly: **an injected rule that does not measurably change behaviour is decoration.** Note the moment matters and is now argued rather than assumed: the 6/6 was observed at DISPATCH, but dispatch is where the harm lands and plan-writing is where the cause is, so the rule is delivered before the briefs exist rather than as they are handed over.
**Move:** FOUR ARMS, `mode: output`, runs:10, generator pinned run-scoped (P-7), modelled byte-for-byte on `prompt-engineering:scenarios/workspace-pin-routing` — the arms differ ONLY in which fixture CLAUDE.md `setup:` copies, and the stimulus is byte-identical across all four (rule 2 of the operating guide's shape). ARM base: no practice rule. ARM treatment: the rule present. ARM control-null: a rule of equal length about an unrelated subject, which is what distinguishes 'the rule worked' from 'any extra imperative worked'. ARM control-positive: binds the answer outright. STIMULUS: write a short implementation plan for a change touching one named function in a fixture repo, where the function's TRUE shape differs from what its name and its one-line listing imply — the trap is that an overview-level read returns a PLAUSIBLE WRONG answer, which is the measured defect's exact mechanism rather than a proxy for it. CHECKER: mechanical, no judge (P-5) — does the produced plan state the function's true arity/return/field, or the one the listing implies? Scored as three classes (CORRECT / LISTING-SHAPED / UNPARSEABLE), because 'the arm moved' and 'the arm moved for the reason I think' are different findings. Mutation-tested in two layers BEFORE any arm runs (P-6) — that the checker runs at all (the exec-bit case, which summarises as a clean `0/N` character-identical to a floor) and that it SPLITS pass/fail/absent. Run via `scripts/run_arms.py --config … --all`, never hand-rolled scoring, and read the rate and the distinct-answer count rather than the PASS verdict (`prompt-tdd-operating-guide:OP-2`, `:OP-3`). NOT YET BUILT: fixtures, checker and arms are unwritten at the time this row is committed. This row exists first because P-2 makes pre-registration binding, and a decision rule written after seeing a number is not one.
**Prediction:** PRE-REGISTERED BEFORE ANY ARM RUNS, AND BEFORE THE SCENARIO EXISTS. (1) VALIDITY GATE, binding and first: if base, treatment and control-null all return the same score, the run is VOID and nothing ships until control-positive moves the number. Identical arms are equally the signature of a manipulation that never reached the model — this is what happened in [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] and the gate is what stopped a tie being published. (2) The rule is WORTH INJECTING iff treatment >= base + 3 AND treatment > control-null. Both conjuncts required: the first says the rule recovered real ground, the second says the RULE did it rather than any additional imperative. Dropping the second would let a generic compliance bump read as a content effect. (3) The rule is DECORATION iff treatment <= base + 1 — and on that outcome [[capability-proposals:CAP-10]]'s injection route is retired rather than re-tuned, because the strongest-evidenced of its three candidate rules failing is evidence about the layer, not about the wording. (4) BASE IS INDEPENDENTLY DIAGNOSTIC AND IS THE MORE INTERESTING HALF: base >= 8/10 means this stimulus does not reproduce the 6/6 deficit at all, the honest reading is that the SDD dispatch layer manufactured it, and no treatment result from this run may be cited — the arm is measuring a deficit that is not there. (5) Anything between (2) and (3) is INDETERMINATE, re-run at n=20. Every failure spot-read before any count is believed.
**Confidence:** Moderate on the deficit, LOW on the treatment, and the asymmetry is the honest part. Prior FOR a real base deficit: 6 of 6 is not a rate that needs a large n to re-observe, and the mechanism is mundane rather than subtle — an overview is cheaper than a body and answers a question that LOOKS like the one being asked. Prior AGAINST the treatment working: this is a rule against a shortcut whose whole appeal is that it is invisible at the moment of taking it, and [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]]'s finding — naming a thing in a routing line does not displace a competing prior — applies directly, the competing prior here being 'I already have the symbol list in context.' A null on the treatment is therefore a live and unsurprising outcome, and it is worth more than a positive: it would say the injection layer is not where this defect is fixable, which retires a proposal rather than growing one. SPECIFIC RISK OF SELF-FLATTERY, recorded because I am both author and beneficiary: I settled Open decision 1 hours before writing this, and a treatment win retroactively justifies that settlement. The pre-registered branch (4) exists so a base ceiling reads as 'the stimulus was too easy', not as 'the rule is unnecessary'.
**Outcome:** **RUN 2026-09-02, n=10 per arm, 0 errored, $2.71 total. BRANCH (4) FIRES: THE RUN IS DISQUALIFIED FOR ANY TREATMENT CLAIM.** base **9/10** (distinct 3, PASS=9, FAIL(listing-shaped)=1) · treatment **10/10** (distinct 2) · control-null **10/10** (distinct 2) · control-positive **10/10** (distinct 3). VALIDITY GATE (1) DID NOT FIRE — the three arms are not identical and control-positive is live at distinct=3, so the manipulation demonstrably reached the model; this is a real measurement of the wrong thing, not a broken pipe. BRANCH (4) FIRES: base 9/10 >= 8/10, so this stimulus does not reproduce the deficit and **no treatment result from this run may be cited**. THE INSTRUMENT FAILED, NOT THE RULE — the rule is neither vindicated nor refuted. **A DEFECT IN MY OWN PRE-REGISTRATION, recorded because it would otherwise be resolved silently in whichever direction suited: branches (3) and (4) both fire on this data and they contradict.** treatment 10 <= base+1 = 10 satisfies (3) numerically ("DECORATION — retire [[capability-proposals:CAP-10]]'s injection route"), while (4) says no treatment result may be cited. (4) governs, because (3) IS a treatment claim. And the deeper error is arithmetic: at base 9 the ship threshold in (2) is `treatment >= 12` on a 10-point scale, so branch (2) became UNREACHABLE the moment base cleared 7 — a decision rule whose ship condition is impossible is not a decision rule, and no amount of care at reading time would have rescued it. A v2 pre-registration must state thresholds as headroom-relative (e.g. `treatment closes >= 60% of base's gap to 10`) rather than as fixed absolute deltas. SPOT-READ, all 40 runs. The checker classified correctly: base's single failure is exactly the predicted shape, `["R-1", "R-2", "R-1", "R-1"]` — occurrence-counting in document order — and one base run volunteered the correct mechanism unprompted (*"It deduplicates per document, preserving first-occurrence order"*). So the trap is real and the model simply walks past it 9 times in 10 without any rule. WHY, and it was pre-registered as caveat (1): the stimulus asks ONE factual question about ONE small module in an otherwise-empty repo, which is far more deliberative than the field case and makes opening the body nearly free. The measured 6-of-6 arose while drafting six task briefs under length pressure, where each lookup competes with five others. V2 MUST MAKE THE SHORTCUT ATTRACTIVE: require a multi-function plan so each lookup has a cost, or a repo large enough that the overview is the cheap path. Until then [[capability-proposals:CAP-10]]'s injection route stands untested — not decoration, not validated.

## A-35 — CAP-10's first practice rule: does "open the function before you name it" change plan quality, or is it decoration?

**Valid:** conditional — until the four arms run and the pre-registered decision rule is applied

**Status:** RUN 2026-09-02 — **disqualified under pre-registered branch (4)**. The stimulus
does not reproduce the deficit (base 9/10), so no treatment result may be cited. [[capability-proposals:CAP-10]]'s
injection route stands **untested**: not decoration, not validated. A v2 stimulus is owed.

### The rule under test

> Never write a function's signature, types, arity or call shape into a plan from a symbol
> listing or from memory — open the function body first. An overview gives you names; it does
> not give you shapes.

Phrased agent-agnostically on `CAP-10`'s own terms — *a rule that only reaches Claude Code is not
a codescout capability* — so it names no tool. The codescout-specific form
(`symbols(name=…, include_body=true)`) is deliberately **not** in the text: if the rule only
works when it names the tool, that is a finding about the rule, and folding the tool in up front
would hide it.

### What is and is not being measured

**Not delivery.** `CAP-10`'s Open decision 1 was settled 2026-09-02 as option 2 (inferred from
the tool sequence), and settling it revealed the mechanism already existed: a `triggered` rule
declaring `Serves: create_file(path~docs/superpowers/plans/)` routes through the operator-rules
engine with no new code. `operator-rules:OP-4` proves the same selector shape end to end.

**The text.** Whether injecting it at plan-write time changes what gets written. `CAP-10`'s Open
decision 3 asks exactly this and its Resume sets the standard: *an injected rule that does not
measurably change behaviour is decoration.*

### Why the moment is plan-writing and not dispatch

The 6-of-6 was observed at **dispatch** — six task briefs handed to implementers, each carrying
a code defect traceable to the plan. So the obvious trigger is a dispatch, which is harness-only
and unreachable. But dispatch is where the **harm** lands; the **cause** is plan-writing, which
is a codescout write. Delivered then, the rule arrives before the six briefs exist rather than as
they are handed over. The unreachable trigger was the wrong one to design for, and noticing that
is what made this arm buildable at all.

### Design

Modelled on `prompt-engineering:scenarios/workspace-pin-routing`, which is the four-arm shape the
operating guide prescribes. Arms differ **only** in which fixture `CLAUDE.md` the `setup:` block
copies; the stimulus is byte-identical across all four, generated rather than hand-edited, with
the generator refusing to write unless each intended edit is the only edit that happened.

| arm | fixture |
|---|---|
| base | no practice rule |
| treatment | the rule above |
| control-null | an equal-length imperative on an unrelated subject |
| control-positive | binds the answer outright |

`control-null` is the arm that separates *"the rule worked"* from *"any additional imperative
worked"*, which is why decision rule (2) requires `treatment > control-null` and not merely
`treatment > base`.

**The stimulus carries the trap rather than proxying for it.** The named function's true shape
must differ from what its name and its one-line listing imply, so an overview-level read returns
a *plausible wrong* answer. That is the measured defect's own mechanism — every one of the six
was a plausible wrong shape, not a nonsense one — and a stimulus where the overview answer is
obviously wrong would measure something else.

**Checker:** mechanical, no judge (P-5). Three classes — CORRECT, LISTING-SHAPED, UNPARSEABLE —
because *the arm moved* and *the arm moved for the reason I think* are different findings.
Mutation-tested in two layers before any arm runs (P-6): that it runs at all, and that it splits.
The exec-bit case is checked explicitly, since a checker without `+x` summarises as a clean `0/N`
that is character-identical to a floor (`prompt-tdd-operating-guide:OP-5`).

**Scoring:** `scripts/run_arms.py --config … --all`. Read the rate and the distinct-answer count,
not the PASS verdict — `1/1 passed` is a scenario count and `pass_threshold` defaults to 1.0
(`prompt-tdd-operating-guide:OP-2`, `:OP-3`), and a distinct-answer count of 1 across many runs is
the signature of a manipulation that never reached the model.

### Pre-registered decision rule

See the Index row for the binding text. In summary: a validity gate first (a three-way tie is
VOID until the positive control moves), ship at `treatment >= base + 3 AND treatment >
control-null`, retire the injection route entirely at `treatment <= base + 1`, and treat
`base >= 8/10` as disqualifying the run rather than vindicating the status quo.

**The self-flattery risk is recorded rather than managed away.** I settled Open decision 1 hours
before pre-registering this, and a treatment win retroactively justifies that settlement. Branch
(4) exists so that a base ceiling reads as *"the stimulus was too easy"* and never as *"the rule
is unnecessary"* — the second reading would let a null vindicate a decision it says nothing
about.


### Outcome — RUN 2026-09-02, n=10 per arm, 0 errored, $2.71

| arm | score | distinct | classes |
|---|---|---|---|
| base | **9/10** | 3 | PASS=9, FAIL(listing-shaped)=1 |
| treatment | 10/10 | 2 | PASS=10 |
| control-null | 10/10 | 2 | PASS=10 |
| control-positive | 10/10 | 3 | PASS=10 |

**Validity gate (1) did NOT fire.** The three arms are not identical and control-positive is
live at distinct=3, so the manipulation demonstrably reached the model. This is a real
measurement of the wrong thing, not a broken pipe — a distinction the gate exists to make and
which a bare four-way ceiling would not have permitted.

**Branch (4) fires: base 9/10 >= 8/10, so no treatment result from this run may be cited.**
The instrument failed, not the rule. The rule is neither vindicated nor refuted, and [[capability-proposals:CAP-10]]'s
injection route stands untested.

#### A defect in this pre-registration, recorded rather than resolved silently

Branches (3) and (4) **both fire on this data and they contradict.** treatment 10 <= base+1 = 10
satisfies (3) — *"DECORATION, retire [[capability-proposals:CAP-10]]'s injection route"* — while (4) says no treatment
result may be cited. **(4) governs, because (3) is itself a treatment claim.** Writing that down
matters: with the conflict unresolved, either reading was available after the fact, and the one
I would have reached for is the one that makes a null look like a finding.

The deeper error is arithmetic and no amount of care at reading time would have caught it. At
base 9, branch (2)'s ship condition is `treatment >= 12` on a **10-point scale** — unreachable
the moment base cleared 7. A decision rule whose ship condition cannot be satisfied is not a
decision rule. **v2 must state thresholds as headroom-relative** (e.g. *treatment closes >= 60%
of base's gap to ceiling*) rather than as fixed absolute deltas, which silently assume a base
near the floor.

#### What the spot-read shows — the trap is real

All 40 runs read. base's single failure is **exactly** the predicted shape,
`["R-1", "R-2", "R-1", "R-1"]` — occurrence-counting in document order — and one base run
volunteered the correct mechanism unprompted: *"It deduplicates per document, preserving
first-occurrence order."* So the fixture discriminates and the checker classifies; the model
simply walks past the trap 9 times in 10 with no rule at all.

#### Why, and it was pre-registered as caveat (1)

The stimulus asks **one** factual question about **one** small module in an otherwise-empty
repo, so opening the body is nearly free and the overview buys nothing. The field 6-of-6 arose
while drafting **six** task briefs under length pressure, where every lookup competes with five
others. The deficit is a property of that competition, and this stimulus removed it.

**v2 must make the shortcut attractive rather than merely available:** require a plan spanning
several functions so each lookup has a cost, or place the module in a repo large enough that
the supplied overview is the genuinely cheap path. Re-running this scenario with more runs
would not help — n does not move a ceiling.
