---
id: d06194e58297a768
kind: bug
status: wontfix
title: External prepared-entry native profile check admits conflicting equals-form Docker options
tags:
- cluster/unclassified
- evaluation
- runtime
closed: 2026-12-01
opened: 2026-11-05
owner: marius
severity: medium
unverified: Fixed and verified on research branch research/fixed-acceptance-population-20261101 at c1d51c446c5712b6a09c82e358f5ffbda834923c (patch-id c9c3d68dfc083d1c570c9a2ba5143b0b1e542f93); not integrated into MAIN.
---

# BUG: Conflicting equals-form Docker options pass the prepared-entry profile guard

## Class fit

This is a research-adapter admission parser gap. The guard counts literal split-form tokens but does not parse the equivalent equals syntax. It differs from the earlier resource-normalization policy issue because the intended profile is already explicit; a second spelling bypasses duplicate detection.

## Symptom (Effect)

Reviewer reproduced four accepted configurations containing the required split options plus --memory=1g, --cpus=99, --network=host or --user=0:0 before the image. Each native-file digest was consistently recomputed in the prepared input fixture. validate_prepared accepted all four, so it cannot establish the declared resource/network/user profile from its own parser.

## Reproduction

V tools/agent_lifecycle/external.py validate_prepared lines46-50 in review snapshot. Exact evidence /tmp/external-capture-review-01a15ca9-20261105/native-conflict-probe.json. No Docker process, credentials or provider calls were used.

## Root cause

Literal native.count(option) and list.index(option) inspect only one spelling. Equals-form duplicates remain unexamined.

## Containment

No paid external entry is admitted. Parse all option spellings, reject duplicate/conflicting or unsupported options, and exercise exact observed cases before any launch. Keep original review snapshot/repro intact.

## Tests added

`ExternalEntryTests.test_conflicting_native_options_reject_before_credentials` inserts digest-rebound equals-form conflicts and unsupported flags. Before fix: seven credential-boundary assertion failures. After fix: 71 lifecycle methods pass. Correction review applied eleven distinct mutations: ten assertion kills, one independent production-error rejection, zero survivors/invalid instruments/harness errors/timeouts. All six restored source hashes match V. Evidence: `/tmp/external-capture-review-01a15ca9-20261105/correction/{review.md,aggregate.json,review-binding.json}`. The review accepts this source scope. Actual prepared-entry native qualification also passed both selected external images; full gate and MAIN integration remain separate. Parser normalizes split/equals forms, rejects duplicate singleton and unknown options, and enforces the native profile. No Docker/provider/real credential access occurred in the regression/review.

## Verified research-branch fix

Committed by exact six pathspecs as `c1d51c446c5712b6a09c82e358f5ffbda834923c`, stable patch-id `c9c3d68dfc083d1c570c9a2ba5143b0b1e542f93`, branch `research/fixed-acceptance-population-20261101`, worktree615e. Full gate `@bg_000000a0` exited0 (2026-11-05): PYTHON_LIGHT=0, FMT=0, CLIPPY=0, LEAN=0, DEFAULT=0. Standard heavy-Python/server-stack/local-ONNX exclusions still apply. Separate lifecycle71, pilot30 and workflow24 unittest methods pass. Gate log and record are preserved under `external-onboarding-once-20261105/admission/`. V and its index were clean after commit. MAIN integration has not occurred, so the issue is not archived or claimed fixed on experiments.
