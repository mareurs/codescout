---
status: fixed
opened: 2026-10-24
closed: 2026-10-30
severity: low
owner: marius
related:
- docs/issues/archive/2026-10-19-a-pinned-projects-memory-vectors-go-into-the-default-projects-embeddings-database.md
tags:
- cluster/unclassified
kind: bug
unverified: "The race itself was never reproduced: the window is between async calls and no hook provokes a concurrent activate. The fix is pinned by a test of what the call hands each consumer (Agent.memory_pin_log), not by an observed split. Gate 2026-10-30 green on a clean worktree (fmt, clippy, lean, default, python light). switch_focus inside one workspace is not covered."
---

# BUG: a memory call resolves its root three times, so a concurrent `activate` between them can write project A's row into B's database embedded with B's model

## Summary

A `memory` call that has no `workspace=` pin resolves "the current default root" independently in three places: `Agent::with_project_at` (project id and root), `Agent::memory_embedder_for` and `Agent::semantic_memory_store_for`. Another caller sharing the process that `activate`s a different project between those resolutions makes them disagree.

## Class fit

A target that is validated or read once is read again later for the same decision, so a change of the target between the reads is not seen. It is the same trait as the time-of-check to time-of-use bug filed for the pinned directory: here the reads are of the session default rather than of a path on disk.

## Symptom (Effect)

Not observed. The possible outcome: a row carrying project A's id (from the first resolution) is embedded with the model of project B and written into B's `.codescout/embeddings` database (from the later resolutions), so B's database holds a foreign project's row in a vector space that is not its own.

## Reproduction

Not yet reproducible. Best lead: two callers on one server, one running `memory(write)` unpinned in a loop, the other alternating `workspace(activate)` between two projects with different embedding models; then list each project's `*.memories.db` for rows whose `project_id` is not the database's own project.

## Environment

Linux, branch `fix/b-20261024` from `experiments` 30f3e728d.

## Root cause

Inferred from the code, not measured:

- `src/tools/memory/mod.rs` `cross_embed_memory` and `create_semantic_anchors` read `(project_id, root)` with `ctx.agent.with_project_at(ctx.workspace_override, ..)`, then call `ctx.agent.memory_embedder_for(ctx.workspace_override)` and `ctx.agent.semantic_memory_store_for(ctx.workspace_override)`. With `workspace_override == None` each of the three resolves `project_root()` on its own.
- A pinned call (`Some(root)`) is not affected: all three resolve the same pin. Only an unpinned call can see the default move.
- Resolving once and passing the resolved root down was not done: the `Memory/call` arms do not resolve a root before the embedder and store calls, and resolving it there would change the no-project behaviour (`require_project_root_for` errors where `semantic_memory_store_for(None)` falls back to the home directory), which is more than a small diff.

## Evidence

The call sites named above; nothing else.

## Hypotheses tried

None.

## Fix

Not implemented. Candidate: resolve the root (or `None`) once at the top of each memory action and pass `Some(&root)` as the override to `memory_embedder_for` and `semantic_memory_store_for`, deciding explicitly what a call with no project should do.


**Checked 2026-10-27 before any code: the candidate is not decision-free.** `Memory/call` and its helpers resolve the pin at about 30 sites (`grep -n workspace_override src/tools/memory/mod.rs`). Resolving once and passing `Some(&root)` would route every one of them through `Agent::with_project_at(Some(root))`, which runs `ensure_resident(root)` and then looks up `inner.workspaces` by the canonical root before taking the workspace's focused project. `None` takes `inner.default_workspace()`. The two are the same workspace only when `root` is the WORKSPACE root. A `p.root` read from the focused sub-project (for example `crates/codescout-embed` in this workspace) would instead be treated as a new pinned workspace (inferred from reading `with_project_at`; not run). So the fix needs two things this file does not yet have: an accessor for the default workspace's root, and a decision on what a call with no active project does (today `with_project_at(None)` errors with `No active project`, while `semantic_memory_store_for_backend` takes `self.project_root().await`, an `Option`, and hands `None` to the directory resolver; what directory that gives was not checked). A race test also needs a hook between the resolutions. The code states the per-call resolution is deliberate (`semantic_memory_store_for_backend` resolves the root "on EVERY call, from this call's pin or else the CURRENT default" so a store never outlives an `activate`), so a fix changes a documented choice.

Not started. Classified as a design item, not a mechanical fix.


**Done 2026-10-30 in the commit that follows this file's `fix(memory): pin a write's resolutions to one root` (SHA in Resume).** The narrow fix from "Re-read 2026-10-30":
- `Agent::default_workspace_root()` (src/agent/mod.rs) reads `AgentInner.default_workspace_root`.
- `call_pin` (src/tools/memory/mod.rs) returns the call's own pin, else that root read once. `cross_embed_memory` pins at the top and passes the pin to the project key, `with_project_at`, `memory_embedder_for`, `semantic_memory_store_for` and (via `find_semantic_anchors`) `require_project_root_for`. The two functions that were `cross_embed_memory` and `create_semantic_anchors` are one now (see the double-embed bug), so the "more than three resolutions" of the anchor pass collapsed into the same pin.
- The test blocker was removed with a test-only seam: `Agent.memory_pin_log` records the `workspace_override` each `memory_embedder_for` / `semantic_memory_store_for` call received, BEFORE the test-double bypass.
- Not covered: `switch_focus` inside one workspace still moves the focused project between reads; the other `Memory/call` arms (remember, recall, delete) were not changed and resolve once each; the log shows the pin handed over, it does not provoke a real concurrent `activate`.

## Tests added

`an_unpinned_cross_embed_pins_every_resolution_to_one_default_root` (src/tools/memory/tests.rs). Red first for the stated reason: `left: [None, None]`, `right: [Some(root), Some(root)]`. Green after the fix. It pins that the embedder and the store receive one explicit root; it cannot show a race, only that the shared pin is what the code hands to each. No mutation probe beyond the red-before state (the unfixed code is the mutation).

## Workarounds

Pin the project (`workspace=`) on memory calls when several callers share the server.

## Resume

Read `cross_embed_memory`, `create_semantic_anchors` and the `remember`/`recall`/`forget` arms of `Memory::call` in `src/tools/memory/mod.rs`; decide the no-project behaviour, then thread one resolved root through.

**Re-read 2026-10-30, a narrower fix exists, and its test is the blocker.** Read this session: `cross_embed_memory` and `create_semantic_anchors` (`src/tools/memory/mod.rs`), `semantic_project_key`, `with_project_at`, `ensure_resident`, `memory_embedder_for_with`, `semantic_memory_store_for_backend`, `project_root`. Not run.

- Both functions call `with_project_at(ctx.workspace_override, ..)` FIRST, and `with_project_at(None)` already errors `No active project`. So the no-project question the section above raises does not arise inside these two functions: no call reaches the embedder or the store without a default.
- `AgentInner.default_workspace_root` is a field, and `activate` sets it. `ensure_resident(root)` returns at once when `root` is resident, and `with_project_at(Some(workspace_root))` takes the workspace's focused project, the same one `None` takes. So one new accessor, `Agent::default_workspace_root()`, read once at the top of each function and used as the pin for every later call, would make all resolutions agree. The sub-project concern above does not apply, because the pin is the WORKSPACE root and not the focused project's root.
- The call is then consistent for A even after a concurrent `activate(B)`: `activate` clears the registry, and `ensure_resident(A)` reloads A. This keeps the documented rule that a store never outlives an `activate`, because the pin lives for one call.
- Limit: `switch_focus` inside the same workspace still moves the focused project between reads. The pin does not cover it.
- `create_semantic_anchors` also reads `require_project_root_for` and `code_search`, so it has more than three resolutions.

**Why it was not built: no test can see the fix.** Under `cfg(test)`, `memory_embedder_for` returns an installed double before it resolves any root, and `semantic_memory_store_for_backend` does the same for the store. A test through `cross_embed_memory` therefore cannot observe which root either one resolved, so reverting the fix would leave every such test green. A test of the new accessor alone would not show that the two call sites use it. A real test needs the `_with` / `_backend` seams (which take an injected resolver) to be reachable from the memory call path, which is a larger change. Decide whether to build that seam first or accept a weak test.


**Fixed 2026-10-30, SHA f12eb6b3e on branch worktree-agent-a3aee1a8919a0949f (patch-id `ba13f6189dab68acd8e45f8296b1584cf94fa97d`).** Re-verified at the bytes first: the separate `workspace_override` resolutions were still in `cross_embed_memory` / `create_semantic_anchors`. Test and limits in Fix and Tests added.

## References

- `src/tools/memory/mod.rs`
- `src/agent/mod.rs` (`memory_embedder_for`, `semantic_memory_store_for`)

## Fix provenance

- **SHA:** `f12eb6b3edabcf909435907f71a2aee24d90e0aa` (`experiments`)
- **patch-id:** `ba13f6189dab68acd8e45f8296b1584cf94fa97d`
