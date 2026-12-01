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

## What this cannot show

- One synthetic Python repository, one task. Nothing here speaks for Rust, large repositories or multi-session work.
- A memory that is wrong or stale, which is the main risk over time, is not tested.
- Audit value is measured only as `l3`.

## Spending and run contract

- Cap 40 USD in total, for pilot, main run and the onboarding run. Per run 3 USD. Stop when the spend reaches 35. The estimate (pilot 2 to 4, Sonnet main 8 to 15) is an extrapolation from old runs of another binary, not a measurement.
- The runner is a clean worktree of `prompt-engineering` at a recorded commit. The main checkout there has uncommitted edits of other sessions to `src/prompt_tdd/cli.py` and `src/prompt_tdd/adapters/anthropic_mcp.py`.
- The codescout binary is a frozen copy, with its sha256 and `git_sha` recorded. The eval-bins binary is of August and does not match today's tools.
- Claude Code version is recorded. Output directories are reserved exclusively.
- Every run writes a row before aggregation. Nothing is aggregated over missing rows.

## Not settled

- Login: the isolation profiles for accounts `default` and `kat` report `loggedIn: false` (2026-12-01). The account is the operator's choice.
- Whether the frozen current binary answers `search_by_description` in the fixture: the index step needs an embedding backend.
- Whether the existing checker reads the tool names of the current binary.
