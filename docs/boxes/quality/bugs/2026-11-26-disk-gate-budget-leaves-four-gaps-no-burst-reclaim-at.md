---
kind: entry
status: open
title: 'Disk gate budget leaves four gaps: no burst reclaim at release, no wait, no df floor, no order test'
anchors:
- scripts/slot-pool.sh sha256:e30db2591779d71c0abbc92c837a3a81159c39890c434f6c4c90e83235866886
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:53f71e3d-995b-49aa-b209-d7250eae3d57'
status_since: 2026-11-26
---

Sections: **Summary** (what is broken, who is affected), **Symptom** (verbatim), **Reproduction** (steps and `git rev-parse HEAD`), **Root cause** (`path:line`, and what measured it), **Evidence** (quoted, with its source), **Fix** (a workaround stays `mitigated`), **Tests added** (`path:line`, or why none), **Resume** (the next action).
