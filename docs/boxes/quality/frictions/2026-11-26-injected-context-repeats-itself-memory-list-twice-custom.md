---
kind: entry
status: duplicate
title: 'Injected context repeats itself: memory list twice, custom instructions repeat CLAUDE.md and the server instructions, reconnaissance is nudged three times'
tags:
- context-pollution
- hooks
closed: 2026-12-20
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-12-20 inbox -> duplicate codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: low
status_since: 2026-12-20
tool: SessionStart / first-call hooks
---

**What happened (read from my own context this session, not sampled):**
- The memory name list arrives in the SessionStart additionalContext and again in the `Project Status (details)` block that the first codescout call injects.
- The injected `Custom Instructions` block repeats CLAUDE.md (gate command, bug-box and box-verb rules, cite-a-fix rule) and its Navigation Strategy repeats the Search/Edit quickref of the MCP server instructions.
- Three separate nudges say to run reconnaissance: SessionStart (SKILLS AVAILABLE), the activation guide, and the PreToolUse:Agent hook.
- The profile `~/.claude-kat` loads two near-identical CLAUDE.md files (`~/.claude/CLAUDE.md` as a file attachment after compaction, `~/.claude-kat/CLAUDE.md` as instructions); exact-line overlap is only 1.4 KB but the content is near-duplicate.

**Measured limit:** an exact-line comparison of the real post-compact rows of e3d5a776 (api-request-* logging rows excluded) found only 1,372 repeated characters, so most of the above is paraphrase, not byte duplicates. I did not measure the token cost of each item.

**Worth keeping:** one fact, one carrier; a hook that restates CLAUDE.md should point to it.

## Closed

Moved on 2026-12-20 to the claude-plugins repository, `quality/frictions` entry 2026-12-20-injected-context-repeats-itself-memory-list-twice-custom, because the hook or text it names lives there. This entry stays as the record of the move; the work continues in that entry.
