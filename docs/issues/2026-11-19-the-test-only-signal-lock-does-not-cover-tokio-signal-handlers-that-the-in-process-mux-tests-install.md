---
id: '7d2b4aa9f1bce56a'
kind: bug
status: open
title: 'BUG: the test-only signal lock does not cover the tokio signal handlers that the in-process mux tests install'
tags:
- cluster/unclassified
opened: 2026-11-19
---

# BUG: the test-only signal lock does not cover the tokio signal handlers that the in-process mux tests install

## Summary
The lock added for bug `5e06d45c6cdb1d8b` (fixed in `d16fefa41`, `eeae15076`) serializes `Forwarding` instances only. Other code in the same test process also installs handlers for SIGTERM and SIGINT: `mux::process::run` registers `tokio::signal` handlers, and lib tests in `src/lsp/client.rs` run it in process. A `Forwarding` that drops can then put back a disposition that is older than tokio's handler. Found by reading the code, in the review of that fix; no failing run is known. Not reproduced.

## Class fit
`cluster/unclassified`: the nearest class would be a test that shares process-wide state with other tests, and no closed-set class in `docs/trackers/issue-clusters/IC-*.md` was checked for this shape.

## Symptom (Effect)
None observed. Candidate effect: when a real SIGTERM or SIGINT reaches a test process in which a `Forwarding` and an in-process mux both exist, the handler that runs may not be the one the code under test expects.

## Reproduction
Not reproduced. What is verified by reading:
1. `src/lsp/mux/process.rs:396-399` installs `tokio::signal::unix::signal` for SIGTERM and SIGINT, in `event_loop`.
2. `src/lsp/client.rs:4709` (`in_process_mux`) runs `mux::process::run` inside the test process; its doc says a real rust-analyzer stands behind it.
3. `Forwarding::install` (`src/cli/py/signals.rs`) saves each previous disposition and `Drop` restores it. If `install` runs first and tokio registers later, the drop restores the older disposition over tokio's.

## Environment
Linux, `experiments` at `7076230f7`, 2026-11-19.

## Root cause
Unverified. The handler state for signals is one table per process, and two unrelated pieces of code write it. The lock in `signals.rs` covers only one of the two writers.

## Evidence
- `src/lsp/mux/process.rs:396-399` (tokio handlers).
- `src/lsp/client.rs:4709` (the in-process mux in a test).
- The review of `d16fefa41`, residual note.

## Hypotheses tried
None. Check first whether the `client.rs` tests that call `in_process_mux` run in the gate (they need rust-analyzer; they may be ignored or skipped there). If they never run beside the `cli::py` tests, this is not a real risk.

## Fix
None yet.

## Tests added
N/A: not fixed.

## Workarounds
None needed so far: no failure is known.

## Resume
1. Find which tests call `in_process_mux` and whether the gate runs them (`cargo nextest list` on the lib, filter `client::`).
2. If they run in the same process as `cli::py` tests under plain `cargo test`, try a run that mixes them with a real SIGTERM sent to the test process.
3. If neither happens, close this as not a real risk.

## References
- `src/cli/py/signals.rs` (`Forwarding::install`, `SERIAL`)
- `src/lsp/mux/process.rs:396-399`
- `src/lsp/client.rs:4709`
- bug `5e06d45c6cdb1d8b` (archived)
