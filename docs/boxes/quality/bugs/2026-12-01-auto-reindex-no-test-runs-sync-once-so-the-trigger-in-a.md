---
kind: entry
status: fixed
title: 'auto-reindex: no test runs sync_once, so the trigger in a linked worktree (sync_worktree) is unpinned'
anchors:
- src/agent/project_sync.rs#sync_once sha256:0d585e6d3f6ecb7d3cc98f0436a47bb28f93f0100e0d8aa76c8f5f99f19ba2b7
closed: 2026-12-11
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:anonymous'
- '2026-12-11 open -> landed codescout:anonymous'
- '2026-12-11 landed -> fixed codescout:anonymous'
severity: low
status_since: 2026-12-11
---

**Summary:** No test runs `sync_once`, the part of a project sync that builds the client and picks `sync_project` or `sync_worktree`. Every auto-reindex test passes a `sync` closure. The trigger's behaviour in a linked worktree is therefore unpinned.

**Symptom:** None observed. This is a coverage gap.

**Reproduction:** At `8acc01aff`, `grep -n -E 'worktree|sync_once' src/agent/project_sync.rs src/agent/auto_reindex.rs` shows the worktree branch only in `sync_once` itself (`src/agent/project_sync.rs:113`). No test in either file names it.

**Root cause:** The test seam is the `sync` closure of `run_project_sync_with`. It replaces `sync_once` whole, including the worktree branch.

**Evidence:** The live check of 2026-12-01 ran in a plain git repository (6.2 s with the feature, never with `CODESCOUT_NO_AUTO_REINDEX`). No live run happened in a linked worktree.

**Fix:** Open. A test needs a seam for the retrieval client, or a worktree fixture (see `worktree_fixture` in `src/agent/mod.rs`) with a stub store.

**Tests added:** None.

**Resume:** Run the live check of `mcp_drive.py` style inside a linked worktree of an indexed project. Then decide on the seam.

## Now

The regression test in `src/agent/auto_reindex.rs` starts with an indexed Git repository and a linked worktree. A source edit goes through the agent write hook and its normal debounce and sync callback. The test verifies that SQLite contains chunks for the edited file under the worktree delta project and that index state records `src/a.rs` as dirty for the overlay.

Forcing the callback to use the full-project sync made the delta assertion fail with zero chunks and zero files. The test passed with the production route restored during `./scripts/gate.sh --check`.

## Fix provenance

- **SHA:** `74a46b560547e9d28968650cf264fc4788578a47` (`experiments`)
- **patch-id:** `8aa0a0cd18c88507bc4fb51a9e04271201454c51`

## Closed

The linked-worktree regression test exercises the real automatic sync path and fails when that path uses a full-project sync. The full development gate passed.
