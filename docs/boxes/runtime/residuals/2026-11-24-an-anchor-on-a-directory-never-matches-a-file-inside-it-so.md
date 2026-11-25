---
kind: entry
status: done
title: An anchor on a directory never matches a file inside it, so an entry anchored at src/ is never delivered by the anchored-entries engine
closed: 2026-11-25
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-25 open -> done codescout:e92f6828-30de-424b-8042-683a37e13e68'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-11-25
---

**What is open.** `lifecycle::anchored::anchored_at` matches an anchor by file: the part before `#` must equal the call's path. A directory anchor matches nothing, not even `src/a.rs`. No live entry anchors a directory today, so nothing is lost yet.

**Where it came from.** Final review of S2 (E7), reviewer a151eb6be. The replay of F-13 (`memory-architecture-session-log`) matched by file only.

**What would close it.** Decide whether a directory anchor is allowed. If yes, match by path prefix in `anchored_at` and add a test; if no, make `box add --anchor` refuse a directory, so the entry is never filed with a dead anchor.

## Closed

Decided: no directory anchors. An anchor names a file, as the add help says. `box add --anchor <dir>` was already refused, but as "untracked", which misled. Fixed in `4425c3a9a`: `prepare_one` refuses a directory with "is a directory; an anchor names a file". Test: `prepare_refuses_a_directory_and_says_a_directory_is_why` (30 passed in the `lifecycle::anchor` filter). The matcher stays by file. Not run: the full gate.
