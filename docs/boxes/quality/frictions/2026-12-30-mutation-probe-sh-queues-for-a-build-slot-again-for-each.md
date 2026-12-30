---
kind: entry
status: inbox
title: mutation-probe.sh queues for a build slot again for each mutation, so a set of 12+ mutations takes hours on a busy machine
created: 2026-12-30
entry_kind: friction
friction_kind: latency
log:
- '2026-12-30 inbox created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-30
tool: mutation-probe.sh
---

Each invocation of `scripts/mutation-probe.sh` enters the `with-slot.sh` build queue anew. On a busy machine with 6-8 queued builds, a loop of 12 `mutation-probe.sh` calls finished 1 mutation in 24 minutes, whereas running all 12 mutations under a single `scripts/with-slot.sh` lease took 28 minutes total.

**Would help:** Support passing multiple `--find`/`--replace` mutation pairs in one `scripts/mutation-probe.sh` invocation under a single leased build slot.
