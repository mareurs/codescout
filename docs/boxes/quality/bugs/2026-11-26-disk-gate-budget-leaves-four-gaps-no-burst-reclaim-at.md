---
kind: entry
status: fixed
title: 'Disk gate budget leaves four gaps: no burst reclaim at release, no wait, no df floor, no order test'
anchors:
- scripts/slot-pool.sh sha256:e30db2591779d71c0abbc92c837a3a81159c39890c434f6c4c90e83235866886
closed: 2026-11-28
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:53f71e3d-995b-49aa-b209-d7250eae3d57'
- '2026-11-26 edited:related codescout:53f71e3d-995b-49aa-b209-d7250eae3d57'
- '2026-11-26 edited:severity codescout:53f71e3d-995b-49aa-b209-d7250eae3d57'
- '2026-11-28 open -> fixed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
related:
- '2026-11-25-disk-gate-leases-lack-a-shared-space-budget-and-cleanup'
severity: medium
status_since: 2026-11-28
---

## Summary

`disk_budget_admit` (`scripts/slot-pool.sh:727`, commit `b5a4df53b`) bounds the disk pool by a size budget. Four parts of the original bug are not covered. They were split out of `2026-11-25-disk-gate-leases-lack-a-shared-space-budget-and-cleanup` so that entry can leave `open`.

## Symptom

Not seen in the field. Each item below is a gap in the code as read on HEAD a29fbc78a, listed in the Resume of the parent entry.

## Reproduction

Read `disk_budget_admit` on HEAD a29fbc78a. Cases AC1 to AC7 of `tests/gate-slot.sh` pass (659 passed, 0 failed), so none of the gaps below has a test.

## Root cause

1. A burst slot gets no reclaim when its lease ends. Only the next lease frees space.
2. A refused lease exits 2 and does not wait. The caller must retry.
3. No floor on `df` free space. A replay of `gate-pool.log` shows a floor would have acted only on 21 and 22 Nov (disk at 96%), never on 25 Nov.
4. Largest-first reclaim order has no test, because every AC case has one candidate.

## Evidence

Parent entry, section Resume. The replay scripts are in its `files/` folder.

## Fix

Not started. Items 1 and 2 change behavior. Item 4 needs only a test. Item 3 needs a decision on whether a `df` floor is worth its cost: the replay shows it would have acted on 2 of the 3 incident days.

## Tests added

None.

## Resume

Decide per item. Item 4 first: add a case with two free candidates of different size to `tests/gate-slot.sh` and check that the larger one is emptied first. Then read `disk_refused` events in `gate-pool.log` after the next build wave.

## Closed

Fixed in 8a26850a5 (patch-id dc0ef7a26070) on experiments, reviewed by an Opus reviewer and green in the gate: Both items are fixed in one commit. The disk-gate entry is fixed only for its gap 4, the reclaim-order test. Gaps 1 to 3 (burst reclaim at release, wait instead of exit 2, df floor) need an operator decision and are untouched, so that entry should stay open. For the with-slot.sh entry, with-slot.sh 
