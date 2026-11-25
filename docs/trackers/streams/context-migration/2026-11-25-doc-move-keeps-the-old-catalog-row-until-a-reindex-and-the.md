---
kind: entry
status: open
title: '`doc move` keeps the old catalog row until a reindex, and the grafted augmentation outlives it'
created: 2026-11-25
entry_kind: lesson
log:
- '2026-11-25 open created codescout:49e636cc-40a1-4734-b0a8-38417b41be6c'
status_since: 2026-11-25
---

**What happened (measured 2026-11-25):** after `doc(move)` of the flat tracker to `docs/research/`, I rewrote the moved file (new frontmatter `kind: research`, `status: reference`, a shorter body). `doc(find)` still returned `kind: tracker`, `status: active`, the old title and `entry_collection: audits`. After `librarian(action="reindex", scope="project")` it returned `kind: research`, `status: reference` and the new title. `entry_collection: audits` stayed: `doc(move)` had grafted the augmentation (21 events, 8 links, 3 entry citations) onto the new id, and the sidecar file I removed does not remove it.

**Order that worked:** `doc(move)`; rewrite the file from `HEAD` text by script; stage both halves; repoint the old id in the files that cite it (the move lists them in `inbound_id_citations`; see also the entry on a graft that deletes the old id); commit; `librarian reindex`; `doc(find)` to confirm. `git status` shows the move as `R` once both halves are staged.

**Not known:** whether a removed sidecar plus a reindex ever drops the grafted augmentation. Here the params end with codescout E7b-2, so it did not matter.
