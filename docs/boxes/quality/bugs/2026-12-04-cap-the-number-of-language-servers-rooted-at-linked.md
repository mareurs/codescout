---
kind: entry
status: open
title: cap the number of language servers rooted at linked worktrees
created: 2026-12-04
entry_kind: bug
log:
- '2026-12-04 open created codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
severity: low
status_since: 2026-12-04
---

## Summary
The LSP pool allows 10 clients, and a rust-analyzer rooted at a linked worktree takes up to 5 GB RSS plus a fresh `target/` and a `cargo check` child. Several worktrees at once fill memory (seen: five servers of 3.7 to 5.7 GB, swap full).

## Open
Feature request. Not measured: the CPU, memory and target/ cost of the server and its check child after the first answer. Decide a cap, and what to evict (the least recently used worktree server).

Origin: [[2026-11-22-the-language-server-a-linked-worktree-gets-answers-its-first]]
