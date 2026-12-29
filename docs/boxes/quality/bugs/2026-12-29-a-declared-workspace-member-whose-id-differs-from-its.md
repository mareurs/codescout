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
