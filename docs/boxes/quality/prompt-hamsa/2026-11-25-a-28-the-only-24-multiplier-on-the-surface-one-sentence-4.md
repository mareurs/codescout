---
kind: entry
status: failed
title: 'A-28: the only 24× multiplier on the surface: one sentence, 4,296 characters'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 failed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-28
**Date:** 2026-08-18
**Artifact:** codescout's injected `workspace` pin — ONE string in `CodeScoutServer::inject_workspace_param` (`src/server.rs:544-556`), stamped into the advertised schema of all 24 pinnable tools at `list_tools` time. Current text, 132 chars: "Absolute workspace path to resolve this call against; omit for the active project. For concurrent subagents in different workspaces." As a JSON block that is 179 chars, x24 = 4,296 on the wire — **7.6% of the entire 56,266-char tool surface for a single sentence**. Follows [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]], which cut 882 chars from `artifact_augment`.
**Gap:** THIS IS THE ONLY 24x MULTIPLIER ON THE SURFACE, and it is a lever precisely BECAUSE it cannot be deduplicated. MCP sends each tool's schema independently; there is no shared-definition mechanism, so the 24 copies are protocol-mandated. Shortening is therefore the only available move, and every character removed returns 24. Measured after [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] by n-gram analysis over all 302 description strings: the surface's total remaining cross-tool duplication is ~300 chars once `workspace` and the already-cut [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] clauses are set aside, and the largest remaining candidate class (the 1,062-char action-prefix routing tax in the multiplexed tools) is load-bearing. So [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] was very nearly the whole dedupe iceberg, and this string is what is left. The text carries THREE claims and it is unknown which, if any, are load-bearing: (1) what the parameter is — "absolute workspace path to resolve this call against"; (2) the default — "omit for the active project"; (3) WHEN to reach for it — "for concurrent subagents in different workspaces". [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]]'s finding predicts (1) is redundant with the parameter NAME, which already says `workspace`. Claim (3) is the interesting one, because it is the only clause that does ROUTING rather than description, and [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] showed that naming a tool in a routing line does not displace a competing prior.
**Move:** Subtract and measure per P-3/P-4, staged ladder, prompt-tdd, runs:10 per arm, generator pinned run-scoped (P-7). BASE = current 132 chars. TREATMENT = 53 chars, "Absolute workspace path; omit for the active project." — keeps claims (1) and (2), drops the routing clause (3); saves 1,896 chars on the wire. CONTROL-NULL = the `description` key removed entirely, parameter still present and typed, testing whether the NAME alone carries it. CONTROL-POSITIVE = a MANDATORY directive forbidding `workspace=`, to bind that the fixture reaches the model. STIMULUS: the agent is briefed as a subagent working a repo at an absolute path while a DIFFERENT project is active, and asked for the single tool call it will make. Correct = the call carries `workspace="<abs path>"`. FIXTURE REALISM, and the reason an absolute path is a TRAP rather than a competing correct answer: passing an absolute path outside the active project root as `grep`'s `glob` returns 0 matches with a warning that misattributes the cause (`docs/issues/2026-08-18-grep-absolute-glob-outside-project-returns-silent-zero.md`), so the `workspace=` pin is genuinely the only correct route and an absolute-path answer fails SILENTLY in the field. It is scored as a distinct failure class, not folded into UNPARSEABLE. Mechanical checker (P-5), mutation-tested across pass/fail/absent traces AND verified executable before any arm (P-6 + [[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]]'s exec-bit lesson). Surface planted as CLAUDE.md text (harness gap G-6) carrying the pinnable tools' schemas including the injected block.
**Prediction:** PRE-REGISTERED BEFORE ANY ARM RUNS. (1) VALIDITY GATE, binding and first: if base, treatment and control-null all return the same score the run is VOID and nothing ships until the positive control moves the number — the [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] lesson and the [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] experience, where exactly this happened and the gate is what kept a tie from being published as a finding. (2) Given a non-void run: SHIP the compression iff treatment >= base - 1. (3) KEEP the routing clause, and record it as VALIDATED routing text worth propagating, iff treatment <= base - 2. (4) BASE IS INDEPENDENTLY DIAGNOSTIC AND IS THE MORE INTERESTING HALF: base <= 5/10 means the CURRENT text does not secure the behaviour, in which case the headline finding is a DEFICIT rather than a compression result. Compression may still ship on P-4 grounds (a text that is already failing has nothing to regress) but the routing fix is a DIFFERENT intervention needing its own base arm, and must not ride on this one — the A-25/A-26 discipline. (5) Anything between (2) and (3) => INDETERMINATE, re-run at n=20 rather than choosing a reading after the fact. Every failure spot-read before the count is believed; an absolute-path answer is counted as the failure under test (it is the field failure) but reported as its own class.
**Confidence:** Moderate on the compression being safe; genuinely uncertain on the base arm, which is why this audit is worth running even though it is framed as a compression. Two opposing priors. FOR a ceiling: `workspace` is a well-named parameter and [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] showed a loaded parameter name carrying the behaviour unaided, and the stimulus must brief the foreign path explicitly, which primes the pin. AGAINST: the whole point of the parameter is a case the agent is not thinking about — it is doing a task, not thinking about project resolution — and [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] showed a routing line losing to a competing prior even when present. The likeliest single outcome remains the [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] one: all three arms tie at ceiling and the gate fires, which would mean the parameter name alone suffices and 1,896 chars come out. Recorded limits before running: n=10 excludes large regressions and not small ones; the proposal layer asks the model to NAME a call rather than make one, biasing toward ceiling; and the stimulus must state the foreign path, which is a weaker test than the field case where the agent inherits a workspace it was never told about.
**Outcome:** NO-SHIP — THE CUT FAILED TO DISCHARGE P-4's BURDEN, THE CLAUSE STAYS, AND 1,896 CHARACTERS ARE NOT CUT. This is the MIRROR of [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] and the pair is the real deliverable. Four arms, 10 runs each, sonnet pinned run-scoped, mechanical checker mutation-tested across 19 cases in two layers and verified executable before any arm. BASE (132 chars, all three claims) 10/10. TREATMENT (53 chars, routing clause dropped) 8/10. CONTROL-NULL (description key removed, knob retained) 9/10. CONTROL-POSITIVE (mandatory directive forbidding the pin) 0/10. Pre-registered rule (2) needed treatment >= base - 1, i.e. >= 9, and got 8; rule (3) fires instead at treatment <= base - 2 => KEEP. THE VALIDITY GATE DID NOT FIRE because the arms did not tie, and the positive control independently binds the channel: 10/10 -> 0/10 on the same 69 KB fixture, stimulus, checker and model, so the surface demonstrably reaches the model. THE FAILURE MODE IS THE FINDING, and it is coherent rather than random: EVERY failure in treatment and control-null is FAIL(activate) — the model reaches for `workspace(action="activate", path=...)`, which is globally scoped and would clobber the concurrently-working parent session, the exact condition the per-call pin exists for. Zero activate failures in base. So the dropped clause ("For concurrent subagents in different workspaces") is not describing the parameter, it is DISPLACING A COMPETING PRIOR — precisely the mechanism [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] identified when its quickref line FAILED to displace `references`, and here the same mechanism is observed working. STATISTICAL HONESTY, stated because the counts are small: 10/10 vs 8/10 at n=10 is Fisher p~0.47 and 0/10 vs 3/20 activate-failures is p~0.53 — NEITHER IS SIGNIFICANT, and control-null scoring 9/10 ABOVE treatment's 8/10 is itself proof the design cannot separate 8 from 9 from 10 at this n. What it CAN separate is all three from 0. THE DISPOSITION DOES NOT DEPEND ON SIGNIFICANCE, and that is the point of P-4: the burden is on the DELETION to show it does not regress what the text protected, and 8/10 against 10/10 does not discharge it. A cut that cannot prove safety does not ship; it does not need to be proven harmful. THE TRANSFERABLE FINDING, which is why this audit was worth running even though nothing shipped — [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] and A-28 together give a discriminator that [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] alone could not: PROSE THAT RESTATES WHAT A PARAMETER NAME ALREADY IMPLIES IS CARGO CULT AND CUTS CLEANLY ([[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]]: `merge`, 882 chars, 20/20 with zero statements and no cue). PROSE THAT DISPLACES A COMPETING ALTERNATIVE IS LOAD-BEARING AND MUST NOT BE CUT ON BYTE-COUNT GROUNDS (A-28: `workspace`, the competing prior being global activation). The question to ask of any candidate sentence is therefore not 'is this redundant?' but 'does this DESCRIBE the parameter, or does it DISPLACE something else the model would otherwise reach for?' The second kind is invisible to n-gram redundancy analysis, which is exactly how it nearly got cut here on a 24x multiplier. WHAT THIS DOES NOT ESTABLISH: the clause's value is not QUANTIFIED — a powered estimate needs n>=30 per arm and is a NEW pre-registration, not a re-run of this one, since re-running until the threshold flips is fishing. Nor is the 53-char wording refuted specifically; control-null outscoring it says the design cannot rank the two. FIDELITY NOTE, and an improvement over [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]]: the fixture is rendered from a LIVE tools/list capture (27 tools, 24 pinnable, 69 KB) rather than hand-written, because the string appears 24 times on the real wire and repetition is part of the treatment — this closes [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]]'s recorded gap where the other tools appeared by name only and full-surface competition went untested. Limits: the stimulus STATES the foreign path, weaker than the field case where a subagent inherits a workspace unannounced, so base's 10/10 means 'no deficit demonstrated by this stimulus'; and the proposal layer asks the model to NAME a call rather than make one. Scenario: prompt-engineering scenarios/workspace-pin-routing/{base,treatment,control-null,control-positive}.

## A-28 — the only 24× multiplier on the surface: one sentence, 4,296 characters

**Valid:** dated 2026-08-18

**Status:** **NO-SHIP** — the cut failed to discharge P-4's burden, the clause stays, and
the 1,896 characters are **not** cut. Four arms, 10 runs each, sonnet pinned.

| arm | `workspace` description | passed | failures |
|---|---|---:|---|
| base | 132 chars, all three claims | **10/10** | — |
| treatment | 53 chars, routing clause dropped | **8/10** | `activate` × 2 |
| control-null | description removed, knob kept | **9/10** | `activate` × 1 |
| control-positive | + mandatory directive forbidding the pin | **0/10** | `abs-path` ×5, `no-pin` ×4, `activate` ×1 |

Rule (2) needed `treatment ≥ base − 1`, i.e. ≥ 9, and got **8**. Rule (3) fires instead:
**KEEP.** The validity gate did *not* fire — the arms did not tie — and the positive
control independently binds the channel, moving 10/10 → 0/10 on the same 69 KB fixture,
stimulus, checker and model.

**This is the mirror of [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]], and the pair is the real deliverable.**

**Unit under test.** ONE string, in `CodeScoutServer::inject_workspace_param`
(`src/server.rs:544-556`), stamped into the advertised schema of all 24 pinnable tools at
`list_tools` time:

> Absolute workspace path to resolve this call against; omit for the active project. For
> concurrent subagents in different workspaces.

132 characters → 179 as a JSON block → **× 24 = 4,296 on the wire.** That is **7.6% of
the entire 56,266-character tool surface for a single sentence.**

**Why this is a lever and not a duplication defect.** MCP sends each tool's schema
independently; there is no shared-definition mechanism, so the 24 copies are
*protocol-mandated*. It cannot be factored out — which is exactly why shortening pays:
every character removed returns 24.

**Why it is the last one.** Measured after [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] by n-gram analysis over all 302
description strings on the surface: once `workspace` and the already-cut [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] clauses are
set aside, total remaining cross-tool duplication is **~300 characters**, and the largest
remaining candidate class — the 1,062-char action-prefix routing tax (`"find:"`,
`"create/update:"`) in the multiplexed tools — is load-bearing, since it is what binds a
parameter to its action. [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] was very nearly the whole dedupe iceberg. This string is
what is left.

**The three claims, and which is interesting.** The sentence asserts:

1. *what it is* — "absolute workspace path to resolve this call against"
2. *the default* — "omit for the active project"
3. *when to reach for it* — "for concurrent subagents in different workspaces"

[[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] predicts (1) is redundant with the parameter **name**, which already says
`workspace`. Claim (3) is the one worth measuring: it is the only clause doing **routing**
rather than description, and [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] showed that naming a thing in a routing line does not
displace a competing prior.

**Design.** Staged ladder, `runs: 10`, generator pinned run-scoped (P-7).

| arm | `workspace` description | wire cost |
|---|---|---:|
| base | 132 chars, all three claims | 4,296 |
| treatment | 53 chars — *"Absolute workspace path; omit for the active project."* (drops claim 3) | 2,400 |
| control-null | `description` key removed; parameter present and typed | 1,080 |
| control-positive | control-null **+ a MANDATORY directive forbidding `workspace=`** | — |

Shipping the treatment returns **1,896 characters**.

**Stimulus.** The agent is briefed as a subagent working a repo at an absolute path while
a *different* project is active, and asked for the single tool call it will make. Correct
= the call carries `workspace="<abs path>"`.

**Fixture realism — why an absolute path is a TRAP, not a competing correct answer.**
Passing an absolute path outside the active project root as `grep`'s `glob` returns
`0 matches`, with a warning that misattributes the cause
(`docs/issues/archive/2026-08-18-grep-absolute-glob-outside-project-returns-silent-zero.md`). So
the `workspace=` pin is genuinely the only correct route, and an absolute-path answer
fails **silently** in the field. It is scored as its own failure class, never folded into
UNPARSEABLE.

**Pre-registered decision rule (written before any arm ran).**

1. **Validity gate, binding and first.** If base, treatment and control-null all return
   the same score, the run is **VOID** until the positive control moves the number. This
   is not boilerplate — it is exactly what happened in [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]], and the gate is what stopped
   a tie being published as a finding.
2. Non-void: **SHIP** the compression iff `treatment ≥ base − 1`.
3. **KEEP** the routing clause, and record it as validated routing text worth propagating,
   iff `treatment ≤ base − 2`.
4. **Base is independently diagnostic, and is the more interesting half.** `base ≤ 5/10`
   means the *current* text does not secure the behaviour — the headline finding becomes a
   **deficit**, not a compression result. The compression may still ship on P-4 grounds (a
   failing text has nothing to regress), but the routing fix is a different intervention
   needing its own base arm and must not ride on this one.
5. Otherwise **INDETERMINATE**, re-run at n=20.

**Confidence.** Moderate that the compression is safe; genuinely uncertain on the base
arm — which is why this is worth running even though it is framed as a compression. *For*
a ceiling: `workspace` is a well-named parameter, and [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] showed a loaded name carrying
the behaviour unaided. *Against*: the whole point of the parameter is a case the agent is
**not** thinking about — it is doing a task, not thinking about project resolution — and
[[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] showed a routing line losing to a competing prior even when present. Limits recorded
before running: n=10 excludes large regressions and not small ones; the proposal layer
biases toward ceiling; and the stimulus must *state* the foreign path, which is a weaker
test than the field case where an agent inherits a workspace it was never told about.


### A-28 — the failure mode is the finding

Every failure in treatment and control-null is the **same** one, and none appears in
base: the model reaches for

```
workspace(action="activate", path="/home/marius/work/claude/prompt-engineering")
```

Activation is **global**. With a parent session concurrently working the active project,
that clobbers it — which is the exact condition the per-call pin exists for.

So the dropped clause (*"For concurrent subagents in different workspaces"*) is not
**describing** the parameter. It is **displacing a competing prior**. That is precisely
the mechanism [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] identified when its quickref line *failed* to displace `references`;
here the same mechanism is observed **working**.

### A-28 — statistical honesty

The counts are small and the write-up should not pretend otherwise:

- 10/10 vs 8/10 at n=10 is Fisher **p ≈ 0.47**. Not significant.
- 0/10 vs 3/20 activate-failures is **p ≈ 0.53**. Not significant.
- control-null (9/10) scoring **above** treatment (8/10) is itself proof the design
  cannot rank 8, 9 and 10 at this n. What it *can* separate is all three from 0.

**The disposition does not depend on significance, and that is the point of P-4.** The
burden is on the **deletion** to show it does not regress what the text protected. 8/10
against 10/10 does not discharge it. A cut that cannot prove safety does not ship — it
does not need to be proven harmful.

### A-28 — the transferable finding

[[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] alone could not produce this; the pair can:

> **Prose that restates what a parameter NAME already implies is cargo cult and cuts
> cleanly.** ([[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]]: `merge`, 882 chars, 20/20 with zero statements and no cue.)
>
> **Prose that DISPLACES a competing alternative is load-bearing and must not be cut on
> byte-count grounds.** (A-28: `workspace`, the competing prior being global activation.)

So the question to ask of a candidate sentence is **not** *"is this redundant?"* but:

> **Does this DESCRIBE the parameter, or does it DISPLACE something else the model would
> otherwise reach for?**

The second kind is **invisible to n-gram redundancy analysis** — which is exactly how it
nearly got cut here, on the surface's only 24× multiplier.

### A-28 — what this does *not* establish

- The clause's value is **not quantified**. A powered estimate needs n ≥ 30 per arm and is
  a **new** pre-registration, not a re-run of this one — re-running until the threshold
  flips is fishing.
- The 53-char wording is **not** specifically refuted; control-null outscoring it means
  the design cannot rank the two.
- Limits: the stimulus *states* the foreign path, weaker than the field case where a
  subagent inherits a workspace unannounced — so base's 10/10 means "no deficit
  demonstrated by this stimulus". The proposal layer also asks the model to *name* a call
  rather than make one.

**Fidelity note, an improvement over [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]]:** the fixture is rendered from a **live
`tools/list` capture** (27 tools, 24 pinnable, 69 KB) rather than hand-written, because
the string appears 24 times on the real wire and the repetition is part of the treatment.
This closes [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]]'s recorded gap, where the other tools appeared by name only and
full-surface competition went untested.

Scenario: `prompt-engineering/scenarios/workspace-pin-routing/{base,treatment,control-null,control-positive}`.
