---
kind: entry
status: open
title: A declared workspace member whose id differs from its project.toml name gets two memory keys
created: 2026-12-29
entry_kind: bug
log:
- '2026-12-29 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: med
status_since: 2026-12-29
---

When `workspace.toml` declares a member with an `id` that differs from the member's `project.toml` `name`, two different memory keys are used for the same directory:
- An MCP server started directly in the member's directory keys memory points by `project.toml` `name`.
- The enclosing workspace's server, `codescout index`, `codescout migrate-memories`, and CLI/dashboard contexts key memory points by the declared workspace `id`.

Consequences (pinned as `KNOWN GAP` tests in `src/tools/memory/tests.rs::declared_member_whose_id_is_not_its_name`, commit `0ef6345e6`):
1. A CLI or dashboard `memory(action="delete")` answers `"ok"` while leaving behind the point written by a server in the member's directory.
2. For a member with its own `.git`, the workspace's server and the member's server write two points for one topic file, so a search through the workspace's server can return stale text.

**Design question:** Decide which key is authoritative for a declared member whose `id != name`, aligned with [[2026-12-29-first-checkout-keeps-the-bare-memory-name-a-second-directory]], then unify server and CLI key resolution and flip the pinned `KNOWN GAP` tests.

## Now

**Decided by the operator (2026-12-29, relayed from session 01f58610):** a directory opened as a root keeps the name of its own `project.toml`. Where `codescout` knows that the workspace `id` differs, it names the fix: `name = "<id>"` under `[project]` in the member's `.codescout/project.toml`, then `codescout migrate-memories --in-place` and `codescout index`. Rejected: using the declared `id` everywhere (onboarding writes each discovered project into `workspace.toml`, so a parent could change a child repo's key; an unreadable `workspace.toml` reads as absent; `worktree_ids` and `semantic_search.rs` read the name from disk; `uncopied_facts` copies only after a name split).

**Next (new branch, after `migrate-memories-parent-walk` is merged):**
1. Keep the on-disk name next to `member_id` (`tool_ctx_for`, `load_member_active_project`), refreshed on config reload.
2. Print the note in `index --verify` and `migrate-memories`, including guidance on old points left under the previous name (they remain and no path reads them again).
3. A `memory(action="delete")` by `id` warns when a point of the topic remains under the on-disk name.
4. Update `src/tools/memory/tests.rs::declared_member_whose_id_is_not_its_name` (commit `0ef6345e6`): delete test expects the warning with points `(1, 0)`; two-servers test keeps `(1, 1)` citing the decision; add the `name = "<id>"` unification test (verified in a temporary test on `0ef6345e6`: `(NAME, ID)` transitions `(1, 0) -> (1, 1) -> (1, 0)` after delete, search returns latest text).
5. File the decision in `knowledge/adr` alongside the code.

**Limits:** user acts once per member; a member without `project.toml` needs the file created; two parents declaring one directory under two ids remain unsolved.
