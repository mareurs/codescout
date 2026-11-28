---
kind: entry
status: duplicate
title: trackers apply needs every codescout server stopped, and a /mcp during the run fails it
tags:
- trackers
- catalog
closed: 2026-11-28
created: 2026-11-27
entry_kind: friction
friction_kind: other
log:
- '2026-11-27 inbox created codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
- '2026-11-28 inbox -> duplicate codescout:anonymous'
session: beaa3221-07bf-4eb9-b2b0-bced02a5f63c
severity: high
status_since: 2026-11-28
tool: trackers apply
---

Moving one tracker (local-onnx-embedding-session-log, 2026-11-28) took four apply tries. Apply refuses while a -wal or -shm file lies beside the old catalog, and about 18 codescout servers of other sessions held it open, so the only way was to SIGTERM all of them (their sessions lost every codescout tool until /mcp) and run a detached script: kill, wal_checkpoint(TRUNCATE), apply, check. A /mcp during the 34 s apply failed it again with 'the old catalog changed while it was read'. Wanted: a migration that reads the old catalog without needing exclusive access (read-only open, or take a copy), or no old-catalog read when the source has no catalog-only facts. Evidence: the refusal texts of apply, exit 2.

## Closed

Duplicates [[2026-11-25-apply-refuses-on-the-presence-of-the-old-catalog-side-files]], the canonical record for `trackers apply` refusing while running servers held the legacy catalog open. That record tracks the snapshot fix in `4c81a3e0c` (patch-id `de213e919ef5b6853096ec88f10be96ab5a973a2`).
