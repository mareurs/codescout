---
kind: entry
status: wontfix
title: Cutover cannot recover params rows for a migrated ledger absent from HEAD
anchors:
- src/librarian/cutover/plan.rs sha256:a4bffe3903b7f49a7c54be82c9442b0027b77d87a635522194650afee5ebd236
closed: 2026-12-04
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
- '2026-12-04 open -> wontfix codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
severity: medium
status_since: 2026-12-04
---

## Summary
After a tracker source has been deleted, the identity cutover cannot place catalog-only params rows that still name it.

## Symptom
`document not in HEAD`.

## Reproduction
Run cutover planning before and after committing the deletion of the catalogued tracker file.

## Root cause
Cutover plans against HEAD and the old document path. The plan has no mapping from the deleted ledger’s records to the new collection entries.

## Evidence
Windows report `5eee095db`, section 3. The written record text was retained in live entries and history for that run. Related context: [[2026-11-25-a-params-ledger-is-more-than-its-file-trackers-apply-would]].

## Tests
`an_augmentation_whose_document_is_not_in_head_is_unrecoverable` confirms the current report for params rows and checks that no files are written.

## Resume
Export recoverable params rows before migration. For recovery after deletion, use a historical checkout of the original ledger and verify the source-to-entry mapping before placing rows. The tracker migration manual documents this sequence.

## Closed

Wontfix: the params rows of a migrated ledger are gone with the old store; recovering them would need data the cutover never kept. No caller depends on it.
