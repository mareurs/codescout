---
kind: entry
status: open
title: 'BL-90: decide a cap for language servers rooted at linked worktrees'
created: 2026-12-18
entry_kind: task
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
status_since: 2026-12-18
---

**Phase:** 3. **Bug:** [[2026-12-04-cap-the-number-of-language-servers-rooted-at-linked]]

**Next:** Decide the cap and the eviction rule (a per-worktree cap or a lower global one, LRU); wontfix is possible.

**Status note:** triaged 2026-12-18, cleanup run 1. Evidence: The pool is global, `max_clients: 10` hardcoded at src/lsp/manager.rs:925, LRU with a cost tier at :1253; the config `max_lsp_clients` (src/config/workspace.rs:24) is not read by the manager.
