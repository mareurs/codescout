---
kind: entry
status: inbox
title: codescout:run_command does not propagate ANTIGRAVITY_CONVERSATION_ID, so codescout box scratch fails with no session id from agy
created: 2026-12-21
entry_kind: friction
friction_kind: other
log:
- '2026-12-21 inbox created codescout:anonymous'
severity: low
status_since: 2026-12-21
tool: run_command
---

Calling `codescout box scratch list` or `scratch add` through the MCP `run_command` tool from an Antigravity CLI (`agy`) session fails with exit 2 (`NOT DONE — no session id (CLAUDE_CODE_SESSION_ID, CODEX_SESSION_ID or ANTIGRAVITY_CONVERSATION_ID)`). Because the persistent MCP server subshell does not inherit per-session `ANTIGRAVITY_CONVERSATION_ID`, agents must manually prefix `ANTIGRAVITY_AGENT=1 ANTIGRAVITY_CONVERSATION_ID=<id>` on every scratch call.
