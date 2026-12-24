---
kind: entry
status: done
title: 'artifact-identity-e7c2: plan stay-list names the wrong callers of graft_rows'
closed: 2026-12-24
created: 2026-11-27
entry_kind: friction
log:
- '2026-11-27 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The E7c-2 plan's stay-list said `catalog/graft.rs` and `graft_rows` stay because `reindex.rs` and `old_row.rs` call them. A grep in Task 1 showed the real production callers are `doctor.rs:2807` and `merge_worktree.rs:767`. The two named files do not call it.

**What I did:** Kept `graft_rows` and `catalog/graft.rs` as the plan's stay-list intended (the overlay and doctor still need them), and wrote the true callers into the ledger. No code depended on the wrong names.

**Worth keeping:** A stay-list that justifies "keep" by naming callers must be grepped at plan time. A wrong caller list would have let a reviewer delete live code on the plan's word.

## Closed

The work it describes has ended. Stay-list of the E7c-2 plan. (src/librarian/catalog/ no longer exists (e6b8d3df1))
