---
kind: entry
status: fixed
title: 'codescout aborts (SIGABRT, core dump) when a thread that outlives the runtime polls a tokio timer: panic=abort turns tokio time/entry.rs:602 into a process kill'
anchors:
- src/main.rs sha256:bf2652e962225281dacf40522bc4b9069ef32c85cb7cf9e01fac951bbea6422e
- src/concept_search/attach.rs sha256:1200998c9df6b8dff62320157f1fa8d0755a71c421d0ab833b8938569e67339f
closed: 2026-12-23
created: 2026-12-20
entry_kind: bug
log:
- '2026-12-20 landed created codescout:efe9e4c6-e149-4841-bca8-37df01d29fd8'
- '2026-12-23 landed -> fixed codescout:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
severity: high
status_since: 2026-12-23
---

## Reproduction

Observed 2026-12-19 22:23 to 2026-12-20 19:44 on one machine: 11 `SIGABRT` cores of `codescout` (`coredumpctl list`). The kernel log has no OOM kill (only the suspend/resume "OOM killer disabled/enabled" lines), so the process aborts itself.

Eight of the eleven cores match a line of `.codescout/crash.log` by epoch, to the second (the epoch is in the core file name `...<epoch>000000.zst` and in the log line). Seven of the eight are the same panic:

```
panicked at tokio-1.50.0/src/runtime/time/entry.rs:602:9:
A Tokio 1.x context was found, but it is being shutdown.
```

Another project's `crash.log` holds more than 20 of the same line over several days. `[profile.release]` has `panic = "abort"` (Cargo.toml), so a panic on any thread kills the whole process; the cores were stripped, so they could not name the function.

Mechanism, reproduced in isolation (scratch crate, tokio =1.50.0, `panic = "abort"`, same `main()` shape as `src/main.rs`): a `spawn_blocking` task runs `Handle::block_on(fut)`, the caller gives up, `runtime.block_on` returns, `runtime.shutdown_timeout(2s)` runs while the blocking future still runs, and the future then awaits `tokio::time::sleep`. Result: the same file, line and message, thread `tokio-rt-worker`, exit 134. Control (the caller awaits the task): clean exit. The thread name does not tell a worker from a blocking-pool thread (both use `tokio-rt-worker`).

Candidate sites that run a future through `Handle::block_on` inside `spawn_blocking`: `concept_search::attach::run_with_timeout` (its doc says a timed-out search "is not cancelled; it finishes on its thread") and `CodeScoutServer::record_refusal_row` (`src/server.rs`). `spawn_blocking` is also used in `qdrant.rs`, `derived_vectors.rs` and `semantic_search.rs`; I did not check them.

## Fix and verification

Fix commit `043bd240d` (isolate spawn_blocking block_on runtimes) gives the two sites above their own `current_thread` runtime. NOT verified: I did not build it separately or reproduce the crash before and after, and the other `spawn_blocking` sites are unchanged.

Evidence for the next look: `fd1ae9eac` makes the panic hook write `thread=<name> shutdown_started=<bool>` and a backtrace to `crash.log`, and the release profile keeps the symbol table (`strip = "debuginfo"`). The release binary built at 2026-12-20 21:05 contains it. After the next abort: `shutdown_started=true` with a `BlockingTask` frame names a leak that B1 missed; `shutdown_started=false` means a cause in the middle of a session. The hook was exercised on a real panic on 2026-12-21 00:17 EET with the 21:05 release binary (see the closed-pipe bug 2026-12-20-a-cli-command-that-prints-to-a-closed-pipe-panics-on-the): the line holds `thread=main shutdown_started=false` and a backtrace with function names, so the record format and the symbol table work end to end. A tokio shutdown panic has not been seen with it yet. Close this entry only when a session that ran the new binary for a day aborts no more.

## Review of 043bd240d and audit of the other sites (2026-12-20)

An Opus subagent reviewed the commit and a Sonnet subagent audited every non-test `block_on`, `Handle::current`, `block_in_place` and `spawn_blocking` under src/ and crates/. I re-checked the items marked "checked by me".

- The commit is sufficient for its two sites. Reviewer experiments (scratch crate in /tmp/b1-review, tokio =1.50.0): the pre-fix shape with a timer registered across the outer shutdown aborts (exit 134, entry.rs:602); the private-runtime shape exits 0 both when the future finishes after the outer shutdown and when a 10 s private sleep spans it. The new test fails on a revert (0 of 20 pass) and passes with the fix (20 of 20). Nothing on the search path or the refusal-row path is bound to the outer runtime (no shared client, stored Handle or `tokio::spawn`).
- NOT covered, a third site: src/librarian/tools/audit_doc_refs/resolver.rs:718-719 runs `tokio::task::block_in_place(|| handle.block_on(fut))` with the OUTER handle; the timers that matter are inside `client.document_symbols`: `LspClient::request` sleeps `tokio::time::sleep(delay)` between retries (src/lsp/client.rs, 300 ms x N warm, 3 s x N in the cold-start window), and `request_with_timeout` awaits `tokio::time::timeout(timeout, rx)` whose sender sits in the client's shared `pending` map, so the channel stays open after the reader task is dropped. `client_within_budget` (src/lsp/mod.rs:134) is NOT such a timer: its `timeout` wraps a `JoinHandle` that resolves with an error when the runtime stops, and `timeout` polls that first and returns without touching its timer. A first test built on a mock that never starts the client passed on the unfixed code for that reason. Production reaches it: audit_doc_refs/mod.rs:567 passes `lsp: Some(ctx.lsp.clone())` (checked by me). The mechanism is reproduced: a spawned task doing `block_in_place` + `Handle::block_on` over a timer, the main `block_on` returns, then `shutdown_timeout(2s)`, aborts with the same panic (scratch crate bin `bip`, exit 134; checked by me). That production hits it is NOT observed: it needs an audit_doc_refs call with a cold or slow LSP still running when the server exits.
- Gaps in the commit: (1) the test does not catch removing `rt.shutdown_background()` or replacing it by `drop(rt)`; a private runtime dropped while a `spawn_blocking` task hangs blocks the closure for the whole hang (3.0 s against 51 ms in a reviewer experiment). (2) `record_refusal_row` has no test of its private-runtime path, and `let Ok(runtime) = ... else { return; }` (src/server.rs:1284-1290) drops the row without a trace, unlike `note_dropped_row` (checked by me). (3) With a timed-out search still running, the outer `shutdown_timeout(2s)` now waits the whole 2 s before main returns (measured 2.06 s); before the fix it aborted.
- The audit found every other `spawn_blocking` closure in non-test code to be plain synchronous code, and the other `block_on` sites to own their runtime. I did not re-read each of them. Not checked: dependency crates (rmcp, hyper, reqwest, tonic), the bodies of functions called from the synchronous closures, and whether qdrant-client's `build()` polls a timer.

Status stays `landed`: the resolver.rs site is fixed on branch `resolver-block-in-place` (commit f3ed55070, merged to experiments as 6b8e6ecce on 2026-12-21; it is in no release yet and the release gate has not run on it). The test failed on the old code (tokio-rt-worker panicked at entry.rs:602 inside resolve_ref) and passes with the fix; 201 audit_doc_refs tests, rustfmt and clippy pass; the full gate was not run. The fix runs `fut` as a task of the server runtime and waits on a std channel in `block_in_place`; it does not use a private runtime as 043bd240d does, because a language server started by `fut` keeps its reader task on the runtime that started it (LspClient::start, client.rs:818, 854, 997). Close this entry only after the merge AND a day of the instrumented binary without a core.

Related friction entries: 2026-12-20-codescout-writes-a-panic-to-codescout-crash-log-at-process, 2026-12-20-codescout-panics-at-shutdown-tokio-1-50-0-time-entry-rs-602.

## Third site fixed on experiments (noted 2026-12-21)

The site this entry listed as open, `src/librarian/tools/audit_doc_refs/resolver.rs` (`block_in_place(|| handle.block_on(fut))` on the outer handle), was fixed by `f3ed55070` and merged as `6b8e6ecce` (2026-12-21, an ancestor of HEAD): the symbol lookup in flight at runtime shutdown no longer polls a dead timer. Per the merging session, the new test was red on the old code and green after, and 201 audit_doc_refs tests, rustfmt and clippy passed; not verified: the full gate, and a build of the merged tree. It is in no release. The entry stays `landed`: its own rule is to close after a day-long session on a binary that holds all three fixes aborts no more; the two gaps the review listed (no test for `record_refusal_row`, the outer `shutdown_timeout(2s)` now waiting its full 2 s) are not touched by this commit. Source of this note: a notice from the session that merged it, confirmed at the bytes (`git merge-base --is-ancestor 6b8e6ecce HEAD`, resolver.rs +81/-10).

## Closed

Fixed by `043bd240d` and `6b8e6ecce`. Verified over a >26h field window on the rebuilt release binary (`2026-12-22 08:38 EET` -> `2026-12-23 10:52 EET`, `43,160` tool calls across `42,425` sessions): `coredumpctl list --since "2026-12-22 08:38:00" codescout` returned `No coredumps found.` and `.codescout/crash.log` remained untouched since `Dec 21 01:51` (`0` `tokio/runtime/time/entry.rs:602` panics).
