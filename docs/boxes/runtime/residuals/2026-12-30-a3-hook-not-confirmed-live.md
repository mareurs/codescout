---
kind: entry
status: done
title: A3 hook not confirmed live
claimed_by: 9bb52739
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:cfebe4bd-4f2c-4e94-b0b9-7eb66970148f'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Not yet confirmed: whether the A3 hook (relativeWriteDenyReason in claude-plugins edit-guards.mjs) works in a real session whose cwd is under .worktrees/, and whether the mod host exports CLAUDE_PROJECT_DIR. If it does not, the guard allows the call, so the failure is silent. Check in a session started after the plugin reload.

**Promoted from:** scratch box of session b979af4a-f3a8-4f06-8bc8-df209a3f70e3, entry 2026-12-18-a3-hook-not-confirmed-live (moved by the root view of session cfebe4bd-4f2c-4e94-b0b9-7eb66970148f)

## Closed

Verified live on claude -p 2.1.358 and fixed in claude-plugins 793e766d (merged in b90e7f56): in the mod host $.env.get('CLAUDE_PROJECT_DIR') was null or inherited from a parent session, allowing an unpinned relative write from an isolation=worktree subagent into the main checkout; io-mod.mjs now reads CLAUDE_PROJECT_DIR from $.process.hookEnv(), and the live isolation=worktree subagent relative create_file is denied cleanly with no stray file written.
