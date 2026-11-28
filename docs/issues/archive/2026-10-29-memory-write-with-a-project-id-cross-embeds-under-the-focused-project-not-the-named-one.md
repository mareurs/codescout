---
kind: bug
status: fixed
tags:
- cluster/declared-not-wired
closed: 2026-10-31
opened: 2026-10-29
owner: marius
related:
- docs/issues/2026-10-29-semantic-search-project-id-takes-the-directory-name-not-the-declared-member-id.md
severity: medium
unverified: TRACKED c351f4a6969588c7 — forget ignoring project_id, a member dormant when a memory is filed, and the root project named by its workspace id while a member is focused. The fix, the four regression tests and a clean-tree gate are verified; those three cases are not.
---

# BUG: memory(write, project_id=<member>) puts the file in the member but cross-embeds it under the focused project's key

## Summary
The `memory` tool takes a `project_id` that scopes it to a workspace project. The file write honors it. The semantic cross-embed and the semantic anchors do not: they read `config.project.name` of the focused project, whatever `project_id` the call named.

## Class fit
`project_id` is declared in the tool's schema as "Scope to a workspace project ID" (src/tools/memory/mod.rs:907), yet two of the write's three effects never read it, so the declaration holds for the file and not for the embedding. The declaration is not executed in part of the call (the `declared-not-wired` trait). It differs from the class's other members because the same call does honor the parameter for the directory.

## Symptom (Effect)
Expected, from the code only: after `memory(action="write", project_id="thecrew-module", topic=..., content=...)` called with another project focused, the markdown lands in the member's memory directory and the cross-embedded point carries the focused project's id as its `project_id` payload and in its point id.

## Reproduction
Run 2026-10-30 on the in-memory store seam (no shared collection touched). In a gradle workspace with an `mcp-server` member and the root focused, `memory(write, project_id="mcp-server")` left 0 points under `mcp-server`. The new tests failed on `left: 0, right: 1` before the fix.

## Environment
Binary `a398925ea`, read from the source tree.

## Root cause
Read 2026-10-29.
- The write arm resolves the directory from the input: `resolve_memory_dir(&input, ctx)` (src/tools/memory/mod.rs:977), which routes through `resolve_memory_dirs` and `ws.memory_dir_for_project(&project_id)` (:587).
- It then calls `cross_embed_memory(ctx, topic, content)` (:1003) and `create_semantic_anchors(ctx, topic, content, &path_files)` (:1031). Neither receives `input`.
- `cross_embed_memory` reads `p.config.project.name` through `with_project_at(ctx.workspace_override...)` (:238-243), which is the focused project. The delete arm does the same when it derives the point id (:1155-1165).
So the embedding key and the file location can name two different projects.

## Evidence
The line references above. No runtime run.

## Hypotheses tried
None yet.

## Fix

- **SHA:** `4c32d4341` (`experiments`)
- **patch-id:** `718e5c2dbf189ea8bdfcbae575afa3eb28972b04`
Done 2026-10-30 in 4c32d4341 (branch `experiments`; patch-id 718e5c2dbf189ea8bdfcbae575afa3eb28972b04, from `git show 4c32d4341 | git patch-id --stable`).
- `Agent::semantic_key_for_project` (src/agent/mod.rs) gives the key for a named project: an activated project answers with `config.project.name`, a dormant one with its id, an unknown id is refused by name with the valid ids.
- `semantic_project_key` (src/tools/memory/mod.rs) returns that key when the call carries `project_id`, else the focused project's name, as before.
- `cross_embed_memory` and `create_semantic_anchors` take the call's `input` and use the helper. The anchor pass re-upserts the cross-embed's point id, so both must use one key.
- The delete arm, `remember` and `recall` use the helper too.
- Wider than the filed bug: `remember` and `recall` also ignored `project_id`. With only the write changed, a member's memory would have become unreadable from the parent, because `recall` read the focused key. The write fix needed the read side.
- `forget` is unchanged. The Qdrant `delete` ignores its `project_id` argument (src/memory/semantic_store.rs), so no key reaches it.
- Behavior change: a memory written with `project_id=<member>` while the parent is focused is no longer found by a `recall` with no `project_id`. It is found by `recall(project_id=<member>)`.

## Tests added
Red first, in src/tools/memory/tests.rs, on the new fixture `multi_project_ctx_with_store` (it keeps a handle on the in-memory store):
- `a_write_with_a_project_id_cross_embeds_under_the_named_project`
- `a_delete_with_a_project_id_removes_the_named_projects_point`
- `remember_with_a_project_id_files_under_the_named_project`
- `recall_with_a_project_id_reads_the_named_projects_points` also asserts that a recall without `project_id` does not return the member's memory. Without that half it passed on the old code, because `remember` and `recall` both ignored `project_id` and agreed.

Mutation probe: restoring the old focused-name lookup in the delete arm turned the delete test red (`left: 1, right: 0`). The write, remember and recall tests were red on the unfixed code. No probe was run on the `recall` arm alone.

## Workarounds
- Focus the member (`workspace(action="activate", path=<member id>)`) before writing, so the focused project and the named project agree.

## Resume

Closed 2026-10-31.
1. Clean-tree gate: done. `./scripts/gate.sh` in a throwaway worktree at `dd4737085` (experiments): PYTHON_LIGHT=0, FMT=0, CLIPPY=0, LEAN=0, DEFAULT=0, FMT_STATE=passed. The two [[operator-rules:OP-2]] failures seen on the combined tree are gone once the peer's retirement of [[operator-rules:OP-2]] is committed. The gate does not cover the heavy Python suites, server-stack, librarian code under LEAN, or the two ONNX weight tests; CI covers those.
2. Live check: done 2026-10-30 on a live server, on the shared store, not an isolated one: write, named recall, unscoped recall and delete with `project_id="codescout-embed"` behaved as fixed.
3. Remaining cases: `docs/issues/2026-10-31-memory-project-id-residuals-forget-ignores-it-and-two-key-cases-are-unobserved.md` (id [[2026-10-31-memory-project-id-residuals-forget-ignores-it-and-two-key-cases-are-unobserved]]).

## References
- docs/issues/2026-10-29-semantic-search-project-id-takes-the-directory-name-not-the-declared-member-id.md (the same id-versus-key theme; its fix made a member's `config.project.name` equal its workspace id, which hides this mismatch only when the member is focused)
- docs/trackers/issue-clusters/IC-3-declared-not-wired.md
