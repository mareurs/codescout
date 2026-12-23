---
kind: entry
status: fixed-verified
title: codescout:run_command does not propagate ANTIGRAVITY_CONVERSATION_ID, so codescout box scratch fails with no session id from agy
closed: 2026-12-23
created: 2026-12-21
entry_kind: friction
friction_kind: other
log:
- '2026-12-21 inbox created codescout:anonymous'
- '2026-12-23 inbox -> fixed-verified codescout:aec19e33-e2e1-4e25-8ae3-886f5f6c76cb'
severity: low
status_since: 2026-12-23
tool: run_command
---

Calling `codescout box scratch list` or `scratch add` through the MCP `run_command` tool from an Antigravity CLI (`agy`) session fails with exit 2 (`NOT DONE — no session id (CLAUDE_CODE_SESSION_ID, CODEX_SESSION_ID or ANTIGRAVITY_CONVERSATION_ID)`). Because the persistent MCP server subshell does not inherit per-session `ANTIGRAVITY_CONVERSATION_ID`, agents must manually prefix `ANTIGRAVITY_AGENT=1 ANTIGRAVITY_CONVERSATION_ID=<id>` on every scratch call.

## Now

**Cause corrected 2026-12-22 (wire capture, agy 1.6.1).** agy does send its identity: every `tools/call` carries `params._meta` keys `antigravity.google/conversation_id` and `antigravity.google/root_conversation_id`. It sends no `ANTIGRAVITY_*` variable to the MCP server, whose environment keeps the `CLAUDE_CODE_SESSION_ID` of a shell that started agy, so `run_command` shells and `usage.db` could also carry a foreign Claude id. The fix is not client-blocked.

**Fixed, not yet released:** `de6f615ee` (patch-id `49b407d48481eb37e52918950fa1975ef29deb6f`) on `fix-agy-session-and-list-footer`. The shell of an agy call gets `ANTIGRAVITY_AGENT`, `ANTIGRAVITY_CONVERSATION_ID` and `ANTIGRAVITY_SOURCE_METADATA` and no inherited Claude or Codex id; `usage.db` records the agy root.

**Still to check:** after a release, one `codescout box scratch list` through `run_command` from a live agy session. Until then, use agy's native shell tool for `codescout box scratch`.

Also fixed by `ec3fc013c` (patch-id `a719f03cd33208e9d6b256ddb343f4069723e72f`): the entry log actor, the write-lock holder label and the `usage.db` row of a call with unreadable ids no longer name the inherited Claude id.

## Closed

Replayed by a live agy session, 2026-12-23 22:07:30 UTC (`.codescout/usage.db`, client `antigravity-client`, session 9bb52739): `run_command("codescout box scratch show <entry> --full")` with no `ANTIGRAVITY_*` prefix exited 0 on server build `c7f3cf167`, which holds the fix `de6f615ee`, and printed an entry of that conversation's own scratch box.
