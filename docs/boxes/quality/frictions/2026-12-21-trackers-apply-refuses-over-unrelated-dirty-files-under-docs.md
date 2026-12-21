---
kind: entry
status: fixing
title: trackers apply refuses over unrelated dirty files under docs/trackers and its message gives no reason to refuse
tags:
- trackers
created: 2026-12-21
entry_kind: friction
friction_kind: gate-too-strict
log:
- '2026-12-21 inbox created codescout:e6a6c9f6-3468-4317-b3d1-de4b6b3f56c4'
- '2026-12-21 inbox -> fixing codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
session: e6a6c9f6-3468-4317-b3d1-de4b6b3f56c4
severity: med
status_since: 2026-12-21
tool: trackers
---

**Observed:** In a consumer repository, `codescout trackers apply <mapping>` for one tracker exited 1 with `refused`: seven other files under `docs/trackers/` each "has an uncommitted change, and this plan does not write or delete it. Commit or restore it, then run this again." The plan named none of them as a source; six had a 1-3 line diff and one was untracked. The sources and the files whose citations the plan rewrites were clean. Dirty files outside `docs/trackers/` were not refused. Nothing was written.

**Cause (read, 2026-12-21):** precondition (b), `dirty_paths` in `src/cli/trackers.rs` (~L1210-1230), refuses any changed path under `docs/trackers/` or the target folder that the plan does not touch, by design ("so a restore of apply's list cannot destroy another session's work"). The message says only "this plan does not write or delete it", which reads as a reason to proceed, not to refuse.

**Status at 0.15.0:** still shows (source read).

**Fix wanted:** either limit the check to the plan's own write and delete set, or state the reason in the refusal (a restore of apply's output could take your change with it) and print the exact `git stash push -- <paths>` to run. On a working repository with a busy tracker folder one tracker cannot move until the operator commits or stashes unrelated work of other sessions.

**Recovery:** none in-session; the files belonged to other work and were left alone.

Promoted from a consumer repository's frictions box (filed there 2026-11-26).

## Now

Fix landed in 0549be1e6 on experiments (not pushed, binary not yet rebuilt). Re-verify live after ./scripts/rb.sh and /mcp before closing fixed-verified.
