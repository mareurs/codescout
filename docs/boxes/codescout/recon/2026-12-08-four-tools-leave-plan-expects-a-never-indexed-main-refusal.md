---
kind: entry
status: done
title: 'four-tools-leave: plan expects a never-indexed-main refusal the worktree build does not have'
closed: 2026-12-24
created: 2026-12-08
entry_kind: friction
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The plan `docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md` Review Focus 3 says `codescout index` in a linked worktree whose main was never indexed must give "the same refusal text the MCP build gave". Neither path refuses: `agent::project_sync::sync_once` routes a worktree to `retrieval::sync::sync_worktree`, which embeds every differing file into `<main>@<worktree>`; no refusal exists in `src/retrieval/sync.rs` or `src/tools/semantic/index.rs`. Only `semantic_search` notes a never-indexed main (`worktree_main_never_indexed_note`).

**What I did:** Ruling R5 in the SDD ledger: Task 3's routing test asserts an observable only `sync_worktree` produces without a live embedder (reused main vectors under the delta id, or `dirty_paths` recorded before the failed embed).

**Worth keeping:** A plan's "expected: the same refusal as X" is a claim about X; grep X for the refusal before a test pins it.

## Closed

The work it describes has ended. One plan expectation. (docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md (ruling R5; landed))
