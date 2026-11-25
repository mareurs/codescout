---
kind: entry
status: in-force
title: Cross-Repo Commit References
created: 2026-11-23
entry_kind: gotcha
log:
- '2026-11-23 in-force created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
revisit_by: 2027-02-21
status_since: 2026-11-23
---

When a tracker cites a commit from a sibling repo, prefix it: `<repo>:<sha>` (e.g. `codescout-companion:0b75991`). A bare SHA implies the current repo. No tooling enforces this.
