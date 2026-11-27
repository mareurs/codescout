---
kind: entry
status: fixed-verified
title: 'box migrate: one git add of 1226 paths is slow'
closed: 2026-11-27
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-27
tool: codescout box migrate
---

The first add of all moved paths in one call took long. Batches of 30 names worked. The printed line could print batches.

## Closed

Fixed by 62f12386f and f5d75d442 (and b4f432640 for the printed line). Cause, measured: the add itself takes 0.013 s with no hook; the time was in scripts/post-index-change-stage-log.sh, which scanned every named path for each path (quadratic) and ran one query over the last 50000 rows of usage.db for each named path. Measured on a scratch repo with 1226 files and the real hooks: one git add of 1226 named paths took 38.6 s before, 2.6 s now with no usage.db and 10.8 s now with the real 800 MB usage.db (a per-path query would have taken about 5 minutes). Batches of 30 were slower than one add (112 s), so the printed line stays one pipeline. tests/hooks-discrimination.sh: 451 passed, 0 failed, including case 19b (a shim counts sqlite3 runs: 4 for 30 paths, 62 with a query per path) and the three suffix cases. Not measured: the full migrate --apply on a real tree, and a run with a busy machine.
