---
kind: entry
status: done-archived
title: 'BL-54: Workspace `read_only` flips mid-session with no `activate` call'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-54
**Task:** workspace `read_only` flips mid-session with no `activate` — also `WP-5`; may share a `with_project_at` root cause with [[2026-11-26-bl-46-decision-2-the-write-root-split:BL-46]]
**Status:** done-archived
**Phase:** 2
**Bug:** [[2026-08-26-workspace-read-only-flips-mid-session]]

### BL-54 — Workspace `read_only` flips mid-session with no `activate` call

**Status:** done-archived — mitigated + archived 2026-09-02 (`3ccfefb2`). Per-call pinning
(`workspace=<abs path>`) is a probe-verified escape; the structural half was **declined**, not
deferred, so nothing is outstanding here. The bug file sits at
`docs/issues/archive/2026-08-26-workspace-read-only-flips-mid-session.md` carrying
`status: mitigated`.

**Valid:** dated 2026-09-11

`docs/issues/archive/2026-08-26-workspace-read-only-flips-mid-session.md`. Silently blocks every write.
Also `resume-workspace-pinning-phase-4b-5:WP-5`, listed there for adjacency to the write-root
split ([[2026-11-26-bl-46-decision-2-the-write-root-split:BL-46]]) — the two may share a root cause in `with_project_at`, which is worth establishing
before either is designed.
