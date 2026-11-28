---
kind: entry
status: done-archived
title: 'BL-21: edit_file''s replace_all and batch paths write managed artifacts unguarded'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-21
**Task:** edit_file's replace_all + batch paths write librarian-managed artifacts with no guard — and the markdown refusal hint routes you there
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-16-edit-file-replace-all-bypasses-the-librarian-guard]]
**Next:** Fixed in 47abcb6d — guard hoisted into read_edit_target, the one thing all three write paths do. Verified live: replace_all and batch on a managed artifact both refused (replace_all returned "ok" before)

### BL-21 — edit_file's replace_all and batch paths write managed artifacts unguarded
**done**
