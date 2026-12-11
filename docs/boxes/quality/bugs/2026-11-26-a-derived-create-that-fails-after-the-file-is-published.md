---
kind: entry
status: fixed
title: A derived create that fails after the file is published leaves the empty parent directory it made
anchors:
- src/librarian/tools/create.rs#write_new_derived sha256:4fd8f2cc1870cd715c00d6d6db9f41483adee971681ad363f99b6545e3466980
closed: 2026-12-11
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-08 edited:severity codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-11 open -> landed codescout:anonymous'
- '2026-12-11 landed -> fixed codescout:anonymous'
severity: low
status_since: 2026-12-11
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
The earlier catalog rollback was repaired in `7e1ac5f3c`. The catalog finalization step was then removed in `b798c7c9e`, so current `doc create` has no fallible catalog write after publication.

A related failure remained before publication. On 2026-12-11, `codescout call doc` with a filename beyond the filesystem's component limit returned an error after creating the new parent directories. The shared no-clobber writer now records exactly the parents it creates and attempts to remove them deepest first if the write fails. The removal is empty-only and stops when a directory is in use.

## Tests added
`a_failed_write_removes_the_parent_directories_it_created` injects a staging write failure after some bytes are written. It verifies removal of the new parents and preservation of the existing ancestor. `a_failed_write_preserves_a_file_another_writer_published_in_the_new_parent` verifies that cleanup leaves a concurrent writer's file in place. Both are in `src/util/fs.rs`.

## Resume
Verified through the CLI against both builds. With the correction, a filename beyond the component limit and an overlong parent component leave the existing ancestor empty. A retry with a valid destination publishes the document. All 43 targeted tests and `./scripts/gate.sh --check` passed.

## Fix provenance

- **SHA:** `7e1ac5f3c1eb9ed97b7325be83c756b36a5a1462` (`experiments`)
- **patch-id:** `5a6a58383ef9be5f0cc0eb236c781208296d7fbe`
- **SHA:** `b798c7c9e689170b939aa1068afcf040e7617a3e` (`experiments`)
- **patch-id:** `6c06d9cc8dd68c91ef65a6029cf6c3fe996a5b6e`
- **SHA:** `ff9d2fb726b2531e2531ec173a4f4dfb1bd062d2` (`experiments`)
- **patch-id:** `fc50ef61a701f3b8fdab410c061dcb3345c804e2`

## Closed

The old post-publication catalog step is gone. The current writer rolls back its empty parents after a creation failure. The CLI replay, rollback regressions and full development gate passed.
