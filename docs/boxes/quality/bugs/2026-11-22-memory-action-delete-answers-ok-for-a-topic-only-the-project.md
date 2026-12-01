---
kind: entry
status: fixed
title: '`memory(action="delete")` answers ok for a topic only the project''s secondary layout holds, leaves the file and the listing, and may delete the topic''s searchable copy'
closed: 2026-11-22
created: 2026-11-22
entry_kind: bug
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> fixed codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
severity: medium
status_since: 2026-11-22
unverified: 'Not established: the probe of 2026-11-19 was a temporary test that was removed after it ran, and it was not re-run when this file was written (the evidence is that run, read from the task report, plus the code read again today); the deletion of the topic''s semantic point is read from the code (`mod.rs:1414-1430`) and was never run, so it is not known that a search by meaning stops finding the topic; whether the dashboard delete path has the same blind spot; whether a worktree session with a secondary-only topic behaves the same. No fix exists, so there is no regression test.'
---

## Summary

In a workspace, `memory(action="delete", project_id=<member>, topic=<t>)` answers `"ok"` when the topic `<t>` exists only in the member's own layout (`<member>/.codescout/memories`). The file is not removed: the next `list` still shows the topic and the file is still on disk (measured). The caller is told a delete happened that did not happen to the file.

Read from the code, not measured: the same call then deletes the topic's semantic point (its searchable copy) without condition, so the file can stay while `read` with a `query` stops finding it.

## Symptom (Effect)

- `delete` answers `"ok"`; `list` with the same `project_id` still returns the topic; the file still exists (all measured in the probe below).
- Read from the code, not measured: the topic's semantic point is deleted as well, so a search by meaning (`read` with `query`) may stop returning a topic whose file is still there.
- The file can be removed by hand (which leaves its anchor sidecar) or through the pin in `## Workarounds`.

## Reproduction

Measured 2026-11-19 by a temporary test during Task 5 of the plan `docs/superpowers/plans/2026-11-19-memory-intent-core-step-1.md` (SDD report `task-5-report.md`, "Fix report 1", in the git-ignored workspace `.superpowers/sdd/2026-11-19-memory-intent-core-step-1/`), then removed:

1. Fixture `workspace_ctx_with_sub_project` (`src/tools/memory/tests.rs`): a workspace with a member `svc`. Seed the topic `only-local` in `svc/.codescout/memories/only-local.md` only, not in `<workspace>/.codescout/projects/svc/memories`.
2. `memory(action="delete", topic="only-local", project_id="svc")` returned `Ok("ok")`.
3. `memory(action="list", project_id="svc")` still answered `{"topics":["only-local"]}`, and `svc/.codescout/memories/only-local.md` still existed.

The probe checked the listing and the file only. It did not search by meaning afterwards, so the point deletion below is not measured.

## Environment

Branch `feat/memory-intent-core-20261119` at `9669e7080`, 2026-11-19. The delete arm is unchanged by that branch.

## Root cause

Read again 2026-11-19 in `src/tools/memory/mod.rs`:

- The `delete` arm (from `"delete" => {`, about line 1372) calls `resolve_memory_dirs`, then `dirs.inherited_holder(topic)` (`:1389`). That check refuses only a topic that a linked worktree sees through from the main checkout (inherited layout) and that the worktree's own directory does not hold.
- It then calls `guarded_delete(&MemoryStore::from_dir(dirs.primary)?, topic)` (`:1405`). `guarded_delete` (`src/memory/guarded.rs:164`) removes the file and the sidecar in the primary directory and treats a missing file as success.
- `dirs.secondary` is not consulted. `MemoryReadDirs::list_union` (`mod.rs:583`) unions primary, secondary and inherited, which is why `list` still shows the topic.
- After `guarded_delete` returns, and when the call is not `private`, the arm resolves the project key and deletes the semantic point `point_id_for(project_id, "structured", topic)` (`:1414-1430`; the delete result is dropped with `let _ =`). Nothing before it checks that a file was removed. This is read from the code; no probe ran the call and then searched.

So a topic held only by `secondary` is neither refused nor removed, the arm falls through to `Ok("ok")`, and the topic's searchable copy goes with it.

## Evidence

The reproduction above; the code lines above. The same blind spot made the new section actions (`add`, `edit`, `drop`) refuse such a topic as missing; the branch fixed that for them only (`held_only_by_the_other_layout`, `src/tools/memory/intent.rs`, commit `9669e7080`). `delete` was left as it was and is the subject of this file.

## Hypotheses tried

None beyond reading the code. The fix is not designed here.

## Fix

Not started. The refusal must come before the semantic-point deletion, or the point goes while the file stays. A design should start from `held_only_by_the_other_layout` in `src/tools/memory/intent.rs`: the same check in the `delete` arm would refuse the call with a hint that names the call reaching the member's own layout (`workspace=<member root>` without `project_id`), as the section actions do. Whether `delete` should instead remove the secondary copy is a decision for the operator: a worktree never writes into another checkout, and the secondary layout is the member's own.

## Tests added

None. The bug is open.

## Workarounds

Pin the call to the member's root (`workspace="<member root>"`, no `project_id`): that makes the member's own layout the write target, so `delete` should then remove the file and its sidecar. The pin was run end to end for `add` (commit `9669e7080`, test `a_section_verb_on_a_topic_only_the_other_layout_holds_is_refused_without_a_write_hint`), not for `delete`: verify with `list`. Deleting the file by hand also works and leaves its anchor sidecar.

## Resume

Add the check to the `delete` arm before the semantic-point deletion, with a red test on `workspace_ctx_with_sub_project` that seeds `only-local` in the member's own layout and asserts that `delete` is refused (or removes the file, per the operator's choice), that `list` agrees with the answer, and that the topic's semantic point is untouched when the call is refused.

## References

- `docs/issues/archive/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/trackers/capability-proposals.md` `CAP-14`
- `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`

## Closed

Fixed by efe4ddfe3 (patch-id 3e1d05b33702e0e949bbddd02b6c2b97b1dee829), on experiments, not pushed. The delete arm of `memory` now calls `intent::held_only_by_the_other_layout` before it touches the file, the listing or the semantic copy, and refuses a topic that only the other layout holds. Test `delete_of_a_topic_only_the_other_layout_holds_is_refused_and_removes_nothing` was red before the fix. A mutation probe that removes the check turns it red again. The probe was proven applied with cmp. The full gate was not green on this branch because of the open flake in `two_flushes_at_once_commit_once` (see its bug entry), which is independent of this change.
