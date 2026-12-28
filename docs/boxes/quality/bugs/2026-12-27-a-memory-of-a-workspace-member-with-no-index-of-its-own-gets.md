---
kind: entry
status: fixed
title: 'A memory of a workspace member with no index of its own gets no semantic anchors: the anchor search does not use the index of the workspace root'
anchors:
- src/tools/memory/mod.rs sha256:5518440917a3d79e7045b09332da929138ac66aa194f87ad6a8fe00bd339ac5d
closed: 2026-12-28
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:817c521e-bc35-4c78-a4a5-bb3bae57f34a'
- '2026-12-28 open -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-28
---

Read in the source 2026-12-27, not reproduced. `find_semantic_anchors` (`src/tools/memory/mod.rs`) searches the code index under the member's id only. A member that is indexed only as a part of its workspace root has no chunks under that id, so its memory is filed without anchors, and nothing in the answer says why.

`search_by_description` has the fallback: `root_index_scope` in `src/tools/semantic/semantic_search.rs` searches the root's index, narrowed to the member's directory, and makes the hit paths relative to the member.

**Effect:** such a memory has no code files to be checked against when they change. No wrong path is stored.

**Fix idea:** take the scope from `root_index_scope` in the anchor search too. It needs the `RetrievalClient`, and the anchor search has only the `CodeChunkSearch` seam, so the "has this id an index" question must move to that seam first. The decision [[2026-11-23-semantic-anchors-are-a-field-on-the-memory-record]] stays as it is.

Found beside [[2026-12-27-a-memory-write-takes-its-semantic-anchors-from-the-index-of]].

## Closed

Fixed on fix/member-memory-semantic-anchors (11d069926, 574b943d4, 427093880, d3c9af9b4; Opus r4 APPROVE; merged into experiments). Extended CodeChunkSearch with has_code_index and is_per_root_store, extracted shared root_index_scope_for over &dyn CodeChunkSearch, wired find_semantic_anchors to fall back to the workspace root code index narrowed to the member directory (including per-root sqlite-vec stores when focused on a member) with strict worktree_main_root submodule isolation and member-relative prefix stripping. Verified with 704 passing tools::memory/tools::semantic/retrieval tests and clean default + --no-default-features clippy.
