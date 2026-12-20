---
kind: entry
status: landed
title: 'codescout aborts (SIGABRT, core dump) when a thread that outlives the runtime polls a tokio timer: panic=abort turns tokio time/entry.rs:602 into a process kill'
created: 2026-12-20
entry_kind: bug
log:
- '2026-12-20 landed created codescout:efe9e4c6-e149-4841-bca8-37df01d29fd8'
severity: high
status_since: 2026-12-20
anchors:
- src/main.rs sha256:bf2652e962225281dacf40522bc4b9069ef32c85cb7cf9e01fac951bbea6422e
- src/concept_search/attach.rs sha256:1200998c9df6b8dff62320157f1fa8d0755a71c421d0ab833b8938569e67339f
---

## Reproduction

Observed 2026-12-19 22:23 to 2026-12-20 19:44 on one machine: 11 `SIGABRT` cores of `codescout` (`coredumpctl list`). The kernel log has no OOM kill (only the suspend/resume "OOM killer disabled/enabled" lines), so the process aborts itself.

Eight of the eleven cores match a line of `.codescout/crash.log` by epoch, to the second (the epoch is in the core file name `...<epoch>000000.zst` and in the log line). Seven of the eight are the same panic:

```
panicked at tokio-1.50.0/src/runtime/time/entry.rs:602:9:
A Tokio 1.x context was found, but it is being shutdown.
```

The overseer project's `crash.log` holds more than 20 of the same line over several days. `[profile.release]` has `panic = "abort"` (Cargo.toml), so a panic on any thread kills the whole process; the cores were stripped, so they could not name the function.

Mechanism, reproduced in isolation (scratch crate, tokio =1.50.0, `panic = "abort"`, same `main()` shape as `src/main.rs`): a `spawn_blocking` task runs `Handle::block_on(fut)`, the caller gives up, `runtime.block_on` returns, `runtime.shutdown_timeout(2s)` runs while the blocking future still runs, and the future then awaits `tokio::time::sleep`. Result: the same file, line and message, thread `tokio-rt-worker`, exit 134. Control (the caller awaits the task): clean exit. The thread name does not tell a worker from a blocking-pool thread (both use `tokio-rt-worker`).

Candidate sites that run a future through `Handle::block_on` inside `spawn_blocking`: `concept_search::attach::run_with_timeout` (its doc says a timed-out search "is not cancelled; it finishes on its thread") and `CodeScoutServer::record_refusal_row` (`src/server.rs`). `spawn_blocking` is also used in `qdrant.rs`, `derived_vectors.rs` and `semantic_search.rs`; I did not check them.

## Fix and verification

Fix commit `043bd240d` (isolate spawn_blocking block_on runtimes) gives the two sites above their own `current_thread` runtime. NOT verified: I did not build it separately or reproduce the crash before and after, and the other `spawn_blocking` sites are unchanged.

Evidence for the next look: `fd1ae9eac` makes the panic hook write `thread=<name> shutdown_started=<bool>` and a backtrace to `crash.log`, and the release profile keeps the symbol table (`strip = "debuginfo"`). The release binary built at 2026-12-20 21:05 contains it. After the next abort: `shutdown_started=true` with a `BlockingTask` frame names a leak that B1 missed; `shutdown_started=false` means a cause in the middle of a session. The hook has been unit-tested for its format only, not exercised on a real panic. Close this entry only when a session that ran the new binary for a day aborts no more.

Related friction entries: 2026-12-20-codescout-writes-a-panic-to-codescout-crash-log-at-process, 2026-12-20-codescout-panics-at-shutdown-tokio-1-50-0-time-entry-rs-602.
