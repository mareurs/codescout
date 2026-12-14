---
kind: entry
status: dropped
title: Eval design rules 31-34 of 44 (archived)
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

**Moved from the topic `eval-design` on 2026-12-14.** Archived on the same day.

## When higher n kills a claim, read what replaced it before recording a loss

Same event, the other half — and the reason thickening is worth doing even when you expect it
to hurt. The three dead claims were **crude versions of a truer one**, and the truer one is
more defensible:

| | n=2 | n=6 |
|---|---|---|
| the bucket the tool should win | 4/4 vs 0/4 | **3.17 vs 1.33** (+1.84) |
| the bucket the tool should lose | noise | **1.83 vs 2.33** (−0.50) |
| net | +4, strictly dominant | **+1.0, a trade** |

At n=2 the tool looked *strictly dominant* — it swept one bucket and the other was noise. At n=6
it shows the **trade the design predicted**: better at one mechanism, worse at another. *A tool
better at one thing and worse at another is a more credible finding than one that wins
everywhere.* The sweep was the artifact; the trade was the result.

Thickening also produced a finding n=2 could not contain: over 6 runs the strong model called
the navigation tool **zero** times where the weaker model called it in 5 of 6 — so the tool's
advantage tracks **usage, not availability**, and its bucket score was *lower* on the stronger
model with the same tools. At n=2 that reads as variance.

**One aggregation choice decided whether any of this was visible.** The bucket probe first
reported a **union** across an arm's runs — "could this arm ever reach it". A union *saturates*
as n grows, so more runs would have made every arm look better and all arms look more alike,
concealing exactly the spread the extra runs were bought to expose. Switching to per-bucket
**means** is what let n=6 speak. **A union is the wrong aggregate for anything you intend to
compare** — it answers a capability question while you are asking a frequency one.

## A control only tests what it is pointed at when something pushes on it

Measured 2026-08-27, two independent instrument defects found by one control arm on its
first run — after both had silently corrupted an entire study.

**The mechanism, and it decides WHICH control to add.** In most evals nearly every arm
behaves the same way on most runs. So an instrument broken in a way *all* your arms share
pairs, denies, or scores things that **happen to be equal**, and its output is
indistinguishable from correct. **The arm that detects it is the one whose runs DIFFER from
the others.**

Both defects fit exactly:

- A FIFO queue paired each run's post-edit tree with a checker by arrival order, and was
  never isolated per round. Every run was scored against an *earlier* run's tree. Invisible
  while every tree was the fixed one; glaring the moment a floor run left the tree unfixed.
  The offset showed up inverted — the floor "fixed the bug" while reaching zero dependents;
  the ceilings "failed" while reaching 11 of 12.
- A no-tools deny-list never named a tool that takes a `command` and runs it. Invisible
  while the weaker model never reached for it; glaring the moment the stronger one did and
  used it as a full shell — `find`, `grep`, `cat`, `python3`, and a patch to the fixture.

**A passing control is a claim about the runs that produced it, nothing more.** Four clean
0.00 runs were read as "tool denial holds." They meant "this model did not go looking."

**Corollary — an opt-in mitigation is an off mitigation.** The queue fix already existed, was
read by both sides at import time, and was documented in the README naming this exact hazard
in this exact wording. Nothing made the driver use it. Full understanding plus a working fix
plus no default is the same as no fix.

**Corollary — separate the verified fact from the inference drawn from it.** The un-denied
tool was left off *deliberately*, with a written reason: absent from one registry, "therefore
not on the headless surface at all." The first half was verified; the second was never tested;
both were written in one sentence at one confidence. When an exclusion carries a reason, the
reason is the thing to re-check — and check it *empirically*, not by re-reading it.

## When a control fails, ask what it measured before calling it a finding

Same session, twice, and the obvious cause was wrong both times:

- The floor scoring above zero read as *"the stronger model answers from priors"* — a
  publishable finding. The transcripts showed it had run a shell. Not a model fact at all.
- The deny-list gap read as version drift; the tool was present in *both* the old and new
  CLI bundles. Not drift.

**A control's failure is evidence about the INSTRUMENT until you have shown otherwise.**
Reading it as a result inverts the one thing the control exists for. The check is cheap —
read the transcript, diff the two versions — and in both cases it changed the published
cause, not merely its confidence.

## Fix the class, not the instance — and ask where else the pattern lives

Measured 2026-08-27. Sweeping a sibling eval for one known defect turned up **four**, every
one of them already recorded and marked `fixed` — fixed in the scenario that surfaced it,
and nowhere else. The sibling shared most of the code and, in one case, the justifying
comment character-for-character.

The worst was a defect whose own title is *"Fixed output path destroyed the evidence for
the headline figure"*: the code that does exactly that was still running in the sibling, on
the ordinary path, deleting the evidence behind published numbers on every invocation.

**A green suite in each place proves nothing about a defect both share.** Each scenario
pinned *its own copy* of the same wrong constant, so each suite confirmed the scenario
matched its own expectation and neither could see that both expectations were wrong. The
only test that can see it is one that compares them — and it has to live where the default
test run collects it, not in either scenario.

**Derive the comparison set, never enumerate it.** A parity test listing the scenarios by
name reproduces the bug: the next one added is covered the day someone remembers to extend
a literal, which is never the day it is added. Glob for the shape instead.

**Verify a new guard by mutation, not by watching it pass.** A parity test is green in
exactly two situations — everything agrees, or it is comparing nothing. Break one side on
purpose and confirm it fails, naming what diverged.

**Watch for defects that a fix makes REACHABLE.** One of the four was latent in the sibling
only because its driver kept a single wiped directory — there was never more than one round
to collide. Fixing *that* made the collision reachable. Porting a fix without its companion
guard would have introduced the bug rather than avoided it. Before shipping a fix, ask what
it makes possible that was previously impossible.

**Rescue evidence before repairing the thing that destroys it.** The script being fixed was
the script that would have deleted the data on its next run. Copy first, verify the copy
re-scores, then edit.

## Closed

Archived 2026-12-14 at the operator's word. Rules 1 to 36 of the topic eval-design (August 2026, from the hidden-information and setup A/B campaigns). Checked on 2026-12-14: only 5 of the 36 titles are quoted anywhere else, each by one historical document; rules 38 to 44, which are kept, are quoted by 34 entries of quality/review-catches (counted on 2026-12-14). Whether an author applies these rules without quoting them is not known. The history of each lesson is in knowledge-log/prompt-surface-measurement-session-log. Rule 18 holds a measurement (6 dependency mechanisms over 8 corpora, 2026-08-26) whose script is in quality/probes.
