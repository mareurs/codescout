---
kind: entry
status: open
title: Subagent background-start hint gives a Claude Code subagent no upper foreground bound below 1800 s
claimed_by: b9ac8abb
created: 2026-12-30
direction: code-mode
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: tool-hints-image-and-timeout
status_since: 2026-12-30
---

Identified during `tool-hints-image-and-timeout` (`d6c87375f`): Claude Code subagents are not moved to the background at 120 s (unlike the main agent), and background wakes do not reach subagents, yet transcripts show an abort around 1800 s without progress. `src/tools/run_command/inner.rs` currently gives a Claude Code subagent no upper foreground bound below 1800 s.

**Next step:** Inspect `src/tools/run_command/inner.rs` and name an explicit foreground limit below 1800 s for a Claude Code subagent.
