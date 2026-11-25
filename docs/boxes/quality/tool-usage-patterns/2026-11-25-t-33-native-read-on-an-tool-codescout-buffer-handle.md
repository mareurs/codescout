---
kind: entry
status: recorded
title: 'T-33: native `Read` on an `@tool_*` codescout buffer handle'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-33
**Tool:** Read
**Verdict:** wrong-tool
**Session:** 75bf7137 (codescout self, 2026-09-03)
**Summary:** Called native Read on an @tool_* buffer handle returned by doc(action="find") — errored with "File does not exist", since @tool_*/@file_* handles are codescout-MCP-internal and only resolvable by codescout's own read_file/run_command tools, never the native Read tool.
**Prompt gap:** Iron Law 1 and the buffer hint text ("read_file(...) to extract...") both name read_file as the follow-up, but neither states the negative — that native Read cannot resolve an @-handle at all. A large-result response returning an @tool_* ref should say so explicitly.

### T-33 — native `Read` on an `@tool_*` codescout buffer handle
**Session:** 75bf7137 (codescout self, 2026-09-03)

`doc(action="find")` returned a large result as `@tool_69062af3` with a `read_file("@tool_69062af3", ...)` hint. Called native `Read("@tool_69062af3")` instead — errored `File does not exist`, because `@tool_*`/`@file_*` handles are codescout-MCP-internal buffer refs, resolvable only by codescout's own `read_file`/`run_command`, never the native `Read` tool.  
**Verdict:** wrong-tool.
