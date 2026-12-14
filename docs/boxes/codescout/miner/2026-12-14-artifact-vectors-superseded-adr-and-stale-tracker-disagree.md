---
kind: entry
status: open
title: 'artifact vectors: superseded ADR and stale tracker disagree on table location'
created: 2026-12-14
entry_kind: friction
log:
- '2026-12-14 open created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
status_since: 2026-12-14
---

**Searched:** box find "sqlite-vec artifacts vectors"; search_by_description (include_memories=true rejected by Qdrant stack, retried without); grep sqlite-vec/vec0 in src; read ADR 2026-12-05; grep src/librarian for artifact_vec/vec0.
**Found in:** src/librarian/derived_vectors.rs:276 (chunk_vec); src/librarian/derived/vectors.rs:10 (.codescout/derived.db.vectors)
**Worth keeping:** Two ADRs disagree (2026-11-23 artifact_vec_v2 in catalog.db, superseded by 2026-12-05 chunk_vec in sidecar). Read the Superseded-by link and check code; L-16 tracker and derived_vectors.rs:25 doc comment still name artifact_vec_v2.
