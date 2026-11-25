---
kind: entry
status: open
title: A call pinned with workspace= to a workspace member delivers no anchored entries, because the member has no docs/trackers
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-11-24
---

**What is open.** `call_content` resolves the root with `project_root_for(ctx.workspace_override)`. For a member project (for example `crates/codescout-embed`) that root has no boxes, so a read of a file there gets nothing, although a box of the parent repository may anchor it. A pin to a linked worktree works, because the worktree holds the boxes (tested in `a_pinned_call_matches_the_boxes_of_the_pinned_root`).

**Where it came from.** Final review of S2 (E6). The member-focus case has no test.

**What would close it.** Decide which root owns the boxes for a member. If the repository root does, pass it to `anchored_at` and make the relative path relative to it. Add a test with a member fixture.
