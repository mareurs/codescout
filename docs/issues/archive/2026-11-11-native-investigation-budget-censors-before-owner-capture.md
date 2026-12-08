---
id: '7e84dd9c59e9a780'
kind: bug
status: wontfix
title: Native R investigation is budget-censored before candidate owner capture
tags:
- cluster/unclassified
closed: 2026-12-08
opened: 2026-11-11
owner: marius
related:
- '4b4e9c353cea58c5'
severity: high
---

# BUG: Native R investigation is budget-censored before candidate owner capture

## Summary

The admitted real pilot generic-evidence-pilot-20261111-path-v2 stopped after two of eight attempts. L closed, then R/investigate was killed by the prospective request budget guard before a native owner pin existed. Six attempts and all private grades remain unexecuted. This is an incomplete experiment, not evidence against the mechanism.

## Class fit

Unclassified evaluation stopping-policy defect: the per-phase transport envelope prevents the model completing a registered phase before its CLI cost target. It resembles the earlier reserve-censoring issue4b4e9c353cea58c5, but now affects the new multi-phase native workflow and leaves candidate capture without an owner identity.

## Symptom (Effect)

The R native receipt records cost_usd0.1636965, forwarded6, requests10, unknown_provider_cost=false, transport_errors empty, exit_code-9 and budget_stop `Campaign budget cannot reserve the next request` against campaign_available_usd0.60. Conservative spent is0.18006615. The denied request count is56958 input tokens and max_tokens8192. Artifact evidence says `capture requires a pinned native owner identity`; cleanup_error is null, context_valid true. The controller reports candidate capture invalid and stops without grading.

## Reproduction

Read the frozen receipt, budget-stop.json, count-9.json and request-9.json in /var/tmp/ep11-01a15/paid-campaign-path-v2/attempts/01-R/investigate/native. Replay Budget.reserve offline with spent0.18006615, cap0.60, input56958 and max_tokens8192. Do not repeat model calls to reproduce the guard.

## Environment

Source worktree cf66, research/evidence-native-integration-20261110. Frozen192-source manifest, path-recovery-final-v1 registration, current414 protocol/108 lifecycle/1392 evaluator tests and gate passed before launch. Those checks did not establish real model completion under the small phase envelope.

## Root cause

Actual Budget.reserve replay in /var/tmp/ep11-01a15/budget-stop-audit-v1/result.json reproduces the exact denial: prospective bound0.5958480 plus already-debited0.18006615 requires0.77591415, exceeding the registered0.60 phase envelope. An algebraic exact-boundary control admits0.77591415; this predicts neither future model cost nor completion. Current cached-usage debit equals1.1 times final client cost; it is not the old cache-read pricing defect. NativeExecutor.execute forwards the phase allowance directly to external.launch as the transport envelope. This couples a conservative full-context next-request bound to the small economic phase allocation.

The missing owner pin is downstream: native_record pins only after observing a background job; native_check pins when public verification begins. This phase has no background record observations and no public verification, because run_session failed before the completion check. capture_patch correctly refuses an absent immutable owner. ResourceSupervisor independently observed the owned container35times, OOM0, resource_oktrue, but this does not create record-owner.json. No source edit or rerun has been made.

## Evidence

Owned output /var/tmp/ep11-01a15/paid-campaign-path-v2/result.json; background job42 exited0 means controller returned, not successful pilot completion. The two final known client charges are0.204106 and0.1636965USD; they do not include root/review/embedding costs. No private outcomes exist. Actual offline audit exits0, provider calls0, owner pin absent, background observations absent, public verification absent. Closed known native-client total is0.3678025USD. Root/review/embedding and direct invoice reconciliation are outside this total.

## Fix

WIP in cf66 under plan a828d5f31294730b. Financial policy functions now reserve P/R3/4/3USD (10total), L6USD and X9USD; original CLI targets/effort/order/prompts remain unchanged. Explicit admission allocation is78USD. Two actual-request/accounting regressions failed before this change. Targeted campaign23tests and paid-admission30tests pass. Full exact-source verification is running as bg4d, /var/tmp/ep11-01a15/headroom-verification-v1; no complete-gate or paid-ready claim yet. Old pilot artifacts/registrations are immutable. New schedule/source require fresh qualification/accounting/review target before any new paid launch.

## Tests added

CampaignTests.test_recorded_investigation_request_fits_transport_without_raising_cli_target executes production Budget.reserve with actual56958/8192input and spent0.18006615; observed RED for bothP/R, then GREEN. It also preserves pending-cost and oversized400ktoken denial. AccountingAdmissionTests.test_headroom_allocation_is_admitted_without_erasing_old_hold observed RED for78allocation, then GREEN; preserves the4USDunknownhold and rejects the old38allocation. Complete-suite/gate verification pending.

## Resume

State at2026-11-11: old pilot stopped, no duplicate launch; diagnosis and closed-output archive completed. Actual source delta is intended to be two financial functions plus three tests. Full check background4d running; do not edit those sources during hash closure. Then fresh financial accounting/zero-forward qualification/independent financial review and typed-Path preflight, before one newly registered8attempt diagnostic. No private quality exposure or new paid call yet.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
