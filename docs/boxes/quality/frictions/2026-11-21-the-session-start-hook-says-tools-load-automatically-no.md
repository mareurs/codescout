---
kind: entry
status: fixed-verified
title: The session-start hook says "Tools load automatically — no ToolSearch or setup step needed" in a session where every codescout tool is deferred
closed: 2026-11-28
created: 2026-11-21
entry_kind: friction
friction_kind: wrong-guidance
log:
- '2026-11-21 inbox created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 150acfa9-7af0-461a-b307-7948c276939a
severity: low
status_since: 2026-11-28
tool: session-start hook
---

**Observed 2026-11-21, session 150acfa9, Claude Code profile `stef`, model `claude-fable-5-2`.**

**The text, from the SessionStart hook context of this session:**

> codescout: Detected in config (codescout).
> Tools load automatically — no ToolSearch or setup step needed.

**The state of the session:** all 20 `mcp__codescout__*` tools were in the deferred list. The harness said that a direct call fails with `InputValidationError` until `ToolSearch("select:<name>,…")` loads the schema. So the first codescout action was a `ToolSearch`, against the hook's word.

**Cost:** 2 `ToolSearch` calls in this session (8 codescout tools in the first, then the session-bridge tool). The agent must also guess which tools to select before it has seen any schema; a tool it did not select costs one more call later.

**Which admission rule:** the guidance text is wrong for this harness state.

**Related cost, same surface, not a separate entry:** the 79 memory topic names reached the context 3 times before the first real question: once in the hook text, once in the `memories` array of `workspace(activate)`, once in its `## Project Status (details)` block.

**Wanted:** the hook drops the sentence, or it tests for deferred tools and then names the `select:` list that a session start needs (`workspace`, `run_command`, `read_file`, `grep`, `symbols`, `memory`, `edit_file`, `edit_code`).

**Not verified:** whether the tools are deferred in the other three profiles or with other models. I read the state of one session. I did not read the hook source in `../claude-plugins/codescout-companion/`.

## Closed

claude-plugins commit 2ffe48f removed the 'Tools load automatically' text. codescout-companion/hooks/session-start.mjs:437-438 now says 'If the tools are deferred, load them with ToolSearch (select:mcp__codescout__<tool>)', and host-text.test.sh:74 pins it.
