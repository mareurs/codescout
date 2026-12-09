---
kind: entry
status: recorded
title: 'T-011: `artifact(get, start_line, end_line)` off-by-one via an invisible blank separator'
closed: 2026-11-25
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 recorded created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-011
**Tool:** artifact
**Verdict:** wrong-tool
**Session:** per-repo usage.db mining pass (backend-kotlin + codescout, 2026-07-01 to 2026-07-09)
**Summary:** 7 occurrences of the same downstream signature: read_file(json_path='$.body') on an artifact(get) result buffer returning '0 lines'. artifact(get, start_line=1, end_line=1) addressed the blank separator line between the frontmatter's closing --- and the body content, not the first visible content line, because frontmatter::parse()'s remainder was assigned to parsed_body verbatim and unshifted. Not a caller mistake — the tool's own 1-indexing pointed one line too early for every line-oriented consumer (full, slice, heading). Root-cause trace and fix in docs/issues/archive/2026-07-09-artifact-get-line-slice-blank-separator-offset.md. NOTE: no **Verdict:** line in the section.

### T-011 — `artifact(get, start_line, end_line)` off-by-one via an invisible blank separator

A per-repo `usage.db` mining pass (backend-kotlin + codescout, 2026-07-01 → 2026-07-09) surfaced 7 occurrences of the same downstream signature: `read_file(json_path="$.body")` on an `artifact(get)` result buffer returning `"0 lines"`. Root cause: `artifact(get, start_line=1, end_line=1)` addressed the blank separator line between the frontmatter's closing `---` and the body content — not the first visible content line — because `frontmatter::parse()`'s remainder was assigned to `parsed_body` verbatim, unshifted. Not a caller mistake — the tool's own 1-indexing silently pointed one line too early for every line-oriented consumer (full, slice, heading). See `docs/issues/archive/2026-07-09-artifact-get-line-slice-blank-separator-offset.md` for the full root-cause trace (including two rejected hypotheses) and fix.
