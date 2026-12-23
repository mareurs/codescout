---
kind: entry
status: open
title: 'Box entries across branches: merged, four follow-ups are open'
created: 2026-12-23
entry_kind: residual
log:
- '2026-12-23 open created codescout:0ce94214-127a-4c6c-942a-cb8e0be46caf'
status_since: 2026-12-23
---

Merged into experiments as 4ce530caa (branch head 4355eecd1, worktree and branch removed). The final report went to the session that asked for the work.

Open:
1. Spec 4.6 refresh: waits for the requester's text. A landed commit that the target later reverted can refuse, not only warn.
2. `codescout box merge-entry` was not checked through the release binary (a panic gives exit 129 by design; git also handles 134).
3. Deferred minors, box remedy: a leftover box-remedy worktree on another branch is never named; no test of ` || exit 1` with an existing checkout as target; the commit verb is re-run from the first redo only.
4. Deferred minors, other: the plan_of/held_late stop paths are untested; the readme stop needs a seam; a new entry whose collection is missing on the target goes into a plain folder; supersede anchors are hashed at the spent HEAD; a file back to old outside any box gets no line; move mode leaves a held old attachment deletion uncommitted; one test is a unit simulation; reaffirm has no subdirectory fixture.

Ledger with each ruling and step (git-ignored, on the machine that did the merge): .superpowers/sdd/2026-12-18-box-entries-across-branches/progress.md
