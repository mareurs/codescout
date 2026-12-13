---
kind: entry
status: fixed
title: through codescout box, a verb stdout and stderr lines arrive in a different order than the verb wrote them
closed: 2026-12-13
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-13 open -> fixed codescout:e6dfda01-f5d2-404f-97ef-a5fa26fb08c3'
severity: low
status_since: 2026-12-13
---

## Summary
`run_verb_with` pipes the verb's stdout and stderr and copies each through its own thread (`src/cli/tee.rs`). The two threads write to the caller independently. A verb that alternates the two streams, with a flush after each line, reaches a shared reader (`2>&1`) out of order.

## Symptom (Effect)
Measured 2026-11-21 with the installed binary and a verb that writes `out<i>` to stdout and `err<i>` to stderr, in that order, for i in 0..299, flushing after each line:

```
order: lines 600 same-order-as-written-through-box: False | direct python: True
  first difference at line 2 got ['err1', 'err2', 'out1', 'out2'] want ['out1', 'err1', 'out2', 'err2']
```

All 600 lines arrive. Only their order differs. The same script run directly keeps the order.

## Reproduction
`codescout box l ordered 2>&1` in a fixture box whose `ordered.py` is:

```python
import sys
for i in range(300):
    print(f"out{i}", flush=True)
    print(f"err{i}", file=sys.stderr, flush=True)
```

The fixture is the one of `tests/cli_box.rs::fixture` with the verb added. The probe was `stream-probe.py` in the session scratchpad of 2026-11-21 (not kept). Commit: `ac236872e` plus the rebuilt binary.

## Environment
Linux, pipe as the caller's stdout (a subprocess with `2>&1` through `sh -c`). Not measured at a terminal.

## Root cause
Inferred from `src/cli/boxes/run_verb.rs:136` (`Tee::start` once for stdout and once for stderr, each its own thread) — the first difference shows interleaving between two readers; the exact scheduling is not measured.

## Evidence
The measurement above.

## Hypotheses tried
1. **Hypothesis:** a verb that writes both streams to one terminal shows them in order. **Test:** not run at a terminal. **Verdict:** deferred.

## Fix
Not started. A fix needs one ordered path for both streams, which a pipe pair cannot give; the cost of the fix is the cost of the tee (it exists to keep the tail of each stream for the usage row). Option: a pseudo-terminal, or accept and document the order.

## Tests added
N/A — not fixed.

## Workarounds
Read the two streams apart (`2>err.txt`).

## Resume
Decide whether order across the two streams is a property of the box contract. If yes, add a failing test in `tests/cli_box.rs` (`the_verbs_output_reaches_the_terminal_unchanged_in_both_streams` pins each stream, not their order).

## References
`src/cli/tee.rs`, `src/cli/boxes/run_verb.rs`; plan `docs/superpowers/plans/2026-11-21-frictions-box-usage-rows.md` (Task 2, Task 3 "Known costs").

## Closed

Fixed by option 1 of the entry (operator's choice, 2026-12-13), in 38ba63b8d (patch-id 3f88dd083bce). When the two sinks are one file, `launch` gives the verb one pipe for both streams and one tee: the sink is `Sink::Stderr`, or this process's stdout and stderr have the same device and inode (`stdout_and_stderr_are_one_file`, `src/cli/tee.rs`). `codescout py` (`run_script`) had its own stderr tee, a second reordering point, so it merges the same way unless its stdout is a terminal. Tests: `a_verb_that_alternates_its_streams_reaches_a_shared_pipe_in_the_order_it_wrote` (`tests/cli_box.rs`, red before: `out0, err0, err1, err2, ...`; 30 of 30 stress runs green) and the same for `py` in `tests/cli_py.rs` (red with the `py` fix disabled). Not covered: a terminal caller of `box` keeps two pipes (not measured, no pty); non-Unix keeps one pipe per stream. In the merged case `stdout_tail` and `stderr_tail` hold the same text; only `reason_of` reads them.
