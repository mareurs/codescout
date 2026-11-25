---
kind: entry
status: dropped
title: A closed old decision that a box moves into archive/ may be recorded at a path that no longer exists
closed: 2026-11-23
created: 2026-11-22
direction: box
entry_kind: finding
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-23 open -> dropped codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: Opus review of 1d674aa1a, aside; unverified
status_since: 2026-11-23
---

`land_decision` (src/cli/boxes/write.rs) records each file at the path the verb knew before it wrote. The review of the partial-write fix noted that the `rewrite` verbs (close, edit) add the archived copy of an entry that the door moves, through `changed_files` (record.rs, rewrite.rs), and that `land_decision` does not. If a box moves a decision into `archive/` when `supersede` closes it to a terminal status, the record of the closed old decision names a missing file. Not verified: whether `doc(update)` to a terminal status moves the file in the boxes of this repository (the test door `FakeDoor::archiving` models a move for the status `done` only). Verify first: close a decision with `supersede` in a batched box that archives, and look at the record. The case holds on the success path and was not introduced by the partial-write fix.

## Closed

Dropped on 2026-11-23 as a duplicate: it is item A of `2026-11-22-the-batched-decision-verbs-have-three-silent-fallbacks-and`, which stays open for its other items. Checked: the real door does not move an old decision on `superseded` (that entry verified it in `rewrite_entry` and by the archived-stream test in decisions.rs); the seven ledgers of this repository hold no file under `archive/`, and a bug closed as `fixed` on 2026-11-23 stayed in place. Not checked: the readmes of the `temp/` and `streams/` boxes, and the door's code for a move rule beyond the test door `FakeDoor::archiving`. Reopen when a box that archives on a terminal status exists: then route the olds of `land_decision` through `changed_files`, as `close` does.
