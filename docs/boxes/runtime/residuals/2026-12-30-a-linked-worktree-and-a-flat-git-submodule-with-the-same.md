---
kind: entry
status: done
title: A linked worktree and a flat git submodule with the same name share one code index key
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Identified during `box-show-addresses-and-submodule-gitdir` (`6a97655f7`, pre-existing): linked worktree `member` and flat git submodule `member` of the same superproject both resolve to `<main>@member`.

**Next step:** Operator decision on whether flat submodule index keys may gain a distinct prefix (which would require re-indexing existing flat submodules).

## Closed

Fixed in f57b519f4 (merged into experiments at 40680d9fa). The index key of every git submodule is now `<super>@modules%2F<name>` (and `<super>@worktrees%2F<wt>%2Fmodules%2F<name>` inside a linked worktree), which no linked worktree can produce because git worktree names hold no `/`. Plain worktrees keep `<super>@<name>`. Each submodule that already had an index under `<super>@<name>` needs one `codescout index` rebuild; its old chunks stay unused in the store. Verified by 4,306 lib tests, 449 `cli_box` tests, 13 `cli_index` tests, 4/4 killed mutations, and Opus review across 26 checkout topologies.
