---
kind: entry
status: open
title: 'shared sqlite-vec store: a member with two names can read another project''s index with no note'
claimed_by: 9bb52739
created: 2026-12-30
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-30 open created codescout:6b089b00-5784-4142-aee1-238608e510bd'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: two-names-hints
status_since: 2026-12-30
---

With one CODESCOUT_SQLITE_DIR and members a/app (indexed) and b/app, a search from b/app returns files of a/app and no hint: other_index_owner (src/retrieval/client.rs) answers None for sqlite-vec. Run by the review of the branch two-names-hints. With Qdrant other_repository_hint answers first and says to choose another name, without the workspace id b-app (read, not run). Existed before branch two-names-hints. Closes when: the search from b/app names the edit in both stores.
