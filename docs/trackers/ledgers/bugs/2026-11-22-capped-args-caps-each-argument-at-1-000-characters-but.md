---
kind: entry
status: open
title: capped_args caps each argument at 1,000 characters, but nothing caps how many arguments a call:box or call:py row stores or what they hold
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: low
status_since: 2026-11-22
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
Read from `src/usage/door.rs:257-269`: `args.iter().map(...).collect()`. The unit of the cap is the argument. Nothing downstream in `src/usage` bounds the row (see the grep above). Not measured with a large call.

## Evidence
The test `capped_args_cut_a_long_argument_and_keep_the_rest` (`src/usage/door.rs`) pins the per-argument cut and nothing else.

## Hypotheses tried
1. **Hypothesis:** a later layer truncates `input_json`. **Test:** the grep above. **Verdict:** rejected for `src/usage`; other crates not searched.

## Fix
Not started. Options: cap the number of arguments and say how many were left out (`…and 4,990 more`), and decide whether a flag such as `--token` or a `KEY=value` argument needs redaction. Redaction is a separate decision: the `call:doc` rows hold their input as typed too.

## Tests added
N/A — not fixed.

## Workarounds
None needed for normal use; a verb call has a handful of arguments.

## Resume
Write a failing test: `capped_args` of 50,000 short arguments must return at most N entries plus a marker. Then decide N with the operator.

## References
`src/usage/door.rs`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md` (Task 3, "Known costs").
