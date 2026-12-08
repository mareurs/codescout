---
id: '2db5e6fbda0834c2'
kind: bug
status: wontfix
title: Pilot cleanup rejects failed remove even after container is absent
tags:
- cluster/unclassified
closed: 2026-12-08
opened: 2026-11-04
owner: marius
severity: low
---

# BUG: Pilot cleanup rejects failed removal before checking final absence

## Summary
A zero-cost scripted qualification exited during cleanup when exact owned-container removal returned1. A subsequent independent inspect found that exact container absent. This conservatively aborts qualification; no provider request occurred.


2026-11-05 rediscovery: lifecycle qualifier v2 reached a successful native continuation (same CLI session, original handle read, terminal exit 0), then legacy cleanup raised CalledProcessError on docker rm -f. Independent docker ps -a --filter label=codescout.hfa returned no containers. Raw v2 receipts are preserved. The new offline qualifier uses an identity-scoped helper checking exact absence after any removal result; closed pilot worker files remain unchanged.

## Class fit
Unclassified asynchronous resource-cleanup defect. An intermediate process exit is treated as the final cleanup outcome. It differs from unsafe deletion because identity was checked before removal and the false failure stops rather than broadens scope.

## Symptom (Effect)
Background job @bg_00000019 failed at run.py cleanup(), subprocess.run docker rm with check=True. Container8873746a7d9b8e61087628a5dafb41ff82e288269488b0085f8c1a9f5460f3d9 returned1; subsequent docker inspect returned1 and `error: no such object`.

## Reproduction
Preserved final qualification directory and @bg_00000019 log. Removal stderr was captured inside CalledProcessError but not retained in the report; exact initial Docker reason is unverified.

## Environment
Linux Docker, containers launched with --rm and exact generated names/identity labels; fingerprint e5215deb2a8f1d40de467cbc78f89c48d47c8cdff30d89c59b4328bec63d3954.

## Root cause
Observed: check=True prevents the final absence check after removal returns nonzero. A race with Docker auto-removal is inferred from --rm plus subsequent absence, not proved by the missing stderr.

## Evidence
Background job @bg_00000019; independent Docker inspect of the exact id. No broad cleanup or peer-container mutation.

## Fix
Pending: preserve remove stderr and decide success from observed final absence after verifying ownership. For the current frozen campaign, retain this failed zero-cost qualification attempt and rerun the fixture using unchanged reviewed code. A paid cleanup error must stop and recover terminal cost before any later cell.

## Tests added
None for asynchronous removal yet; foreign-image/label removal is already regression-tested.

## Fix commit
None.

## Triage (2026-12-08)

The original hint-authority pilot is retired on `experiments`. The archived study retains the original frozen controller and its follow-up qualification work. Keep this report as evidence for any future replay of that study.
