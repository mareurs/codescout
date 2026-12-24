---
kind: entry
status: done
title: 'gate-slots: reading the pool log and the RAM-tier plan first showed that the 30 GB slot was designed, and stopped a wrong fix'
closed: 2026-12-24
created: 2026-12-15
entry_kind: win
log:
- '2026-12-15 open created codescout:0156d842-1900-4c26-aa21-990727c3e47e'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The symptom was "every new worktree builds a slot of about 30 GB". Before any edit I read `gate-pool.log` and `docs/superpowers/plans/2026-10-31-gate-ram-tier.md`. Since 2026-12-14 the 62 disk leases had neither `CARGO_PROFILE_DEV_DEBUG=line-tables-only` nor `CARGO_INCREMENTAL=0` and held 29 to 31 GB a slot; the 443 RAM leases had both and held 11 to 13 GB for the same code. The plan's case V4 asserted that a disk lease exports neither, and the issue of 2026-10-30 called the debug-info trade-off "the operator's call".

**Counterfactual:** Without that read I would have built the first fix that the symptom suggests (empty the slot of a removed worktree). That fix does not shrink a slot, and it makes the next lease build cold, about 30 GB written again. I would also have changed V4 without knowing that I reversed a recorded choice. I asked for the decision, and the operator chose the two settings on disk plus a free-space limit.

**Worth keeping:** when a size symptom has a pool log, compare the leases by the settings they ran with, before you choose a lever.

## Closed

The work it describes has ended. Fix landed. (scripts/slot-pool.sh:1062 (disk leases now set line-tables-only))
