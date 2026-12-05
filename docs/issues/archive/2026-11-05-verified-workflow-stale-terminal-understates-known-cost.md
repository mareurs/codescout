---
id: '0b471a97357e4b0f'
kind: bug
status: fixed
title: Verified workflow reports previous turn cost as known after a later billed request loses its terminal
tags:
- cluster/unclassified
- agent-lifecycle
closed: 2026-11-05
opened: 2026-11-05
owner: marius
severity: high
---

# BUG: Verified workflow reports a stale terminal cost as known

## Summary
The opt-in adapter can label a previous turn's cost as reconciled after another fully billed provider request exits without a CLI terminal. Reproduced during independent review, without real credentials or paid calls.

## Class fit
Unclassified pending roster reconciliation: this is a temporal reconciliation defect between provider completion and cumulative client receipts. Unlike an unknown in-flight request, the second response has already closed normally and cleared pending state.

## Symptom (Effect)
receipt.json reports cost_usd 0.08 and unknown_provider_cost false, although two generations were forwarded to the local fake provider and upper_usage_cost is 0.15404400. The lifecycle correctly reports incomplete and cost_is_final false. A campaign reader trusting the top-level known-cost field can undercount expenditure.

## Reproduction
Run python3 -B /tmp/workflow-reproduce-20261105.py. It copies the uncommitted research code into /tmp/workflow-repros-20261105/tree, reuses the real worker/proxy test with campaign allowance 0.65, and exits the local CLI fixture after its second complete provider response without emitting the second terminal. Dummy token only.

## Environment
Research worktree /home/marius/.codex/worktrees/615e/codescout at base f89af31e371268944b4e5e920f27a591bfe7bf75 plus verified composition changes, 2026-11-05.

## Root cause
workflow.execute considers provider cost unknown only when budget.pending remains non-null or no extractable terminal exists. It selects records[-1:] without tying that terminal to the last completed provider request or checking that the retained terminal is final. A prior terminal therefore survives a missing latest terminal.

## Evidence
/tmp/workflow-repros-20261105/missing-latest-terminal.json contains the observed receipt. Reproducer process exited 0. Baseline lifecycle suite passed 26 tests before mutation probes.

## Hypotheses tried
Direct local provider reproduction confirmed the issue; not inferred from source alone.

## Fix

Each valid terminal snapshots forwarded-generation count through terminal_observer. A later forwarded request without another covering terminal sets unknown_provider_cost=true, preserving the last known cumulative amount as a lower bound. Cleanup-only failure still preserves known cost.

## Tests added

WorkflowFailureTests.test_cli_dies_after_second_billed_request_marks_cost_unknown observed RED then GREEN. The real local proxy with dummy credentials forwards two simulated responses, the client emits only one terminal, and the receipt correctly marks the stale0.08 amount unknown. No paid provider was used.

## Workarounds
Do not resume a paid campaign based on this top-level cost receipt after incomplete continuation.

## Resume

Defect fixed and verified in the research worktree. No further repair on this issue; integration onto experiments and the future paid calibration are separate. No push.

## Fix provenance

- **SHA:** `0998c3b64f81c13331db26e0091ff25404272c66` (`research/fixed-acceptance-population-20261101`, unmerged)
- **patch-id:** `971ae969a0c1417a98d387e1c314a1fec4dbf3b2`

Full research worktree gate passed all five lanes; current lifecycle/composition suite34 tests and actual native controls3/3 passed. Keep unarchived until integrated and verified on experiments.

## References
Plan [[2026-11-05-verified-worker-composition]]; parent lifecycle issue [[2026-11-04-hint-worker-turn-exit-masks-pending-verification]].
