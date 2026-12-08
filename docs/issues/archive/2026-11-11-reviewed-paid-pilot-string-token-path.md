---
id: '919389d3a2a17044'
kind: bug
status: wontfix
title: First reviewed paid pilot stops with string stat error after preflight accepted its credential argument
tags:
- cluster/unclassified
- effort-steering
- native-runtime
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-11
owner: marius
severity: high
unverified: 'TRACKED d96c176fdac2802f: caller Path seam is reproduced offline. Proposed pre-transport zero settlement and fresh administrative target await independent binding check; raw unknown cost remains intact, no retry launched.'
---

# Reviewed pilot stops at a string stat call

## Summary

The final current-source gate and seven-proof preflight passed, then the first L/Lean repair attempt stopped with AttributeError: str object has no attribute stat. One attempt was recorded and seven were unexecuted. The generic mechanism has no comparative result.

## Class fit

Provisionally unclassified: a concrete paid-path runtime argument seam differs from the scripted qualification path despite accepted preflight. Root has not yet established the exact failing call or whether the caller violated a Path contract.

## Symptom (Effect)

Invocation receipt reports actor_started true, native path owned under paid-campaign-v1/attempts/00-L/repair/native, cost_usd null/cost_is_final false. Decision is measurement_invalid; ledger retains the new reservation. The actor_started flag alone does not prove a CLI request or provider forwarding.

## Reproduction

Owned continuation @bg_00000035 launched the fixed reviewed registration under /var/tmp/ep11-01a15/paid-registration-final-v1. Actual result and receipt under /var/tmp/ep11-01a15/paid-campaign-v1. NativeBackend was constructed by the orchestration helper with the credential_path string from the reviewed registration. No retry was started.

## Root cause

The new orchestration helpers constructed NativeCampaignBackend with the JSON credential_path string. NativeCampaignBackend and NativeExecutor preserve that argument; external.launch expects a pathlib.Path (its default is a Path) and calls token_path.stat at line212. The caller's type error happens before token_path.read_text, transport.server and workflow.execute. Scripted qualification bypasses this else branch, so it did not exercise this argument seam. started.json is created earlier and therefore records entry, not proof that a real CLI started.

## Evidence

Actual invocation.json reason, actor_started flag and decision cost unknown; controller paid-pilot.log records one attempt/seven unexecuted. All prior qualification/model-independent evidence is retained; the stopped pilot must not be reported as scientific NO-GO. Offline actual-entry control /var/tmp/ep11-01a15/paid-argument-seam-v2/result.json reproduces string.stat with transport/workflow counts0; Path with a non-secret placeholder reaches the intentionally blocked transport, workflow0. This control reconstructs frozen validated fields because the original live embedding network was correctly cleaned; it does not claim that network is still live or constitute a provider invoice.

## Fix

Prepare a NEW orchestration helper passing Path(registration['admission']['credential_path']); leave all192 contracted source files and original bound helpers unchanged. New registration uses a fresh campaign id/output root and a linked append-only pre-transport audit; tasks/schedule/prompts/resources/evaluator/budgets are identical. Independent original reviewer checks only administrative equivalence and proposed causal zero-cost settlement; no second code/mutation review. Old report and failed output stay immutable. No launch while the new review target is unbound.

## Tests added

Retained actual external.launch string-vs-Path control, no provider calls. Original attempted post-cleanup validate_prepared probe failed because the embedding network was gone and is retained as a failed probe; v2 honestly reconstructs its frozen validated fields and rechecks context/input hashes. Exact body branches and zero transport/workflow counters are asserted.

## Resume

No new paid call. Determine exact source location, actual CLI/proxy state and whether financial settlement can be proved. Unknown costs never become zero through missing-file inference.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
