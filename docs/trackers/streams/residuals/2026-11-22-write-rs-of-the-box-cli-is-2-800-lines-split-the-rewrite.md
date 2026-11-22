---
kind: entry
status: open
title: 'write.rs of the box CLI is 2,800 lines: split the rewrite verbs into write/rewrite.rs'
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-22
---

**Open.** `src/cli/boxes/write.rs` is 2,822 lines (checked 2026-11-22): the parse, the door, the rewrite verbs, the commit line and the tests share one file. What would close it: move the rewrite verbs into `src/cli/boxes/write/rewrite.rs`: `now`, `edit` and `close`, `rewrite_run`, `rewrite`, `Change`, `RewriteVerb`, `changed`, `commit_line` and `lands_elsewhere`, with their tests.

Timing: do it when no peer branch edits `changed()` or `file()`. The batched-commits branch `feat/box-batched-commits-20261122` builds on them, so a move now makes its rebase conflict on every hunk.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.
