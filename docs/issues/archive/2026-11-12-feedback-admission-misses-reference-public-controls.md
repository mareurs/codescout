---
id: fe23922870e3df1d
kind: bug
status: wontfix
title: Repair-only admission reuses a baseline-only public compile proof
tags:
- cluster/unclassified
- effort-steering
- evaluation-integrity
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-12
owner: marius
severity: medium
unverified: No paid admission or new actor run has used this intermediate policy. Regression and concrete reference controls are pending.
---

# BUG: Repair-only admission reuses a baseline-only public compile proof

## Summary

The prospective native-public-feedback design requires the ordinary and broader public compile scopes on both baseline and reference. The new FeedbackAdmission.verify_paid currently delegates its public_commands role directly to the legacy baseline-only verifier. Its inspected loop reopens only task.source and the configured public_checks rows; it has no reference source/control branch. Therefore that role alone cannot establish the newly required reference/public overlap.

## Class fit

Temporarily unclassified experimental admission contract gap. This is a versioned research preparation proof missing an additional source state, rather than a product repair defect or a grader outcome bug.

## Symptom (Effect)

Seven-role composition may report its public command role ready after reopening only baseline receipts. No full new paid admission is claimed: fresh task preparation, final qualification and review remain open.

## Reproduction

Read feedback_admission.verify_paid in managed worktree2aa6: public_commands maps to the imported paid_admission.verify_public_commands with no new-policy option. Read that verifier: source is always task.source and evidence rows enumerate only public.public_checks. A focused regression should require an explicit baseline/reference inventory and two exact compile scopes, rejecting the legacy baseline-only shape.

## Environment

Managed revision /home/marius/.codex/worktrees/2aa6/codescout; native-public-feedback-v1; source snapshot task3-controller retained in the effort-steering tracker. Old cf66 sources stay unchanged.

## Root cause

The reused leaf validates its original baseline contract. The new composition does not yet extend that contract to reference controls.

## Evidence

Native public-feedback design a9c77953d7e8ce09 and implementation plan f4c24b91d21fe0a7 Task4. Inspected functions above; no paid run or efficacy inference.

## Hypotheses tried

No speculative production fix. Scouted the reused verifier and new composition before changes.

## Fix

Local new-policy verifier now requires exact ordinary/broader commands on both states, reopens private config/record bindings, derives the reference from baseline plus canonical patch in a private temporary tree, compares its full input digest, then delegates actual command receipts for each source to the unchanged legacy reader. The reference bytes/private record stay outside actor packets. Intermediate source custody112members is retained; real fresh reference controls, final gate and independent review remain pending.

## Tests added

Seven focused new-policy tests now pass. The original regression was observed RED: the legacy baseline-only shape was accepted, while the valid new baseline/reference shape was rejected. After correction, both sources are reopened for both scopes, the reference is independently re-derived by applying the bound canonical record.patch to a scratch baseline copy, and missing/borrowed/failing/drifted controls are rejected. The test fixture's initial receipt/source directory overlap was corrected separately; its failed intermediate output is retained. Full feedback suite79passes and full effort suite497passes with68explicit native/Docker skips.

## Workarounds

Keep new paid admission closed until Task4 and final qualification finish.

## Resume

The current controller owns this local repair. Preserve original failed preparation receipts and continue source-only qualification in frozen task order.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
