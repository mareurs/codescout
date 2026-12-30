---
kind: entry
status: fixed-verified
title: 'symbols: the 5 s limit of the pointer search after a zero under a path does not cut its synchronous parts'
closed: 2026-12-30
created: 2026-12-30
entry_kind: friction
friction_kind: other
log:
- '2026-12-30 inbox created codescout:a5df1763-2b2a-4ecd-a477-eb4ca3bf4205'
- '2026-12-30 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: a5df1763-2b2a-4ecd-a477-eb4ca3bf4205
severity: low
status_since: 2026-12-30
tool: symbols
---

Read in the code on 2026-12-30, latency not measured. `found_elsewhere` (src/tools/symbol/symbols.rs) wraps `search_project_symbols` in `tokio::time::timeout(FOUND_ELSEWHERE_TIMEOUT, ..)`. A timeout acts only where the future yields. Two parts of that search have no await: the `ignore::WalkBuilder` walk of the root, and the last tree-sitter loop, which reads every accepted file and parses those that hold the name. On a large tree a zero can therefore take longer than 5 s, and it holds a runtime worker for that time. Check first: time a zero under a path on the largest indexed repository. If it passes 5 s, test a deadline inside both loops, or run them with `spawn_blocking`.

## Now

**Fixed on `experiments` (branch `grep-missing-path-and-symbols-timeout`, commit `d7e3c0f64`), awaiting live install verification:** Both synchronous phases of `found_elsewhere` (the `WalkBuilder` walk and the tree-sitter parse pass) now run on a blocking thread with a per-entry/file `CancellationToken` cancelled on timeout/drop, and `search_files` awaits its text read. Measured on 18,845 source files (debug build): total time dropped from 92.4 s to 5.01 s and longest tokio worker stall dropped from 92.4 s to 0.07–0.11 s.

## Closed

Live-verified on installed release build 0258a2f00 (includes d7e3c0f64): symbols(name="WalkClock", path="src/cli/boxes/batch.rs") and symbols(name="NonExistentWave6SymbolZzz", path="src/cli/boxes") run found_elsewhere via run_blocking_until_dropped within the 5 s bound and return cleanly.
