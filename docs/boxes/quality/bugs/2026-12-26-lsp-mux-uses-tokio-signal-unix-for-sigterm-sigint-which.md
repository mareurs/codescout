---
kind: entry
status: open
title: LSP mux uses tokio::signal::unix for SIGTERM/SIGINT, which hangs under codex sandbox seccomp blocking sendto(2)
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-26
anchors:
- src/lsp/mux/process.rs sha256:31dabb6b34e02f4ec04740e6016de1ff8e7d560202be982d6efc8f2b81e2be4e
---

**Summary:** `src/lsp/mux/process.rs` (`event_loop`) still installs `SIGTERM` and `SIGINT` handlers via `tokio::signal::unix::signal(...)`. Tokio's Unix signal driver wakes via `UnixStream::pair` (`sendto(2)`), which `codex sandbox` seccomp denies with `EPERM`, so an LSP mux spawned inside that sandbox ignores `SIGTERM` and `SIGINT` (the same root cause fixed for `codescout start` in `9469af5f4` / [[2026-12-25-codescout-start-does-not-exit-on-sigterm-in-a-codex-sandbox]]).

**Impact:** Low — the mux's idle timeout bounds its lifetime, so it does not stay alive forever, unlike `codescout start`.

**Origin:** Spotted during adversarial review of `fix/start-sigterm` (`8a5344d06`, IMPORTANT-3).

**Fix:** Reuse the POSIX `pipe`/`pipe2` self-pipe signal handler (`ShutdownSignals` / `unix_signals` from `src/server.rs`, moved to a shared Unix signal helper) in `src/lsp/mux/process.rs`.
