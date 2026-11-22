---
kind: entry
status: open
title: The batched decision verbs have three silent fallbacks and four untested cases
created: 2026-11-22
direction: box
entry_kind: finding
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: Opus review of fc5712385 (fix/box-batched-supersede-20261122)
status_since: 2026-11-22
---

Minor findings of the review of the batched `supersede` and `reaffirm` recording.

A. `land_decision` does not route a closed old through `changed_files` as `close` does. The real door does not move an old decision on `superseded` (verified in `rewrite_entry` and by the archived-stream test in decisions.rs), so nothing is wrong today. A door that archives on a terminal status would record `pre=X, post=Absent` and miss the archive path. Route the olds through `changed_files`, or state in a comment that `superseded` does not move the file.

B. Two silent fallbacks put a file on the commit line with no `not recorded:` note: `supersede_reach(...).unwrap_or_default()` in `supersede_through`, and the `_ => left.push` arm of `land_decision` for a batched box that has no pre-image in `reach.pre`. Both are safe and unexplained. Split `(true, None)` out to a `say_not_recorded` note.

C. Test gaps: `git config codescout.boxCommit false` for the decision verbs (every file on the line); the `Some(Err)` pre path (an old that is a symlink) and its note text; a supersede across two batched boxes (a mutation that uses the plan of `key` for every group passes today); the failure path of the other residual of this date.
