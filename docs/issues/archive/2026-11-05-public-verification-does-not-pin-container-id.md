---
id: f0e56c3c59f66b42
kind: bug
status: fixed
title: Public verification accepts different container IDs under one reused worker name
tags:
- cluster/guard-narrower-than-its-name
- agent-lifecycle
closed: 2026-11-05
opened: 2026-11-05
owner: marius
severity: high
---

# BUG: Public verification accepts replacement worker containers

## Summary
native_check pins the worker name but accepts a different Docker container ID for a later public check if name, image and label match. Two checks can therefore qualify different candidates while the manifest reports one successful round.

## Class fit

[[ic-14-guard-narrower-than-its-name:IC-14]]: the public verification worker identity mismatch guard promises exact worker identity but checks only the current image and label behind a mutable name. Unlike guards missing an entire worker, this one revalidates a name while omitting cross-check container-ID continuity.

## Symptom (Effect)
Two sequential native_check calls both return zero while public-worker-identities.jsonl records container id-A and then id-B under the same name, image and ownership label.

## Reproduction
Run python3 -B /tmp/workflow-reproduce-20261105.py. The native-check reproduction mocks only subprocess Docker replies: inspect returns two live records with identical name/image/label and differing IDs; exec returns zero. Both checks are accepted. This proves adapter acceptance, not that an actual Docker replacement happened during qualification.

## Environment
Research worktree base f89af31e371268944b4e5e920f27a591bfe7bf75 plus verified composition changes, 2026-11-05. Private copied Python module under /tmp/workflow-repros-20261105/tree.

## Root cause
record-owner.json stores only name. Each native_check resolves a fresh ID and executes on that ID without comparing it with the ID used by the prior check or native job owner.

## Evidence
/tmp/workflow-repros-20261105/worker-replacement.json records the two accepted IDs; reproduction exits zero. Native identity checks occur in workflow.py lines 29-50 in reviewed snapshot.

## Hypotheses tried
Applied the replacement response on two real native_check calls in an isolated imported copy; second call was accepted.

## Fix

Pin the exact container ID alongside the previously witnessed native worker name; re-inspect image/label/liveness and reject a different ID before exec.

## Tests added

NativeIdentityTests.test_replaced_container_id_is_rejected_between_checks observed RED then GREEN. Additional negative cases reject image/label mismatch and ambiguous live workers. Corrected native v2 readback confirms one container ID and job owner through all public commands.

## Workarounds
Do not recycle a worker name during an attempt; this is operational avoidance, not a code guard.

## Resume

Defect fixed and verified in the research worktree. No further repair on this issue; integration onto experiments and the future paid calibration are separate. No push.

## Fix provenance

- **SHA:** `0998c3b64f81c13331db26e0091ff25404272c66` (`research/fixed-acceptance-population-20261101`, unmerged)
- **patch-id:** `971ae969a0c1417a98d387e1c314a1fec4dbf3b2`

Full research worktree gate passed all five lanes; current lifecycle/composition suite34 tests and actual native controls3/3 passed. Keep unarchived until integrated and verified on experiments.

## References
Plan [[2026-11-05-verified-worker-composition]] requires same worker identity and latest-candidate verification.
