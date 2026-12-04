---
kind: entry
status: fixed
title: a read verb resolves or classifies its key after the audit stamp, so a refused key still stamps doc.get or doc.event_list on a derived checkout
anchors:
- src/cli/doc.rs sha256:7c8383270bf85f8463ce2ab3277b942468012de30ad805430236aa2aa75bcdb5
closed: 2026-12-04
created: 2026-11-29
entry_kind: bug
log:
- '2026-11-29 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-04 open -> fixed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
severity: low
status_since: 2026-12-04
---

## Symptom

On a Checkout context a refused read key (not hex, not a key, or a key the index does not know) leaves an audit stamp (`doc.get`, `doc.event_list`). The CLI contract says a refused key leaves none.

## Evidence

Found by E7e-5 Task 2. Two tests passed only through the old-catalog door of an Absent context: `a_refused_key_leaves_no_audit_stamp_on_the_cli` and `input_that_is_neither_hex_nor_a_key_is_refused_with_the_resolve_text` in `src/cli/doc.rs`. Task 2 marks both `#[ignore]` with assertions unchanged. Production always read through Checkout, so the gap is older than E7e-5.

## Fix

Classify the key in the door, before the stamp, to refuse a form error (neither hex nor key). An unknown key needs the index, so it cannot be refused before the stamp: decide whether the stamp may stay for that case and narrow the test.

## Closed

Resolved by deletion: E8-3 removed the audit verb stamp (6164cce88), so no read verb resolves or classifies its key after a stamp.
