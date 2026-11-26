---
kind: entry
status: dropped
title: 'SRI-12: `artifact_event` legibility'
closed: 2026-11-25
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 dropped created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-12
**Notes:** DROPPED 2026-09-01 - premise not established on live data. The 26.1% rate is an aggregate spanning TWO fixes: 6ba720bc (2026-08-16, advertise per-kind payload keys) cleared the 08-15 errors, and the with_hint messages landed 08-27. Since 08-27: 12 calls, 0 errors. Small n, so this is 'not established', NOT 'proven fixed' - reopen if the rate returns. Second of two tasks tonight scoped on an aggregate that straddled a fix
**Status:** dropped
**Task:** artifact_event legibility: make the kind->required-payload-keys mapping machine-reachable

## SRI-12 — `artifact_event` legibility

**Why:** worst error rate of any tool on the surface — **26.1% (6 of 23)** — and **100% of its failures are `missing_required_param`**, at 2,258 chars of per-request cost. The `kind`→required-payload-keys mapping (`note`→`text`, `status_change`→`to`, `verdict`→`outcome`, …) exists only as description prose, so it is not reachable by the machine at the moment of failure.

**Shape:** surface the mapping from prose into the schema, or make the error name the required keys **for the `kind` actually passed**.

**Acceptance:** a `create` call with a valid `kind` and a missing payload key errors naming that key. Re-judge its 7 never-passed params **after** the fix, never before — both time-travel actions (`artifact:state_at`, `librarian:workspace_state_at`) were attempted exactly once each and **both failed on the same missing param**, so a 0/2 discovery rate is what "never passed" can mean.
