---
kind: entry
status: open
title: lookup_tool_ctx can now use the exact workspace_member_id instead of directory name
created: 2026-12-29
direction: memory-and-surface
entry_kind: residual
log:
- '2026-12-29 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: migrate-memories-parent-walk
status_since: 2026-12-29
---

`src/cli/tool_ctx.rs::lookup_tool_ctx` keys an undeclared workspace member by its directory name because `workspace_member_id` used to walk the entire ancestor workspace (seconds under `$HOME`). As a result, a search from a colliding undeclared member `b/app` does not use the `b-app` key that `codescout index` writes.

Now that `migrate-memories-parent-walk` (`560a2292c`, `d85cfb66c`, `3e0e2f407`) makes `workspace_member_id` fast (~52–61 ms on `$HOME` / level-1 members), `lookup_tool_ctx` can be evaluated to use `workspace_member_id`.

**Next step:** Decide whether `lookup_tool_ctx` should switch to `workspace_member_id`, then update `src/cli/tool_ctx.rs` and the test that pins the current behavior.
