---
kind: entry
status: recorded
title: 'T-007: `grep(^import, specific_file)` before editing'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-007
**Tool:** grep
**Verdict:** legitimate
**Session:** c5daabbe (eduplanner-ui, 2026-05-03) — x8 (calls 52, 61, 97, 102, 106, 127-134)
**Summary:** grep(pattern='^import', path=<single file>) to check existing imports before adding one — fast, returns only import lines, whereas symbols(path=file) returns all symbols and is heavier. Used in batch across 8 files before bulk editing.

### T-007 — `grep(^import, specific_file)` before editing
**Session:** c5daabbe (eduplanner-ui, 2026-05-03) — ×8 (calls 52, 61, 97, 102, 106, 127–134)

Checking existing imports before adding a new one. `grep(pattern="^import", path=<single file>)` — fast, returns only import lines. `symbols(path=file)` returns all symbols (heavier). Used in batch (8 files before bulk editing) — efficient.  
**Verdict:** legitimate.
