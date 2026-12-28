---
kind: entry
status: current
title: The agent of a session reads that its server was replaced or died, in the first tool result after it and in a refusal until it chooses a project
created: 2026-12-26
entry_kind: surface
log:
- '2026-12-26 current created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
reader: the main agent and the subagents of a session under the launcher
ships: all
status_since: 2026-12-26
anchors:
- src/server/swap.rs#swap_line sha256:3d3924a39cfc924fae75fb5d6443b6ab47cf020b19d73e53696e8b7d3fa189ef
- src/launcher/took_over.rs sha256:921d85b40019c2331ea2df3ebc553fd800c82599c0aa93f4ed1ed70f8d5d2ad5
- src/launcher/router.rs#DIED sha256:06e8bba32c16e57cfb26af3a249773a8f8a16996073fb3896a61ecdb0878d8ef
- src/tools/output_buffer.rs#OutputBuffer/before_swap sha256:57d9bc38a92a555976d80d3b114468c301c10c44f96f0d47f835881e4cfe3844
- src/tools/output_buffer.rs#OutputBuffer/swap_fact sha256:7d2812b8b69206e8d82fe3fbb184953ddc214b96d0ee53473dd95cc79737f6d9
---

**When:** three moments, each only when the server runs under the launcher (`codescout start`):
1. The first tool result of a server that took over ends with one line, once (`end_with_swap_line`, `src/server/swap.rs`): after a planned swap `swap_line`, after a death `TookOver::line` (`src/launcher/took_over.rs`).
2. After a death, when the dead server had another active project: each call with no root of its own (except `workspace`), each non-absolute `workspace=` pin, each non-absolute `workspace(action="activate", ...)` (for main agents and unrooted subagents), `resources/list`, and each project-dependent `resources/read` (all URIs except static `doc://`) is refused until an activate by absolute path (`lost_default`, `src/agent/default_project.rs`). For a subagent without its own root, the refusal names `workspace=` rather than `workspace(action="activate", ...)`. A call that was open at the death gets the error `DIED` from the launcher (`src/launcher/router.rs`), and calls held for a server that does not know `codescout/tookOver` get the refusal from the launcher.
3. A handle from before the swap adds the fact of the swap to its "gone" hint (`before_swap`, `src/tools/output_buffer.rs`).
**Fed by:** the start flag `--swapped-at`, the build's sha, and the request `codescout/tookOver` (time of death, where the project was, and its workspace root when it was a non-root member, read from the slot of the dead server).
**Holds / Must not hold:** what changed (build, time), what is gone (handles, write approvals), and the one next call that repairs it, with the path in it. Must not ask for `/mcp`: the swap is what made it needless. Must not say that a call "was not run" when it may have run in part (`DIED`). The launcher and the server must use the same words: both take them from `src/launcher/took_over.rs`.
