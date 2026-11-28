---
kind: entry
status: done-archived
title: 'BL-27: update_entry''s entry-param guard only fires when fields is absent'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-27
**Task:** update_entry's entry-param guard only fires when fields is absent — send both and `entry` is silently dropped again
**Status:** done-archived
**Phase:** 3
**Bug:** [[2026-08-16-update-entry-drops-entry-silently-when-fields-is-also-present]]
**Next:** Fixed and archived. Verified live with the byte-identical both-present call from the bug's Symptom section: now refused, was a success envelope discarding entry's payload

### BL-27 — update_entry's entry-param guard only fires when fields is absent
**done**
