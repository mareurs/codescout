---
kind: entry
status: inbox
title: The timeout_secs text names the cut of agy and Codex, not that Claude Code moves a call to the background at 120 s
created: 2026-12-29
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-12-29 inbox created codescout:e617abb0-2813-43ef-9fc7-99fef57f2ad2'
severity: low
status_since: 2026-12-29
tool: run_command
---

**What happened (dogfood 2026-12-25, Claude Code):** a foreground `run_command(timeout_secs=220)` was moved to the background at 120 s ("MCP tool codescout/run_command is still running after 120s. It was moved to the background as task ..."). Nothing was lost.

**Now (2026-12-29, 7d5635f57):** `src/tools/run_command/mod.rs:459` says "A client may cut a foreground call earlier (agy: 180 s, Codex: 300 s): for longer work use run_in_background." The Claude Code figure is not there, so an agent there picks foreground for a wait that its client will not hold.

**Fix:** name it: "Claude Code: 120 s, then it goes on in the background". Measure the figure again on the current client first; it was seen once.
