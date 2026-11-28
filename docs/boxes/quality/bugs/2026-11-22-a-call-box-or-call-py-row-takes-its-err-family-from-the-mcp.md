---
kind: entry
status: fixed
title: a call:box or call:py row takes its err_family from the MCP error classifier, which reads the text of a script failure
closed: 2026-11-28
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: low
status_since: 2026-11-28
unverified: The chain is read from code (src/usage/door.rs:149, src/usage/db.rs:1172), not run end to end with a Python FileNotFoundError.
---

## Summary
Every door row (`call:<tool>`) gets its `err_family` from `normalize_err_family`, a classifier of MCP tool error text. A `call:box` or `call:py` row holds the reason of a script (`exit code N: <last stderr lines>`). The classifier reads that text as if a tool wrote it. A Python `FileNotFoundError` becomes `path_not_found`. Probes that count rows by family then count script failures as tool failures.

## Symptom (Effect)
A `call:box` row whose reason holds `No such file or directory` carries `err_family = path_not_found`. The row of a refusal such as `NOT DONE — bad arguments` carries no family, so the column is filled by the accident of the script's wording.

## Reproduction
Inferred from code, not run end to end with a Python script: a verb whose script raises `FileNotFoundError` leaves `exit code 1: ... No such file or directory`. `src/usage/door.rs:149` (`record_call`) calls `db::normalize_err_family(tool, m)` for every door row. `src/usage/db.rs:1172` maps the text to `path_not_found`. Measured 2026-11-21: row 395529 (`call:box`, exit 2, `NOT DONE`) has `err_family` NULL, so the column is filled only when the text matches a rule.

## Environment
experiments at `ac236872e`, Linux, codescout CLI (`codescout box`, `codescout py`).

## Root cause
Inferred from `src/usage/door.rs:149` and `src/usage/db.rs:870` — not measured with a script failure. `normalize_err_family(tool_name, msg)` has no rule for the door tools `box` and `py`, so their text meets rules written for MCP errors. `scripts/measure_buffer_misuse.py` counts every row by family.

## Evidence
Code citations above. Row 395529 shows the NULL case.

## Hypotheses tried
1. **Hypothesis:** the `open_db` backfill classifies these rows too. **Test:** read `src/usage/db.rs:1506`, which calls `normalize_err_family(door::underlying_tool(&tool_name), &msg)`. **Verdict:** confirmed from code, not run.

## Fix
Not started. Options: give `box` and `py` an explicit `None` (or a `script_failure` family) before the substring rules, and pin it with a test that feeds `No such file or directory` under tool `box`.

## Tests added
N/A — not fixed.

## Workarounds
Probes that count families should leave out `call:box` and `call:py`.

## Resume
Add a failing test in `src/usage/db.rs` (`normalize_err_family("box", "exit code 1: No such file or directory")` must not be `path_not_found`), then add the early return in `normalize_err_family`.

## References
Plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md`; commits `8409a7be0`, `91b100a40`.

## Closed

Fixed in b1fafe8ed (patch-id c7a72dc1e85c) on experiments, reviewed by an Opus reviewer and green in the gate: All three items are fixed in one commit. (1) and (2): the three timing tests no longer use fixed wall-clock bounds. The two checkpoint tests set the door's busy timeout to 5 s and assert under 2 s. The door test asserts under 4 s. (3): normalize_err_family returns None for tool box and py, so a scri
