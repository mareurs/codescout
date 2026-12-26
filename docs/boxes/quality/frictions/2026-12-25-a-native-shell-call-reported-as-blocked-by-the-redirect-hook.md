---
kind: entry
status: inbox
title: 'A native shell call reported as blocked by the redirect hook had run: its file writes were on disk, so the retry through edit_file failed with old_string not found'
created: 2026-12-25
entry_kind: friction
friction_kind: other
log:
- '2026-12-25 inbox created codescout:c01b8e1c-eca6-4014-9630-f8231a742863'
session: c01b8e1c-eca6-4014-9630-f8231a742863
severity: low
status_since: 2026-12-25
tool: run_command
---

**Seen:** a native Bash call (a heredoc that writes a script, the script's run, then a type check and tests, over two minutes in all) came back as an error: "This call is blocked because codescout offers a leaner path". Its file writes were on disk at the second of the call. Minutes later a background-task notification gave the full output of the same command, exit 0.

**Not known:** why the redirect gave the refusal after it had started the command. A likely reading is that the call outlived the foreground limit and went on as a background task.

**Cost:** the retry through `edit_file` failed with `old_string not found`, and one call went on finding out who had written the files. A command that is not idempotent would have run twice.

**Wanted:** a refusal only when nothing ran; else the answer names the background task.
