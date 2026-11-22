---
id: '433eca005c0d5df8'
kind: bug
status: mitigated
title: Native qualification launches without enough headroom for concurrent project gate
tags:
- cluster/unclassified
- effort-steering
closed: 2026-11-12
no_fix_commit: Versioned ignored controller growth guards and consuming tests, independently mutation-checked; no commit.
opened: 2026-11-12
owner: marius
severity: medium
unverified: 'Actual fresh16qualification/resume still unstarted: capacity below92GiB and cleanup decision pending.'
---

## Observed

Qualification v3 and the project gate ran concurrently. The qualification stopped at attempt9 after9closed native workflows, because current host resource admission failed. A subsequent statfs measurement reported84,519,120,896available root bytes, below the registered85,899,345,920byte floor. The gate target had grown from the earlier36GiB observation to40GiB by du; qualification root occupied3.7GiB. These observations establish insufficient current capacity, not an exclusive attribution of all host growth to this session.

## Impact

Ten attempt records, one invalid, six unexecuted, zero private grade fields and no grades directory. The invalid record conservatively retains unknown cost;9actual closed scripted receipts show zero client cost, zero forwarding and no real credential read. The stopped root is immutable failed qualification evidence, not a model-quality result. See evidence/native-feedback-preparation-20261112/qualification-v3-stopped-v1.json under the experiment tracker.

## Correction

Keep the80GiB registered floor. Complete the host gate before starting a fresh native batch; measure capacity beyond the floor for growth rather than treating initial floor success as a batch reservation. Preserve stopped evidence. Identify only session-owned closed build caches, and obtain the operator decision before deleting frozen build trees. A new batch must use a new registration/root. No runtime efficacy or paid admission established.

## Fresh preparation — 2026-11-12

Normal qualification v4 registration has been prepared without launching actors. It retains the exact16schedule/tasks/context and changes source binding only for the two reviewed consuming tests. The new controller requires92GiB available at launch (80GiB original floor plus12GiB growth margin), writes an exclusive capacity observation and refuses before dispatch below it. Actual capacity-only invocation measured87,508,193,280available bytes against98,784,247,808required, launch_admitted:false/exit2. The stopped v3root remains unchanged. The unbound resume v5driver carries the same margin check before any new initial actor batch. Its preparer requires completed normal v4, preventing premature resume control. No cleanup, actor invocation or paid admission performed by this preparation.

## Current boundary evidence

Seven new boundary tests pass, including the separately copied resume-v5guard. Actual normal-v4scripted preflight is ready:true while higher-margin launch admission is false; these answer different questions. The preflight is saved as preflight-offline.json and does not create the output campaign root or a paid reservation. Read-only inventory finished0:8,904files hashed per cache; retained source digests, stdout/stderr and closed receipts all reopen correctly. Inventory SHA9ade1ea796636595ceae82e34e60b5fefe632d2672441d4e0e72fb4440be7677. No references found among inspected processes/running-container mounts, with1,044processes not fully inspectable. This is a scoped observation, not proof of global nonuse. No deletion authorization has arrived and no cache has been removed.

## Guard verification and remaining dependency

Independent final focused review passes14tests;3actual mutations across both growth guard sites are killed,0survivors/inconclusive. No source/API/dependency mismatch found. Final report preserved in the experiment evidence folder as fresh-qualification-growth-review-v1.json SHA282b3f3177c4f94b86d79430d69d79ab2df0e871c5f3f6ef3abe31e02833111a. The software mitigation is present and pre-dispatch refusal observed; actual full-batch completion remains unverified. Latest root capacity86,881,480,704bytes remains below98,784,247,808required. No deletion, model/provider call or paid admission. Approval of a cache decision must not be inferred from automatic goal continuation.

## Class fit

Unclassified experiment orchestration defect: passing an instantaneous disk threshold did not reserve growth capacity for two concurrent jobs. The safety guard worked and stopped the batch; this differs from an ENOSPC compiler failure misgraded as a model failure.
