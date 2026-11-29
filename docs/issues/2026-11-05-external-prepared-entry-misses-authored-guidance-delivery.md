---
id: cfb38a5fc9c62780
kind: bug
status: mitigated
title: External prepared entry retains authored system prompt on disk without delivering it in the measured native channel
tags:
- cluster/unclassified
- evaluation
- runtime
closed: 2026-11-05
no_fix_commit: Containment is in source-bound external research preparation scripts and exact four-arm data; no production code commit. Kept in docs/issues, not archived.
opened: 2026-11-05
unverified: Research preparation containment verified on four actual synthetic CLI contexts; production native automatic prompt-delivery behavior is not fixed or certified.
---

# BUG: Frozen onboarding guidance is present on disk but absent from the measured external native wire

## Summary

The external prepared-entry draft assumed that preserving `.codescout/system-prompt.md` supplied its source-only navigation and runtime corrections to the evaluated client. Actual Nushell final-snapshot MCP initialize plus14 subsequent responses do not contain that authored guidance. No paid external repair has launched.

## Class fit

Instruction-delivery omission in the research preparation, not an absent knowledge file or vector. Both code and memory stores pass their measured checks. This record does not yet establish a production regression: the pinned native runtime may intentionally omit custom instructions from compact channel surfaces, leaving a client/hook delivery responsibility.

## Symptom (Effect)

The exact isolated source snapshot contains the authored Nushell system prompt and its environment-only correction. Native initialize.instructions is1805 characters, contains generic Codescout rules and `status trimmed: custom instructions`, but neither `Code Explorer Guidance` nor the corrected `Code semantic collections and authored-memory vectors` text. A structured scan of all15 recorded responses finds neither string in any response. The bare CLI actor directory in the prepared draft contains frozen CLAUDE.md/AGENTS.md only; the draft task prompt did not explicitly carry or require reading the project system prompt.

## Reproduction

`BASE=/home/marius/.cache/codescout-resident/codescout`. Run `/tmp/qualify-external-runtime-snapshot-01a15ca9-20261105.py nushell__nushell-18863` on the closed source-only runtime snapshot. Evidence `BASE/external-runtime-qualification-20261105/nushell__nushell-18863/{initialize.json,wire.jsonl,launch.json,cleanup.json}`; source prompt at `BASE/external-runtime-snapshots-20261105/nushell__nushell-18863/knowledge/system-prompt.md`. Exact probe container removed/absent/noOOM. Provider/credential calls0.

## Root cause

Draft preparation equated an on-disk source-only onboarding file with instruction delivery. Whether current production native behavior is intended or regressed remains unverified; only pinned runtime e6f07e9a6 was measured. Do not infer complete CLI hook delivery from this MCP-only witness.

## Fix

Research preparation now includes the exact frozen adapted source-only system prompt in the CLI task context, identically within each low/xhigh pair. Frozen project/global instruction files remain byte-identical. Provider-disabled actual pinned CLI qualification completed all four prepared arms:6 requests each/24 total, exact source-guidance bytes in first request, same guidance in native read_file tool result (terminal newline normalized for the comparison), actual Recon skill body on wire, global/project context audit passed, original paid-arm input clones unchanged, all recorded native containers independently absent,0 provider/credential calls/cost. Evidence BASE/external-guidance-wire-20261105/results.json and per-arm raw request/result/receipt artifacts. No production native implementation was changed; no general claim about other client/hook channels.

## Tests added

Original native-only15-response literal absence witness retained. Corrected actual four-arm CLI control:24 complete requests, explicit first-request content and native tool-result presence predicates plus existing transport global/project audits. Synthetic replies establish delivery and permission boundaries; modified short public check is a fixture, not repair efficacy.

## Resume

Correct the four-arm preparation once before any repair outcomes; preserve the original failed delivery assumption and compare exact source-guidance bytes on an actual synthetic client request. Production fix is not required to continue the generic experiment if preparation supplies the intended common context explicitly.
