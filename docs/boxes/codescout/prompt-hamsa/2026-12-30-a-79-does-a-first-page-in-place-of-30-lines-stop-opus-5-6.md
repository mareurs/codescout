---
kind: entry
status: open
title: 'A-79: does a first page in place of 30 lines stop Opus 5.6 from reading source twice? run_command, old against page'
created: 2026-12-30
entry_kind: audit
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
status_since: 2026-12-30
---

**Artifact:** what `run_command` shows of a shell read of source that is over the inline limit. `old`: the first 20 and last 10 lines, at most 2,000 bytes. `page`: the first page up to the limit, `stdout_shown`, `stdout_total`, and the call for the rest. No served text differs: law 1 is in both arms.

**Why this row.** On Opus 5.6 in the field, 559 of 2,559 shell reads of source were cut, and after 270 of them (48%) the agent read the same lines again; after an uncut read it did so in 1.5% ([[quality/frictions/2026-12-30-run-command-cuts-a-sed-read-of-source-to-30-lines-and-the]]). A-77 and A-78 could not see this: their agents loaded `symbols`, `grep` and `read_file` through ToolSearch at the start, which 7 of 138 field agents do.

**Instrument (attached):** `run_ab.py` of A-78 with `--shell-start`: the prompt asks for `git log` and `git status` first, as most field sessions begin in the shell. `claude-opus-5-6`, real MCP server, native tools disallowed, the same field context in both arms. `reread.py` scores: a REPEAT is a read (`sed -n` range or `read_file` range) of which 60% or more of the lines were asked for by an earlier read of the same file in the run, with no edit of that file between them.

**Pilot** (without law 1, old behaviour, 12 runs, 5.54 USD): 17 shell reads, 10 cut, all 10 read again. With `--shell-start` alone, e1 had 2 cut reads in each run, as many as with all tools loaded at the start, for 70% of the cost; so the scored runs use it alone.

**Pre-registered rule (fixed before any scored run).** Tasks e1 and e6 (they read long ranges), 2 arms, 8 runs each: 32 runs, random order, cap 15 USD.
- DEAD INSTRUMENT if the `old` arm has fewer than 8 cut shell reads in its 16 runs, or more than 3 runs are not valid.
- Primary measure: REPEATS in a run, `page` minus `old`, mean over the two tasks; permutation inside each task (20,000 draws).
- PAGE HELPS iff the repeats fall by half or more and p < 0.05.
- PAGE COSTS, and the change does not ship as it is, iff the bytes of tool answers in a run rise by more than 10%, whatever the repeats do.
- Otherwise NO MEASURED EFFECT.
- Reported with no verdict: calls, model turns, cost, cut reads, uses of the named next call, and if each patch does what the task asks.

**Prediction:** PAGE HELPS, bytes within 5%. Confidence: medium; the pilot has only 10 cuts.

**Limits:** two tasks on one crate, short sessions, one model, tools loaded through ToolSearch (the field loads them at the start). In the field 35% of the cut reads had no second read: a page gives those up to 7 kB more, and these tasks may not show that cost.
