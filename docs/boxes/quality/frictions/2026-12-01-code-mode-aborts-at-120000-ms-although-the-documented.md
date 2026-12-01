---
kind: entry
status: duplicate
title: 'code-mode: `$` aborts at 120000 ms although the documented default is 600000 ms'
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

**What happened:** A cargo test run through `$` with no timeout stopped at about 120 s.

**Worth keeping:** Honour the documented default, or document the real limit.

## Closed

Moved to the Code Mode box of claude-plugins: codemode/issues 2026-12-01-aborts-at-120000-ms-although-the-documented-default-is.
