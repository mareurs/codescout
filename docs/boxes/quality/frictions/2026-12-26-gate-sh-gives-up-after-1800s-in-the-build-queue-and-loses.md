---
kind: entry
status: inbox
title: gate.sh gives up after 1800s in the build queue and loses its place, although the queue is first in, first out
created: 2026-12-26
entry_kind: friction
log:
- '2026-12-26 inbox created codescout:dccb64c1-06b5-49a7-8584-974c28ba712f'
severity: med
status_since: 2026-12-26
---

**What happened (2026-12-27):** a release gate (`scripts/gate.sh`, clean worktree of `experiments`) waited 1800 s behind a targeted run, printed "nothing was run. Run again when it ends" and exited 2. Run again on the version with the queue (`a901cae7d`), it was at "queue position 1" when its 1800 s ended, exited 2 again, and the next start got position 4 with 3 older runs ahead. One hour, no lane run.

**Cost:** 60 minutes, three starts. A run that waits its whole limit goes to the end of the queue, so with a busy machine (load 25, one compile of 26 minutes) the longest waiter can be the one that never runs.

**What worked:** `CODESCOUT_GATE_POOL_WAIT_S=14400`. The refusal does not name that variable; two other sessions already set 3600 by hand.

**Wanted:** the refusal names `CODESCOUT_GATE_POOL_WAIT_S`, or a run at position 1 keeps its place, or the default limit is longer now that the queue is fair.
