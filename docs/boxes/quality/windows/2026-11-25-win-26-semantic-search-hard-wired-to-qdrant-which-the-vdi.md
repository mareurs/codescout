---
kind: entry
status: fixed
title: 'WIN-26: semantic_search hard-wired to Qdrant, which the VDI cannot run'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 fixed created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-26
**Area:** retrieval-stack
**Since:** 2026-06-16
**Ref:** docs/plans/archive/2026-06-16-two-stack-retrieval-lite.md
**Old status:** fixed
**Summary:** VDI can't run Docker/Qdrant, so the WIN-22 remote-embeddings fix is necessary but NOT sufficient: code `semantic_search` is hard-wired to Qdrant (the in-process path was removed 2026-05-07). Needs a daemon-free "lite" stack = remote OpenAI dense + in-process sqlite-vec (statically-linked `vec0`, EDR-safe — already proven for librarian via `ArtifactBackend::SqliteVec`, see `migrate_v6.rs`). Plan: generalize that escape hatch to code search + memory. Phase 0 (dense always OpenAI-compatible + drop TEI + dense-only-leak fix) shipped 825c0c52; Phases 1-4 ALL SHIPPED to master (1: 0ff972f7 CodeVectorStore trait, 2a: b96c8ae4 SqliteVecCodeStore, 2b: 93ef0d43 sqlite memory store, 3: 9d40d36b dense-only + lite flag, 4: 5c1ecfa8 lean default build, server-stack feature-gated). Closed 2026-07-02 by verify-open pass.

`retrieval-stack` · **fixed** · 2026-06-16 · `docs/plans/archive/2026-06-16-two-stack-retrieval-lite.md`
WIN-22's remote-embeddings fix was necessary but not sufficient without a daemon-free stack. Phases 0-4 all shipped to master; closed 2026-07-02 by a verify-open pass.

**Valid:** dated 2026-07-02
