---
kind: entry
status: dropped
title: 'SRI-5: Archive back-tagging sweep'
closed: 2026-12-17
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Old id:** SRI-5
**Task:** Archive back-tagging sweep (377 untagged files; adjudicate 4 clusters)
**Status:** open

## SRI-5 — Archive back-tagging sweep

**Why:** 377/531 bug files (71%) carry no `cluster/` tag. [[ic-6-addressing-without-an-escape-hatch:IC-6]] jumped 2→27 when the archive was counted once; IC-11/13/14/15 sit at "spread unadjudicated". At least one more CLAUDE.md-section-sized class is plausibly hiding in the untagged 377.

**Shape:** batched classification sweep over `docs/issues/archive/`, tags written through the catalog ([[2026-11-26-bl-48-edit-markdown-s-frontmatter-write-never-touches-the:BL-48]]: direct frontmatter edits don't reach it). Track adjudication of the four "spread unadjudicated" clusters as part of the sweep.

**Acceptance:** archive tag coverage substantially complete (or files explicitly marked unclassifiable); each cluster's n and subsystem spread re-derived and recorded in `issue-clusters.md`.

## Closed

Swept 2026-12-17. The adjudication of IC-11, IC-13, IC-14 and IC-15 is done in docs/trackers/issue-clusters/. The premise (377 of 531 untagged) is stale: 1039 of 1425 archive files carry a cluster tag. docs/trackers/issue-clusters.md:453-455 says the archive-coverage campaign is not decided. Reopen as a new task if the campaign is decided.
