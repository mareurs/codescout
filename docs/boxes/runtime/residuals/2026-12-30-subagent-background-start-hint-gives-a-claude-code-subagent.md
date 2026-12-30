---
kind: entry
status: done
title: Subagent background-start hint gives a Claude Code subagent no upper foreground bound below 1800 s
claimed_by: b9ac8abb
closed: 2026-12-30
created: 2026-12-30
direction: code-mode
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: tool-hints-image-and-timeout
status_since: 2026-12-30
---

Identified during `tool-hints-image-and-timeout` (`d6c87375f`): Claude Code subagents are not moved to the background at 120 s (unlike the main agent), and background wakes do not reach subagents, yet transcripts show an abort around 1800 s without progress. `src/tools/run_command/inner.rs` currently gives a Claude Code subagent no upper foreground bound below 1800 s.

**Next step:** Inspect `src/tools/run_command/inner.rs` and name an explicit foreground limit below 1800 s for a Claude Code subagent.

## Closed

Fixed and merged in experiments (d2e87b329, commit 74e82baf2 on tool-hints-image-and-timeout): subagent_start_hint in src/tools/run_command/inner.rs now names a 1700 s foreground limit for clients not in CLIENT_CUTS (Claude Code / OpenCode), below Claude Code 2.1.358's ~1800 s no-progress abort. Verified 723 tests + result_caps 71/71 + Opus review.
