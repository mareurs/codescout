---
kind: entry
status: open
title: 'Stage 4b second band set: 15 unscreened Python and Rust tasks, bare screen first; the pooled interval decides code-intel'
created: 2026-12-08
entry_kind: decision
log:
- '2026-12-08 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
status_since: 2026-12-08
---

**What happened or what I chose:** The analysis plan of the second band set, written on 2026-12-08 before any trial of the new tasks ran. It follows the first paired run (`pair-bare-1`, `pair-ci-1`, `pair-full-1`: code-intel cost x1.37 [1.23, 1.53], pass -0.05 [-0.16, +0.06], inconclusive; full kill; harnesses entry `2026-12-06-harbor-smoke-on-swe-rebench-07-2026-the-code-intel-arm-runs`, decision [[2026-12-07-stage-4b-paired-run-the-verdict-reads-cost-first-by-task]]). My user chose the scope and this rule; the peer session stef:codescout-c0 asked for the second set and for this entry.

- **Task pool:** the 15 Python and Rust tasks of `swe-rebench-07-2026` that the first screen did not take (language from each task's `tests/config.json`; 45 Python and Rust tasks, 30 screened): nanobot-4274, marimo-9754, marimo-9766, pydantic-ai-5842 (Python); fallow-824, fallow-913, lisette-627, lisette-657, ironclaw-3735, vize-1281, vize-1508, vize-769, vize-774, coral-1179, coral-1186 (Rust). TypeScript, Java and Go stay out: the bundle has no language server for them. All 15 share a repository with a task of the first screen (it took one task per repository, then a second task of 4 repositories), so the tasks are new and the repositories are not: task is still the unit, and tasks of one repository are not independent of each other.
- **Selection:** one bare screen of the 15 tasks, k=3, the same settings as the first screen (Sonnet 5.5, no codescout, no plugin). A task enters the second band set at a bare pass rate of 1/3 or 2/3, the first screen's rule. The selection reads only bare pass rates. It does not read any per-task cost ratio or codescout result of the first set.
- **Arms:** `bare`, `code-intel` and `full` all run on the new band tasks, k=10, bundle `1b134bc2c`, CodeRankEmbed indexes, as in the first run. `full` is run so that the kill of `full` is read on 15 or more tasks too; it does not decide code-intel.
- **Decision rule for code-intel:** the pooled interval decides. Pool the first band set (10 tasks) and the new band tasks (the number the screen gives, about 5), with the same statistics as the first plan: unit = task, geometric mean of per-task cost ratios and mean per-task pass-rate difference, bootstrap over tasks, 10,000 resamples, 95%. The verdict rules are unchanged: *Kill* if the cost interval lies wholly above 1.3 and the pass-rate interval does not lie wholly above 0; *Keep* if the cost interval holds 1.0 or lies below and the pass-rate interval does not lie wholly below 0; else *inconclusive*, with the next step named first. The first set's trials are not re-run and are not recomputed.
- **Reported, not deciding:** the new set alone, as a replication (same statistics and a separate line), and `full` against bare on the pooled tasks.
- **EXC:\* trials** are run again, and the record lists the re-runs per arm. The record gives start and end times (UTC) of every arm, and the arms run together.

**Alternatives considered:**
- The new set alone decides. Rejected: about 5 tasks give an interval wider than the first set's, so the verdict would again be inconclusive by construction.
- Take the 81 unscreened tasks of every language. Rejected for now: the bundle needs three more language servers, and the cost and the scope change are large.
- Choose tasks where the first run's cost ratio was near 1.3. Rejected: it reads the first set's results to pick the second.

**Consequences:** Easier: one interval answers the question the first run left open. Harder: if fewer than about 5 of the 15 tasks fall in the band, the pooled set has 14 or fewer tasks and the interval may stay wide; the record then says so and names the next pool (the TypeScript, Java and Go tasks need a bundle with their language servers).

**Change scenario absorbed:** the new results arrive and the reading cannot drift to the one that suits a hope.

**Status 2026-12-08 (run owner `kat:e3a26c2d`, by my user's decision):** stopped after the bare screen. `screen2-bare-1` ended (45 trials, 4 band tasks: fallow-824, fallow-913, lisette-627, ironclaw-3735). The three arms on those tasks are **not run**, and nothing further starts. The code-intel verdict stays inconclusive and `full` stays kill, both from the first set alone. This plan applies unchanged if the arms are run later; the screen ran on Claude Code 2.1.339 while the first set ran on 2.1.337, so a later run pins 2.1.337 (`run_arm.sh`). Reproduction record: `MANIFEST.md` attached to the harnesses entry.

**Revisit when:** the bare screen ends (the number of band tasks is known), or the run owner changes k or the arms.

**Confidence:** medium. The size of the pooled set is unknown until the screen ends.

**Unanchored:** an analysis plan; no codescout code implements it. `analyze_pair.py` reads the three jobs of any pair run.
