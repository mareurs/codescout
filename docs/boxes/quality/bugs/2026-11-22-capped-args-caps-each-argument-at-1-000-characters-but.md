---
kind: entry
status: fixed
title: capped_args caps each argument at 1,000 characters, but nothing caps how many arguments a call:box or call:py row stores or what they hold
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
unverified: 'RESOLVED: the cause is the per-argument unit of the cap, read in the code and measured by a test with 50,000 arguments. Not run: a real call with many arguments on a rebuilt binary.'
---

## Summary
`capped_args` (`src/usage/door.rs:257`) cuts each argument of a run to 1,000 characters. It leaves the number of arguments and their content alone. A run with many arguments stores all of them in `usage.db`, and an argument that holds a secret is stored as typed.

## Symptom (Effect)
From the doc comment of `capped_args`: "so a verb given a 50 KB `--body` does not put 50 KB into `usage.db`". The row is bounded only by the operating system's limit on the arguments of one process (measured 2026-11-21: `getconf ARG_MAX` is 2097152 bytes). So one row can hold up to about 2 MiB of argument text, and more bytes than that when many short arguments are quoted and separated in JSON. Not run with such a call; read from the code.

## Reproduction
Not yet reproducible as a failure — best lead: `codescout box <key> <verb> $(seq 1 50000)` with a verb that ignores its arguments (about 340 KB of argument text, under `ARG_MAX`), then read the size of `input_json` of the new `call:box` row. Read from code at `ac236872e`: `capped_args` maps each argument and keeps all of them. Measured 2026-11-21: `grep -rn -E 'redact|ARG_CAP|INPUT_CAP' src/usage` finds only `ARG_CAP` in `src/usage/door.rs` (lines 189, 260, 261): no count cap and no redaction in the usage module.

## Environment
experiments at `ac236872e`.

## Root cause

`capped_args` (`src/usage/door.rs`) mapped every argument and kept all of them. The unit of its cap was the argument. Measured by a test that passed 50,000 short arguments and got 50,000 back.

## Evidence
The test `capped_args_cut_a_long_argument_and_keep_the_rest` (`src/usage/door.rs`) pins the per-argument cut and nothing else.

## Hypotheses tried
1. **Hypothesis:** a later layer truncates `input_json`. **Test:** the grep above. **Verdict:** rejected for `src/usage`; other crates not searched.

## Fix

`ARG_COUNT_CAP` is 64: a run of more arguments keeps the first 64 and one marker, `…and N more`. The number 64 is a choice made in this session, not a measured limit; change the constant to change it. Redaction of an argument that holds a secret is not part of this fix; it is the entry `a-run-argument-that-holds-a-secret-a-token-flag-a-key-value`.

## Tests added

`capped_args_keep_a_bounded_number_of_arguments_and_say_how_many_were_left_out` in `src/usage/door.rs`. A mutation that keeps one argument more fails it. `tests/result_caps.rs` accepts the new `cap-class` constant.

## Workarounds
None needed for normal use; a verb call has a handful of arguments.

## Resume

none for the count. The cap of 64 is open to the operator; the secret case has its own entry.

## References
`src/usage/door.rs`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md` (Task 3, "Known costs").

## Fix provenance

- **SHA:** `1425a3702` (`experiments`)
- **patch-id:** `b1bd7baa4439890968a6243325839ec5d135d16e`
