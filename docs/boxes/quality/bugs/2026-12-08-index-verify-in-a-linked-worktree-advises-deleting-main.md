---
kind: entry
status: fixed
title: index --verify in a linked worktree advises deleting main orphan memory points with a delete that only changes the worktree
closed: 2026-12-11
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:0e605d6d-986a-4cca-a9c9-899cdfc9a34c'
- '2026-12-11 open -> landed codescout:anonymous'
- '2026-12-11 landed -> fixed codescout:anonymous'
severity: low
status_since: 2026-12-11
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
The combined worktree report keeps both checkouts' findings and asks the caller to run `codescout index --verify` from the main checkout before repairing a topic. Single-checkout reports name the repair for each kind of finding.

The regression fixture put one orphan point in each checkout and a shared topic on disk in main with no vector point. Before the fix the combined orphan hint proposed one unscoped `memory(action='delete', topic=<name>)` call. The fixed report names the follow-up verification and the main report names both repairs. The related worktree deletion test confirms that worktree deletion leaves main's point in place.

All 18 targeted tests and `./scripts/gate.sh --check` passed.

## Fix provenance

- **SHA:** `979a928534ef32c6d7d665daae3ce81b675d878f` (`experiments`)
- **patch-id:** `63bb98e85b040e17e32563f77695c97e63939181`

## Closed

The regression test confirms that worktree verification asks for a separate main checkout check, while the single-checkout report names the local repairs. The full development gate passed.
