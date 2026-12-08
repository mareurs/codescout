---
kind: entry
status: open
title: memory recall in a linked worktree returns nothing, because points are keyed by the worktree's own project name
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
severity: med
status_since: 2026-12-08
anchors:
- src/tools/memory/mod.rs#semantic_project_key_at sha256:f0574e483eb2c069360fee5a2d09639c4fac7323b31930039c0315590ab4895c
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
Not made.
