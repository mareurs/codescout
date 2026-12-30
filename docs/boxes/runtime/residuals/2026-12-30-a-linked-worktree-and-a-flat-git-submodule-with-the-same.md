---
kind: entry
status: open
title: A linked worktree and a flat git submodule with the same name share one code index key
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Identified during `box-show-addresses-and-submodule-gitdir` (`6a97655f7`, pre-existing): linked worktree `member` and flat git submodule `member` of the same superproject both resolve to `<main>@member`.

**Next step:** Operator decision on whether flat submodule index keys may gain a distinct prefix (which would require re-indexing existing flat submodules).
