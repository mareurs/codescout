---
kind: entry
status: duplicate
title: Files written by a codescout CLI run (trackers apply) count as a peer's content at commit time
tags:
- commit-guard
- provenance
closed: 2026-11-28
created: 2026-11-27
entry_kind: friction
friction_kind: other
log:
- '2026-11-27 inbox created codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
- '2026-11-28 inbox -> duplicate codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
session: beaa3221-07bf-4eb9-b2b0-bced02a5f63c
severity: med
status_since: 2026-11-28
tool: git commit
---

trackers apply wrote 14 entry files and deleted the tracker; the commit guard listed all of them as 'content another session wrote', because the provenance recorder sees only edit tools, not a CLI the agent ran through run_command or a detached script. Same shape as the hint 'has uncommitted changes that no edit through this hook accounts for'. Wanted: a CLI verb that writes files (trackers apply, box new) records its written paths for the session, as the box write verbs do, so the guard does not blame a peer for the agent's own apply.

## Closed

The cause named in this entry was wrong. The commit guard listed the 16 files as another session's because my staging used `git add --pathspec-from-file`, which the stage recorder read as a blanket add (owner `-`, route `unnamed`); who wrote the files did not matter. Checked on 2026-11-28: in tests/hooks-discrimination.sh the files are created by a plain shell `echo`, with no editing hook involved, and after `git add --pathspec-from-file=<f>` the row says route `named` and owner S_A. So the case is the one of the entry "the commit guard reads --pathspec-from-file as a blanket add", fixed in c6acd5e52. Not checked: a file that a CLI wrote and that is then staged with a bare directory add; that one stays a blanket form by design.
