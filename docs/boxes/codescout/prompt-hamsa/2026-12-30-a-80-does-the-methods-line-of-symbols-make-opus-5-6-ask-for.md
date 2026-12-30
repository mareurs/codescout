---
kind: entry
status: open
title: 'A-80: does the methods line of symbols make Opus 5.6 ask for Type/method?'
created: 2026-12-30
entry_kind: audit
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
status_since: 2026-12-30
---

**Artifact:** the line that `symbols` adds to a type: `methods in this file: new 11-13, …; symbols(name="Foo/<method>", path="…", include_body=true)`. Arm `methods` has it. Arm `none` is the same commit without the one call that adds it. No other byte of the served text differs.

**Why this row.** On edit tasks Opus 5.6 asks `symbols` for a type, gets a struct with no methods, and then reads the file by ranges ([[quality/frictions/2026-12-30-symbols-on-a-type-name-returns-the-struct-body-and-does-not]]). In the 72 runs of A-78 it never asked for `Type/method`.

**Instrument (attached):** `run_ab.py` of A-79 with the field context and without `--shell-start`, because with that option no run of A-79 asked for a type. Tasks e1 and e6: in A-78, 30 of their 36 runs asked for a type. `methods.py` scores.

**Pre-registered rule (fixed before any run).** 2 arms, 2 tasks, 6 runs each: 24 runs, random order, cap 10 USD.
- DEAD INSTRUMENT if fewer than 8 of the 12 runs of either arm ask for a type, or more than 2 runs are not valid.
- Primary measure: runs with at least one `symbols` call for `Type/method`.
- METHODS LINE USED iff at least 5 more runs of `methods` than of `none` do so and Fisher p < 0.05 (5 of 12 against 0 of 12 gives 0.037).
- METHODS LINE COSTS iff the bytes of tool answers in a run rise by more than 10%, whatever the calls do.
- Otherwise NO MEASURED EFFECT.
- Reported with no verdict: source lines asked for by range after the type call, calls, turns, cost.

**Prediction:** METHODS LINE USED. Confidence: low. The line also gives the line numbers, so an agent can go on with `read_file` and a better range. Then the primary measure stays near 0 and the lines asked for by range fall.

**Limits:** two tasks on one crate, one model, tools loaded through ToolSearch. In the field few sessions load `symbols` at all, and this row does not measure that.
