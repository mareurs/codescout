---
kind: entry
status: done
title: 'mcp-surface-trim: the CLI index would have dropped the worktree delta index'
closed: 2026-12-24
created: 2026-12-08
entry_kind: win
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The first plan said "index moves to the CLI; `codescout index` exists". The scout read `cli::index::index_project_on` (src/cli/index.rs:13-42): it always calls `sync_project`. The MCP build goes through `agent::project_sync::sync_once` (src/agent/project_sync.rs:98), which routes a linked worktree to `sync_worktree` under `<main>@<worktree>`. The companion worktree-activate hook asks for a build in every worktree.

**What I did:** Plan 2026-12-08-four-mcp-tools-leave-the-surface, D3 and Task 3: the CLI build calls `sync_once`, with a test that the chunks land under the delta id.

**Without the scout:** every worktree agent would have run `codescout index` and written a full index under the worktree's own name; search_by_description in the worktree would read the delta id and find nothing.

**Worth keeping:** Before a plan says "the CLI already does X", read the CLI body against the MCP body; two entry points to one job can diverge in routing.

## Closed

The work it describes has ended. CLI index now routes as the MCP build did. (src/cli/index.rs:34 sync_once_on)
