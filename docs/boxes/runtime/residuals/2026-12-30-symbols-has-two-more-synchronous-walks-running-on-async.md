---
kind: entry
status: done
title: symbols has two more synchronous walks running on async tokio workers (library search and directory walk)
closed: 2026-12-30
created: 2026-12-30
direction: code-mode
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:706a30f4-a40c-400a-a71f-f1c440e28959'
- '2026-12-30 edited:claimed_by codescout:706a30f4-a40c-400a-a71f-f1c440e28959'
source: grep-missing-path-and-symbols-timeout
status_since: 2026-12-30
---

Identified during `d7e3c0f64` (`grep-missing-path-and-symbols-timeout`), read and not measured yet: two other synchronous walks in `src/tools/symbol/symbols.rs` (library search and directory walk) still run directly on async tokio worker threads.

**Next step:** Measure their latency and worker-stall duration on a large repository/library set, then wrap them with `run_blocking_until_dropped` if they exceed a few milliseconds.

## Now

**Measured 2026-12-30 (`usage.db`, 30 days):** Beyond the two remaining unmeasured synchronous walks in `symbols` (library search and directory walk), **`grep`'s filesystem walk also runs synchronously on the async tokio worker** and cannot stop when a call is cancelled: **634 of 13,556 `grep` calls took over 1 s (longest 23 s)**.

**Next step:** Route `grep`'s walk (and, if measured above a few ms, `symbols`'s directory and library walks) through `run_blocking_until_dropped` with cooperative cancellation on drop/timeout.

## Closed

Fixed in 82ffe016f and 8c01c13d7.

- The walks of `grep` (both modes, with the read, the match and the symbol lookup), the directory walk and the library scan of `symbols` run in `tools::blocking::run_blocking_until_dropped`. Each takes its entries from `next_entry`, which ends once the call is dropped.
- `completeness_cause::record` is a task-local, so it stays on the caller's task.

Measured 2026-12-30 with a temporary test, on a runtime with one async worker: a scan of `~/.cargo/registry/src` as a library, for a name that nothing holds. The number is the longest gap of a 1 ms ticker on that worker, on a machine that also ran other builds.

| library | before | after |
|---|---|---|
| the whole registry (31,621 files) | 13.1 s | 16 ms |
| `tokio-1.50.0` | 1.46 s | 3 ms |

The walk alone, by `rg -j1 --files`: 26 to 92 ms for this repository, 41 to 153 ms for the registry.

Still on the async worker: [[2026-12-30-the-glob-walk-and-the-directory-overview-of-symbols-still]].
