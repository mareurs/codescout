---
kind: entry
status: duplicate
title: After EnterWorktree the companion hook tells the agent to activate another session's worktree
tags:
- hooks
closed: 2026-12-20
created: 2026-11-24
entry_kind: friction
friction_kind: other
log:
- '2026-11-24 inbox created codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
- '2026-12-20 inbox -> duplicate codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
session: b93b94fc-25c1-47de-aa74-0d437673c264
severity: low
status_since: 2026-12-20
tool: EnterWorktree
---

The hook that runs after EnterWorktree said to call workspace(action="activate") on the worktree batched-worktree-20261124 and that the MCP write tools stay blocked until then. The session had entered box-template-bundles-20261124. The named worktree belongs to a peer session (branch feat/batched-worktree-20261124). A session that follows the text writes into the peer worktree. The agent activated the worktree it had entered, with read_only=false: the first activation came back read-only (a foreign root opens read-only by default), which would have blocked every subagent edit. Expected: the hook names the path that EnterWorktree returned, and says that a foreign root opens read-only unless read_only=false is given.

## Closed

Moved on 2026-12-20 to the claude-plugins repository, `quality/frictions` entry 2026-12-20-after-enterworktree-the-companion-hook-tells-the-agent-to, because the hook or text it names lives there. This entry stays as the record of the move; the work continues in that entry.
