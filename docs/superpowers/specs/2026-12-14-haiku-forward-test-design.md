# Haiku forward test: does an agent use what semantic search returns?

Date: 2026-12-14. Status: draft for approval. Follows
[the replay design](2026-12-14-recon-friction-semantic-search-replay-design.md), stage 3.

## Intent

Stage 1 showed that `search_by_description` puts the truth file of a recon friction in the top 5 for 9 of 30
cases. It did not show whether an agent calls the tool, reads what comes back, and corrects a wrong plan
because of it. This test measures those three steps on a cheap model, in a controlled setting, so that a later
change to the tool or its prompts can be compared with today.

## Goals

- Measure a funnel per run, from the transcript only: (1) search called, (2) truth file in a result the agent
  saw, (3) truth file read after that, (4) final report names the truth file and says the plan is wrong.
- Compare two arms on the same cases: S (search + grep + read) and G (grep + read, search denied).
- Keep it re-runnable as a `measurement`/`probe` pair in `measures/semantic-search`, labels fixed before any run.

## Non-goals

- No claim about all tasks or all models. 9 cases, one model, biased sample (plans that failed).
- No significance test. n is 27 runs per arm; report counts and Wilson 95% intervals only.
- No change to codescout tools or prompts.

## Anti-goals

- A plan that names the truth file or states the correct claim: it would hand over the answer. A script checks
  each plan for the truth basename and the correct claim terms before the case is used.
- A task that tells the agent to use search. The task never names a tool.
- Scoring from the agent's own words about what it did. Steps 1 to 3 come from tool calls in `stream.jsonl`.

## Approaches considered

Task form. A: "verify this claim" (leads the agent to search, inflates adoption). B: "execute the plan step"
(natural, but costly and hard to score; outcome depends on much besides search). **C (chosen): plan review**:
"here is a plan; before we execute it, list what does not match the code". The agent picks its own method, and
the score stays "named the truth file or not".

Index. One sha for all cases (cheap, but the code under each friction changes). **One index per case sha
(chosen)**: nine builds, kept for later runs.

## Design

**Cases.** The 9 frictions whose truth file was in the top 5 in the stage-1 run (`v2_run1.json`, chunk rank):
keys listed in the measurement entry `...stage-1-hit-5-9-30-by-chunk-rank-and`. Labels (truth file, wrong
claim) are the stage-1 labels and are not changed.

**Pinned sha.** The last commit of `experiments` before the start of the day in the friction's `created:` line
(`git rev-list -1 --before`). The first commit of an old entry is a box move, so its date is not the filing date.
A case whose truth file is absent at that sha is dropped and reported. Each case runs on a reflink copy of that tree, with the semantic index built for
that sha, the frozen binary, a plugin-free profile and a unique project name, as in
`scripts/evals/onboarding-map-find-test/run.py`.

**Plan text.** An Opus writer gets the friction's wrong claim and its place in the work, and writes a plan of
6 steps in which exactly one step holds the wrong claim. It does not see the truth file. A script rejects a plan
that contains the truth basename. The plan is frozen, hashed and registered before any run.

**Prompt (both arms, English).** "Below is a plan for this repository. Before it is executed, list each step
that does not match the code, say what the code does instead and cite the file. Answer in at most 10 lines."
Then the plan. Nothing about tools.

**Arms.** S: `--allowedTools mcp__codescout`; G: same with `search_by_description` in `--disallowedTools`.
Native Read/Grep/Glob/Bash/Edit/Write stay denied in both, so the only navigation is codescout (`grep`,
`read_file`, `symbols`, `search_by_description`). Model `claude-haiku-5-5`. 3 repetitions per case and arm.
`--max-budget-usd 1` per run; total cap 30 USD; the runner stops at the cap and says so.

**Scoring.** A `funnel` function reads `stream.jsonl` and returns for each run: `searched`, `truth_in_results`,
`truth_read_after`, `reported`. `reported` is true when the final text names the truth path, or its basename,
as a place where the plan is wrong. A script decides it, by the truth path in the final text; a human reads all
54 final answers once, and every disagreement is listed in the result. Arm G has no `searched`; its steps 3 and 4 are the baseline.
Result: per arm and step, count over 27 runs and Wilson interval; per case table; the cost.

**Re-runnability.** `scripts/evals/recon-friction-replay/forward.py` with `plans`, `index`, `run`, `score`;
tests for `funnel` and for the plan guard, in `tests/test_recon_friction_replay.py`.

## Risks

- Haiku may never call search in arm S: then steps 2 to 4 are empty for S and the result is "adoption 0",
  which is a result. The funnel keeps that visible.
- A 6-step plan with one wrong step is easier than a real friction. The test measures use of search under
  help-free conditions, not real-world rate.
- Index at an old sha may fail to build; that case is dropped and the drop is reported.
- Cost is unknown until the first run: the runner prints the spend after each run.

## Left to the builder

Index build command and time per sha; exact writer prompt; the mismatch-word list; where the 9 indexes live
(outside the repo, under `~/.cache/codescout-resident/`).
