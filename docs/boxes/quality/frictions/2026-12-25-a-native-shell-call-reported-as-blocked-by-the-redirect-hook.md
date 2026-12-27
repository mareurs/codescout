---
kind: entry
status: fixed-verified
title: 'A native shell call reported as blocked by the redirect hook had run: its file writes were on disk, so the retry through edit_file failed with old_string not found'
closed: 2026-12-27
created: 2026-12-25
entry_kind: friction
friction_kind: other
log:
- '2026-12-25 inbox created codescout:c01b8e1c-eca6-4014-9630-f8231a742863'
- '2026-12-27 inbox -> fixed-verified codescout:d232d37f-fb13-4d7f-9929-f42d7324dd25'
session: c01b8e1c-eca6-4014-9630-f8231a742863
severity: low
status_since: 2026-12-27
tool: run_command
---

**Seen:** a native Bash call (a heredoc that writes a script, the script's run, then a type check and tests, over two minutes in all) came back as an error: "This call is blocked because codescout offers a leaner path". Its file writes were on disk at the second of the call. Minutes later a background-task notification gave the full output of the same command, exit 0.

**Not known:** why the redirect gave the refusal after it had started the command. A likely reading is that the call outlived the foreground limit and went on as a background task.

**Cost:** the retry through `edit_file` failed with `old_string not found`, and one call went on finding out who had written the files. A command that is not idempotent would have run twice.

**Wanted:** a refusal only when nothing ran; else the answer names the background task.

## Closed

**Cause:** Claude Code answers for an MCP call that runs 120 s (or during which a message arrives) with the text 'MCP tool ... moved to the background', and the command goes on. The Bash redirect took that text for a refusal and passed the call to the guard, which says that nothing ran. The four false refusals in the transcripts since 2026-12-23 all came at 122 to 125 s.

**Fixed:** claude-plugins d053459c and 24ac8e85 (on main since 2026-12-27). The agent gets Claude Code's notice and 'The command still runs: do not start it again.' Seen live on 2.1.358 in an interactive session with the limit set to 5 s (CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS): one run, no repeat, the result came as a notification. An open session has it after /reload-plugins.
