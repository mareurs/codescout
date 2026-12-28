---
kind: entry
status: inbox
title: 'Two worktrees tested inside one with-slot lease: the second run reused the first one''s binary and printed a green verdict'
created: 2026-12-28
entry_kind: friction
log:
- '2026-12-28 inbox created codescout:ad5e0942-a8e5-49f6-b478-80972e2b1e72'
severity: med
status_since: 2026-12-28
---

**What happened:** check4.sh ran cargo test in mcp-surface-slim, then in home-without-activate, under one lease. Both share the leased target dir and the package hash, and the second tree's files were older than the build, so cargo printed "Finished in 0.46s" and ran the first tree's tests: 6762 passed, with none of the second branch's own tests in the output.
**What I did:** compared the counts, dropped the verdict, queued one lease per worktree, touched the sources and grep for the new test names.
**Worth keeping:** one lease per checkout; a green run counts only if the new tests are in its output.

**Promoted from:** scratch box of session ad5e0942-a8e5-49f6-b478-80972e2b1e72, entry 2026-12-27-two-worktrees-tested-inside-one-with-slot-lease-the-second
