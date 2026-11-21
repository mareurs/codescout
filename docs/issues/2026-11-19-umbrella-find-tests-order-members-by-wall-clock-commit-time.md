---
id: '396097a09e7ccda1'
kind: bug
status: fixed
title: Two umbrella find tests assert a member order that depends on the second a fixture commit lands in
owners:
- marius
tags:
- cluster/unclassified
- testing
closed: 2026-11-19
opened: 2026-11-19
severity: medium
unverified: 'Reproduced by inserting a 1.1 s sleep between the two member commits (both tests went red; the fixed-times fix turned both green, 20 of 20 runs). The natural flake rate was not measured: it was seen red once and green on rerun. Linux only.'
---

# BUG: Two umbrella find tests assert a member order that depends on the second a fixture commit lands in

## Summary

`find_scope_all_aliases_umbrella_and_is_refused_without_one_as_today` and `find_with_a_pending_member_is_partial_and_names_it` (both in `src/librarian/tools/find_derived_tests.rs`) commit their two umbrella members at wall-clock time through the `member()` helper. The merged `find` order puts `updated_at` descending first (`find_derived.rs`, `by_recency`). When a second boundary falls between the two commits, the two members swap and the fixed-order assertion goes red.

## Class fit

No existing class names a test that bakes the real clock into an expected order. The nearest are the other gate flakes, but those depend on load or on shared temporary paths, while this one depends only on which second each commit lands in, so cluster/unclassified keeps the mechanism visible until a second member shows the pattern.

## Symptom (Effect)

The gate goes red on one of the two tests and is green on the rerun. The E4b-2 Task 11 implementer saw it once on the first test; the whole-branch review found the second test with the same shape.

## Reproduction

Insert a sleep of more than one second between the two `member()` commits in either test. Both go red on the order assertion. Without the sleep they pass unless a second boundary falls between the commits.

## Root cause

`member()` (`find_derived_tests.rs`, around line 1270) does not pass a commit time, so git stamps the commit with the current second. `by_recency` sorts by `updated_at` descending, then repo name. Two members committed one second apart reverse the name order the tests expect.

## Fix

Fixed in commit `980cf5b9b` (E4b-2 final fix wave): both tests commit at fixed, distinct times. A swapped-times mutation turns both red, and each passed 20 of 20 runs. Landed on `integration/identity-e4-e8-20261117` at `c93e1abf9` on 2026-11-19; it reaches `experiments` with that branch.

## Fix provenance

- **SHA:** `980cf5b9b` (`integration/identity-e4-e8-20261117`)
- **patch-id:** `bb5aae576442`

## Prevention

A test that asserts an order across fixtures must give those fixtures explicit times, or compare as sets when the order is not what the test is about.
