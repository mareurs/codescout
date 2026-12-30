---
kind: entry
status: done
title: A search in a submodule whose index sits under an older key returns only superproject hits with no note
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:765204ce-e273-4b73-8049-b16056d66115'
source: f57b519f4
status_since: 2026-12-30
---

After `f57b519f4` moved git submodule index keys to `<super>@modules%2F<name>`, a submodule whose existing index was built under `<super>@<name>` has `dirty_paths` non-empty while the `<super>@modules%2F<name>` delta holds zero chunks. `codescout index --status` reports that the submodule index is missing, whereas `search_by_description` returns only superproject hits without a scope note explaining that the submodule delta has no chunks yet.

**Seam:** `classify_worktree_index_state` in `src/tools/semantic/semantic_search.rs` when `dirty_paths` is non-empty and the delta holds zero chunks.

## Closed

Fixed in 42d45a655 (on experiments). When the sidecar records changed files, at least one of them is a non-empty file here, and the delta holds no chunks, the search answer has a `worktree_state_warning` with the index key and `codescout index`. A checkout that only deleted or emptied files gets no warning. A file that the sync skips (ignored, or with no text) can keep the warning, so it says "may be missing".

Verified: 6355 lib tests of tools, prompts and retrieval; clippy clean; 6 of 6 mutations killed; Opus review APPROVE. Not run: gate.sh, a real submodule index.
