---
kind: entry
status: dropped
title: 'BL-90: decide a cap for language servers rooted at linked worktrees'
closed: 2026-12-29
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-29 open -> dropped codescout:11524cc6-514a-433f-9da3-1e332885a596'
status_since: 2026-12-29
---

**Phase:** 3. **Bug:** [[2026-12-04-cap-the-number-of-language-servers-rooted-at-linked]]

**Next:** Decide the cap and the eviction rule (a per-worktree cap or a lower global one, LRU); wontfix is possible.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: The pool is global, `max_clients: 10` hardcoded at src/lsp/manager.rs:925, LRU with a cost tier at :1253; the config `max_lsp_clients` (src/config/workspace.rs:24) is not read by the manager.

## Closed

The operator's decision, given through a delegate on 2026-12-29: no separate cap for servers rooted at linked worktrees now. The pool of each codescout server holds 10 clients and evicts the least recently used. One reading on 2026-12-29: 18 language-server processes, 4.1 GB of 125 GB. Open it again when language servers fill the memory once more, with a measurement of that moment.
