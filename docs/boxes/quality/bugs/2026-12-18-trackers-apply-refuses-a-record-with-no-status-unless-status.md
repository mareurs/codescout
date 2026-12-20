---
kind: entry
status: fixed
title: trackers apply refuses a record with no status unless status_none is set, even when an override gives it a status
anchors:
- src/librarian/tracker_migration/mapping.rs sha256:0006ec67fe089fceb8b0ec517023dfbcb4b4462e41cf28385264e2a419984b8a
claimed_by: codescout:53442150-b8fe-42da-8e11-5db8672645c2
closed: 2026-12-20
created: 2026-12-18
entry_kind: bug
log:
- '2026-12-18 open created codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
- '2026-12-19 open -> taken codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 edited:claimed_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-19 taken -> landed codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-20 landed -> fixed codescout:054d2aa0-e1a8-4cc1-a84d-8027a7417525'
severity: low
status_since: 2026-12-20
unverified: not reproduced on HEAD at filing; taken from the friction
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
`an_override_status_satisfies_a_record_with_no_status` in mapping.rs: one record with an override status is not listed, one with an override that has no status still is, and with every record covered no `status_none` is needed. The refusal text of `records_with_no_status_need_status_none` changed.

## Resume
Fixed in b3e4c0fdc (merge de84038d6): `source_problems` skips a record that has `overrides.<name>.status`, and the refusal reads "need status_none, or overrides.<name>.status for each: <records>". Gate green; with the filter removed the new test fails. Not run: `trackers apply` itself on a real mapping (the unit check is the one `apply` calls). A record named by a fixed stem has an override key that differs from its `no_status` name (token, else title); that case is still refused, as before.

## Closed

Fixed by b3e4c0fdc (merge de84038d6): source_problems in src/librarian/tracker_migration/mapping.rs:560-575 drops records that have overrides.<name>.status before the status_none check. Tests an_override_status_satisfies_a_record_with_no_status (mapping.rs:1410) and records_with_no_status_need_status_none (:1390). Residual (listed in the entry): a record named by a fixed stem has an override key that differs from its no_status name and is still refused. trackers apply itself was not run.
