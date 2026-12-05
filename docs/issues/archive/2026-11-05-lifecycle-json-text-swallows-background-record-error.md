---
id: a926056cc47be553
kind: bug
status: fixed
title: Lifecycle JSON text decoder swallows background record failures and reports settlement
tags:
- cluster/unclassified
closed: 2026-11-05
opened: 2026-11-05
owner: marius
related:
- bf167b83c0166a24
severity: high
---

# BUG: Lifecycle JSON text decoder swallows background record failures

## Summary

The new lifecycle controller reports settled with all_jobs_succeeded=true when a native-shaped MCP text payload reports record_error for a background job.

## Class fit

Unclassified pending taxonomy reconciliation: an exception handler intended to ignore non-JSON prose also catches a recursive semantic validation failure. This concerns decoding a tool response, rather than native record production.

## Symptom (Effect)

A launched but unobservable job disappears from the job inventory; the controller closes stdin after the initial turn and falsely reports successful settlement.

## Reproduction

Run `python3 -B /tmp/lifecycle-review-20261105/reproduce.py`. The private copy changes only the test fixture response into `{content:[{type:'text',text:JSON({output_id:'@bg_00000001',record_error:'disk full'})}]}`. Direct dict input raises; the equivalent text block returns an empty list. End-to-end receipt: status settled, continuations 0, jobs [], all_jobs_succeeded true.

## Environment

2026-11-05; uncommitted tools/agent_lifecycle/session.py on research worktree /home/marius/.codex/worktrees/615e/codescout, base 083d95a8b28e55fc3ad5a11caf7cc9b40969bd60. Offline Python subprocess fixture; no provider or credential access.

## Root cause

`background_launches`, session.py lines 20-24, wraps both json.loads and recursive yield-from in the same ValueError handler. The record_error rejection at lines 30-31 is caught by that outer handler whenever the structured record arrived as JSON text.

## Evidence

Private reproduction and captured receipt: /tmp/lifecycle-review-20261105/reproduce.py and reproduce.json. Native-shaped input observed to return no launch despite reporting record_error.

## Hypotheses tried

Compared direct dict and equivalent JSON text block; only the latter suppresses the semantic error.

## Fix

Narrowed the decoding exception handler to json.loads and recurse outside it. Research commit f89af31e371268944b4e5e920f27a591bfe7bf75 on research/fixed-acceptance-population-20261101; stable patch-id b6635eb237a411a4bc62a3184794683a694a15a2. Full worktree gate exited0 (all five lanes0), lifecycle18/18 and native offline controls3/3. Not integrated into experiments or the legacy paid launcher.

## Tests added

ObserverTests.test_native_text_record_failure_is_not_swallowed observed RED (ValueError not raised), then GREEN after the fix. Actual observer subprocess round-trip preserves the native text envelope. Exact applied mutation removing record_error rejection now fails the suite; lifecycle18/18 pass.

## Workarounds

None established.

## Resume

No remaining work on this decoder defect. Production composition is tracked by [[2026-11-04-hint-worker-turn-exit-masks-pending-verification]]; preserve historical receipts and keep this file unarchived until the fix is verified on experiments.

## References

Plan [[2026-11-05-agent-background-continuation]]; original lifecycle issue [[2026-11-04-hint-worker-turn-exit-masks-pending-verification]].


## Fix provenance

- **SHA:** `f89af31e371268944b4e5e920f27a591bfe7bf75` (`research/fixed-acceptance-population-20261101`, unmerged)
- **patch-id:** `b6635eb237a411a4bc62a3184794683a694a15a2`

Verified in the research worktree. Do not archive as an experiments fix until integrated and verified there.
