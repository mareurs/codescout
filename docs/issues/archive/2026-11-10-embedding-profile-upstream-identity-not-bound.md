---
id: '4947d15998c9e32f'
kind: bug
status: wontfix
title: Embedding runtime profile does not bind its fixed upstream endpoint to the pinned service
tags:
- effort-steering
- validation
- cluster/unclassified
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-10
owner: marius
severity: high
---

# BUG: embedding profile validates membership but not endpoint identity

## Summary

The prospective uncommitted embedding runtime profile pins a service container and image but the relay still connects by a DNS name. Independent review reproduced acceptance with a relay ExtraHosts override pointing that name elsewhere. Merely seeing the pinned service on the same upstream network does not bind the actual destination.

## Class fit

Validation gap at a new prospective runtime boundary; no paid or repair model run has used this profile.

## Symptom (Effect)

The validator accepts ExtraHosts=[codescout-dense-amd:203.0.113.5]. It also accepts a pinned service unrelated to the configured name, and both relay/service upstream NetworkIDs changed together. Thus valid=True would overstate the declared endpoint binding.

## Reproduction

Independent read-only review in /tmp/ep-embedding-profile-review-j5d1mi7_ applies fixture edits to the real validator. Reviewer reports38 focused baseline tests passed and14 applied mutations with9 killed,5 surviving,0 invalid. Final report/probe paths will be linked after receipt. Review is ongoing; author has not yet rerun these endpoint reproductions.

## Root cause

The validator compares two live network IDs with each other and checks a fixed command string; it does not anchor that shared network to a registered ID or prove that the DNS name resolves to the pinned service.

## Evidence

Uncommitted tools/agent_lifecycle/embedding_profile.py and independent reviewer observations on2026-11-10. The successful native-canaries-v5 control proves operation for that observed topology, not rejection of changed endpoint identity.

## Fix

Implemented in local WIP and preserved in custody commit d7236b843. The descriptor pins upstream_network_id and numeric service_ip; both live memberships and the service IP must match, the relay URL uses that numeric address, and host/DNS overrides reject. RED tests reproduced original acceptances; final independent43-test baseline and18 applied mutations all pass/kill as registered. Actual corrected-profile controls pass on both projects. The final product gate retains an unresolved Rust mux control red; no runtime source commit, main integration or paid admission is claimed.

## Tests added

Existing tests miss DNS overrides and coordinated upstream drift. Add observed negative fixtures, retain the original review evidence and rerun exact mutations.

## Workarounds

Keep paid admission closed; do not treat the current module or one successful canary as complete endpoint attestation.

## Resume

Receive the frozen review, reproduce each reported acceptance, write RED tests, make one bounded correction and replay actual/live controls.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
