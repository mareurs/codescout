---
kind: entry
status: inbox
title: A subagent could not Read a file four times in a row, then the fifth Read passed, and Write was disabled for it
tags:
- subagent
- hooks
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
session: 0bed4486-6e89-40e4-a3bd-d29d9c5c4294
severity: med
status_since: 2026-11-23
tool: Read
---

Reported, not reproduced: the subagent a34a924618101b62e of session 0bed4486 (2026-11-23, brief: compress .codescout/memories/gotchas.md, 40957 B, and write the result to a scratchpad file) said the Read hook blocked gotchas.md four times in a row and let the fifth through, and that Write is disabled for this session in subagents as well. The brief named Read and Write only, so the draft of 19 sections was lost and the work ran again. Unknown: which hook blocked the Read and for what reason (the report gives no text). Wanted: a block that names its reason and the call that passes; and a brief rule that says which write tool a subagent has (codescout create_file works from the main session).
