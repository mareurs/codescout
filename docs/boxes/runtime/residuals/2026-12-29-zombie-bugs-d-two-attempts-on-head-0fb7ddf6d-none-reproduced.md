---
kind: entry
status: done
title: 'Zombie bugs D: two attempts on HEAD 0fb7ddf6d, none reproduced; no zombie closed'
closed: 2026-12-30
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:11524cc6-514a-433f-9da3-1e332885a596'
- '2026-12-30 open -> done codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
status_since: 2026-12-30
---

parallel-background-command-replies (bug 2026-11-22): 3 run_command calls in one message with run_in_background and distinct echo markers. Each handle bound to its own command and its own output (bg_5 ALPHA, bg_6 BRAVO, bg_7 CHARLIE). One round only; the original report came from Promise.allSettled in agent script code and an older record path (/tmp/codescout-bg/), so this does not prove it gone. Next try: the same from `codescout py` with asyncio or a thread pool.
symbols-returns-stale-ranges (bug 2026-11-22): its reproduction needs .worktrees/ecc-bfs-identity-20261110; that worktree does not exist any more. Cannot reproduce; wontfix is possible with that reason.
adversarial_query_shapes: passed (27.9 s) in the full nextest --lib run on HEAD; one more data point for zombie, not a reproduction.
Not tried: atomic_write (needs Windows), opus-review (a mining task, not a code bug), edit_file heading + workspace pin (re-run needs a linked worktree and a librarian-managed file), worktree-guard cd chain (harness strips the command), read_file not found (already not reproduced once).

**Promoted from:** scratch box of session 966ccd7c-c443-48a4-8f56-f284200a07d6, entry 2026-12-17-zombie-bugs-d-two-attempts-on-head-0fb7ddf6d-none-reproduced (moved by the root view of session 11524cc6-514a-433f-9da3-1e332885a596)

## Closed

The two bugs it tried (parallel background replies, stale symbol ranges) are wontfix. The zombies it did not try keep their own entries in quality/bugs.
