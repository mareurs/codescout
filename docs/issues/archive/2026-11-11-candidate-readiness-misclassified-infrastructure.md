---
id: '21a0cf77020b065f'
kind: bug
status: wontfix
title: Candidate-broken source fails readiness canaries and invalidates the entire campaign
tags:
- cluster/unclassified
- effort-steering
- evaluation-validity
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-11
owner: marius
severity: high
unverified: 'TRACKED d96c176fdac2802f: local WIP correction; final full runtime qualification/gate/review not completed.'
---

# Candidate-broken source is classified as infrastructure invalid

## Summary
A controlled R challenge input with a deliberately invalid Cargo manifest fails a baseline references canary. invoke_native reports measurement_invalid true before any actor starts. The runner would stop the entire campaign instead of retaining the candidate as a workflow/quality outcome.

## Class fit
Unclassified: evaluation validity at candidate source and tool readiness. Initial project onboarding must be qualified, but a changed candidate can invalidate a source-dependent semantic witness without establishing broken infrastructure.

## Symptom (Effect)
Actual zero-forward control candidate-nonreadiness-v1 reports ReadinessViolation: public operation witness not observed: references; actor_started false, cost_usd0, cost_is_final true, context/capture/cleanup flags false, state incomplete with2previous turns. The known intervention replaced rust/Cargo.toml with invalid TOML; no provider call or private grade ran.

## Reproduction
cf66 .superpowers/sdd/2026-11-10-campaign-integration/qualify_candidate_nonreadiness.py; full raw output at /var/tmp/ep11-01a15/candidate-nonreadiness-v1. The standalone controller exited0 and retained observed.json. Do not rerun this control merely to inspect it.

## Root cause
validate_readiness requires the same positive source-dependent probe needles on every phase. invoke_native catches its failure as an infrastructure exception, without distinguishing a changed candidate from initial source qualification. The exact source-caused versus service diagnostic details are being inspected before choosing a correction.

## Evidence
The recorded source intervention and actual native refusal are preserved. Existing positive native controls passed on the same frozen runtime. No claim is made that every readiness error is a candidate failure.

## Fix

Implemented locally in cf66, uncommitted. Bind the physical initial task as source_baseline and check it against the registered task/source hash. Baseline source retains all positive semantic witnesses. A changed candidate retains runtime identity, active root/languages/tools, current index/memory, exact arguments and successful RPC checks, while recording each observed semantic witness rather than demanding the old answer. Default callers remain strict. P and R use the same rule; no candidate is dropped or paid retry introduced.

## Tests added

Observed the original failure before correction. Source-aware readiness regressions:33tests; combined relevant native tests:95tests at that checkpoint; backend source-baseline guards:18tests. Corrected actual control candidate-nonreadiness-v2 uses the same invalid-manifest source hash4864022175fd5172790107680d5fd179105aebb0f7cfaf27daea62d5f362aceb. It observes2positive witnesses of4RPCprobes, starts the actor and returns measurement_invalid false, final client cost0, valid context/capture/cleanup, incomplete after3turns because final public verification failed. This is a valid workflow failure, not evidence of repair improvement. No provider call or private grade.

## Resume

Local correction and actual control are complete; preserve v1/v2 raw controls under /var/tmp/ep11-01a15. Full persistent eight-attempt qualification, final gate and whole-admission review remain required before paid pilot or source commit.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
