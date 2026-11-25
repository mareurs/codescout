---
kind: entry
status: open
title: A renamed or deleted file leaves its entry anchors pointing at nothing, and no check reports it, so the entry silently stops being delivered
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-11-24
---

**What is open.** An anchor on a path that no longer exists matches no call. `anchored_at` finds nothing for it and nothing says so. Today 0 live anchors point at a missing file (checked 2026-11-24); the count grows as files are refactored.

**Where it came from.** Final review of S2 (E4). The entry is marked suspect only when the anchored text changes (`box check`); a missing file is not the same signal for a delivery.

**What would close it.** Make `codescout box check` (or the hot view) report a live entry whose anchor file is missing. Then a rename shows up as a suspect entry, and `box <key> reaffirm` or `supersede` re-anchors it.
