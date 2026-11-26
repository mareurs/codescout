---
kind: entry
status: done
title: A renamed or deleted file leaves its entry anchors pointing at nothing, and no check reports it, so the entry silently stops being delivered
closed: 2026-11-26
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-26 open -> done codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-11-26
---

**What is open.** An anchor on a path that no longer exists matches no call. `anchored_at` finds nothing for it and nothing says so. Today 0 live anchors point at a missing file (checked 2026-11-24); the count grows as files are refactored.

**Where it came from.** Final review of S2 (E4). The entry is marked suspect only when the anchored text changes (`box check`); a missing file is not the same signal for a delivery.

**What would close it.** Make `codescout box check` (or the hot view) report a live entry whose anchor file is missing. Then a rename shows up as a suspect entry, and `box <key> reaffirm` or `supersede` re-anchors it.

## Closed

Closed by two changes. For the kinds a box judges (decision, and law or gotcha through `judged_kinds`) a gone anchor file was already a suspect reason after the judging work: `box laws check` showed "anchor docs/trackers/tool-usage-patterns.md is gone: file is missing" on 2026-11-26. For an anchored kind that is not judged (a bug) 74429caa1 adds the missing piece: `box <key> check` lists a live entry whose anchor target is gone, and never a changed one. Measured 2026-11-26 over docs/boxes: 143 anchors (76 decision, 22 gotcha, 45 bug), none on a missing file. The test failed first and covers a gone file, a changed file and a closed entry. The installed binary does not report it until `./scripts/rb.sh` and `/mcp`.
