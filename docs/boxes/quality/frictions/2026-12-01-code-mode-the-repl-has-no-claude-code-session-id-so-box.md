---
kind: entry
status: duplicate
title: 'code-mode: the REPL has no CLAUDE_CODE_SESSION_ID, so box scratch add refuses'
tags:
- codemode
closed: 2026-12-01
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:anonymous'
- '2026-12-01 inbox -> duplicate codescout:anonymous'
severity: low
status_since: 2026-12-01
tool: codemode
---

**What happened:** `codescout box scratch add` run through `$` refuses with "no session id". The same call from the Bash tool works.

**Worth keeping:** Pass the session id into the REPL shell environment.

## Closed

Moved to the Code Mode box of claude-plugins: codemode/issues 2026-12-01-the-repl-has-no-claude-code-session-id-so-box-scratch-add.
