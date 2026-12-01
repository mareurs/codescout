---
kind: entry
status: open
title: 'auto-reindex: the trigger syncs without check_index_scope, the guard the index tool and the library path run first'
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:anonymous'
severity: low
status_since: 2026-12-01
anchors:
- src/agent/mod.rs#Agent/note_dirty_for_reindex sha256:b0665cb8aba199571719aef4c5884248a72bacd363fcb231ee56f4e6aa541358
---

**Summary:** The auto-reindex trigger syncs without `embed::preflight::check_index_scope`. The `index` tool and the library background path both run that guard first.

**Symptom:** None observed. The assumption is unverified: a project that has an index was accepted once, so its scope is fine.

**Reproduction:** Not run. Plan: index a small project, add a large un-ignored tree (for example a `.venv`), edit one file through `edit_file`, and read the sync's file count in the server log.

**Root cause:** `Agent/note_dirty_for_reindex` gates on `read_index_state(&root).is_some()` only (`src/agent/mod.rs`). The library path documents why its guard exists: a giant un-ignored tree "wastes embed-server work" (comment before `check_index_scope` in `src/agent/mod.rs`; `docs/issues/archive/2026-06-19-mcp-server-oom-68gb.md`).

**Evidence:** `grep -rn check_index_scope src` shows callers in the `index` tool path and the library path, none in `src/agent/auto_reindex.rs` or `src/agent/project_sync.rs`.

**Fix:** Open. Candidate: run the preflight once in the timer task before the first sync and stop the timer on `RequiresConfirmation`.

**Tests added:** None.

**Resume:** Run the reproduction plan above. If the sync walks the new tree, add the preflight.
