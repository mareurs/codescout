---
kind: entry
status: inbox
title: Files written by a codescout CLI run (trackers apply) count as a peer's content at commit time
tags:
- commit-guard
- provenance
created: 2026-11-27
entry_kind: friction
friction_kind: other
log:
- '2026-11-27 inbox created codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
session: beaa3221-07bf-4eb9-b2b0-bced02a5f63c
severity: med
status_since: 2026-11-27
tool: git commit
---

trackers apply wrote 14 entry files and deleted the tracker; the commit guard listed all of them as 'content another session wrote', because the provenance recorder sees only edit tools, not a CLI the agent ran through run_command or a detached script. Same shape as the hint 'has uncommitted changes that no edit through this hook accounts for'. Wanted: a CLI verb that writes files (trackers apply, box new) records its written paths for the session, as the box write verbs do, so the guard does not blame a peer for the agent's own apply.
