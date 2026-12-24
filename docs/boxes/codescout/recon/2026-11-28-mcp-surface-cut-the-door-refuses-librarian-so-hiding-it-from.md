---
kind: entry
status: done
title: 'mcp-surface-cut: the door refuses librarian, so hiding it from tools/list would strand its admin actions'
closed: 2026-12-24
created: 2026-11-28
entry_kind: friction
log:
- '2026-11-28 open created codescout:6abd98ad-82c2-47cb-8a70-67e2ecbdc85d'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The plan was to hide `librarian` (8,417 of 35,182 surface chars, 313 calls in 30 days: doctor, link_scan, merge_worktree, reindex, audit_doc_refs) behind the same switch as `doc` (`[librarian] doc_over_mcp = false`). `codescout call librarian '{"action":"help"}'` answers "`librarian` is not callable through `codescout call`; callable tools: doc" (`src/cli/call.rs:61`, `CALLABLE_TOOLS = &["doc"]`). `tests/cli_call.rs:331` pins `librarian` as the refused example. The CLI has `doctor` and `audit-doc-refs` verbs only; link_scan, merge_worktree, reindex, tracker_design and context have none.

**What I did:** Step 1 now adds `librarian` to `CALLABLE_TOOLS` first (the code comment asks for a check that it runs on the `open_ctx` context), then gates its availability. The test example moves to another name.

**Worth keeping:** a presentation switch is safe only when a second route exists for every action; check the door's allow-list before hiding a tool.

## Closed

The work it describes has ended. Surface cut landed. (docs/superpowers/plans/2026-12-08-four-mcp-tools-leave-the-surface.md (doc and librarian left MCP))
