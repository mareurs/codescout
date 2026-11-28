---
kind: entry
status: open
title: Cutover cannot recover params rows for a migrated ledger absent from HEAD
anchors:
- src/librarian/cutover/plan.rs sha256:a4bffe3903b7f49a7c54be82c9442b0027b77d87a635522194650afee5ebd236
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
severity: medium
status_since: 2026-11-28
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

## Resume
Export recoverable params rows before migration. For recovery after deletion, establish a trusted source-to-entry mapping before attempting to place rows.
