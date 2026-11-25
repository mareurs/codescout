---
kind: entry
status: recorded
title: 'T-006: `cat file | head -50` to read source (#123)'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-006
**Tool:** run_command
**Verdict:** wrong-tool
**Session:** c5daabbe (eduplanner-ui, 2026-05-03)
**Summary:** `cat file | head -50` to read source (call #123). Double violation: Iron Law 1 (reading source via shell) plus Iron Law 3 (piping). symbols(path=...) gives structured output in fewer tokens.

### T-006 — `cat file | head -50` to read source (#123)
**Session:** c5daabbe (eduplanner-ui, 2026-05-03)

Double violation: Iron Law #1 (reading source via shell) + Iron Law #3 (piping). `symbols(path=...)` gives structured output in fewer tokens.  
**Verdict:** wrong-tool.
