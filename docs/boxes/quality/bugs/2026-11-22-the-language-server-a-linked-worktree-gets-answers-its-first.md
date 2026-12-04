---
kind: entry
status: mitigated
title: the language server a linked worktree gets answers its first call after 23 s, and runs a full cargo check into a fresh target/ on top of 4 to 5 GB
closed: 2026-12-04
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-12-04 open -> mitigated codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
severity: medium
status_since: 2026-12-04
unverified: The 23 s was one measurement on one worktree at load 54 with swap full. The probe rounds (two per arm, loads 39 to 70) cannot separate the options from load noise, and they stop at the first answer. The cost after the first answer is not measured. The telemetry rows mix calls from before and after the routing fix.
---

## Summary

Since `64105b3e1`, a file under a linked worktree is served by a language server rooted at that worktree (`e0e36385bef18e11`). That server is expensive. The first answer from a new worktree server took 23.4 s, and a `rename` sent while it was still loading took 16.0 s. Calls to a loaded server take 0.2 to 0.3 s. Measured once on 2026-11-18, on one worktree, on a machine under heavy load.

## Symptom (Effect)

Timings from this session's transcript, a scratch worktree at `b5fb604f2`, main project active:

- First `references` on a file of the new worktree: 23.4 s (the server did not exist before the call).
- `edit_code(action="rename")` 50 to 66 s after the server started: 16.0 s.
- Second `references`: 2.4 s.
- Three `references` calls through a fresh MCP client once the server was loaded: 1.5 s, 0.3 s, 0.2 s.

The server 96 s after it started:

- rust-analyzer at 80% CPU and 5.0 GB RSS.
- Its child `cargo check --workspace --message-format=json --manifest-path <worktree>/Cargo.toml --keep-going --all-targets`, with two `rustc` at about 90% CPU (1.5 GB and 2.3 GB) compiling `tree-sitter-*` grammars.
- The worktree's own `target/` at 1.2 GB.

The machine at the same time: load average 54.5, swap 49151 of 49151 MB used, 15 GB available, five rust-analyzer processes of 3.7 to 5.7 GB.

Telemetry in `.codescout/usage.db`, last three days, calls whose `input_json` names `.worktrees/` against the rest: `symbols` 1541 calls, average 907 ms, 120 over 5 s, against 483 calls, 438 ms, 11 over 5 s; `references` 19 calls, average 9.5 s, 7 over 5 s. These rows mix calls from before the routing fix (each waited the full 5 s `null` budget) and after it.

## Reproduction

1/1. Create a linked worktree under `.worktrees/`, with the main project active and a binary that holds `64105b3e1`, and call `references` on a file in it. Time the call, then call again.

## Environment

Linux, 128 GB RAM, 49 GB swap (full), `target/release/codescout` built 2026-11-18 14:00, rust-analyzer from toolchain `1.99.1`. Codescout sends rust-analyzer only `files.excludeDirs` (`src/lsp/init_options.rs`), so check-on-save, build scripts and proc-macros are at their defaults.

## Root cause

Established: rust-analyzer's own `cargo check` child compiles the whole workspace, all targets, into a fresh `target/` inside the worktree, which is what the process command line shows.

Not established: how the 23 s splits between that compile, rust-analyzer's own indexing, CPU contention (load 54) and swap. Not established either that the compile delays the first answer rather than only competing for CPU.

## Evidence

- The transcript timings above (`tx_times.py` over the session file, 2026-11-18 12:01 to 12:03 UTC).
- `ps`, `du` and `uptime` readings at 14:02:59 local.
- The process list printed by `scripts/worktree-remove.sh` when the scratch worktree was removed (nine holders, including the `cargo check` line).
- An earlier standalone probe with check-on-save, build scripts and proc-macros turned off answered `documentSymbol` after 5.2 s. That is a different request, so it is a hint and not a comparison.

## Hypotheses tried

Probe: `ra_probe.py` (stdio client, `didOpen` of `src/util/path_security.rs`, then `textDocument/references` on `lsp_root_for` every 5 s until a non-empty answer) on three fresh worktrees of `f22838a1e`, `target/` removed before each round, one rust-analyzer at a time, 2026-11-18 15:26 to 15:30. Arms: `prod` (only `excludeDirs`, what codescout sends), `nocheck` (`checkOnSave` off), `min` (`checkOnSave`, build scripts and proc-macros off).

| Arm | Round 1 (order min, nocheck, prod; load 39 to 52) | Round 2 (order prod, nocheck, min; load 61 to 70) |
|---|---|---|
| `prod` | 35.3 s | 30.3 s |
| `nocheck` | 28.6 s | 35.3 s |
| `min` | 17.3 s | 32.2 s |

- H1, check-on-save delays the first answer: not supported. `prod` minus `nocheck` is +6.7 s in round 1 and -5.0 s in round 2.
- H2, the load decides: consistent with the data. The same arm moved by up to 15 s between rounds (`min`), more than the gap between arms in round 2.
- H3, build scripts and proc-macros are part of the wait: weak support. `min` was 11 s faster in round 1 and 3 s slower in round 2. The `nocheck` and `prod` arms wrote 554 to 592 MB into `target/` before answering; `min` wrote none.
- A first probe that asked `documentSymbol` instead of `references` answered in 0.2 s in all three arms. A single-file request does not wait for the workspace, so it says nothing about this cost.
- Not measured: what rust-analyzer and its `cargo check` child cost after the first answer (the probe stopped there), and the codescout path itself (the run used the probe, not `references` through the MCP server).


Repeat on a quiet start (2026-11-18 15:36 to 15:40, load 7.4 at the first run, then 24 to 39 because the probes themselves load the machine; three runs per arm, rotated order, `target/` cleared before each run):

| Arm | Run 1 | Run 2 | Run 3 | Mean |
|---|---|---|---|---|
| `prod` | 22.8 s | 25.1 s | 27.5 s | 25.1 s |
| `nocheck` | 22.9 s | 27.7 s | 23.6 s | 24.7 s |
| `min` | 16.5 s | 16.3 s | 17.1 s | 16.6 s |

- Check-on-save: no effect on the time to the first answer (`prod` 25.1 s against `nocheck` 24.7 s, ranges overlap). H1 is refuted for the first answer.
- Build scripts and proc-macros: `min` is about 8 s faster in every run and its three runs do not overlap with the other two arms. They account for roughly a third of the wait. Turning them off would also hide code that macros and build scripts generate from `references`; that cost was not measured, so it is not a recommendation.
- The rest, about 16.6 s, is rust-analyzer's own load of this workspace. No option tried removes it.
- The earlier round-2 figure for `min` (32.2 s) was load noise.

Parts of `rename` (the 16 s in the first measurement): `rename_probe.py` polled `textDocument/rename` every 0.5 s on a fresh worktree, `didOpen` first, load 23. The server answered `-32602 "No references found at position"` within 0.01 s for the first 5 s, then one request sent at t = 6.3 s was held for 17.25 s and returned 10 edits. So the 16 s is rust-analyzer holding the request until the workspace is loaded. It is not codescout overhead. In the first seconds the server answers with a fast `-32602`, which `is_retryable_lsp_error` (`src/lsp/client.rs:144`) does not retry. What codescout shows the caller for that error: live check 2026-11-18 with the 18:50 binary (first `edit_code rename` in a fresh linked worktree, server 9 s old, two identical calls): both returned `LSP error (code -32602): No references found at position` plus the hint from `fbb6365a7` (a loading server, a wrong position). The same call 64 s after the server start succeeded (1 file, 2 edits).

## Fix

N/A. Options, none tried:

- Turn check-on-save off for servers rooted at a worktree. Navigation does not need diagnostics.
- Start the server the first time a path under a worktree is seen, so the cold start is not paid by a user call.
- Bound the number of worktree servers. The pool allows 10 clients, at up to 5 GB each.


Done 2026-11-18, commit `27af4712c`: `rust` is on `PREWARM_LANGUAGES`, so activation, a project-id switch and server start pre-warm rust-analyzer for the activated root. This moves the first-call wait off the first call. It does not remove the load, and it does not cover a linked-worktree server that the main project reaches only by a call (activating the worktree itself does warm it). Gate: green except one failure caused by a peer's uncommitted archive move, see the memory `lsp-worktree-routing-state-20261118`. Not measured live: the first `references` after a Rust activation with this binary.


Live check of `27af4712c` (2026-11-18 16:54 to 17:00; binary `target/release/codescout` built 16:53:58; `mcp_call.py` starts `codescout start` in a fresh worktree, then asks `references` on `lsp_root_for`):

- The pre-warm starts the server before any call. In a fresh worktree with no `project.toml` (the file is gitignored), `lsp_events` holds `rust | new_session | 14:58:05` one second after launch, and the Rust mux process was 5 s old at the first sample, 44 s before the first call.
- First `references` on a quiet machine, paired: no delay 25.1 s (load 17 at start); first call 45 s after start 9.9 s (load 25 at start), with `first_response_ms` 9746 recorded for it. The second call took 0.2 to 0.3 s in both. So the pre-warm removed about 15 s of the first-call wait.
- About 10 s remained on the first `references` 45 s after the start. Correction of what this file first said (that it was "the first query itself"): the data does not show that. A cold rust-analyzer on a fresh worktree went through these phases (probe `first_query_probe.py`, four starts with the first `references` at T = 20, 40, 60 and 80 s, 17:05 to 17:09, load 21 to 94 because of other sessions): a crate graph and roots scan within 2 s; `Building compile-time-deps` (build scripts and proc-macros into a fresh `target/`) ending at 38 to 44 s; a second roots scan; `Indexing` ending at 52 to 62 s; then `cargo check` starting. Asked before `Indexing` ended, the server answered fast with an empty result (T = 40: 4.0 s, no locations; T = 60: 1.8 s, no locations). So at the 45 s mark the server was still loading, and the ~10 s was the rest of that load. The first query on an idle server was then measured (`first_query_probe.py` with `READY=1`, 17:15 to 17:18, load 57 at the start and 42 when ready, one run): `Indexing` ended at 53.2 s, `cargo check` ended at 162.1 s (about 109 s of check-on-save after the load), the server counted as idle at 176.7 s, and then the first `references` took 4.48 s (10 locations) and the second 0.02 s. So a first query costs about 4.5 s at that load even on an idle server. Not known: whether a first `references` on a different symbol is cheap after this one (that decides if a warm-up query at pre-warm time can pay for it), the figure on a quiet machine, and the cost of the 109 s `cargo check` to other sessions. The startup is slower in a fresh worktree because of the cold `target/`; the main checkout has a warm one.
- One pair only. The two earlier runs (28.7 s with no delay, 24.3 s with a 45 s delay) ran at load 62 and do not separate the arms.
- Main-checkout check: after `/mcp`, `lsp_events` shows rust, kotlin and java started in the same 4 s at server start. The `references` that followed took 251 ms, but a Rust mux of this workspace was already running for another session, so it proves nothing about the benefit.


`call_graph` on a cold server (2026-11-18 18:03, load 58, fresh worktree, `docs/boxes/quality/probes/files/2026-11-26-how-long-does-a-cold-rust-analyzer-take-to-answer-its-first/probe-mcp-call.py`, seven calls 8 s apart, callers of `lsp_root_for`): the first call hit the 60 s tool timeout (`isError`, "Increase tool_timeout_secs"); calls 2 and 3 took 40.8 s and 37.0 s and returned 9 callers by tree-sitter; calls 4 to 7 took 5.6 s each with the same 9. A silent `0 edges` while the server loads, which I had seen once, did not reproduce, and an empty adjacency is never cached (`EdgeCache::store_resolution` returns early on an empty set). One run at high load. The cause of the 60 s is read from code and not measured: `uses_cold_start_retry_budget` in `src/lsp/client.rs` excludes only `workspace/symbol` from the long cold-start retry budget, and a comment there says that budget blows the 60 s tool limit. The early `rename` refusal is fixed separately in `fbb6365a7`. **The `call_graph` timeout recurred** on 2026-11-19 09:00 (binary of 08:55; load 34 to 48 with a spike to 68 at the end; 19 GB free; fresh worktree; same call; seven calls 8 s apart): call 1 hit the 60 s tool timeout again (server log: `LSP initialized in 157ms`, then `Tool 'call_graph' timed out after 60s`); calls 2 and 3 took 41.0 s and 40.7 s and returned 9 callers marked `ts`; calls 4 to 7 took 5.6, 6.0, 5.6 and 5.6 s. It recurs at a lower load than the first run (58), so it is not a one-off. Read in code: `prepare_call_hierarchy` sends a plain `request`, which retries only -32800 and -32801 (delay 3 s times the attempt number, 30 s per attempt, 10 retries on Linux); `request_until_answered`, which re-asks a `null` while the server reports progress, is used only by `documentSymbol` and `references`. NOT shown: which request takes the 40 s of calls 2 and 3, because the server log is at `info` level. Done 2026-11-19 09:43: the same run with debug logging showed call 1 cut by the tool timeout while `callHierarchy/incomingCalls` was in its cold-start retry (retry 2 of 10), and `call_graph` has no bound like the one `references` has. Filed as bug `7bb565987d2f25c7`.

Pre-warm checked again on 2026-11-19 08:57 with the binary built at 08:55, on a quiet machine (one run; load 8 rising to 17; 41 GB free): a fresh worktree as the project, no `target/`, 45 s before the first call. The rust mux of that worktree existed 2 s after launch, and its `cargo check` ran from 3 s to somewhere before 40 s, so the server started before any call. The first `references` (`lsp_root_for`) took 7.6 s and returned 10 references in 6 files; the second took 0.2 s. `lsp_events` held one row, `rust|new_session`, `first_response_ms` 7445. Not measured: a no-delay arm on this binary (so no pair), a second symbol, and what the 7.6 s consists of.

## Tests added

N/A.

## Workarounds

The first call to a new worktree is slow, the next ones are not. Removing a worktree you no longer use (`scripts/worktree-remove.sh`) frees its server.

## Resume

1. Done (see Hypotheses tried): check-on-save off gives no gain for the first answer; build scripts and proc-macros are about 8 s of about 25 s; the rest is rust-analyzer's own load; the 16 s of `rename` is the server holding the request.
2. Not measured: the CPU, memory and `target/` cost of the server and its `cargo check` child after the first answer (check-on-save on against off). What codescout shows the caller for the fast `-32602` of `rename` is now checked (see the `rename` paragraph in the section "Hypotheses tried").
3. Decide among the options under Fix. On this evidence: check-on-save off is not justified by the first-answer time. Starting the server on first touch moves the wait, it does not remove it. A bound on the number of servers addresses the memory cost, which no experiment here touched.
4. A probe that SIGKILLs rust-analyzer leaves its `cargo check` child running. Stop it with `scripts/worktree-remove.sh --stop <worktree>` before removing the worktree.
5. `ra_probe.py` (`ARM=prod|nocheck|min`, `REQ=refs`, `DID_OPEN=1`) and `rename_probe.py` (ROOT FILE) are in the scratchpad of session `22ef6ed8` and may be gone.

## References

- `docs/issues/archive/2026-11-18-documentsymbol-is-null-for-a-file-in-a-linked-worktree-because-the-main-rust-analyzer-excludes-dot-worktrees.md` (`e0e36385bef18e11`)
- `docs/issues/archive/2026-11-18-rename-and-references-sweep-the-project-root-so-an-edit-in-a-linked-worktree-meets-the-main-checkouts-copy-of-the-file.md` (`1e05f4a3bb804f98`)
- `src/lsp/init_options.rs`, `src/lsp/manager.rs`

## Closed

Mitigated by 27af4712c: rust-analyzer is pre-warmed at activation, which cut the first-call wait from about 25 s to 8-10 s. The rest is rust-analyzer's own workspace load (about 16 s); check-on-save off gives no first-answer gain. Remaining idea (a cap on worktree servers) is filed as its own entry.
