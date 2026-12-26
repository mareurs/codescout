---
kind: entry
status: fixed-verified
title: codescout start does not exit on SIGTERM in a Codex sandbox while its stdin is open
closed: 2026-12-26
created: 2026-12-25
entry_kind: friction
friction_kind: other
log:
- '2026-12-25 inbox created codescout:6b6d7124-550c-42fd-97c6-a5dd6b059877'
- '2026-12-26 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: 6b6d7124-550c-42fd-97c6-a5dd6b059877
severity: low
status_since: 2026-12-26
tool: start
---

Seen 2026-12-25 with a test client that spawns `codescout start` over stdio, sends `initialize`, reads the answer and then sends SIGTERM (Node `child.kill()`).

- Inside `codex sandbox` (workspace-write, codex-cli 0.179.0): the process is still alive 5 s later and the client waits for ever.
- Closing the child's stdin first, then SIGTERM: it exits (code 1).
- On the host the same client ends, so SIGTERM alone is enough there.

Cause not investigated. Workaround: close stdin before the signal.

## Now

Fixed in `8a5344d06` and `0deeffa6c` (merged into `experiments` at `9469af5f4`; passed full gate `15,329/15,329` at `32b1d3af8` and `15,510/15,510` at `c6f619ff0`, installed via `./scripts/rb.sh`).

Three root causes were verified and fixed:
1. `tokio::signal::unix` wakes its signal driver via `UnixStream::pair` (`sendto(2)`), which `codex sandbox` seccomp denies with `EPERM`; `ShutdownSignals` on Unix now uses a POSIX `pipe`/`pipe2` self-pipe (`AsyncFd<OwnedFd>`, zero socket syscalls).
2. `guard_stdio`'s `reader` task kept `lines_tx` alive while stdin stayed open, forcing the 2 s `writer` drain timeout on signal/idle exits; `GuardedStdio` now returns `reader` and aborts it before draining `writer` across handshake, `join_error`, and signal/idle exits.
3. `tokio::io::stdin()`'s uncancellable blocking `read(0)` thread forced `runtime.shutdown_timeout(2s)` on every handled signal; replaced with `CancellableStdin` using `poll(2)` + stop pipe (with `POLLNVAL` TTY fallback).

Verified:
- `tests/server_exit_record.rs` (9/9, including Linux seccomp-bpf `SYS_sendto -> EPERM`, read-only HOME, and pre/post `notifications/initialized` SIGTERM tests), `tests/safety_comments.rs` (3/3), `server::stdio_guard_tests` (17/17).
- `codex sandbox` (workspace-write) replay: before fix hung >7 s; after fix exited `rc=0` in `15.5-31.6 ms` (`SIGTERM`, `SIGINT`, `SIGHUP`).
- Live replay on installed `~/.cargo/bin/codescout` (`c6f619ff0`): `SIGTERM` with stdin open exited `rc=0` in `7.4 ms` both before and after `notifications/initialized` (down from `2.1 s` / `4.0 s`).
