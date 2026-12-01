---
id: '96a60491203bc120'
kind: bug
status: wontfix
title: Pilot reserve charges cache reads as cache writes and aborts before repair
tags:
- cluster/unclassified
closed: 2026-12-01
opened: 2026-11-04
owner: marius
severity: high
---

# BUG: Pilot reserve charges cache reads as cache writes

## Summary
The first real compatibility attempt was stopped by the host cost guard before the first edit. CLI reported $0.16765020000000003; the conservative cumulative usage debit was $0.5710562. This is an infrastructure-aborted attempt, not model repair failure.

## Class fit
Unclassified evaluation-budget defect. A worst-case request reserve was also used to debit already-known cached usage, suppressing useful work well below the actual cost limit. Unlike overspend bugs this fails conservatively and prematurely.

## Symptom (Effect)
Four provider requests completed, then the fifth was rejected with `ValueError: Request exceeds remaining reserve`. All four completed requests have usage records; no unknown provider cost. The controller stopped the campaign after grading this interrupted attempt.

## Reproduction
Receipts: /home/marius/.cache/codescout-resident/codescout/hint-authority-effort-20261104/launch-v1/paid-0/receipt.json. usage-3.json has input_tokens2, cache_creation_input_tokens2545, cache_read_input_tokens35333, output_tokens213; count-4.json estimates45117 input tokens for the next request. CLI terminal stdout.json has cost above.

## Environment
Reviewed fingerprint ff2eeebee1c33db32f1795edec47a4aa848de4e5453c5299007de88da2c4c5b4; Sonnet5.5, frozen CLI2.1.309, private native Codescout. Paid attempt low/absent only; other cells not started.

## Root cause
Budget.complete summed input, cache creation and cache read tokens and charged all at the maximum cache-write rate4.4USD/M (including 10% geographic margin). Cache reads should debit0.11USD/M with that margin; uncached input2.2USD/M. Reserving worst-case cost before contact remains separate. Measured2026-11-04 using actual usage and CLI receipts and two red category-price tests.

## Evidence
New tests observed old cache-read debit0.044 for10000 tokens against literal0.0011, and mixed debit0.0242 against0.01771. After separating components both pass; current full pilot Python suite15/15 passes.

## Fix
Working-tree Budget.complete now debits categories separately with conservative geographic margin, keeps maximum cache-write price for unknown cache creation TTL, and rejects unpriced speed. Requalification and fresh delta review required before a restarted block. First attempt remains charged to the same4USD pilot ceiling.

## Tests added

Two category-cost regression tests were observed red before the fix and green afterwards. Full pilot Python suite now17/17 passes. Independent review applied the old cache-read rate and ignored-prior-spend mutations separately: both killed, zero survivors. Review: /tmp/hfa-review-budget-delta-final-20261104.md, accepted fingerprint e5215deb2a8f1d40de467cbc78f89c48d47c8cdff30d89c59b4328bec63d3954. Independent calibration of four actual usage records: corrected debit0.18441522 equals1.1×CLI0.16765020000000003; the next reserved request is admitted. New fingerprint-bound qualification and controls still required before restart.

## Fix commit
None yet; research worktree only.
