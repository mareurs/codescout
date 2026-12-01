---
kind: entry
status: inbox
title: 'code-mode: `$` aborts at 120000 ms although the documented default is 600000 ms'
tags:
- codemode
created: 2026-12-01
entry_kind: friction
friction_kind: other
log:
- '2026-12-01 inbox created codescout:anonymous'
severity: low
status_since: 2026-12-01
tool: codemode
---

**What happened:** A cargo test run through `$` with no timeout stopped at about 120 s.

**Worth keeping:** Honour the documented default, or document the real limit.
