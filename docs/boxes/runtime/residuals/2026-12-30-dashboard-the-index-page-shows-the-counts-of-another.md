---
kind: entry
status: open
title: 'dashboard: the index page shows the counts of another repository with the same name'
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: b8989ba9c
status_since: 2026-12-30
---

`src/dashboard/api/index.rs` does not check `other_index_owner` before querying vector counts, so on a shared Qdrant or shared `CODESCOUT_SQLITE_DIR` store it can display the chunk counts of another repository that owns the same project name.

**Next step:** Query `other_index_owner` before reading counts in `src/dashboard/api/index.rs`, matching `IndexStatus`.
