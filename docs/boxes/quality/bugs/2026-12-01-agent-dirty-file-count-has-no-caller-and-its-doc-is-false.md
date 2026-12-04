---
kind: entry
status: fixed
title: Agent/dirty_file_count has no caller and its doc is false; Agent/mark_file_dirty has only test callers
anchors:
- src/agent/mod.rs#Agent/dirty_file_count sha256:9bd2bc10d151d499d4e2ecc31453c0a7b612937faf9da3d5e444d4d5afb28f0a
closed: 2026-12-04
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:anonymous'
- '2026-12-04 open -> fixed codescout:af8b5f36-00af-4fbe-a91b-9d57902ffc79'
severity: low
status_since: 2026-12-04
---

**Summary:** The old dirty-set accessors have no production caller, and one doc comment is now false. `Agent/dirty_file_count` has no caller at all. `Agent/mark_file_dirty` has callers only in tests.

**Symptom:** `dirty_file_count` says "Number of files written in this session but not yet re-indexed". The auto-reindex sync takes the set at its start (`std::mem::take` in `run_project_sync_with`). Files that are being embedded no longer count, though they are not indexed yet.

**Reproduction:** At `8acc01aff`: `grep -rn 'dirty_file_count' src` gives the definition and one comment (`src/agent/mod.rs`). `grep -rn 'mark_file_dirty(' src` gives the definition and two test lines (`src/agent/mod.rs`).

**Root cause:** They are leftovers of the drain design that commit `97b8a6aca` cut. `mark_file_dirty_for` replaced `mark_file_dirty` for the pinned path.

**Evidence:** The two greps above.

**Fix:** Open. Delete both, or fix the comment. A verb with no user goes (CLAUDE.md, Boxes).

**Tests added:** None.

**Resume:** Delete both accessors, drop them from the list in the comment near `src/agent/mod.rs:445`, and run the gate.

## Closed

Fixed in 037c79727: Agent::dirty_file_count and Agent::mark_file_dirty are deleted; the drain test fills the dirty set directly. Not in this bug and left: Agent::drain_dirty_files has only that test as caller, and the unpinned Agent::dirty_files_arc has no caller (its pinned twin dirty_files_arc_for is used).
