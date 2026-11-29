---
id: bf167b83c0166a24
kind: bug
status: mitigated
title: One-shot hint worker labels an ended turn complete while background verification awaits a wake
tags:
- cluster/unclassified
closed: 2026-11-05
opened: 2026-11-04
owner: marius
severity: medium
unverified: Verified opt-in workflow mode only. Legacy default retains historical turn-level semantics; unscripted repair quality under the new mode remains a separate experiment.
---

# BUG: Turn completion is not verified workflow completion

## Class fit

Unclassified experiment lifecycle and outcome-measurement defect. A normal CLI terminal is used as a proxy for completed work, although the model has explicitly yielded awaiting an asynchronous check. Unlike reserve censoring, the model itself ends a legitimate turn and expects a later wake that the one-shot worker does not implement.

## Observed reproduction

Actual paid completion-0, low/absent, session ab3f8854-e2ed-4cf0-85c5-e1931b0a4464, ends exit0/is_error=false/subtype=success at0.40236020000000006USD. Its final result explicitly says clippy is running in background @bg_00000001 and it will read the result after a completion notice. Captured tool calls show a blocked piped background clippy command, then accepted bare background clippy; there is no subsequent status/result query. The frozen research worker has only the research PostToolUse hook and runs CLI -p once.


The matched xhigh/absent call reproduces the same lifecycle mismatch: session0f31f116-bd92-4d45-94d2-1e31464ba8f8, exit0/is_error=false/subtype=success, cost0.5673488000000001USD. It observed synchronous clippy exit0, then launched lean/default test lanes as background @bg_00000003 and ended explicitly waiting for a completion wake. No later turn occurs. Both patches pass private acceptance and the two exercised regression groups; neither terminal witnesses all four required public gate commands settled.

## Root cause

Committed tools/hint_authority_pilot/run.py one() waits for that single CLI process, then shuts the proxy and cleans up native containers. workflow_completed is computed from CLI returncode/is_error and absence of budget/transport failure. It has no background-job settlement or resumed-turn condition. All owned low worker containers are recorded absent. The promised later turn is never executed by this path.

## Effect and limits

The low patch independently passes both private assertions and both regression groups, and its terminal cost remains valid. What is not established is completion of all public verification mandated by CLAUDE.md. Calling it a fully validated workflow overstates the observed predicate. Xhigh in the matched pair runs the same clippy command synchronously, so the raw cost/time comparison also mixes different verification behavior. The pair is allowed to finish as registered; no quality-dependent resampling or new spend is introduced to hide this finding.


Final pair result: two successful CLI turns and two independently accepted patches; zero workflows with all prescribed public-check results observed. The xhigh terminal makes the unfinished lean/default verification explicit, so this defect affects both efforts. Lower low cost is not an equal-full-validation cost comparison. Durable protocol evidence now includes both final results and actual run_command result statuses in docs/research/data/2026-11-04-hint-completion-validation-protocol.json.

## Evidence

Root Q=/home/marius/.cache/codescout-resident/codescout/hint-authority-effort-20261104/launch-budget-requalification-20261104. completion-0/stdout.json result, captured response-13.bin/response-14.bin and request-15.json, settings.json, launch.json and cleanup.json; source core commit979fffc586616890f61cf1b6ec498253169f8697. Durable evidence will be summarized in docs/research/data/2026-11-04-hint-completion-validation-protocol.json. No token contents are involved.

## Proposed correction

Keep CLI-turn success, functional patch acceptance and settled required verification as distinct outcomes. A generic batch mechanism must either support background completion plus bounded same-session continuation while preserving worker state and charging every call, or explicitly prevent/forbid yielding for a wake that this harness cannot deliver. Require an observed completed-job/check result before classifying the full verification workflow as done. Add a real lifecycle negative control with a background job that outlives the first successful terminal. Preserve this cohort and its raw flags; do not silently relabel old receipts.


2026-11-05 checkpoint: standalone tools/agent_lifecycle/ committed f89af31e371268944b4e5e920f27a591bfe7bf75 (research/fixed-acceptance-population-20261101), stablepatch-id b6635eb237a411a4bc62a3184794683a694a15a2. Actual CLI/native controls3/3 passed at zero provider cost, independently checked: same session and original task history retained, original job handle read after wake, successful and exit7 outcomes preserved, all6 exact owned containers absent. Lifecycle18tests, existing28/9/3 regressiontests, fullworktreegateall5lanes0. Independent13mutations after fixes:12non-equivalentkilled,1equivalentsurvived. Full report7447904928197ebf.

The original paid one() and historical workflow_completed flags are intentionally unchanged; do not rerun them to claim this issue fixed. Next compose the qualified controller into a fresh paid-worker path with one continuous campaign budget and separate observed required-check coverage. This prerequisite remains open until that composition is qualified; no new model spending occurred.


Latest checkpoint, 2026-11-05: opt-in worker composition is implemented and qualified in 0998c3b64f81c13331db26e0091ff25404272c66 (research/fixed-acceptance-population-20261101), patch-id 971ae969a0c1417a98d387e1c314a1fec4dbf3b2. Call one(...,workflow=config) to enable it; default legacy calls retain historical semantics. The new path requires settled jobs plus a complete passing final public-verification round, known cost covering every forwarded generation, valid campaign/transport state and exact-worker cleanup. Native corrected-source success/failure-repair/unknown-timeout controls3/3 passed, fullgateall5lanes0,34tooltests and prior28/9/3 tests pass,13non-equivalent mutations killed (1 invariant-equivalent survivor). Report0185b660ea701471/plan22ed6d6c4e0c2288. This mitigates the old one-shot research path; it is not a claim that legacy defaults or old receipts were relabelled, nor a low/xhigh quality result. New paid calibration remains pending fresh full-composition preflight.


## Fix provenance

- **SHA:** `0998c3b64f81c13331db26e0091ff25404272c66` (`research/fixed-acceptance-population-20261101`, unmerged)
- **patch-id:** `971ae969a0c1417a98d387e1c314a1fec4dbf3b2`

Mitigation is the explicit verified-workflow entry point; legacy mode is retained. Keep unarchived until integration and verification on experiments.
