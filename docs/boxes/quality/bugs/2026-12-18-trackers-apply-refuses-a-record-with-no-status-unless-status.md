---
kind: entry
status: open
title: trackers apply refuses a record with no status unless status_none is set, even when an override gives it a status
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
severity: low
status_since: 2026-12-18
unverified: not reproduced on HEAD at filing; taken from the friction
anchors:
- src/librarian/tracker_migration/mapping.rs sha256:0006ec67fe089fceb8b0ec517023dfbcb4b4462e41cf28385264e2a419984b8a
---

**From friction:** 2026-12-17-trackers-apply-refuses-a-record-with-no-status-unless-status

## Summary
A mapping can give every record its status through `overrides` and still must set `status_none`; the refusal does not say that an override does not satisfy it.

## Symptom
`trackers apply` refuses with a missing `status_none` although each status-less record has an `overrides.<n>.status`.

## Reproduction
Mapping whose status-less records all have an override status, no `status_none`; run `trackers apply`. Code read on 2026-12-17, not run; not reproduced on HEAD at filing.

## Root cause
`source_problems` in src/librarian/tracker_migration/mapping.rs (about line 555) tests `reads_status && !src.no_status.is_empty() && m.status_none.is_none()` and ignores `m.overrides`, while `status_of` in plan.rs honours `overrides.<n>.status` first. Test `records_with_no_status_need_status_none` has no override case.

## Evidence
Code read only.

## Fix
Drop the records that have an override status from `no_status` before the check, or make the refusal say that an override does not satisfy it.

## Tests added
None; add a case of a record with an override status and no `status_none`.

## Resume
Apply the fix and add the test.
