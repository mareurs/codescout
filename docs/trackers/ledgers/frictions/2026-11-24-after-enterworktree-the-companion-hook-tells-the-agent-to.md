---
kind: entry
status: inbox
title: After EnterWorktree the companion hook tells the agent to activate another session's worktree
tags:
- hooks
created: 2026-11-24
entry_kind: friction
friction_kind: other
log:
- '2026-11-24 inbox created codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
session: b93b94fc-25c1-47de-aa74-0d437673c264
severity: low
status_since: 2026-11-24
tool: EnterWorktree
---

The hook that runs after EnterWorktree said to call workspace(action="activate") on the worktree batched-worktree-20261124 and that the MCP write tools stay blocked until then. The session had entered box-template-bundles-20261124. The named worktree belongs to a peer session (branch feat/batched-worktree-20261124). A session that follows the text writes into the peer worktree. The agent activated the worktree it had entered, with read_only=false: the first activation came back read-only (a foreign root opens read-only by default), which would have blocked every subagent edit. Expected: the hook names the path that EnterWorktree returned, and says that a foreign root opens read-only unless read_only=false is given.
