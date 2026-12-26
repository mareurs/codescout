---
kind: entry
status: open
title: 'A session that works in another active project takes a new release by itself: the new server activates that project from the slot'
created: 2026-12-26
entry_kind: idea
log:
- '2026-12-26 open created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
source: build of the release launcher, 2026-12-26
status_since: 2026-12-26
when: later
---

A server under the launcher says no to a swap while its active project is not the one it started with (`blockers_of`, `src/server/swap.rs`). So a session that works in an activated worktree never takes a release by itself: it needs one `/mcp`, or an activation of the start project.

Since the launcher's recovery work the slot of the server names that project (`moved`, `src/launcher/took_over.rs`). The new server could activate it before the first client line, and the reason would no longer hold a swap back.

**Before it is built:** count how often `blocked_by` names this reason, in how many sessions. **Risk:** the new server activates another project than the agent thinks; the same rule as after a death (refuse until chosen) must hold when the activation fails.
