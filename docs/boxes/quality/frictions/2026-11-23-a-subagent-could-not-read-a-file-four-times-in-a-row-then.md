---
kind: entry
status: fixed-verified
title: A subagent could not Read a file four times in a row, then the fifth Read passed, and Write was disabled for it
tags:
- subagent
- hooks
closed: 2026-11-28
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 0bed4486-6e89-40e4-a3bd-d29d9c5c4294
severity: med
status_since: 2026-11-28
tool: Read
---

Reported by the subagent (see Correction below for what the transcript shows): the subagent a34a924618101b62e of session 0bed4486 (2026-11-23, brief: compress .codescout/memories/gotchas.md, 40957 B, and write the result to a scratchpad file) said the Read hook blocked gotchas.md four times in a row and let the fifth through, and that Write is disabled for this session in subagents as well. The brief named Read and Write only, so the draft of 19 sections was lost and the work ran again. Unknown: which hook blocked the Read and for what reason (the report gives no text). Wanted: a block that names its reason and the call that passes; and a brief rule that says which write tool a subagent has (codescout create_file works from the main session).

**Correction (2026-11-23, traced in the subagent's own transcript, `~/.claude-stef/projects/-home-marius-work-claude-codescout/0bed4486-6e89-40e4-a3bd-d29d9c5c4294/subagents/agent-a34a924618101b62e.jsonl`):**

1. The Read was denied six times, not four: three full reasons and three bare pointers `BLOCKED (see previous message)`, from 18:08:09 to 18:08:18. The seventh Read, at 18:08:20, passed because the guard's circuit breaker stood down after its fourth strike.
2. The hook is `pre-tool-guard.mjs` of `codescout-companion`, the branch for a Read of a markdown file. This repo sets `block_reads: false`, which exempts the main agent only. A subagent is not exempt.
3. The brief said "Work only with the Read and Write tools", so the subagent never called a codescout tool. The codescout tools were deferred for it, and the deny text did not say how to load them (`ToolSearch`).
4. The Write failure is not the hook. `permissions.deny` in the profile settings lists Write, Edit and Bash, so Claude Code removed the tool: `No such tool available: Write. Write is disabled for this session, in subagents as well as here.` The subagent had composed the 19 sections for about 56 s before that call.
5. The `SubagentStart` payload was 12.2 KB. Claude Code replaced it with a 2 KB preview that ended inside the memory-name list, so the routing rules never arrived. Over 10 days, 536 of 1,959 payloads (27%) were cut that way.

**Status:** changed in the working tree of the claude-plugins repo on 2026-11-23, not released. The hook now sends a pointer of about 3.4 KB, the deny reasons name the `ToolSearch` call, and the dispatcher hint says to name codescout tools in every brief. The wider idea is in [[2026-11-23-a-prompting-surface-sorted-by-intent-serve-each-kind-of]].

## Closed

claude-plugins commits f440129 (bootstrap is a pointer and a deny names how to load the tools) and 892ecb4 (a subagent's first block gets its own full reason) are committed. The repeat deny in hooks/pre-tool-guard.mjs now names the codescout tool and the ToolSearch select call.
