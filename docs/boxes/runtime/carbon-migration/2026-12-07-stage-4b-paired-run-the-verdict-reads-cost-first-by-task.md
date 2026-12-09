---
kind: entry
status: promoted
title: 'Stage 4b paired run: the verdict reads cost first, by task, with bootstrap intervals; adoption is described, not compared'
closed: 2026-12-08
created: 2026-12-07
entry_kind: decision
log:
- '2026-12-07 open created codescout:75840d0b-294c-4395-8871-c0310db04460'
- '2026-12-08 open -> promoted codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-08
---

**What happened or what I chose:** The analysis plan of the Stage 4b paired run (`pair-bare-1`, `pair-ci-1`: 10 band tasks, k=10, 100 trials per arm, bundle `1b134bc2c`), written on 2026-12-07 while the run was going and before anyone had read a result past the first 23 trials. It replaces the kill rule of [[2026-12-04-validation-backlog-stage-4b-hard-task-eval-non-codescout-box]] ("cost >1.3x bare without >= +10% pass rate"), because 100 trials per arm detect a pass-rate difference of about 20 points, not 10.

- **Unit:** the task. Every interval is a bootstrap over the 10 tasks (resample tasks, keep each task's trials), 10,000 resamples, 95%. Trials with a Harbor exception (`EXC:*` in `summarize.py`) are run again and are not counted as failures.
- **Primary: cost.** Per task, mean `cost_usd` of `code-intel` divided by mean `cost_usd` of `bare`; the summary is the geometric mean of the 10 ratios, with its interval.
- **Secondary: pass rate.** Per task, pass rate of `code-intel` minus pass rate of `bare`; the summary is the mean of the 10 differences, with its interval. An interval that holds 0 reads "not known", never "no effect".
- **Descriptive only: adoption.** codescout calls per trial and the share of trials with at least one, per task. No comparison of trials with and without codescout calls is read as an effect: the agent chooses the tools after it reads the task, so the two groups differ before any tool runs.
- **Verdict:**
  - *Kill:* the cost interval lies wholly above 1.3, and the pass-rate interval does not lie wholly above 0.
  - *Keep:* the cost interval holds 1.0 or lies below it, and the pass-rate interval does not lie wholly below 0.
  - *Inconclusive:* any other result. The record then names the next step (more trials on the tasks that drive the width, or other tasks) before anyone reads the results a second way.
- **Also reported, not part of the verdict:** turns, input tokens, and the cost of the definitions alone (12,219 bytes of `tools/list`).

**Context:** The kill rule was written before any power count. The run's owner is session `kat:e3a26c2d` (codescout-3e), which started it about 10:25 UTC; this plan was sent to it as a notice.

**Alternatives considered:**
- Keep the old rule. Rejected: its +10 point half cannot be shown at this size, so it would read every result as kill or as noise.
- Pool all 100 trials per arm and test pass rate with a two-proportion test. Rejected: trials of one task are not independent, so a pooled test claims more certainty than the data holds.
- Read the effect from the trials where the agent used codescout. Rejected: selection, see above.

**Consequences:** Easier: a result reads the same whoever reads it. Harder: a likely outcome is "inconclusive" on pass rate, and that costs another run.

**Change scenario absorbed:** the results arrive and the reading cannot drift to the one that suits a hope.

**Revisit when:** the run ends, or its owner changes the task set or k.

**Confidence:** medium-high. The bootstrap over 10 tasks is wide; that width is the honest answer at this size.

**Scope:** Covers the reading of `pair-bare-1` and `pair-ci-1` only. It does not cover the outside-repository box run or the cross-harness smoke.

**Extension 2026-12-07 12:10 UTC (run owner `kat:e3a26c2d`, written before any `pair-full-1` trial finished):** A third arm, `pair-full-1` (arm `full`: every codescout tool plus codescout-companion at claude-plugins `3361e9aee` with its hooks, mod and skills; the same 10 tasks, k=10, bundle and index), is read by the same rule with `full` in place of `code-intel`, against `pair-bare-1`. The two comparisons get separate verdicts, with no correction for multiple comparisons; the record says so. `full` against `code-intel` is reported descriptively only. `pair-full-1` started at 12:03 UTC, 1 h 36 min after the other two arms (10:27 UTC), so a change in the model service over that span would show in `full` alone; the record gives the start and end times of each arm.

**Unanchored:** an analysis plan; no codescout code implements it.

**Why it matters later:** It is the verdict rule for the gate that orders the rest of the stream.

## Closed

**Promoted to:** knowledge/adr, entry 2026-12-08-stage-4b-paired-run-the-verdict-reads-cost-first-by-task.
