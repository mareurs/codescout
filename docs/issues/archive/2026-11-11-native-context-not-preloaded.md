---
id: e782380ebb78a4cb
kind: bug
status: wontfix
title: Mandatory native onboarding and recon context depend on model-selected tool calls
tags:
- cluster/unclassified
- effort-steering
- evaluation-validity
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-11
owner: marius
severity: high
unverified: 'TRACKED d96c176fdac2802f: local WIP; full eight-attempt qualification and final checks/review not yet complete.'
---

# Required native context is fetched only after the first model request

## Summary
The harness validates project/global CLAUDE in every provider request, but the raw CodeScout onboarding and full Recon skill body arrive through model-selected tools. NativeExecutor._context later requires those particular tool calls and turns missing delivery into invalid context. The synthetic controls always select those calls, masking the dependency on model behavior.

## Class fit
Unclassified: evaluation context delivery. Unlike the older HTML-comment normalization issue, the actual first API payload lacks the complete registered visible onboarding and skill lines. File availability and later tool use are different from supplying the same required input before every arm begins.

## Symptom (Effect)
The two actual disk controls' first requests contain0of6and0of7registered visible onboarding lines respectively. Each contains8of121visible frozen skill lines, not the complete skill body. _context recognizes onboarding only after a read_file tool result and Recon only after Skill acknowledgment plus its injected body. These literal-line predicates were measured on decoded request system/messages; no model-adherence claim follows from them.

## Reproduction
Inspect native-controls/{obscura-421,lean-ctx-1168}/native/request-0.json against worker.visible(actor/.codescout/system-prompt.md) and the frozen plugin Skill body. Existing successful controls explicitly call Skill and read the onboarding file before their scripted edits.

## Root cause
Context availability, model choice to fetch it and actual input delivery are coupled. A model which does not perform the fetch would fail the context audit after potentially spending money; this should not select or exclude model outcomes.

## Evidence
NativeExecutor.execute and _context were read. The pinned CLI help confirms --append-system-prompt. Existing global/project request auditing is independent and stays required.

## Fix

Implemented in uncommitted cf66 WIP: prepare the exact frozen onboarding and Recon body once per cloned actor, copy unchanged supporting files under .codescout/prepared-context/reconnaissance, bind every file and use the pinned CLI --append-system-prompt option. The pre-forward request auditor requires ordered full visible preload lines in the system field. NativeExecutor independently checks request-0.json and does not demand model-selected Skill/onboarding-read calls in this mode. Legacy callers retain their original behavior. Existing global/project CLAUDE and the public task remain separate required inputs.

## Tests added

Observed new audit/CLI/native bridge/composition/admission regressions fail before their respective corrections and pass afterwards. Scoped runs:core5tests, CLI-entry16, native-executor32, native-composition14, paid-admission19. Actual CLI controls with an empty scripted tool plan completed for both projects:134Obscura/135Lean visible preload lines in the first system payload, zero first-request tool-use blocks, one native worker,4actual cgroup probes andOOM0each; zero provider forwarding and final client cost0. The payload count measures literal delivered input, not model adherence. Full source bindings/result/raw requests remain at /var/tmp/ep11-01a15/preloaded-context-v1.

## Resume

Corrected first-request controls are complete. The persistent original-population eight-attempt scripted qualification is running with this actor runtime frozen. Final whole checks, durable full-output closure and the one whole-admission mutation review remain required before paid repair or source commit.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
