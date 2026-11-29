---
id: ec430b3a1b23cdcb
kind: bug
status: fixed
title: Lifecycle qualifier confuses native probe connection with background job owner
tags:
- cluster/attribute-derived-at-container-granularity
closed: 2026-11-05
opened: 2026-11-04
---

# Lifecycle qualifier confuses native probe connection with background job owner

## Class fit

The qualifier attributes job ownership from the total number of native containers, rather than the specific server holding the job record. Unlike source-container attribution bugs, this is a conservative false rejection of a valid runtime; arbitrary first-container selection would create a wrong-owner risk.

## Observation

Offline actual-client run agent-lifecycle-20261105-v1/negative stopped at the continuation limit, with zero provider forwards and no transport errors. It created two native MCP launch records; both exact owned containers were absent after cleanup. The qualifier incorrectly required exactly one launch record, so it rejected the control. The previous paid pair also produced two native containers per CLI session.

## Impact

Connection inventory is not the identity of the server owning a background job. Requiring one launch prevents valid lifecycle qualification; selecting an arbitrary launch could poll the wrong server.

## Required fix and verification

Resolve the exact job owner by reading its structured record from identity-checked owned live containers, require one match, then pin that owner for subsequent polls. Report connection inventory separately from job-owner continuity. Preserve v1 as failed qualification evidence and rerun in a fresh root; no provider access.


Implemented and verified: native_record resolves one identity-checked container actually holding the exact job record, pins it, and uses that same owner for subsequent polls. Two actual native connections remain a separately reported inventory. OwnerTests.test_probe_connection_is_not_assumed_to_own_the_job observed RED then GREEN. Native v5 success and failed-job controls independently confirmed the same owner through running→terminal states and original-handle reads. Research commit f89af31e371268944b4e5e920f27a591bfe7bf75 on research/fixed-acceptance-population-20261101; stable patch-id b6635eb237a411a4bc62a3184794683a694a15a2. Full worktree gate exited0 (all five lanes0), lifecycle18/18 and native offline controls3/3. Not integrated into experiments or the legacy paid launcher.

## Evidence

/home/marius/.cache/codescout-resident/codescout/agent-lifecycle-20261105-v1/negative/summary.json and lifecycle-receipt.json. Job @bg_00000033 exited 1; no credentials read or paid requests forwarded. Regression test test_probe_connection_is_not_assumed_to_own_the_job observed RED against the one-launch assumption.


## Fix provenance

- **SHA:** `f89af31e371268944b4e5e920f27a591bfe7bf75` (`research/fixed-acceptance-population-20261101`, unmerged)
- **patch-id:** `b6635eb237a411a4bc62a3184794683a694a15a2`

Verified in the research worktree. Do not archive as an experiments fix until integrated and verified there.
