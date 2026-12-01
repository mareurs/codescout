---
kind: entry
status: done
title: find hints hidden_archived, more_in_repo and more_in_umbrella count main twins in a worktree session
closed: 2026-11-20
created: 2026-11-18
direction: collections
entry_kind: residual
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-20 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: docs/issues/archive/2026-11-17-find-hints-hidden-archived-more-in-repo-and-more-in-umbrella-still-count-main-twins-in-a-worktree-session.md
status_since: 2026-11-20
---

**What is open:** bug `3da0c4251d56a2b9`, severity low, status open. In a worktree session `build_hints` subtracts the in-scope main twins from `here` but not from the other counts it reports. The bug file says it was read from code only; no `find` was run in a worktree session.

**What would close it:** reproduce with a `find` from a worktree session, then fix it or close the bug as a false alarm.
