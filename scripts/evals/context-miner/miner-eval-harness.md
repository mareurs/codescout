# context-miner eval harness

Measures the `codescout-companion:context-miner` agent on sealed questions of rising difficulty. The controller dispatches
with the Agent tool; the scripts build the prompts, read the transcripts and grade. `harness.py` documents every command.

## A run, step by step

1. Write the scenario file **outside this repository** (the scratchpad). It holds the truth; the agent under test searches
   this repository and would find it. Tiers: `easy`, `medium`, `hard`, `trap` (a question whose near-answer is wrong).
2. `python3 -I scripts/evals/context-miner/harness.py check SCENARIOS` validates it, prints its SHA-256 and refuses a path
   inside the repository. Verify every `truth` at the bytes, and list every sibling entry that holds the same decision under
   `known`.
3. Write the pre-registration as a `quality/probes` entry: the hypotheses, the arms file, the rule, the SHA-256. Commit it
   **before any dispatch**.
4. `harness.py prompts SCENARIOS ARMS RUN` prints the dispatches. Send each with `description` as printed (`<RUN> <arm> <item>`).
5. `harness.py collect RUN SUBAGENT_DIR runs.json --arms ARMS` reads the transcripts: report, model, tool calls, tokens,
   validity (the guide markers), recon-skill load and writes to the recon and miner boxes.
6. `harness.py report SCENARIOS runs.json [HUMAN.json]` grades. A human reads every run whose answer screen fails and every
   BAD bullet at the bytes, then records the verdicts in `HUMAN.json` (`"S1/H": true`, `"S1/H#known": false`).
7. Attach the scenario file to the probe entry (the reveal), check its SHA-256 against the registered one, and commit the result.

## Files

- `harness.py`: check, prompts, collect, report.
- `grade.py`: the mechanical grader of the quotes (does each quote occur at its citation). `controls.json` are its
  controls: run `python3 -I grade.py --controls controls.json` after any change; the gate runs it through
  `tests/test_context_miner_eval_harness.py`.
- Replay: `collect` on run 4 of 2026-12-14 gives the 36 briefs that the run recorded, and `report` gives its counts.

What the numbers are: one run per item and arm, so a difference between arms is a hint, not a rate. A rule that ships
something needs a later run on new sealed questions.
