---
id: '5e2a0ee73b27a6c6'
kind: bug
status: open
title: '`memory(action="delete")` answers ok for a topic only the project''s secondary layout holds, and removes nothing'
owners:
- marius
tags:
- cluster/selector-narrower-than-its-population
opened: 2026-11-19
severity: medium
unverified: 'Not established: the probe of 2026-11-19 was a temporary test that was removed after it ran, and it was not re-run when this file was written (the evidence below is that run, read from the task report, plus the code read again today); whether the dashboard delete path has the same blind spot; whether a worktree session with a secondary-only topic behaves the same. No fix exists, so there is no regression test.'
---

# BUG: `memory(action="delete")` answers ok for a topic only the project's secondary layout holds, and removes nothing

## Summary

In a workspace, `memory(action="delete", project_id=<member>, topic=<t>)` answers `"ok"` when the topic `<t>` exists only in the member's own layout (`<member>/.codescout/memories`). Nothing is removed: the next `list` still shows the topic and the file is still on disk. The caller is told a delete happened that did not.

## Class fit

The delete resolves the topic through the write target only, a path narrower than the population that `list` and `read` search (primary, secondary and inherited layouts). It runs to the end over the subset, answers well-formed, and the topic it never examined is not marked. That is the trait of this class: a resolution path narrower than the population its caller's intent implies. It differs from the class's other members in that the narrow side is a write and the answer is `ok`, not a zero.

## Symptom (Effect)

- `delete` answers `"ok"`; `list` with the same `project_id` still returns the topic; `read` still returns its text; the file still exists.
- The only recovery today is to delete the file by hand, which also leaves its anchor sidecar.

## Reproduction

Measured 2026-11-19 by a temporary test during Task 5 of the plan `docs/superpowers/plans/2026-11-19-memory-intent-core-step-1.md` (SDD report `task-5-report.md`, "Fix report 1", in the git-ignored workspace `.superpowers/sdd/2026-11-19-memory-intent-core-step-1/`), then removed:

1. Fixture `workspace_ctx_with_sub_project` (`src/tools/memory/tests.rs`): a workspace with a member `svc`. Seed the topic `only-local` in `svc/.codescout/memories/only-local.md` only, not in `<workspace>/.codescout/projects/svc/memories`.
2. `memory(action="delete", topic="only-local", project_id="svc")` returned `Ok("ok")`.
3. `memory(action="list", project_id="svc")` still answered `{"topics":["only-local"]}`, and `svc/.codescout/memories/only-local.md` still existed.

## Environment

Branch `feat/memory-intent-core-20261119` at `9669e7080`, 2026-11-19. The delete arm is unchanged by that branch.

## Root cause

Read again 2026-11-19 in `src/tools/memory/mod.rs`:

- The `delete` arm (from `"delete" => {`, about line 1372) calls `resolve_memory_dirs`, then `dirs.inherited_holder(topic)`. That check refuses only a topic that a linked worktree sees through from the main checkout (inherited layout) and that the worktree's own directory does not hold.
- It then calls `guarded_delete(&MemoryStore::from_dir(dirs.primary)?, topic)`. `guarded_delete` (`src/memory/guarded.rs:164`) removes the file and the sidecar in the primary directory and treats a missing file as success.
- `dirs.secondary` is not consulted. `MemoryReadDirs::list_union` (`mod.rs:583`) unions primary, secondary and inherited, which is why `list` still shows the topic.

So a topic held only by `secondary` is neither refused nor removed, and the arm falls through to `Ok("ok")`.

## Evidence

The reproduction above; the code lines above. The same blind spot made the new section actions (`add`, `edit`, `drop`) refuse such a topic as missing; the branch fixed that for them only (`held_only_by_the_other_layout`, `src/tools/memory/intent.rs`, commit `9669e7080`). `delete` was left as it was and is the subject of this file.

## Hypotheses tried

None beyond reading the code. The fix is not designed here.

## Fix

Not started. A design should start from `held_only_by_the_other_layout` in `src/tools/memory/intent.rs`: the same check in the `delete` arm would refuse the call with a hint that names the call reaching the member's own layout (`workspace=<member root>` without `project_id`), as the section actions do. Whether `delete` should instead remove the secondary copy is a decision for the operator: a worktree never writes into another checkout, and the secondary layout is the member's own.

## Tests added

None. The bug is open.

## Workarounds

Pin the call to the member's root (`workspace="<member root>"`, no `project_id`): that makes the member's own layout the write target, so `delete` should then remove the file and its sidecar. The pin was run end to end for `add` (commit `9669e7080`, test `a_section_verb_on_a_topic_only_the_other_layout_holds_is_refused_without_a_write_hint`), not for `delete`: verify with `list`.

## Resume

Add the check to the `delete` arm, with a red test on `workspace_ctx_with_sub_project` that seeds `only-local` in the member's own layout and asserts that `delete` is refused (or removes the file, per the operator's choice) and that `list` agrees with the answer.

## References

- `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/trackers/capability-proposals.md` `CAP-14`
- `docs/adrs/2026-08-27-negative-results-name-their-scope.md`
