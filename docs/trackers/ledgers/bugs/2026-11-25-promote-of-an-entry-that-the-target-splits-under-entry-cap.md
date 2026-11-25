---
kind: entry
status: fixed
title: promote of an entry that the target splits under entry_cap prints a commit line that names the index entry and not the child entries
anchors:
- src/cli/boxes/promote.rs sha256:5609cc4824e04a443e652c94b3eba18ed0ff57efc97845f67bccd111e4ceb5cb
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 open created codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
- '2026-11-25 open -> fixed codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
status_since: 2026-11-25
---

**Summary:** `codescout box <src> promote <entry> --to <box>` into a target box whose `entry_cap` splits the new body files an index entry and child entries. The git line that promote prints names the source entry and the index entry only. After the agent runs that line, the child entries stay untracked.

**Reproduction:** a target box with `entry_cap: 200`; a source entry with a body of two `## ` sections; run the promote, then the printed `git add … && git commit …` line; `git status` still lists the two child entry files as untracked.

**Seen by:** the Task 9 reviewer of the box-files plan (docs/superpowers/plans/2026-11-24-box-memories-and-attachments.md), in a scratch repo under the session scratchpad. It predates that plan's diff.

**Fix:** name every created child path in the printed line (`created["children"]` of the target answer).

## Fix provenance

- **SHA:** `1809448f0d85d289575de3fe9c185ceb961c730c` (`experiments`)
- **patch-id:** `5ed0fa679496367231c64da047d5985012d5fbb9`

## Closed

Fixed in 1809448f0 (patch-id 5ed0fa679496367231c64da047d5985012d5fbb9): `Done` carries the child entry paths of a split body and `answer` names them in the printed git line after the index entry. Covered by promote_into_a_box_that_splits_the_body_commits_every_part.
