---
kind: entry
status: open
title: A derived create that fails after the file is published leaves the empty parent directory it made
anchors:
- src/librarian/tools/create.rs#write_new_derived sha256:4fd8f2cc1870cd715c00d6d6db9f41483adee971681ad363f99b6545e3466980
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: low
status_since: 2026-11-26
---

## Summary
`write_new_derived` creates missing directories with `write_new_utf8` before the row work. When a step after that point fails, `commit_failed` removes the file and leaves the directories this call made. The archived bug `2026-10-31-a-refused-doc-create-leaves-the-empty-parent-directory` covers only refusals that happen before the publish. E7c-1 Task 6 deleted the comment that cited it and the directory assertion of the converted `assert_failed_catalog_finalization_is_atomic`, so no test pins this case. Git does not track empty folders, so the user sees nothing in `git status`. Found by the Opus review of Task 6 (minor 3).

## Symptom
An empty directory under the checkout after a failed derived create.

## Reproduction
Not run. Read from code: `write_new_derived` in src/librarian/tools/create.rs and `commit_failed`.

## Root cause
Directory creation is not part of the undo of a failed write.

## Evidence
Reviewer reading of Task 6 (diff `review-c12e46640..10797c6db`), named concern 9.

## Fix
Remove the directories this call made, deepest first, in the failure path, or create them only when the file write succeeds.

## Tests added
None.

## Resume
Add a test that makes the row write fail after the publish and asserts the tree is unchanged, then fix.
