---
kind: entry
status: fixed-verified
title: The timeout_secs text names the cut of agy and Codex, not that Claude Code moves a call to the background at 120 s
closed: 2026-12-30
created: 2026-12-29
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-12-29 inbox created codescout:e617abb0-2813-43ef-9fc7-99fef57f2ad2'
- '2026-12-30 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-30
tool: run_command
---

**What happened (dogfood 2026-12-25, Claude Code):** a foreground `run_command(timeout_secs=220)` was moved to the background at 120 s ("MCP tool codescout/run_command is still running after 120s. It was moved to the background as task ..."). Nothing was lost.

**Now (2026-12-29, 7d5635f57):** `src/tools/run_command/mod.rs:459` says "A client may cut a foreground call earlier (agy: 180 s, Codex: 300 s): for longer work use run_in_background." The Claude Code figure is not there, so an agent there picks foreground for a wait that its client will not hold.

**Fix:** name it: "Claude Code: 120 s, then it goes on in the background". Measure the figure again on the current client first; it was seen once.

## Now

**Fixed on `experiments` (`d6c87375f`, branch `tool-hints-image-and-timeout`, commits `a77d588bc`, `9a12f7fbb`, `ea39232bd`), awaiting live install verification:** Measured live on Claude Code `2.1.358` (and 21 days of transcripts): only the Claude Code **main agent** moves foreground calls to background at 120 s (subagents and `claude -p` return in-place past 125 s, and wakes do not reach subagents). Updated `run_command`'s `timeout_secs` description to scope `"background it (Claude Code main agent: 120 s)"` alongside `agy: 180 s, Codex: 300 s`, and documented the 1800 s no-progress abort in `docs/manual/src/tools/workflow-and-config.md`.

## Closed

Live-verified on installed build fc5a08301 (2026-12-30): MCP `tools/list` serves `run_command.inputSchema.properties.timeout_secs.description` as `"Max seconds. A client may cut a foreground call (agy: 180 s, Codex: 300 s) or background it (Claude Code main agent: 120 s): for longer work use run_in_background."`
