---
kind: entry
status: fixed
title: The root view promotes entries out of the scratch box of a live Codex session, because a Codex owner always reads as Unknown
closed: 2026-12-27
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:7ad436d6-1b19-415e-9dc8-5b34b7b0d57f'
- '2026-12-27 open -> fixed codescout:7ad436d6-1b19-415e-9dc8-5b34b7b0d57f'
severity: med
status_since: 2026-12-27
---

**Summary:** a bare `codescout box` promotes the open friction, residual, question and ruling entries of a scratch box when its session is not live and the box had no write for one hour. `liveness_with` answers `Unknown` for each Codex owner (`_codex-<thread>`) before it looks at anything, and the promote step reads `Unknown` as gone. So a Codex session that is idle for an hour, or works for an hour without a scratch write, loses its open entries to the collections while it runs.

**Measured (2026-12-27, installed build 817a16f6b):** a bare `codescout box` moved 2 residuals of a Codex thread into the target and counted 30 more as left open. At that moment the Codex app server held the thread's rollout and `$CODEX_HOME/thread-writer-locks/<thread id>.lock` open (`/proc/<pid>/fd`), and its TUI ran.

**Same fault, fixed for another harness:** be0a74f97 (2026-12-24) made a conversation of the Antigravity CLI read as live by its open presence lock, for this reason.

**Fix:** the same scan of `/proc` also takes the locks that a `codex` process holds open in `thread-writer-locks/`. A Codex owner with no holder stays `Unknown`, as before; a sweep of `flush` still leaves Codex owners alone.

**Limit:** Linux only, as for the Antigravity CLI.

## Closed

Fixed in 3e5c5421b, merged into experiments at d0f26aac9 (local). `lock_live_sessions_in` reads the open locks of `agy` and `codex` processes; a Codex owner with a held thread-writer lock is Live.

Replayed on the live case, 2026-12-27, debug build of the branch (code of 577c47ac6): `codescout box --json | jq .scratch` in the repository with the live Codex thread. The installed build 817a16f6b listed its box (52 open); the new build did not, and listed the two boxes of gone sessions as before.

Side effect, wanted: the claims and edits of a Codex thread in the overlay no longer lapse after one hour while its lock is held, as for a Claude Code session; `--force` still takes a claim.

Limits: Linux only. A Codex binary that runs under another name than `codex` still reads as Unknown. How long the app server holds the lock after its TUI closes was not measured.

### Fix provenance

- **SHA:** `3e5c5421b1d86fb6b44f043da68fb7493c227e2d` (`experiments`)
- **patch-id:** `a2ac7b7f6f418c5e48269a8988bbb7c42347424f`
