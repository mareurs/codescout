---
kind: entry
status: duplicate
title: 'code-mode: write() and edit() throw "failed" with a status ok body when the redirect hook ran the write'
tags:
- codemode
closed: 2026-12-01
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:anonymous'
- '2026-12-01 inbox -> duplicate codescout:anonymous'
severity: med
status_since: 2026-12-01
tool: codemode
---

**What happened:** In a Code Mode script, `write(path, content)` and the batch form of `edit()` throw although the file was written. The error text is "[codescout-redirect] codescout create_file(...) failed: {\"status\": \"ok\", \"wrote_to\": ...}", so the failure message holds a success answer. For `edit()` the error says "failed after 0 were applied" while edit 1 was on disk. A script that retries then finds its anchor gone.

**Worth keeping:** a redirected native Write/Edit that the codescout tool completed must return success to the script, not an error that carries the success body.

## Closed

Moved to the Code Mode box of claude-plugins: codemode/issues 2026-12-01-write-and-edit-throw-failed-with-a-status-ok-body-when-the.
