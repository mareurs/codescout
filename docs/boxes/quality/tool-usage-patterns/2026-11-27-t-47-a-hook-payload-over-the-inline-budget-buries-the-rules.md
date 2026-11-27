---
kind: entry
status: open
title: 'T-47: a hook payload over the inline budget buries the rules: it needs a summary and a command, as a tool result gets a summary and a handle'
created: 2026-11-27
entry_kind: observation
log:
- '2026-11-27 open created codescout:9b367a15-845a-4d4b-ad6a-87d67ffdcf36'
status_since: 2026-11-27
---

**Tool:** the SessionStart hook of `codescout-companion` (`hooks/session-start.mjs`, `hooks/hot-view.mjs`): `additionalContext` with the HOT VIEW block, the one block with no byte cap.

**Session:** `9b367a15-845a-4d4b-ad6a-87d67ffdcf36`, 2026-11-27.

**Verdict:** `debatable`. **Severity:** `high`.

**Observed.** The hook's payload was 14,713 bytes. The HOT VIEW block was 12,718 bytes of it (86%), and the hook asked for at most 8 collections, so the cap counted collections and not bytes. Claude Code cuts a hook payload of about 10 KB or more to a 2 KB preview and writes the rest to a `<persisted-output>` file. The CODESCOUT RULES block started at byte 1418 and ended at byte 1995, 53 bytes inside the preview. A fixture of nine large views made a 21,104-byte payload. A peer reported a run on 2026-11-26 in which the rules fell outside the preview and the agent followed 1 of 8 start rules; that run is the peer's report and was not re-measured here. A tool result has no such problem: over 2,500 tokens (`MAX_INLINE_TOKENS`) it is stored, and the agent gets a summary of about 2 KB and a handle (`@cmd_*`, `@tool_*`) that `grep`, `head`, `tail` and `read_file` can read.

**Ideal.** The same rule for a hook: the payload stays under the inline line, the fixed rules come first, and a view that does not fit is named in one line with the command that prints it. A hook cannot create a buffer, so the command takes the place of the handle. `claude-plugins:20f96f5` (patch-id `b8fa6fc4ad3bd363308d7d8a82b922e0c264be41`) caps the views at 6,000 bytes and lists the rest as `over the 6000-byte limit (read one with codescout box <name>)`. This entry is the rule for designers: over the inline budget, return a summary and a handle; where no handle can exist, name the command that prints the rest.

**Prompt gap.** Not checked: whether `src/prompts/source.md` says that a result over the inline budget is a summary plus a handle that the shell tools read. The agent-facing surfaces were not read for this entry.
