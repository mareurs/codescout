---
kind: entry
status: done
title: linked_worktree in memory::intent::boxes re-derives what CurrentProject already holds, so two places answer is this root a linked worktree
closed: 2026-11-27
created: 2026-11-23
direction: box
entry_kind: residual
log:
- '2026-11-23 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: B1 of the repo-memories S1 plan, 2026-11-23
status_since: 2026-11-27
---

**Open.** `linked_worktree` (`src/memory/intent/boxes.rs`, about line 108) derives the checkout and the main checkout of a root from `lookup_git_root`, `is_linked_worktree` and `worktree_main_root`. `CurrentProject` already holds `git_root` and `main_root`. `box_root` in `src/tools/memory/intent.rs` calls `linked_worktree`, so the question has two answers on the memory route and one on the CLI route. What would close it: one function beside `current_project` or in `util::path_security` answers "is this root a linked worktree, and where is its main checkout", and both callers use it.

**Came from.** Point 2 of `box-domain-module-memory-intent-boxes-depends-on-the-cli`, split off when point 1 closed (B1 of `docs/superpowers/plans/2026-11-23-repo-memories-s1-laws-box-and-write-rules.md`). Point 3 of that entry (two meanings of `DocDoor.root()`) is closed by E6a: the trait doc now states the contract and `box_root` resolves the worktree root when the write gate is open.

## Closed

Fixed 2026-11-27: one linked_checkout answers the worktree question for resolve and the box route (commit 'fix(librarian): one linked_checkout answers...', merged to experiments; gate green).
