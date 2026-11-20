---
id: '721ee800e9d7ac4c'
kind: bug
status: open
title: The anchor root of a memory write by `project_id` is the focused project's root, not the root of the project the topic belongs to
owners:
- marius
tags:
- cluster/accepted-parameter-silently-dropped
opened: 2026-11-19
severity: low
unverified: 'Not established: that anything goes wrong at runtime (nothing was run: the effect is inferred from the code, including what the anchor step does with a root of another project); whether a workspace session can have a focused project other than the member the call names in practice; that `Workspace::project_root_by_id` is the right root for a topic stored under `<workspace>/.codescout/projects/<id>/memories`; the Workarounds pin was not run. No fix exists, so there is no regression test.'
---

# BUG: the anchor root of a memory write by `project_id` is the focused project's root, not the root of the project the topic belongs to

## Summary

In a workspace, `memory(action="write", project_id=<member>, ...)` stores the topic in the member's memory directory, but resolves its code anchors against the root of the workspace's focused project. The new section verbs (`add`, `edit`, `drop`) read the same expression and inherit it. When the focused project is not the member, the anchor step hashes paths against the wrong tree.

## Class fit

The call carries two ways to say which project it is about, `project_id` and the session's focus. The store follows `project_id`, and the anchor root follows the focus, so a parameter the caller set is honoured for one path and dropped for the other. The call succeeds and shows no sign of it. That is the trait of this class: a parameter accepted at the boundary and discarded downstream. It differs from the class's other members in that the parameter is not dropped everywhere: it is applied to the store and dropped for the anchors, so the effect is a mixed result, not an absent one.

## Symptom (Effect)

Not observed. This is read from the code (see Root cause); no call was run against a workspace with a focused project other than the member. The expected effect: the anchor sidecar of a member's topic holds hashes of files taken from, or missing in, the focused project's tree, and the anchor step's outcome (a dropped anchor, a re-hash of another file) reports no error.

## Reproduction

Not yet reproducible by the filer. A start: a workspace with two member projects with a file of the same relative path but different content, focus on the first, `memory(action="write", project_id="<second>", topic="t", content="see `src/a.rs`")`, then compare the sidecar hash with the hash of the file in the second project.

## Environment

Branch `feat/memory-intent-core-20261119` at `502a45131`, 2026-11-19; read only.

## Root cause

Re-read by the filer on 2026-11-19:

- The section verbs: `topic_verb` (`src/tools/memory/intent.rs:136`) resolves the store with `super::resolve_memory_dirs(input, ctx)` (`:163`), which honours `project_id` (`src/tools/memory/mod.rs:695-821`, the lookup `ws.memory_dir_for_project(&project_id)` at `:777`), then takes `anchor_root` from `ctx.agent.require_project_root_for(ctx.workspace_override.as_deref())` (`intent.rs:181-185`). `project_id` is not an input of that call.
- The whole-topic `write`: its arm computes `anchor_root` with the same expression (`src/tools/memory/mod.rs:1186-1193`) and the store with `resolve_memory_dir(&input, ctx)` (`:1214`), so the same split exists there. The post-write embedding also reads the root the same way (`:1247`). This confirms that the section verbs share the behaviour with `write` and did not introduce it.
- `require_project_root_for` (`src/agent/mod.rs:1443-1449`) returns the focused project's root of the workspace named by `workspace_override`, or of the default workspace.
- The root reaches `update_anchors_on_write` and `update_anchors_on_section_write` through `write_then_anchor` (`src/memory/guarded.rs:138-154`), which hashes the cited paths against it.

## Evidence

The citations above; the filer confirmed that the `write` arm uses the same expression.

## Hypotheses tried

None beyond reading. Source: Task 5 review, `.superpowers/sdd/2026-11-19-memory-intent-core-step-1/progress.md` (git-ignored).

## Fix

Not started. A design to start from: resolve the root by id with the by-id resolver `resolve_root` or `Workspace::project_root_by_id` that `resolve_memory_dirs` already uses for the secondary layout, and use it for `anchor_root` in both arms. Which root a topic in the workspace-level layout (`<workspace>/.codescout/projects/<id>/memories`) should anchor against is the operator's call if the member's root is not the right one.

## Tests added

None. The bug is open.

## Workarounds

Pin the call to the member's own root (`workspace="<member root>"`, no `project_id`): then the focused project is the member, and the store and the anchor root agree. Not run for this file.

## Resume

Write the reproduction under Reproduction as a test in `src/tools/memory/tests.rs` on `workspace_ctx_with_sub_project`, confirm the wrong hash, then fix both arms together.

## References

- `src/tools/memory/intent.rs`, `src/tools/memory/mod.rs`, `src/agent/mod.rs`, `src/memory/guarded.rs`
- `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (the branch that found it)
- `docs/adrs/2026-08-27-negative-results-name-their-scope.md`
