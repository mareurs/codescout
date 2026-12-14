---
kind: entry
status: dropped
title: 'Box core part 1: Contract for frictions plan B Task 3'
closed: 2026-12-14
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

Row `call:box`, input `{"key": <key|null>, "verb": <verb|"open">, "args": [...]}` through `record_run`, `run_result` and `capped_args` (`src/usage/door.rs`). A help request is verb `help`, key the box key, args `[<verb>, ...rest]` without the help flag. A trailing `--json` is not in args. `check` with exit 1 is a success row. Script verbs write a `call:box` row since `8409a7be0` (frictions plan B Task 3): the test `a_script_verb_run_leaves_no_call_box_row` was removed and replaced by eight tests in `tests/cli_box.rs`. A failed run records `exit code N: <reason>`.

**Part of:** [[box-core-part-1-what-was-deferred-what-costs-what-2026-11-21]]

## Closed

Archived 2026-12-14 at the operator's word. The contract is implemented in src/usage/door.rs.
