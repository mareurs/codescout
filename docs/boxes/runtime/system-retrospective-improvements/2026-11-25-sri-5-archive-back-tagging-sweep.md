---
kind: entry
status: open
title: 'SRI-5: Archive back-tagging sweep'
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-5
**Task:** Archive back-tagging sweep (377 untagged files; adjudicate 4 clusters)
**Status:** open

## SRI-5 — Archive back-tagging sweep

**Why:** 377/531 bug files (71%) carry no `cluster/` tag. [[ic-6-addressing-without-an-escape-hatch:IC-6]] jumped 2→27 when the archive was counted once; IC-11/13/14/15 sit at "spread unadjudicated". At least one more CLAUDE.md-section-sized class is plausibly hiding in the untagged 377.

**Shape:** batched classification sweep over `docs/issues/archive/`, tags written through the catalog ([[2026-11-26-bl-48-edit-markdown-s-frontmatter-write-never-touches-the:BL-48]]: direct frontmatter edits don't reach it). Track adjudication of the four "spread unadjudicated" clusters as part of the sweep.

**Acceptance:** archive tag coverage substantially complete (or files explicitly marked unclassifiable); each cluster's n and subsystem spread re-derived and recorded in `issue-clusters.md`.
