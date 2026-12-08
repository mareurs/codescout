---
kind: entry
status: open
title: index --verify in a linked worktree advises deleting main orphan memory points with a delete that only changes the worktree
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
severity: low
status_since: 2026-12-08
---

## Summary
In a linked worktree, the `memories` block of `codescout index --verify` lists orphan points that belong to the main checkout, and its hint says to drop them with `memory(action="delete", topic=<name>)`. From a worktree that call deletes only the worktree own point, so the orphan stays.

## Symptom
In `.worktrees/worktree-memory-recall` on 2026-12-08: `orphan_count 7`, the same 7 titles as in the main checkout, with the hint above.

## Root cause
Read from code, the delete was not run there: `memory_coverage_hint` in `src/tools/semantic/index.rs` does not know that the report covers two keys. The `delete` arm removes `point_id_for(own key, "structured", topic)` only (`src/tools/memory/mod.rs`), which the test `a_topic_write_and_delete_in_a_worktree_leave_mains_point_alone` pins.

## Known before
Made visible by a49d61756: before it, a worktree reported `in_store 0` and so no orphans.

## Fix
Not made. A likely shape: in a linked worktree the hint says to run the delete in the main checkout.
