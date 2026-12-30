---
kind: entry
status: done
title: In a linked worktree without its own workspace.toml, CLI index --verify and migrate-memories do not find the workspace
claimed_by: 9bb52739
closed: 2026-12-30
created: 2026-12-30
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: declared-member-two-keys
status_since: 2026-12-30
---

In a linked worktree that does not carry its own `.codescout/workspace.toml`, `codescout index --verify` and `codescout migrate-memories` do not find the enclosing workspace: no two-name mismatch note is emitted, and the CLI keys a member by its own name.

Older than `declared-member-two-keys` (`285428dbe`, `928ee734e`); both the ADR (`2026-12-30-a-workspace-member-keeps-the-name-in-its-own-project-toml`) and the closed bug entry state this limit.

**Next step:** Decide who owns the index of a worktree's member (`src/retrieval/index_owner.rs`), then file in `quality/bugs` if it should resolve through the main checkout's `workspace.toml`.

## Now

**Cause (verified 2026-12-30 by session 23ebf271):** Who owns the index is already decided (`src/retrieval/index_owner.rs::other_owner`: reading main's index from a worktree is safe and writing into it is not, so `claim` refuses). The actual gap is that `member_in` (`src/agent/mod.rs`) skips each ancestor without a `.codescout/workspace.toml`, whereas the MCP server reads through to main's file (`load_declared_projects`).

**Fix direction:** Let `member_in` accept a linked-worktree root whose main checkout has `.codescout/workspace.toml`. Running `codescout index` in such a member on Qdrant is then refused while main holds the id; adjust that refusal's hint for a member inside a worktree so it does not advise `"Give this checkout its own name"` (which would undo the one-name `project.toml` alignment).

## Closed

Fixed in 7d8511963 (merged into experiments at b8989ba9c). member_in reads the workspace.toml of the main checkout at a linked-worktree root, so index, index --verify, and migrate-memories use the workspace id and name the two-names edit. The refusal to index a member that another checkout of the repository holds names that checkout, never a new name. Test: a_member_in_a_linked_worktree_is_found_through_the_workspace_file_of_main.
