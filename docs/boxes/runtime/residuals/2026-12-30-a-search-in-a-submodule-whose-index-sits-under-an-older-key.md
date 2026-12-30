---
kind: entry
status: open
title: A search in a submodule whose index sits under an older key returns only superproject hits with no note
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: f57b519f4
status_since: 2026-12-30
---

After `f57b519f4` moved git submodule index keys to `<super>@modules%2F<name>`, a submodule whose existing index was built under `<super>@<name>` has `dirty_paths` non-empty while the `<super>@modules%2F<name>` delta holds zero chunks. `codescout index --status` reports that the submodule index is missing, whereas `search_by_description` returns only superproject hits without a scope note explaining that the submodule delta has no chunks yet.

**Seam:** `classify_worktree_index_state` in `src/tools/semantic/semantic_search.rs` when `dirty_paths` is non-empty and the delta holds zero chunks.
