---
kind: entry
status: wontfix
title: The old arm of event_create forks a document that has no file in the worktree, and doc(link) keeps an edge row for such a source
anchors:
- src/librarian/tools/event_create.rs sha256:efec3f34ab1b282f28c869a0a772b0064fc4524bb9c8e40c2db9e35f86e6166d
closed: 2026-11-26
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-11-26 open -> wontfix codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Summary:** On the old catalog arm in a linked worktree, a write to a document of the main checkout forks it (a shadow `artifact` row, a `worktree_fork` event, a `worktree_of` link, a registration) even when the worktree has no file at that path. `doc(link)` guards its destination with `require_shadow_file` and detects a missing source file, but `event_create` does neither. Found by the E7b-1 reviews; both are old-arm behaviour that was already there before E7b-1 and that E7c removes with the old arm.

**Symptom:** (1) `event_create` of a note in a linked worktree on a document that exists only in the main checkout: the fork commits a shadow row whose file is missing, and the text twin is skipped (`document unreadable`). (2) `doc(link)` on the old arm with a source that has no worktree copy (`src_not_here`, `src/librarian/tools/link.rs:300`): the source is not judged by the shared-document check, the fork happens, the edge row is recorded and the relation line is skipped with `source file is not in this worktree`. A main-checkout ledger therefore still gets an edge row with no text.

**Reproduction:** Not reproduced by hand; both paths are pinned by tests of branch `feat/e7b1-shared-refusals-20261125`: `the_old_arm_skips_the_twin_when_the_worktree_has_no_copy` (event, in `src/librarian/tools/event_create.rs`) and the `src_not_here` leg of the old-arm link tests (`src/librarian/tools/link.rs`). Base of that branch: `1143b7ee6`.

**Root cause:** `src/librarian/tools/event_create.rs` (old arm `call`) never calls `worktree::require_shadow_file` or `worktree::shadow_file_missing` (`src/librarian/tools/worktree.rs:185`, `:218`), which `link.rs:295-300` uses. `write_landing` judges the worktree copy at the shadow path, so a missing copy reads as `document unreadable`, which is a skip, not a refusal. Read from the code, not measured by a run of the full flow.

**Fix:** Not done. Either call the same guard in the old `event_create` arm, or leave both: E7c removes the old arm.

**Resume:** Read at E7c. If the old arm goes first in that plan, close this entry `wontfix` with that plan's name.

## Closed

Moot: plan E7c-1 (the write gate and the old write arms go) removed the old arm of event_create and of doc(link) (commit 8ab7289cb, branch feat/e7b2-params-refusal-20261125), as the Resume line said it would. event_create_derived and link_derived now refuse a document the worktree has no file for and fork nothing: pinned by a_note_on_a_document_only_the_main_checkout_has_is_refused_and_forks_nothing (event_create_derived_tests.rs) and the link test at link_derived_tests.rs:1051. require_shadow_file, shadow_file_missing and the src_not_here guard no longer exist.
