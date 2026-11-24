---
kind: entry
status: open
title: Bugs and frictions anchor nothing, so the 64 live bugs that name a file are never delivered at an edit of that file
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-11-24
---

**What is open.** The `bugs` box has no `anchored_kinds` key in its readme, so a bug entry carries no anchors, and the anchored-entries engine delivers none of them. The replay of 2026-11-24 found 33 live anchored entries on 65 files: 20 in `adr`, 9 in `laws`, 2 in `horizon` and 1 each in `context-migration` and `residuals`. `bugs` (64 live), `frictions` (68 live), `debug`, `runtime`, `albert-feedback`, `recon` and `work-streams` anchor nothing. Open bugs name `src/lsp/client.rs` and `src/util/path_security.rs` in their bodies, two of the 8 paths of the S1 reach gap that no entry anchors.

**Where it came from.** F-13 of `memory-architecture-session-log` (the all-box replay) and the S2 plan, which names this as out of scope: "Anchors on `bugs`, `frictions` and other boxes that anchor nothing today (`anchored_kinds`): a separate decision."

**What would close it.** A decision on three points, measured before it is made: (1) which kinds get `anchored_kinds` (a bug is the best candidate: it names the file it is about); (2) how an existing bug gets its anchors (the bug's own `fix anchor` and the files its body names are two sources); (3) the cost: every anchored bug adds to the block, so the 3-line cap and the 2 KB average of the S2 pass rule must still hold. Run the replay `s2_replay_boxes.py` with the bug anchors added as a what-if first, as F-13 did for `laws`.
