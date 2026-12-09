---
kind: entry
status: recorded
title: 'T-008: `edit_file` drift for structural TS mutation callbacks'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-008
**Tool:** edit_file
**Verdict:** wrong-tool
**Session:** c5daabbe (eduplanner-ui, 2026-05-03) — ~20 calls
**Summary:** Started with edit_code correctly for structural service-file changes (calls 39-45), then drifted to edit_file for adding onError callbacks inside useMutation bodies in hook files. Both are structural TS edits and edit_code is correct for both — the model used the right tool first and then regressed, because edit_file feels natural when 'adding a field to an options object'. NOTE: the section carries no **Verdict:** line, so verdict is left null rather than inferred.
**Prompt gap:** Anti-Patterns table should add: 'Adding a callback/handler inside a function call → edit_code, not edit_file'.

### T-008 — `edit_file` drift for structural TS mutation callbacks
**Session:** c5daabbe (eduplanner-ui, 2026-05-03) — ~20 calls

Started with `edit_code` correctly for service file structural changes (calls 39–45), then drifted to `edit_file` for adding `onError` callbacks inside `useMutation` bodies in hook files. Both are structural TS edits — `edit_code` is correct for both.

**Pattern:** model used the right tool first then regressed. `edit_file` feels natural when "adding a field to an options object".  
**Prompt gap:** Anti-Patterns table should add: "Adding a callback/handler inside a function call → `edit_code`, not `edit_file`".
