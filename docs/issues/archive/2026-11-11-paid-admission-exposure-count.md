---
id: '75e26e5ca72e7880'
kind: bug
status: wontfix
title: Paid admission labels all exposure registry IDs as excluded population tasks
tags:
- cluster/unclassified
- effort-steering
- measurement
topic: effort-steering
closed: 2026-12-08
opened: 2026-11-11
owner: marius
severity: medium
---

# Paid admission exposure statistic uses the wrong population

## Summary
The initial new verify_population helper returns excluded_tasks as len(exposure). The frozen registry includes IDs outside the171-task universe, so that predicate counts registry entries rather than excluded universe members. The actual first probe printed36; no new paid run or model result used it.

## Class fit
Unclassified: evaluation measurement scope. The selector itself still intersects membership while iterating real universe rows; this bug affects the labelled summary, unlike an outcome-dependent selection or altered exclusion decision.

## Symptom (Effect)
Initial paid-population-actual.log prints metadata_tasks171 and excluded_tasks36 while reproducing the original two selected IDs. The predicate is literally len(exposure), not the count of original universe IDs in that set.

## Reproduction
Use the bound public-cohort-20261110 archive with metadata-universe.json, exposure-exclusions.json and qualification-status-v4.json through qualify_paid_population.py in cf66. Preserve that initial probe; add an explicit exposure ID outside the fixture universe to the consuming regression.

## Root cause
The first fixture's one exposure ID belongs to its universe, making registry size and excluded member count equal. That green result did not discriminate the real populations.

## Evidence
The original return expression and actual171/36probe were read. A consuming fixture with one external-history ID failed first on the missing explicit statistics. Corrected real-archive replay measures171universe tasks,36registered exposure IDs and10universe members in their intersection, while reproducing the same ordered pair. The full initial log remains; the corrected result is paid-population-actual-v2.log and population-admission-v2/readback.json.

## Fix

Implemented locally: exposure_ids literally counts the registry set; excluded_universe_tasks literally counts the intersection of frozen universe IDs and that set. Selection algorithm, statuses, seed, exposure file and frozen archive bytes remain unchanged. Five population tests pass; the admission module now has11tests passing including command and accounting checks. Final integration review/gate remain pending.

## Tests added

The consuming fixture contains an exposure outside the four-row universe and expects registry2/intersection1. ObservedRED before correction; all5populationtests pass after correction. Actual checked42-member cohort capsule independently reproduces171/36/10andtheoriginalorderedpair.

## Resume
Observe the new regression fail, correct the count, rerun the same frozen archive into a new output namespace and retain the original probe log.

## Triage (2026-12-08)

The reported route belongs to the retired effort-steering or evidence-protocol study. Its runnable controllers were removed from the current `experiments` backlog, and its source and results are preserved in [the effort-steering archive](../../trackers/effort-steering/README.md). Closure records retirement of the measured route.
