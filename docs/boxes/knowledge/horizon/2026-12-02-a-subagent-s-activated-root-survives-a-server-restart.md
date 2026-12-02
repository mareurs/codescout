---
kind: entry
status: open
title: A subagent's activated root survives a server restart
created: 2026-12-02
entry_kind: idea
log:
- '2026-12-02 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
status_since: 2026-12-02
---

**Idea.** The roots a subagent activates live only in the server's memory (`src/agent/principal_roots.rs`). After `/mcp` or a crash, a subagent's unpinned write resolves to the main agent's project with no signal, and the companion's own copy of the root lets its worktree guard pass the write.

**Options.** Persist `principal -> root` under the per-user state directory, keyed by the session; or carry the root in the companion's call record, which changes the format on both sides.

**Found by** the final review of `docs/superpowers/plans/2026-12-02-subagent-workspace.md`. Shipped as a stated limit in the `workspace-state` guide.
