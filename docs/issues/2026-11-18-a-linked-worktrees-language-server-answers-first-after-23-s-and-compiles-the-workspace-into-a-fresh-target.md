---
id: '47e51f455165c4ed'
kind: bug
status: open
title: 'BUG: the language server a linked worktree gets answers its first call after 23 s, and runs a full cargo check into a fresh target/ on top of 4 to 5 GB'
owners:
- marius
tags:
- cluster/unclassified
- lsp
- worktree
- performance
opened: 2026-11-18
severity: medium
unverified: The 23 s was one measurement on one worktree at load 54 with swap full. The probe rounds (two per arm, loads 39 to 70) cannot separate the options from load noise, and they stop at the first answer. The cost after the first answer is not measured. The telemetry rows mix calls from before and after the routing fix.
---

# BUG: the language server a linked worktree gets answers its first call after 23 s, and runs a full cargo check into a fresh target/ on top of 4 to 5 GB

## Summary

Since `64105b3e1`, a file under a linked worktree is served by a language server rooted at that worktree (`e0e36385bef18e11`). That server is expensive. The first answer from a new worktree server took 23.4 s, and a `rename` sent while it was still loading took 16.0 s. Calls to a loaded server take 0.2 to 0.3 s. Measured once on 2026-11-18, on one worktree, on a machine under heavy load.

## Class fit

No class in the part of the roster that was readable describes this cost, so the tag is the sanctioned escape hatch. It is a cost of a design choice more than a wrong value, and the roster was read only to line 500 of 936.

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

## Fix

N/A. Options, none tried:

- Turn check-on-save off for servers rooted at a worktree. Navigation does not need diagnostics.
- Start the server the first time a path under a worktree is seen, so the cold start is not paid by a user call.
- Bound the number of worktree servers. The pool allows 10 clients, at up to 5 GB each.

## Tests added

N/A.

## Workarounds

The first call to a new worktree is slow, the next ones are not. Removing a worktree you no longer use (`scripts/worktree-remove.sh`) frees its server.

## Resume

1. Experiment (a) is done, see Hypotheses tried: turning check-on-save off is not a measured win for the first answer. Do not ship it for speed on this evidence. It may still cut the CPU and disk cost after the answer; that was not measured.
2. Next measurement, if the cost still matters: sample CPU and the `target/` size of the server and its `cargo check` child for 5 minutes after the first answer, check-on-save on against off, on a quiet machine (load under 10). Repeat each arm at least three times.
3. Time the parts of `rename` (server request, scan, write) to explain the 16 s.
4. Decide among the options under Fix. Starting the server on first touch moves the wait but does not remove it. A bound on the number of servers addresses the memory cost, which no experiment here touched.
5. `ra_probe.py` lives in the scratchpad of session `22ef6ed8` and may be gone. It takes `ARM=prod|nocheck|min`, `REQ=refs`, `DID_OPEN=1`.

## References

- `docs/issues/2026-11-18-documentsymbol-is-null-for-a-file-in-a-linked-worktree-because-the-main-rust-analyzer-excludes-dot-worktrees.md` (`e0e36385bef18e11`)
- `docs/issues/2026-11-18-rename-and-references-sweep-the-project-root-so-an-edit-in-a-linked-worktree-meets-the-main-checkouts-copy-of-the-file.md` (`1e05f4a3bb804f98`)
- `src/lsp/init_options.rs`, `src/lsp/manager.rs`
