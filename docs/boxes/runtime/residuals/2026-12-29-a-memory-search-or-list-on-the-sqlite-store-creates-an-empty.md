---
kind: entry
status: open
title: A memory search or list on the sqlite store creates an empty database in a project that has none
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
status_since: 2026-12-29
---

Read in the code on 2026-12-29 (`68d89194e`), not run.

`search` (line 138) and `list` (line 211) of `src/memory/sqlite_semantic_store.rs` get their connection from `conn_for`, which calls `sqlite_vec_ext::open_conn`. That function makes the folder, its `.gitignore` and the database file. So a read in a project without a memory database leaves one behind. The code store had the same fault; `1683c8760` and `7d5635f57` fixed it there.

**Fix:** the way `conn_to_read` in `src/retrieval/sqlite_code_store.rs` does it, best as one shared function in `src/sqlite_vec_ext.rs`. First a test that shows that a search creates the file.
