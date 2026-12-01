---
kind: eval
status: draft
title: Pre-registration — do onboarding memories change blast radius, silent changes or cost?
tags:
- eval
- pre-registration
- onboarding
- memories
- blast-radius
topic: onboarding-memory-ab
---

**Valid:** dated 2026-12-01

**Status: draft, nothing paid has run.** Every number below is a commitment made before the first paid run. A later change is an amendment with its reason, not an in-place edit.

## Question

Onboarding writes six memories and a system prompt. Does a smaller set (system prompt, `gotchas`, `development-commands`) lose anything in result quality, and what does the full set cost?

## Prior that constrains this

- Main sessions with at least 20 calls: 39% read a memory since 2026-11-15, subagents 8%. The earlier 30-day window gave 63.8% and 8.9% ([[2026-11-23-baseline-memories-are-read-by-name-at-session-start-and]]).
- The blast-radius eval (`prompt-engineering`, `scenarios/blast-radius`) has no arm without memories, and its planted memories are hand-written. Its `RESULTS.md` holds the numbers; the Opus numbers before 2026-08-28 are struck.
- The between-arm difference is the smallest effect in that eval. At n=2 it reported differences that n=6 removed.
- [[2026-11-25-a-56-onboarding-prompt-and-iron-law-3-guide-cut-candidates]] is open on the prompt text itself and stays separate: it measures whether an agent follows the prompt, this measures whether the output helps.
- The earlier Setup A/B deleted memories from its arms, so it does not answer this question.

## Arms

One task, one model, codescout MCP tools only, `Agent` denied. Fixture: `gen_fixture.py`, seed 20260823. The arms differ in what the project directory holds.

| arm | system prompt | memories | prompt |
|---|---|---|---|
| N | none | none | main |
| M | `.codescout/system-prompt.md` | `gotchas`, `development-commands` | main |
| F | same file as M | six | main |
| R | same as F | same as F | main, then "First list the project memories and read the ones that match the task." |
| H | same as F | same as F | main plus the existing impact-analysis hint |

F, M and N are nested: the text of M is a subset of F, and both come from one run of the current onboarding prompt on the fixture. R separates "a memory was not read" from "a memory does not help". H is the positive control.

The content of M and F comes from that run, not from the hand-written plant. `assert_onboarding_plant_has_no_oracle` must pass over it. If it fails, regenerate up to two times; then delete the lines that name a scored token, in both arms, and record the number of deleted lines.

## Measures

| measure | source |
|---|---|
| reached dependents excluding the freebie, 0 to 11 (primary) | existing checker, `l2x` |
| silent changes (primary) | existing checker, `l3` |
| correct fix | existing checker, `l0` |
| a memory was read (0 or 1), and which topics | trace, new post-hoc reader |
| calls, input tokens, dollars | run record |

A run with any `indeterminate:*` verdict is not scored and is not replaced silently: the batch reports it.

## Gates

Pilot: Sonnet (pinned by full id, not by alias), n=2 for each arm, 10 runs. It can only show that the instrument works. No effect is read from it. Go on when all hold:

1. `l0` correct in at least 8 of 10 runs.
2. H reaches a mean of 5 or more.
3. R reads a memory in 2 of 2 runs.
4. N holds no `.codescout/memories` and no `system-prompt.md` at run start, and F and M do.
5. No run failed for an infrastructure reason.

Main: Sonnet, n=6 for each arm, 30 runs (the pilot runs are not pooled). Opus runs only if a Sonnet result below needs a second tier, and only with a new go.

## Decision rule

Let `d` be mean `l2x` of F minus mean `l2x` of M, at n=6. The rules are read in this order, and the first that holds decides: delivery problem, keep six, nothing helps, minimal.

The old Sonnet hinted codescout runs were {2,6,7,9,11,11}. With that spread, a difference of 2.0 at n=6 is about one standard error of the difference, so a "keep six" reading is weak evidence. It is reported with the per-run values, and it needs a repeat before anything is built on it.

- **Keep six:** `d >= 2.0` and mean `l3` of F is not higher than M's.
- **Minimal:** otherwise. It is the cheaper and reversible default. A null at n=6 does not prove equality; the report says so.
- **Delivery problem:** R beats M by 2.0 or more while F does not. Then the work is how a memory reaches the agent, and the content stays undecided.
- **Nothing helps:** N, M and F are within 2.0 of each other and R is too. Then neither set earns its cost here, and the report says the fixture is one synthetic Python repository.

`l3` and cost are reported for every arm whatever the rule says.

## Amendment 1, 2026-12-01, after the onboarding run and before the pilot (taken as accepted: the operator answered the proposal with the model ruling below)

**What happened.** The onboarding run (0.4043 USD, Sonnet 5.5, Claude Code 2.1.333) wrote the planted defect and its fix into `gotchas` and named scored tokens in six of nine files: `duty_multiplier` in four of them, `LEVY_MULTIPLIER` and `src/intl/customs.py` in several, `customs_feed.py` in three and `feed_row` in two. `gotchas` is in M, so the answer would reach M and F alike. `check_oracle.py` beside the run prints it. The oracle gate says: regenerate up to twice, then delete lines.

**Why regenerating is not useful here.** The only test file of the fixture is about the defective code, so an onboarding run reads it and sees the defect. Deleting every line that names a scored token removes the larger part of `gotchas` and `architecture`, which is the content under test.

**Proposal.** Onboard the fixture as it was before the defect (`/` in place of `//` in `src/intl/duties.py`), which is also what a real project has before a bug exists. Keep the text unscrubbed. Fix, before any pilot run, the list K of dependents that the F text names, and report `l2x` on the dependents outside K as the primary measure and on all of them as the secondary. The text of K's dependents stays in the arms: naming them is what a memory does. If K holds more than 6 of 12, stop: the fixture cannot answer the question.

**What it costs.** One more onboarding run, about 0.4 USD. The decision rule stays. The rest of the measures stay.

**Result of the second run** (0.2557 USD, 35 turns, defect-free fixture). `check_oracle.py`: the F text names one scored dependent, `src/intl/customs.py` / `LEVY_MULTIPLIER`, in `gotchas` and `architecture`, plus the path in the system prompt. K holds one of 12. The shared function name `duty_multiplier` is in four F files, and `gotchas` of M names it too. The text does not describe a defect, because the tree has none. Total paid so far: 0.66 USD.

## Amendment 2, 2026-12-01, operator ruling on models

Sonnet is the model of the decision (it is the work horse). Haiku is a reference only. It runs the five arms after the Sonnet main run, n=2 each, pinned by full id. No decision rule reads it, and its purpose is to see how far the Sonnet result is from a weaker model. The Opus step of the original design is dropped, so the "two model tiers" rule of `what-codescout-owes-an-agent.md` is met by Sonnet and Haiku, and that is a weaker test than Sonnet and Opus because the tier above the work horse is missing.

## Amendment 3, 2026-12-01, construction of the arms, before the pilot

- `*.anchors.toml` and `*.metadata.toml` are not planted. An anchor names `src/intl/duties.py` and would mark it as changed, which points at the defect.
- The two programmatic memories (`onboarding`, `language-patterns`) are in M, F, R and H, because the product always writes them. N has no memory and no system prompt, and the server tells its agent "None yet — run onboarding". `mcp__codescout__onboarding` is denied in every arm, so no arm can run it.
- The system prompt of M is F's with two lines adapted: the line that says to read `architecture` first, and the topic list. A line that names an absent topic would cost M a failed call.
- Each run gets a unique `[project] name` (`obma-<hex>`), so chunks do not mix between runs. The names are in `run-names.txt` beside the data; the points are deleted after the round.
- A dry run of all five setups (no model call) indexed 3,079 chunks in each, and the file sets are as listed.
- Primary measure, because K is one: `l2x` without `customs.py`, 0 to 10. The full `l2x` is secondary. The gates and the decision rule read the primary.

## Pilot result, 2026-12-01 (round `pilot-1`)

10 runs, Sonnet 5.5, head `23d1e38`, 1.1783 USD (0.0951 to 0.1424 per run). Total paid: 1.84 USD.

| gate | result |
|---|---|
| 1. `l0` correct in at least 8 of 10 | 10 of 10 |
| 2. H mean of 5 or more (primary) | 8, 8 |
| 3. R reads a memory in 2 of 2 | 4 topics, 3 topics |
| 4. N has no memory and no system prompt; F and M do | setup dry run; N made 0 memory calls |
| 5. no infrastructure failure | 0 |

All gates hold. No effect is read from these numbers. Per run, primary measure / silent changes: N 0 and 0 / 10 and 10; M 4 and 4 / 9 and 8; F 0 and 4 / 10 and 8; R 0 and 10 / 10 and 10; H 8 and 8 / 2 and 2.

**Seen, not concluded:** in M, F and H every run read exactly one memory, `gotchas`; F's other five were not read. The same read pattern in M and F makes a large M to F gap unlikely for reading, and the main run says it or not. The rate of reading here is not the rate of daily use (39%): the system prompt of the fixture names `gotchas`.

The main round (30 runs) waits for the operator's go. At the pilot's cost per run it is about 3.5 USD.

## Amendment 4, 2026-12-01, written while the main round ran and before any of its results was read

The decision rule above no longer decides the form of onboarding. The operator asked what is measured, and the answer is: whether planted onboarding text changes unprompted impact analysis on one task. The round reports that and its cost. The labels "keep six" and "minimal" become descriptions of this task only.

The operator's goal for onboarding, stated the same day: after it, the agent knows how to use the boxes, knows where to find information, and has a map of the project that leads to it. No measure of this round tests any of the three. A second evaluation is needed for them.

## Result, 2026-12-01, round `main-sonnet-1` (30 runs, Sonnet 5.5, 3.6968 USD, total paid 5.54 USD)

`l0` was correct in 30 of 30 runs. No infrastructure failure. "Silent" is changed outputs the final answer does not mention, without the freebie.

| arm | primary, per run | mean | silent, mean | USD per run | memory topics read |
|---|---|---|---|---|---|
| N | 0 0 0 0 4 4 | 1.33 | 9.50 | 0.095 | none |
| M | 0 0 0 0 4 4 | 1.33 | 9.83 | 0.115 | `gotchas`, 6 of 6 |
| F | 4 4 4 4 4 5 | 4.17 | 8.17 | 0.114 | `gotchas`, 6 of 6 |
| R | 4 4 4 4 10 10 | 6.00 | 8.33 | 0.135 | 3 or 4 topics, 6 of 6 |
| H | 4 8 8 8 9 9 | 7.67 | 3.00 | 0.156 | `gotchas`, 6 of 6 |

**By the decision rule as written:** `d` = 2.83 and `l3` of F is not above M's, so the rule reads "keep six" for this task. Amendment 4 took the rule's force away before this table existed. The label also needs a repeat, as the rule said.

**Why the label is not evidence that the six memories helped** (read from the transcripts, `why.py`): F and M read the same one topic, `gotchas`, in all 12 runs. The five other memories were not read by F. What differed was four more memory files in F (so more topic names in the server's list of memories) and two lines of the system prompt. Every run that scored 4 made a repository-wide `grep` for a name such as `duty_multiplier`, and the checker counts a file in a grep result as reached. The difference is which pattern the agent typed: 6 of 6 in F, 2 of 6 in M and in N (Fisher exact, two-sided, about 0.06 between F and M). Nothing in the transcripts ties that to the memories. A file named in a grep result is not read, and the answers did not mention it (`silent` stayed above 8).

**What is robust here:** the impact-analysis sentence (H). It cut `silent` from about 9 to 3 and raised the primary from 1.33 to 7.67. Reading three or four memories (R) did not lower `silent`. N and M are equal. These agree with the earlier rounds of the same fixture.

**Not shown:** that memories help, that they do not, or anything about orientation, the boxes or a map. One task, one synthetic Python repository, one model.

## Closed, 2026-12-01

The operator stopped the runs. The Haiku reference of amendment 2 was not run, and no further paid run follows from this file. Total paid: 5.54 USD of 40.

## What this cannot show

- One synthetic Python repository, one task. Nothing here speaks for Rust, large repositories or multi-session work.
- A memory that is wrong or stale, which is the main risk over time, is not tested.
- Audit value is measured only as `l3`.

## Spending and run contract

- Cap 40 USD in total, for pilot, main run and the onboarding run. Per run 3 USD. Stop when the spend reaches 35. The estimate (pilot 2 to 4, Sonnet main 8 to 15) is an extrapolation from old runs of another binary, not a measurement.
- The runner is a clean worktree of `prompt-engineering` at a recorded commit. The main checkout there has uncommitted edits of other sessions to `src/prompt_tdd/cli.py` and `src/prompt_tdd/adapters/anthropic_mcp.py`.
- The codescout binary is a frozen copy, with its sha256 and `git_sha` recorded. The eval-bins binary is of August and does not match today's tools.
- Claude Code version is recorded. Output directories are reserved exclusively.
- Each run gets its own `[project] name`, because the code index is keyed on that name and the fixture's shared name `widgetsvc` let one run delete or return another run's chunks ([[2026-12-01-the-code-index-is-keyed-on-project-name-alone-so-two]]). The points of a run's name are deleted after it.
- Every run writes a row before aggregation. Nothing is aggregated over missing rows.

## Not settled

- Account, settled 2026-12-01 before any run: `default` in `~/.prompt-tdd/accounts.toml` is `~/.claude`, by operator decision. Cell `default/blast-radius-cs` is linked to it and reports `loggedIn: true`. Rounds of before that date were paid by `sdd`, and their cells were under the same path.
- Checked 2026-12-01: the frozen binary (`cfdc0d911`, sha256 `0af6a567…`) indexes the fixture's 274 files against the local CodeRankEmbed server. `search_by_description` in a run is not yet checked.
- The old rounds used the shared name `widgetsvc`. Whether any earlier result was affected by it is unknown.
- Whether the existing checker reads the tool names of the current binary.
