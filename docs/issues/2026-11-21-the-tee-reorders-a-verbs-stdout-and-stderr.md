---
id: '49999707d5bc64c8'
kind: bug
status: open
title: through codescout box, a verb stdout and stderr lines arrive in a different order than the verb wrote them
tags:
- cluster/unclassified
opened: 2026-11-21
owner: marius
severity: low
---

# BUG: through codescout box, a verb stdout and stderr lines arrive in a different order than the verb wrote them

## Summary
`run_verb_with` pipes the verb's stdout and stderr and copies each through its own thread (`src/cli/tee.rs`). The two threads write to the caller independently. A verb that alternates the two streams, with a flush after each line, reaches a shared reader (`2>&1`) out of order.

## Class fit
Classes checked: `cluster/value-correct-in-a-frame-its-name-does-not-state` fails because no name states a frame; `cluster/transient-shared-state-lies-to-readers` fails because the order is not shared state that changes; `cluster/guard-narrower-than-its-name` fails because no guard is involved. Candidate class for a second instance: a new class, "a layer inserted between a process and its reader changes a property the reader relied on (order, buffering, `isatty`)". The sibling file `docs/issues/archive/2026-11-21-a-verbs-python-stdout-is-block-buffered-because-the-tee-makes-it-a-pipe.md` (fixed in `8408d0413`) is the second instance.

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
