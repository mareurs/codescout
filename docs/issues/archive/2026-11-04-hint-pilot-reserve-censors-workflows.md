---
id: '4b4e9c353cea58c5'
kind: bug
status: fixed
title: Hint pilot reserve censors all workflows below the configured CLI budget
tags:
- cluster/unclassified
closed: 2026-11-04
opened: 2026-11-04
owner: marius
related:
- '96a60491203bc120'
severity: medium
---

# BUG: Hint pilot reserve censors all workflows below CLI budget

## Summary
All four comparable pilot workflows were cut off by the host per-request reserve at client-reported costs around $0.35–0.37, before the configured CLI budget of0.65USD. One resulting patch passed independently; three were incomplete and failed compilation. This prevents interpreting the pilot as normally completed task performance.

## Class fit
Unclassified evaluation stopping-policy defect. The admission instrument itself imposes a context-dependent cutoff that limits the outcome being compared. It differs from96a60491203bc120: cached usage debit is now corrected and calibrated; the prospective next-request reserve still stops every workflow.

## Symptom (Effect)
Each of four exact terminal receipts records `ValueError: Request exceeds remaining reserve`, followed by `ValueError: Earlier transport failure`, terminal is_error=true and unknown_provider_cost=false. Costs in registered order:0.36428510000000003,0.3669376999999999,0.35197569999999995,0.35570720000000006USD. No workflow completed normally.

## Reproduction
Frozen worker fingerprint e5215deb2a8f1d40de467cbc78f89c48d47c8cdff30d89c59b4328bec63d3954. Raw receipts and count/usage inputs: /home/marius/.cache/codescout-resident/codescout/hint-authority-effort-20261104/launch-v1/paid-v2-0 through paid-v2-3. Cumulative terminal-verified total including the earlier compatibility abort:1.60655589999999997USD. Do not rerun paid cells merely to reproduce this; retained request counts and usage allow offline replay.

## Environment
Sonnet5.5, pinned Claude Code2.1.309, qualified native Codescout, full global/project instructions, same four-cell task hce-07-build_chunks. Per-cell CLI budget0.65USD; next-run reserve1USD; totalpilot4USD.

## Root cause

The proxy reserved each next request against a hard-coded $1 per-run envelope, independently of the $0.65 CLI target and the $4 campaign limit. At the four recorded cutoffs, conservative accumulated debit plus next-request reservation was respectively $1.02039201, $1.00947627, $1.02290287 and $1.00693472. Each exceeded $1 but fit the terminal-verified campaign balance available when that cell started. This is an admission-policy defect, separate from the corrected cached-read debit. Offline replay establishes that those requests can be admitted safely against the real campaign envelope; it does not establish how an unobserved model continuation would finish.

## Evidence
Report f789fec3ea4737ba, paid-v2-results.json, four exact-session stdout.json results and each private grade record. Independent reconstruction during this check matched all known costs. The three rejected candidates failed compilation on remaining three-argument callers; this is not evidence of semantic assertion failures or an intrinsic effort/authority effect.

## Fix

Implemented in the isolated research worktree. Each paid run explicitly receives $4 minus all terminal-verified prior costs; both ordinary and resume campaign loops propagate the decreasing balance. The proxy uses that campaign envelope, with no implicit paid default. Missing balance is rejected before credential access. Genuine campaign exhaustion is persisted as budget_stop, separately from transport errors, and marks the workflow incomplete.

The CLI target remains $0.65, the output bound remains 8192, and conservative next-request reservation, known-usage rates, pending/unknown-cost blocking and the $1 before-start admission reserve remain unchanged. Closed pilot artifacts were not modified and no new provider/model calls were made. Changed controller fingerprints require fresh zero-cost qualification before any later paid comparison.

## Tests added

Observed targeted verification: 28/28 pilot tests and 3/3 resume tests passed. New regression coverage executes both actual campaign loops, the real one() launcher through loopback HTTP and the actual proxy/receipt path, all four recorded cutoff reservations, genuine campaign denial before generation, 30 local cached-response exchanges, missing balance before credential access, and pending-cost blocking. Provider/CLI boundaries use local fixtures and a noncredential sentinel.

Independent review applied eight mutations: five were killed and three survived the initial 24-test suite (drop launcher-to-proxy balance, erase persisted budget_stop, force workflow_completed=true). Durable launcher tests were then added; each of those three exact mutations was reapplied and killed by the current 28-test suite, zero survivors in the recheck. Baseline and restored suites both passed. Durable evidence: docs/research/data/2026-11-04-hint-authority-budget-mutations-initial.json and 2026-11-04-hint-authority-budget-mutations-recheck.json. Reviewer approved the scoped fix. Full isolated-worktree ./scripts/gate.sh --check (@bg_00000020) exited 0 with PYTHON_LIGHT=0, FMT=0, CLIPPY=0, LEAN=0, DEFAULT=0. Archived log: docs/research/data/2026-11-04-hint-authority-budget-fix-gate.log.gz. The gate's stated heavy-Python/server-stack/ONNX exclusions remain; normal paid-model completion is still unmeasured.

## Fix commit

Source committed locally in the isolated research worktree as 979fffc586616890f61cf1b6ec498253169f8697; all 20 controller/helper/test files are tracked and the worktree is clean. No integration or push. Main-checkout report/issue/evidence updates remain local.


## Fix provenance

- **SHA:** `979fffc586616890f61cf1b6ec498253169f8697` (`research/fixed-acceptance-population-20261101`; not integrated into experiments)
- **patch-id:** `1045bcc95e696a1c0d9cbd2ff5de2ba480a98c34`
