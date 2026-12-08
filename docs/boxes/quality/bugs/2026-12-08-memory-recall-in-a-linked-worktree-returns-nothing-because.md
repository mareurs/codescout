---
kind: entry
status: landed
title: memory recall in a linked worktree returns nothing, because points are keyed by the worktree's own project name
anchors:
- src/tools/memory/mod.rs#semantic_project_key_at sha256:f0574e483eb2c069360fee5a2d09639c4fac7323b31930039c0315590ab4895c
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-08 open -> landed codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
severity: med
status_since: 2026-12-08
---

## Summary
A session in a linked worktree lists and reads the main checkout's memory topics, but `memory(action="read", query=…)` finds none of them.

## Symptom
In `.worktrees/index-verify-worktree` on 2026-12-08, Qdrant backend: `memory(action="read", query="how to run the gate before completing a task")` returned `count 0` and named the store of project `index-verify-worktree`. `codescout index --verify` there reports memories `on_disk 73, in_store 0`, and its hint advises `codescout migrate-memories --in-place`.

## Root cause
`semantic_project_key_at` takes `config.project.name`. A worktree has no `project.toml` (gitignored), so the name is the directory name, and no point carries it.

## Known before
docs/issues/archive/2026-09-24-residual-worktree-memory-resolution-choice.md records that the vector memory index is per root and does not index inherited topics. It was not tested then.

## Fix
`a49d61756` on `experiments`. `src/memory/checkout.rs` is the one rule: a linked worktree reads its own points and the main checkout's, its own hides main's of the same bucket and title, it writes its own under `<main>@<worktree>`, and `remember` files a fact in main. Regression tests: `src/tools/memory/tests/worktree.rs`, `memory::checkout::tests`, and `verify_in_a_linked_worktree_covers_memories_from_both_checkouts`.

Limit: a topic that a branch changed through git alone is searched with main's text until it is written there or merged.
