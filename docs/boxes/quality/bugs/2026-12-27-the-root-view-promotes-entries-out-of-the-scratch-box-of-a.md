---
kind: entry
status: open
title: The root view promotes entries out of the scratch box of a live Codex session, because a Codex owner always reads as Unknown
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:7ad436d6-1b19-415e-9dc8-5b34b7b0d57f'
severity: med
status_since: 2026-12-27
---

**Summary:** a bare `codescout box` promotes the open friction, residual, question and ruling entries of a scratch box when its session is not live and the box had no write for one hour. `liveness_with` answers `Unknown` for each Codex owner (`_codex-<thread>`) before it looks at anything, and the promote step reads `Unknown` as gone. So a Codex session that is idle for an hour, or works for an hour without a scratch write, loses its open entries to the collections while it runs.

**Measured (2026-12-27, installed build 817a16f6b):** a bare `codescout box` moved 2 residuals of a Codex thread into the target and counted 30 more as left open. At that moment the Codex app server held the thread's rollout and `$CODEX_HOME/thread-writer-locks/<thread id>.lock` open (`/proc/<pid>/fd`), and its TUI ran.

**Same fault, fixed for another harness:** be0a74f97 (2026-12-24) made a conversation of the Antigravity CLI read as live by its open presence lock, for this reason.

**Fix:** the same scan of `/proc` also takes the locks that a `codex` process holds open in `thread-writer-locks/`. A Codex owner with no holder stays `Unknown`, as before; a sweep of `flush` still leaves Codex owners alone.

**Limit:** Linux only, as for the Antigravity CLI.
