---
kind: entry
status: open
title: run_command heartbeat sends a log notification rather than an MCP progress notification
created: 2026-12-30
direction: code-mode
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: tool-hints-image-and-timeout
status_since: 2026-12-30
---

Identified during `tool-hints-image-and-timeout` (`d6c87375f`): `src/tools/run_command/inner.rs` sends a log message on its heartbeat rather than an MCP progress notification, while transcripts show Claude Code aborting calls after ~1800 s without progress.

**Next step:** Measure whether sending an MCP progress notification in `src/tools/run_command/inner.rs`'s heartbeat resets Claude Code's 1800 s no-progress limit on a call over 1800 s.
