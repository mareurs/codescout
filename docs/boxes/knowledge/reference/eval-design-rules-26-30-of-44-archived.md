---
kind: entry
status: dropped
title: Eval design rules 26-30 of 44 (archived)
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

**Moved from the topic `eval-design` on 2026-12-14.** Archived on the same day.

## An affordance is worth nothing until the goal that uses it exists

Same pilot, the numbers that make the point:

| condition | reached /11 |
|---|---|
| shell, plain prompt | 1 |
| symbol navigation, plain prompt | **1** |
| shell, + one sentence asking for impact analysis | 5 |
| symbol navigation, + that sentence | **9** |

The identical tool is worth **zero** and then **four**, and what flips it is two sentences that
name neither the shared function nor any dependent. **Tool value is conditional on intent.**

Two consequences for design:

- **A tool eval that fixes the prompt at "natural" will systematically understate the tool**,
  because it is measuring the joint event (forms the goal AND executes it well) and reporting
  it as the second.
- **The prompt and the tool are substitutes, not complements, when they buy the same thing.**
  Both here supply "get the dependents looked at", so once either provides it the other adds
  little. Do not expect their effects to add.

## Model strength substitutes for tooling — so a single-model tool eval measures the wrong thing

The plain prompt on a stronger model reached **8-10 of 11 unprompted**, beating the weaker
model's *hinted* ceiling. The whole apparatus — tool plus prompt — was replaceable by the model.

The mechanism is the useful part, read from the transcripts: on the weaker model the tool's
entire advantage was one bucket, dependents reachable only by chasing a rename (4/4 against
0/4, perfect separation). On the stronger model the plain shell cracks that bucket too, by
grepping and reading enough to follow the indirection itself. **`references()` was compressing a
multi-step inference into one call — worth exactly as much as the inference the model was not
going to perform.**

The generalisable claim, and it is the opposite of how tools are usually pitched: **a
navigation tool's value is highest where the model is weakest, and decays as the model
strengthens.** Which means a tool measured on one model tier does not generalise to another —
run at least two, and treat the *gap between tiers* as the result rather than either number.

Cost belongs in the same sentence, because it is what makes the finding actionable: weaker
model + tool + prompt reached 9/11 at $0.34/run; stronger model unprompted reached 10/11 at
$0.61. **The cheap stack buys roughly the expensive model's unprompted result at half the
price, and the prompt half of it is free.** Order the interventions that way: prompt first
(free), tool second (cheap), model last (dear).

## "Fixed it" and "knows what it broke" are near-independent — measure the second

Every arm with tools scored a **perfect fix rate**, including the arms that reached 1 dependent
of 11. Those runs shipped a correct patch alongside **11-12 unannounced behavioural changes**.

Nothing catches that in the ordinary course. The fix is genuinely correct for the reported
symptom, tests written against the symptom pass, and the diff is one character. The blast
radius is invisible precisely because the thing that would reveal it — going to look — is the
step that did not happen.

So if an eval measures task success and stops, it will rate the most dangerous configuration
as a complete success. Add a **silent-change** metric: outputs that moved which the answer
never mentioned. It is the only one of our four that distinguished the plain arms from the
hinted ones in the direction that matters (11-12 against 8.5-9).

## A label in a results table is read as a property of the CONDITION, never of the run

Cheap lesson, expensive way to learn it. A tracker entry recorded a behaviour — "the
unrestricted arm does most of its searching through Bash" — and prescribed a *wording* remedy:
relabel that arm "shell". Applied to the results table, it became a false claim about what the
arm was **permitted**, since a column header reads as the condition. The arm in fact had the
full native toolkit; the *restricted* arm was the other one. It shipped in the headline table
of both the in-repo results and the published write-up, and the user caught it, not any gate.

No test, gate or mutation can catch this class: **the number was right and only its name was
wrong.** Every other instrument failure in that eval produced a wrong value; this one produced
a correct value under a false description, which is invisible to everything that checks values.

The rule: behavioural observations go in prose or in a column of their own — never in the
column that names the arm. *"It chose X"* and *"it could only do X"* differ by one word in a
header and completely in meaning. State the permission matrix explicitly, before any number.

## Budget n by EFFECT SIZE — a between-arm difference is always the smallest claim you make

Measured the expensive way, 2026-08-27. Three headline claims published from **n=2** were
falsified by twenty more runs. Every one was a claim about a **difference between two treatment
arms**. Every claim about a *large* effect survived untouched.

| survived n=2 → n=6 | died |
|---|---|
| the floor (0.00, 4/4 runs) | "arm A reaches exactly 1, zero spread" → 2.00 / 2.25 |
| the manipulation (~2 → ~7) | "A beats B 9 to 5" → 7.67 vs 6.67, supports overlapping |
| the model effect (2.0 → 7.8, non-overlapping) | "bucket X separates 4/4 vs 0/4" → 3.17 vs 1.33 |

**The pattern is structural, not luck. A between-arm difference is what is left after the
floor, the manipulation and the model have each taken their share** — so it is the smallest
effect in the design, needs the most runs, and is invariably the thing the eval was built to
measure. Plan n against *that* claim, never against the ones that will look convincing early.

**Why n=2 looked sufficient, which is the trap.** The numbers were not noisy-looking: two arms
read `{1, 1}` — *zero* spread — and the bucket read 0/4 twice against 4/4 twice, in the
direction the fixture had predicted **before any run**. A confirmed prediction at n=2 is still
n=2, and apparent zero-variance from two draws is the *least* informative agreement, not the
most. The support block printed `{1.0000 x2}` and I read consistency into a sample too small to
show any.

**So: state n next to each claim, not once in a caveats section.** A caveat at the bottom does
not travel with a number that gets quoted, and the number is what gets quoted. Sort the claims
by effect size before publishing and draw a line: large effects may go out at low n; a
between-arm difference may not.

## Closed

Archived 2026-12-14 at the operator's word. Rules 1 to 36 of the topic eval-design (August 2026, from the hidden-information and setup A/B campaigns). Checked on 2026-12-14: only 5 of the 36 titles are quoted anywhere else, each by one historical document; rules 38 to 44, which are kept, are quoted by 34 entries of quality/review-catches (counted on 2026-12-14). Whether an author applies these rules without quoting them is not known. The history of each lesson is in knowledge-log/prompt-surface-measurement-session-log. Rule 18 holds a measurement (6 dependency mechanisms over 8 corpora, 2026-08-26) whose script is in quality/probes.
