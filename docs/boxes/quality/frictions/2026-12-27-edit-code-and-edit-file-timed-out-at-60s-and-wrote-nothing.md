---
kind: entry
status: inbox
title: edit_code and edit_file timed out at 60s and wrote nothing while the language server started in a new worktree
created: 2026-12-27
entry_kind: friction
log:
- '2026-12-27 inbox created codescout:37ed5c1c-a3f6-44a8-aebc-185963388530'
severity: med
status_since: 2026-12-27
---

In a linked worktree, one edit_file (imports of a .rs file) went through, but two edit_code calls (replace and insert) and one edit_file in the same batch returned "timed out after 60s". None of the three changed the file. The error names tool_timeout_secs, not whether a write happened; a git diff was needed to know. Sending the edits again with edit_file worked.

**Promoted from:** scratch box of session 097928bc-cddd-4b86-94ea-4b1edcde9ae7, entry 2026-12-26-edit-code-and-edit-file-timed-out-at-60s-and-wrote-nothing
