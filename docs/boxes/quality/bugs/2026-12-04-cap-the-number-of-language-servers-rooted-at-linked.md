---
kind: entry
status: wontfix
title: cap the number of language servers rooted at linked worktrees
closed: 2026-12-29
created: 2026-12-04
entry_kind: bug
log:
- '2026-12-04 open created codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
- '2026-12-29 open -> wontfix codescout:11524cc6-514a-433f-9da3-1e332885a596'
severity: low
status_since: 2026-12-29
---

## Summary
The LSP pool allows 10 clients, and a rust-analyzer rooted at a linked worktree takes up to 5 GB RSS plus a fresh `target/` and a `cargo check` child. Several worktrees at once fill memory (seen: five servers of 3.7 to 5.7 GB, swap full).

## Open
Feature request. Not measured: the CPU, memory and target/ cost of the server and its check child after the first answer. Decide a cap, and what to evict (the least recently used worktree server).

Read in the code 2026-12-18 (HEAD 7637856d0): a global cap exists. `LspManager` starts with `max_clients: 10` (`src/lsp/manager.rs:925`), `evict_lru_if_at_capacity` evicts when the pool is at the cap, and it picks by (restart-cost tier, last use), so Kotlin and Java servers go last; idle clients are also reaped after `idle_ttl`. What the entry asks for is narrower: a cap for servers rooted at linked worktrees only, with the least recently used worktree server evicted first. That does not exist. A snapshot of 2026-12-18 shows 14 `rust-analyzer` processes, the largest 1.2 GB; this is one reading and not the 3.7 to 5.7 GB of the sighting, so the cost is still not measured. The cap value is the operator's decision.

Origin: [[2026-11-22-the-language-server-a-linked-worktree-gets-answers-its-first]]

## Closed

The operator's decision, given through a delegate on 2026-12-29: no cap for worktree servers now. The global cap of 10 with eviction of the least recently used stays. Open it again with a measurement when language servers fill the memory.
