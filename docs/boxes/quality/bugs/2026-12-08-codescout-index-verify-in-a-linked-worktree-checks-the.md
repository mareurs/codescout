---
kind: entry
status: open
title: codescout index --verify in a linked worktree checks the worktree's own project id, so it reports every memory missing and exits 1
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
severity: med
status_since: 2026-12-08
anchors:
- src/tools/semantic/index.rs#IndexVerify sha256:0ee4f527586439b96f20d5c388ce239468f3de6db9e808b6eebe4e2994748a94
---

## Summary
In a linked worktree, `codescout index --verify` verifies the index under the worktree's own project id. A worktree's chunks are stored under the main id (`codescout`) and the delta id (`codescout@<worktree key>`), never under the worktree's own id, so the report is wrong.

## Symptom
Run in `.worktrees/four-tools-leave` on 2026-12-08 (binary from 01926805b): `"verdict": "incomplete"`, `"project_id": "four-tools-leave"`, memories `on_disk 73, in_store 0, missing_count 73`; exit 1. The index of that checkout was healthy.

## Root cause
`impl Tool for IndexVerify::call` (src/tools/semantic/index.rs) takes `p.project_id()` and passes it to `verify_index_coverage`. It never calls `worktree_ids` (src/retrieval/sync.rs), which is the one derivation of `(main_project_id, delta_id)` that the build (`sync_worktree`) and the search agree on.

This was pre-existing behaviour of the `index(action="verify")` MCP action. Since the `index` MCP tool left the tool list (experiments 8ecd81e4c), `codescout index --verify` (src/cli/index.rs `index_verify`) is the only path to it.

## Reproduction
In any linked worktree of an indexed project: `codescout index --verify`. Compare `project_id` in the answer with `worktree_ids(<main>, <worktree>)`.

## Fix
Not made. In a linked worktree, verify must check the main id plus the delta id, as the search reads them, or say that it verifies only the main checkout. A test: the `linked_worktree()` fixture of src/cli/index.rs tests, asserting the id `index_verify` reports.

**Tests added:** none, no fix yet.
