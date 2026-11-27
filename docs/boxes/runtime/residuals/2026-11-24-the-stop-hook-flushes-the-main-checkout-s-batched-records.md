---
kind: entry
status: done
title: The Stop hook flushes the main checkout's batched records first, so a batched box written in a linked worktree depends on that order; it needs a companion release
closed: 2026-11-27
created: 2026-11-24
direction: box
entry_kind: residual
log:
- '2026-11-24 open created codescout:ef7129b4-315f-48f6-a643-7d5ac9b2c3e3'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: batched boxes in a linked worktree, minor M-5
status_since: 2026-11-27
---

**What is open:** the companion Stop hook (box-flush-stop.mjs) flushes the main checkout first, then the linked worktree. This is minor M-5 of the batched-boxes-in-a-linked-worktree slice, deferred in the final review. Fixing it changes the hook, so it needs a companion release (../claude-plugins/scripts/release.sh codescout-companion). That release was not approved.

**Why it waits:** the peer session codescout-8f reported a move of the box folder to .codescout/box/, with a hook change on the claude-plugins branch feat/hook-box-dir-20261124. I did not verify that report. Changing the same hook twice before the move ships would collide with it.

**What closes it:** after the box-folder move and its hook change ship, re-read box-flush-stop.mjs, make the flush order independent of which checkout runs it (or document the order in the hook), add its test, and release the companion.

## Closed

Verified 2026-11-27 in claude-plugins: box-flush-stop.mjs lists every checkout with git worktree list, main first, whatever the cwd (header, lines 15-17), and box-flush-stop.test.sh covers it (line 131: two flushes, main checkout first).
