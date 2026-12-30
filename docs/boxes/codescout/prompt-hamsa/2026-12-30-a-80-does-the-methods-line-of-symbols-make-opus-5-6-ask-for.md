---
kind: entry
status: unobserved
title: 'A-80: does the methods line of symbols make Opus 5.6 ask for Type/method?'
closed: 2026-12-30
created: 2026-12-30
entry_kind: audit
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
- '2026-12-30 open -> unobserved codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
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

**Result (2026-12-30, 24 scored runs, all valid, 9.35 USD): DEAD INSTRUMENT.** 2 of 12 runs of `methods` and 4 of 12 of `none` asked for a type; the rule asks for 8 in each arm. So this row gives no verdict on the line. The prediction is not tested.

| | none | methods | methods - none |
|---|---|---|---|
| runs with a `Type/method` call | 0 of 12 | 0 of 12 | 0 |
| runs that asked for a type | 4 | 2 | |
| bytes of tool answers in a run | 49,975 | 52,107 | +4.3%, p = 0.32 |
| calls, USD in a run | 12.3, 0.39 | 11.2, 0.39 | |

The 2 runs that saw the line did not use its call. Both read ranges of the file next (709 and 623 lines; the 4 runs of `none` read 643 to 1,074). Two runs show nothing about the effect.

**The base rate moved, and the reason is not known.** On the same tasks 30 of 36 runs of A-78 asked for a type, two hours before; here 6 of 24 (Fisher p < 0.0001). The model ID, the version of the client, the context file and the task texts are the same, and the first three calls of the runs look the same. The binaries give the same `initialize` and `tools/list` answers, byte for byte. The one served sentence that changed ("for a shell read of source: its first page") reached at most 3 of the 24 runs before that choice, so it does not explain the change.

**Lesson for the next row.** A base rate from an earlier batch does not hold, not even on the same day. Compare only arms that run together, and run 4 to 6 control runs first: go on only if the behaviour under test appears in them.

## Closed

Dead instrument: 2 and 4 of 12 runs asked for a type, 8 needed. The field count of the friction decides, 14 days after the release.
