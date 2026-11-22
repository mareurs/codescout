---
kind: entry
status: done
title: 'write.rs of the box CLI is 2,800 lines: split the rewrite verbs into write/rewrite.rs'
closed: 2026-11-22
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
- '2026-11-22 open -> done codescout:150acfa9-7af0-461a-b307-7948c276939a'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-22
---

**Open.** `src/cli/boxes/write.rs` is 2,822 lines (checked 2026-11-22): the parse, the door, the rewrite verbs, the commit line and the tests share one file. What would close it: move the rewrite verbs into `src/cli/boxes/write/rewrite.rs`: `now`, `edit` and `close`, `rewrite_run`, `rewrite`, `Change`, `RewriteVerb`, `changed`, `commit_line` and `lands_elsewhere`, with their tests.

Timing: do it when no peer branch edits `changed()` or `file()`. The batched-commits branch `feat/box-batched-commits-20261122` builds on them, so a move now makes its rebase conflict on every hunk.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`.

## Closed

Done in e4909a365 (patch-id 995bf84248789c61be097a29f47261b15e563727): now, edit, close, rewrite_run, rewrite, Change, RewriteVerb, RewriteArgs, the flag and change parsing, lands_elsewhere and their tests moved to `src/cli/boxes/write/rewrite.rs`. Proof: 541 tests before and after, the same set of test function names (37 stay in write::tests, 22 are in write::rewrite::tests), only visibility keywords differ in the moved production text. `changed` stays in write.rs because supersede and reaffirm call it; write.rs went from 4,564 to 2,958 lines.
