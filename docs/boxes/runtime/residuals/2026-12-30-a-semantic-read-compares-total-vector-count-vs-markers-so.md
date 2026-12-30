---
kind: entry
status: wontfix
title: A semantic read compares total vector count vs markers, so equal orphan vectors can hide lost ones until sync
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> wontfix codescout:8918c059-e91a-4aa0-9ca7-71947595239b'
status_since: 2026-12-30
---

Identified during `derived-vector-marker-drift` (`30503045e`, `60b5d31c6`): `DerivedVectorStore::count` lets a read subtract any net shortfall (`marked_count - store_count`) from `semantic_coverage.embedded` before sync runs, whereas sync itself reconciles exact IDs via `stored_ids()`. If a store holds orphan vectors without markers that happen to offset lost marked vectors before the next sync runs, the read-time total comparison will not see the hidden loss until sync runs `stored_ids()`.

**Next step:** Decide whether to add a generation id in sidecar + store or keep the read-time `count()` bound as documented at `lost_vectors`.

## Closed

Accepted as a limit (the operator's decision, 2026-12-30): the state is rare, the next sync compares ids and repairs it, and a generation id would add a second consistency mechanism. The limit is documented at lost_vectors in src/librarian/tools/find_semantic_derived.rs.
