---
kind: entry
status: wontfix
title: lookup_tool_ctx can now use the exact workspace_member_id instead of directory name
closed: 2026-12-30
created: 2026-12-29
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-29 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> wontfix codescout:6b089b00-5784-4142-aee1-238608e510bd'
source: migrate-memories-parent-walk
status_since: 2026-12-30
---

`src/cli/tool_ctx.rs::lookup_tool_ctx` keys an undeclared workspace member by its directory name because `workspace_member_id` used to walk the entire ancestor workspace (seconds under `$HOME`). As a result, a search from a colliding undeclared member `b/app` does not use the `b-app` key that `codescout index` writes.

Now that `migrate-memories-parent-walk` (`560a2292c`, `d85cfb66c`, `3e0e2f407`) makes `workspace_member_id` fast (~52–61 ms on `$HOME` / level-1 members), `lookup_tool_ctx` can be evaluated to use `workspace_member_id`.

**Next step:** Decide whether `lookup_tool_ctx` should switch to `workspace_member_id`, then update `src/cli/tool_ctx.rs` and the test that pins the current behavior.

## Now

**Operator question (2026-12-29, from `migrate-memories-parent-walk` `3e0e2f407`):** Should a one-shot search (`lookup_tool_ctx`, `src/cli/tool_ctx.rs`) key an undeclared member by its exact workspace id? Today `codescout index` writes `b-app` while a search from `b/app` asks for `app` (differs only when two members share a directory name).

- **Option A (recommended):** Use `workspace_member_id` in `lookup_tool_ctx`, drop the `walk` parameter and `declared_member_id`, and update the test pinning the old key. Measured cost: ~0.08 s per search for a level-2 fixture member, ~0.17 s for a level-3 member under real `$HOME`, a few ms for a linked worktree.
- **Option B:** Keep current behavior (`declared_member_id` / directory name fallback).

## Closed

Not switched. The exact workspace id was built and tested (`0d89923bf`, branch `lookup-exact-member-key`, not merged): the one-shot search then finds the index of `codescout index`, but misses the one that a server started in the member's directory refreshes under the name on disk. The operator kept [[2026-12-30-a-workspace-member-keeps-the-name-in-its-own-project-toml]] on 2026-12-30: `codescout index` and the empty search name the edit that gives the member one name.
