---
id: '389d5f429f5194f3'
kind: bug
status: wontfix
title: Embedding runtime profile leaves hidden relay tmpfs mounts unverified
tags:
- effort-steering
- validation
- cluster/unclassified
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-10
owner: marius
severity: medium
---

# BUG: relay mount validation omits HostConfig.Tmpfs

## Summary

The new prospective embedding profile validates Docker Mounts but not HostConfig.Tmpfs. Actual Docker inspection shows tmpfs masks are absent from Mounts, so a check of that array alone does not cover all relay mounts.

## Class fit

Namespace/representation coverage gap discovered while qualifying the new runtime. No paid repair run has used this profile.

## Symptom (Effect)

A hardened relay using the task image inherited a writable anonymous /mnt_tmp volume and correctly failed the existing mount check. A subsequent control explicitly masked that path with a small read-only tmpfs: all native canaries passed, while Mounts showed only the script bind and HostConfig.Tmpfs carried the mask separately. That successful control does not prove rejection of arbitrary tmpfs declarations.

## Reproduction

Resident evidence-cohort-20261110/common-obscura-421-v1/native-canaries-v4/relay-before.json includes the inherited volume. The v5 counterpart has Mounts containing only /relay.py and HostConfig.Tmpfs={/mnt_tmp: ro,noexec,nosuid,nodev,size=1m}.

## Root cause

The module assumes the Mounts array is the complete mount namespace. It never checks HostConfig.Tmpfs.

## Evidence

Actual before-inspection records and v4 refusal/v5 successful four-operation canaries. The source is uncommitted and under independent review.

## Fix

Implemented in local WIP and preserved in custody commit d7236b843. HostConfig.Tmpfs must exactly match /mnt_tmp:ro,noexec,nosuid,nodev,size=1m; unknown paths and writable/executable substitutions reject. Anonymous writable volumes still reject. Original accepted masks were reproduced before the guard, final mutation removal is killed, and live corrected-profile controls pass on both projects. Runtime source remains uncommitted because the final product gate has an unresolved Rust integration red; no paid admission.

## Tests added

Pending negative tests on real-shaped Tmpfs fields, plus actual runtime replay. Do not claim live completeness from the synthetic mount fixture alone.

## Workarounds

Keep paid admission closed and retain both refused and successful controls.

## Resume

After the current immutable review finishes, add RED coverage, implement the exact mask guard and replay the real relay profile.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
