---
id: d18a0367e1d39131
kind: bug
status: fixed
title: Semantic controller accepts changed future SQLite state through unregistered WAL files
tags:
- cluster/guard-narrower-than-its-name
- research
- semantic-contract
closed: 2026-11-06
no_fix_commit: Private versioned experiment orchestration; code/tests and immutable v1 plus post-review v2 registration preserved under /home/marius/.cache/codescout-resident/codescout/semantic-contract-controller-20261106
opened: 2026-11-06
owner: marius
severity: high
---

# BUG: Semantic controller accepts changed future SQLite state through unregistered WAL files

## Summary
The future-state guard hashes only registered filenames. A committed SQLite WAL update changes the effective database state while the registered main database bytes remain identical, and preflight accepts it.

## Class fit
The guard promises pristine future writable state but observes only the old filename population. Unlike ordinary hash mismatches, this case preserves every registered hash while adding a SQLite sidecar that changes the state a future actor reads.

## Symptom (Effect)
campaign.py:114-115 accepts a future arm with new state.db-wal and state.db-shm; the SQL value changes from pristine to unregistered altered state. This can admit a model call using unregistered project knowledge even though the registered main database hash is unchanged.

## Reproduction
Run python3 -B /tmp/semantic-contract-controller-review-20261106/future_wal_probe.py. The probe copies the original local test fixture, replaces its future arm state with a real SQLite database, checkpoints and registers the database, commits a WAL-only update, and calls preflight with the original engine.

## Environment
Private /home/marius/.cache/codescout-resident/codescout/semantic-contract-controller-20261106/campaign.py SHA256 997bda59edf8c1df48c0ef890fe152db69eb74e998db02fa3bd4e7f6db91bf69. All fixtures are disposable under /tmp. No real prepared state or paid/provider boundary was executed.

## Root cause
check_hashes at campaign.py:39-44 only iterates the hash map. preflight at campaign.py:114-119 does not compare the current writable file population against its frozen population. freeze-controller.py:47-53 records existing files but no pristine root population contract.

## Evidence
future_wal_probe.json: same_registered_db_bytes=true; effective_value=unregistered altered state; new_sidecars=[state.db-shm,state.db-wal]; preflight_accepted=true; provider_calls=0.

## Hypotheses tried
Real SQLite update with WAL disabled autocheckpoint confirms this is effective data drift rather than a harmless extra filename. Database connection was held open during the check; it was closed after observing acceptance.

## Fix

future_population now compares exact registered writable-root file populations for current/future arms, rejecting new SQLite WAL/SHM and symlink/special entries while exempting completed arms. The real SQLite regression exercises effective data drift with unchanged registered database bytes.

## Tests added

Original review: 22 tests passing, fourteen applied mutations: seven killed / seven survived. One offline fix pass: 32 tests passing; the same fourteen exact mutations reapplied: fourteen killed / zero survived. New counterexample tests first observed six assertion failures against the original engine. Logs: /home/marius/.cache/codescout-resident/codescout/semantic-contract-controller-20261106/review-tests-red.log, review-suite-green.log and fix-pass-results.json. Updated real read-only preflight @bg_0000011f closed exit 0 with paid admission correctly false and no real arm started. No paid behavior or efficacy claim.

## Workarounds
Keep paid admission false.

## Resume

This bounded private-controller defect is fixed. Paid integration still requires qualified grader/public policy/controls and a concrete paid adapter; no model run was launched.

## References
Plan 7b38d45d1bb07e12; private review root /tmp/semantic-contract-controller-review-20261106.
