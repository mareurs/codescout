---
kind: entry
status: done
title: 'auto-reindex: begin_project_sync reads the ambient lock dir, so its HeldElsewhere test needs a lock_dir seam'
closed: 2026-12-01
created: 2026-12-01
entry_kind: friction
log:
- '2026-12-01 open created codescout:anonymous'
- '2026-12-01 open -> done codescout:anonymous'
status_since: 2026-12-01
---

**What happened:** My plan for the characterization tests of `Agent::begin_project_sync` (commit 88a7eae42) said `Agent::new(None)` is enough. It is enough for the `Idle` and `AlreadyRunning` paths. The `HeldElsewhere` path calls `crate::retrieval::index_lock::peek(project_id)`, which reads the real per-user runtime dir (`per_user_runtime_dir()`), not a test dir. `peek_in` and `acquire_in` are the seams, and `begin_project_sync` does not take a lock dir.

**What I did:** The plan changes: `begin_project_sync` gets a `lock_dir: Option<&Path>` argument (the `SyncOpts.index_lock_dir` shape), and the test holds the lock with `acquire_in` in a temp dir. No test touches the real runtime dir.

**Worth keeping:** A function that I extract and then test must show its ambient reads (env, dirs, locks) in its signature, or the test either pollutes the real dir or skips the path.

## Closed

The plan it describes was carried out: begin_project_sync takes lock_dir (76be7f4de) and the three characterization tests use it (61ef5d1ba, on experiments).
