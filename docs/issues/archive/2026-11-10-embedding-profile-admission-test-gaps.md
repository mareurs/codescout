---
id: '5d362867555d6bfb'
kind: bug
status: wontfix
title: Embedding profile tests miss five independently removable admission guards
tags:
- effort-steering
- testing
- cluster/unclassified
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-10
owner: marius
severity: medium
---

# BUG: five embedding profile admission guards survive applied mutation

## Summary

The first independent review applied14 mutations to the real prospective profile and ordinary dispatch. Five non-equivalent guard removals survived the38-test focused suite: upstream network-name restriction, private relay DNS alias, relay mount type, relay mount source, and rejection of profile-only Docker flags on the default profile.

## Class fit

Observed test-rigor gaps in the new embedding profile; distinct from the older execution-profile predicates in [[2026-11-09-execution-profile-guard-test-gaps]]. No paid trial used the new code.

## Symptom (Effect)

Each mutation admits an input rejected by the unmutated validator, while the existing suite stays green. Broad malformed-network or malformed-mount examples did not isolate these individual predicates.

## Reproduction

Independent artifacts /tmp/ep-embedding-profile-review-j5d1mi7_/mutations.json and survivor-confirmation.json retain exact edits and original/mutated results. Baseline38/38;14 applied,9 killed,5 survived,0 invalid. Both ordinary dispatch mutants were killed.

## Root cause

The fixtures changed several guards together or did not supply an independently valid negative for the removed predicate. In particular an unknown upstream name must rename both inspected network-map keys coherently; otherwise another missing-key rejection masks the absent name allowlist.

## Evidence

Independent review.txt and logs. Author separately reran reproduce.py and confirmed the accepted endpoint fixtures; the correction replay is separate and pending.

## Fix

Final fresh independent correction replay is complete:43 baseline tests pass;18 applied,18 killed,0 survived,0 invalid. It includes13 byte-exact previous edits,1 relocated command guard and4 new guards. All5 original survivors are killed. The earlier racing snapshot is excluded from these totals and retained. Source/review/evidence bytes are preserved in local custody commit d7236b843; the six runtime source/test files remain WIP, with no main integration or full campaign admission.

## Tests added

Independent coherent upstream-name rename, private alias removal, correct-type/wrong-source and correct-source/wrong-type mounts, and default-profile flags with updated input hashes. New endpoint and tmpfs tests cover the separate runtime issues.

## Workarounds

Do not count suite green as guard coverage without observed mutation failures. Keep initial review and invalid collection attempts separate.

## Resume

Read fresh correction replay logs, record exact/relocated mutation accounting and residual survivors, then preserve source and evidence. No extra reviewer loop or paid attempt is authorized by this issue.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
