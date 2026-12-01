---
kind: entry
status: landed
title: semantic_search does not re-embed files edited through codescout's own write tools; the dirty set has no reader
anchors:
- src/agent/mod.rs#Agent/drain_dirty_files sha256:75ac266f46280ce6817352bca0639d890b8d0a9ff34eb87b9656b2906a7ad79d
- src/tools/semantic/semantic_search.rs#SemanticSearch/call sha256:0feac65f57a1e7e2242085a9a840f023280abf277214d267953451fd376b74ca
claimed_by: claude-2026-12-01-auto-reindex, worktree .worktrees/auto-reindex-on-edit-20261201
created: 2026-11-30
entry_kind: bug
log:
- '2026-11-30 open created codescout:c9d44e71-4f1d-454f-8007-bea8929516a8'
- '2026-12-01 open -> taken codescout:anonymous'
- '2026-12-01 edited:claimed_by codescout:anonymous'
- '2026-12-01 taken -> landed codescout:anonymous'
- '2026-12-01 edited:unverified codescout:anonymous'
related: []
severity: medium
status_since: 2026-12-01
unverified: 'CLEARED 2026-12-01 for the sqlite-vec backend, n=1 per arm: a worktree binary (f3f1c66d9, debug build, default features) ran as an MCP stdio server on a 2-file project in /dev/shm with the local embedder at 127.0.0.1:48081. After index(action=build), edit_file changed a marker in src/alpha.rs and search_by_description showed the new text after 7.0 s; the server log shows "sync task succeeded added=1 deleted=1". With CODESCOUT_NO_AUTO_REINDEX=1 the new text did not show within 40 s. Not run: the Qdrant hybrid stack (server-stack feature), the reranker, a linked worktree, a large project.'
---

**What happens:** After an agent edits a file with `edit_file`, `edit_code` or `create_file`, the next `semantic_search` queries the index as it was last built. It returns the old text of that file. The write tools still add the file to `dirty_files` (`Agent/mark_file_dirty_for`), but no production code reads that set for search.

**Expected:** The spec `docs/superpowers/specs/2026-05-02-auto-reindex-on-edit-design.md` says the next `semantic_search` drains the dirty set and re-embeds the changed files first. Commit `7a8fe37e4` (2026-05-02) built that.

**Cause (verified):** Commit `97b8a6aca` (2026-05-07, "drop legacy code-search else branch from semantic_search") collapsed `semantic_search.rs` to the stack-only call. It removed the drain. Its message lists the behavior changes for callers and does not mention this one. `Agent/drain_dirty_files` now has only test callers. `index(action=build)` still clears the set after a build (`src/tools/semantic/index.rs`).

**Evidence of the check:** `grep -rn drain_dirty_files src` shows no non-test caller. `SemanticSearch::call` reads no dirty set. The worktree delta path keeps its own dirty-path record (`worktree_sync_embeds_only_dirty_files_and_records_them` in `src/retrieval/sync.rs`) and does not read this one.

**Docs fixed:** commit `14e254f3f` rewrote `docs/manual/src/concepts/auto-reindex-on-edit.md`, `docs/state-protocol.md` and a comment in `src/retrieval/index_state.rs` to say what the code does. The behavior is not fixed.

**Open question:** whether the removal was deliberate (a stack-backed search may need a different freshness path) or a regression. The fix is either to restore an edit-time or search-time sync through the retrieval stack, or to close this as wontfix and keep the corrected docs.

**Landed (2026-12-01, branch `feat/auto-reindex-on-edit-20261201`, not yet in `experiments`):** the open question is answered with the first option, moved from search time to write time. `mark_file_dirty_for` starts one timer task per project root; after 5 s without a write the task runs the project sync (`src/agent/auto_reindex.rs`). `semantic_search` stays a pure read. Three commits matter for the cause: `02bb1b5c3` (the sync cleared the whole dirty set, so a write that landed mid-run was dropped), `6d511f06e` (the trigger), `7323f71c3` (the manual page). Switch off: `CODESCOUT_NO_AUTO_REINDEX`. It never builds a first index.

**Resume:** the live run is done for the sqlite-vec backend (see `unverified`). Left: the same run on the Qdrant stack (`cargo rb` build) and in a linked worktree, then the integration gate, then `fixed` with `codescout box bugs provenance <entry> <sha>` after the merge.
