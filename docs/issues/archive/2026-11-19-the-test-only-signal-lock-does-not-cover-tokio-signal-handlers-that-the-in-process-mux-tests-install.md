---
id: 989933ef811d5fe9
kind: bug
status: wontfix
title: 'BUG: the test-only signal lock does not cover the tokio signal handlers that the in-process mux tests install'
tags:
- cluster/unclassified
closed: 2026-11-19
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

Checked on 2026-11-19 by reading `src/lsp/client.rs`:
- Two tests call `in_process_mux`: `hover_follows_a_write_made_outside_codescout_through_the_mux` (line 4510) and `two_clients_on_one_mux_follow_a_write_made_outside_codescout` (line 4742). Each starts with `if !rust_analyzer_available() { return; }`, so they run the mux in process only where rust-analyzer is installed.
- Under `cargo nextest` (the gate) each test has its own process, so they never share a process with a `Forwarding` test. Under plain `cargo test` they share one.
- No test in the process sends a SIGTERM or SIGINT to the test process itself (the reviewer's grep of `kill`, `killpg` and `process_group` found none), so the handler that a `Forwarding` drop leaves in place changes no test result unless a signal comes from outside, for example Ctrl-C on `cargo test`.
- Not checked: whether tokio's registration survives a `Forwarding` drop that restores the older disposition. It matters only in the same outside-signal case.

## Fix

Not fixing, by the operator's decision on 2026-11-19. Reason: it needs plain `cargo test`, a rust-analyzer on the machine and a real signal from outside the process; the effect is limited to which handler sees that signal, and no test result changes (see `## Hypotheses tried`). Reopen if a test ever sends a signal to its own process while a `Forwarding` and an in-process mux are both alive.

## Tests added
N/A: not fixed.

## Workarounds
None needed so far: no failure is known.

## Resume

Closed as `wontfix`; the reopen trigger is in `## Fix`.

## References
- `src/cli/py/signals.rs` (`Forwarding::install`, `SERIAL`)
- `src/lsp/mux/process.rs:396-399`
- `src/lsp/client.rs:4709`
- bug `5e06d45c6cdb1d8b` (archived)
