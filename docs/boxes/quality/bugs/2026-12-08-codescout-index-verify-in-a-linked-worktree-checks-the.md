---
kind: entry
status: fixed
title: codescout index --verify in a linked worktree checks the worktree's own project id, so it reports every indexed file missing
anchors:
- src/tools/semantic/index.rs#IndexVerify sha256:0ee4f527586439b96f20d5c388ce239468f3de6db9e808b6eebe4e2994748a94
closed: 2026-12-08
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-08 edited:title codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-08 open -> landed codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-08 landed confirmed codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-08 landed -> fixed codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
severity: med
status_since: 2026-12-08
---

## Summary
In a linked worktree, `codescout index --verify` verifies the index under the worktree's own project id. A worktree's chunks are stored under the main id (`codescout`) and the delta id (`codescout@<worktree key>`), never under the worktree's own id, so the report is wrong.

## Symptom
Run in `.worktrees/four-tools-leave` on 2026-12-08 (binary from 01926805b): `"verdict": "incomplete"`, `"project_id": "four-tools-leave"`. Reproduced in `.worktrees/index-verify-worktree` (HEAD dfb1b42eb): `stored_files 0` of `expected_files 6022`; the command exits 0.

The same report also showed memories `on_disk 73, in_store 0`. That half is a true report, not this bug: `recall` keys points by the checkout's own project name, and a live recall in the worktree returned 0 results.

## Root cause
`impl Tool for IndexVerify::call` (src/tools/semantic/index.rs) takes `p.project_id()` and passes it to `verify_index_coverage`. It never calls `worktree_ids` (src/retrieval/sync.rs), which is the one derivation of `(main_project_id, delta_id)` that the build (`sync_worktree`) and the search agree on.

This was pre-existing behaviour of the `index(action="verify")` MCP action. Since the `index` MCP tool left the tool list (experiments 8ecd81e4c), `codescout index --verify` (src/cli/index.rs `index_verify`) is the only path to it.

## Reproduction
In any linked worktree of an indexed project: `codescout index --verify`. Compare `project_id` in the answer with `worktree_ids(<main>, <worktree>)`.

## Fix
In a linked worktree, `verify` compares the walk with what the search reads: main's chunks minus the excluded paths, plus the delta (`worktree_main_share` in src/tools/semantic/index.rs, `MainShare` in src/retrieval/sync.rs). The state and the excluded paths come from the search's own functions. The answer names the delta id and `main_project_id`.

**Tests added:** six `verify_*` tests in src/tools/semantic/worktree_store_tests.rs.

## Fix provenance

- **SHA:** `56cb8f65c76d6836895e0339cd5d0b327703bdc8` (`experiments`)
- **patch-id:** `f08096537cef93a9042b1ed299c88247bd99cfaa`

## Closed

Verified on the installed binary (target/release, written 2026-12-08 21:28): `codescout index --verify` in `.worktrees/usage-caller` answers `project_id codescout@usage-caller` and `main_project_id codescout`. A server-stack build of the fix, run in a worktree with no delta index, reported 5894 of 6022 files where it reported 0 before.
