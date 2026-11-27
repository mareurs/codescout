---
kind: entry
status: done
title: The batched decision verbs have three silent fallbacks and four untested cases
closed: 2026-11-27
created: 2026-11-22
direction: box
entry_kind: finding
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: Opus review of fc5712385 (fix/box-batched-supersede-20261122)
status_since: 2026-11-27
---

Minor findings of the review of the batched `supersede` and `reaffirm` recording.

**Status 2026-11-23** (merged as `09b5bca6f`, patch-id 38820a67611a68828a79f00f8d4df800940ba890; `c19f94fb1`, patch-id cc13da91440a55770fbce78f8fcb417f30552521; `2be92c980`, patch-id c0b6a0dfb406572c0961967aea289892c79d3475): B is done for the `(true, None)` arm of `land_decision`, which now says `not recorded: <path> was not read before the write`, and the four notes of `land_decision` print the reason only (the stdout line is the one commit command). `supersede_reach(...).unwrap_or_default()` stays: the doc of `supersede_reach` says its error is the one `box_supersede_tracked` gives for the same input, so a refusal follows and nothing is written. C is done for `codescout.boxCommit false` with the decision verbs, the failure path of a record, and the `(true, None)` arm; those two are done on 2026-11-24 (`b9122b6e6`, tests only, each proven by a mutation of `land_decision`). Still open: A (an old decision does not go through `changed_files`; harmless while `superseded` does not move the file). A is the same case as the dropped entry `2026-11-22-a-closed-old-decision-that-a-box-moves-into-archive-may-be`.

A. `land_decision` does not route a closed old through `changed_files` as `close` does. The real door does not move an old decision on `superseded` (verified in `rewrite_entry` and by the archived-stream test in decisions.rs), so nothing is wrong today. A door that archives on a terminal status would record `pre=X, post=Absent` and miss the archive path. Route the olds through `changed_files`, or state in a comment that `superseded` does not move the file.

B. Two silent fallbacks put a file on the commit line with no `not recorded:` note: `supersede_reach(...).unwrap_or_default()` in `supersede_through`, and the `_ => left.push` arm of `land_decision` for a batched box that has no pre-image in `reach.pre`. Both are safe and unexplained. Split `(true, None)` out to a `say_not_recorded` note.

C. Test gaps: `git config codescout.boxCommit false` for the decision verbs (every file on the line); the `Some(Err)` pre path (an old that is a symlink) and its note text; a supersede across two batched boxes (a mutation that uses the plan of `key` for every group passes today); the failure path of the other residual of this date.

## Closed

Verified 2026-11-27: B and C are done (the (true, None) arm of land_decision says 'was not read before the write', write.rs:1734, with a test at :4613). A is moot: changed_files (record.rs:239) is one element, because an entry is archived where it stands, so no write moves a file and routing olds through it would change nothing.
