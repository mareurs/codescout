---
kind: entry
status: fixed-verified
title: 'A native Bash call answered ''This call is blocked'' had already been run by the redirect: the retry through run_command ran the same edits and test suite a second time, side by side'
closed: 2026-12-27
created: 2026-12-25
entry_kind: friction
friction_kind: other
log:
- '2026-12-25 inbox created codescout:fd35f209-8e23-42a4-b4af-7f51b7b431a5'
- '2026-12-27 inbox -> fixed-verified codescout:d232d37f-fb13-4d7f-9929-f42d7324dd25'
session: fd35f209-8e23-42a4-b4af-7f51b7b431a5
severity: low
status_since: 2026-12-27
tool: run_command
---

No detail given.

## Closed

**Cause:** Claude Code answers for an MCP call that runs 120 s (or during which a message arrives) with the text 'MCP tool ... moved to the background', and the command goes on. The Bash redirect took that text for a refusal and passed the call to the guard, which says that nothing ran. The four false refusals in the transcripts since 2026-12-23 all came at 122 to 125 s.

**Fixed:** claude-plugins d053459c and 24ac8e85 (on main since 2026-12-27). The agent gets Claude Code's notice and 'The command still runs: do not start it again.' Seen live on 2.1.358 in an interactive session with the limit set to 5 s (CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS): one run, no repeat, the result came as a notification. An open session has it after /reload-plugins.
