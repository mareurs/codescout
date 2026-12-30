---
kind: entry
status: done
title: run_command heartbeat sends a log notification rather than an MCP progress notification
closed: 2026-12-30
created: 2026-12-30
direction: code-mode
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: tool-hints-image-and-timeout
status_since: 2026-12-30
---

Identified during `tool-hints-image-and-timeout` (`d6c87375f`): `src/tools/run_command/inner.rs` sends a log message on its heartbeat rather than an MCP progress notification, while transcripts show Claude Code aborting calls after ~1800 s without progress.

**Next step:** Measure whether sending an MCP progress notification in `src/tools/run_command/inner.rs`'s heartbeat resets Claude Code's 1800 s no-progress limit on a call over 1800 s.

## Now

**Measured 2026-12-30 (Claude Code 2.1.358, `claude -p`, `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT=20000`, stdio server whose tools run 60 s and emit every 3 s):**
- Silent: aborted at 30 s (`"sent no response or progress for 30s; aborting"`).
- `notifications/message` (what `report_text` currently sends): aborted at 30 s (same error).
- `notifications/progress` with the call's progress token: **returned whole after 60 s**!
*(Not yet measured: the default 1800 s window itself, a subagent, a call moved to background, agy, Codex.)*

**Exact fix when approved by operator:**
- In `src/tools/run_command/inner.rs`, have the heartbeat call `p.report(elapsed as u32, None)` (`src/progress.rs`); `ctx.progress` is `None` when the client sent no token, so no unsolicited progress goes out (`BUG-038`).
- Re-evaluate `UNLISTED_CLIENT_LIMIT_SECS` (1700) and its two hints, the 1800 s sentence in `docs/manual/src/tools/workflow-and-config.md`, and the heartbeat tests in `src/tools/run_command/tests.rs` (`emit_text`).
- Verify against built `codescout` with `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT=20000` and `sleep 60`.

## Closed

Fixed and merged in experiments (031a12d94, commit 84a0c1619): run_command heartbeat now sends notifications/progress every 3 s when the client provides a progress token, removing the 1700 s workaround limit and capping the timeout hint at 86400 s. Verified live on Claude Code 2.1.358 (60 s calls under 20 s idle limit returned whole for main agent, subagent, and background-moved calls; 1900 s subagent call returned whole at default limit) + 951 unit tests + Opus review.
