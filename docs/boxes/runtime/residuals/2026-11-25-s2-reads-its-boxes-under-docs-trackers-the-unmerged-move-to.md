---
kind: entry
status: done
title: 'S2 reads its boxes under docs/trackers: the unmerged move to docs/boxes (02295a5e7) would silence it, and no test would fail'
closed: 2026-11-25
created: 2026-11-25
entry_kind: residual
log:
- '2026-11-25 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-11-25 open -> done codescout:e92f6828-30de-424b-8042-683a37e13e68'
status_since: 2026-11-25
---

**What is open.** The anchored-entries engine (S2, live since 2026-11-24, ADR `2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a`) finds box entries itself: `src/librarian/lifecycle/anchored.rs` builds `docs/trackers/{ledgers,streams,temp}/<box>/readme.md` (about line 180) and reads every entry file under those folders. Commit `02295a5e7` on the branch `feat/box-collections-20261124` (not in `experiments` on 2026-11-25) moves the boxes of this repository to `docs/boxes`. After that merge the engine finds no box and delivers nothing; it logs only at debug level, and its tests build their own `docs/trackers` fixtures, so nothing fails. The live measure `s2_live_measure.py` loads entries from `docs/trackers` as well, so the 7-day window would read zero deliveries.

**Where it came from.** The peer notice of `codescout-80` of 2026-11-25, 12:26 UTC; notice 257 told the sessions of the repository.

**What would close it.** `anchored.rs` and `s2_live_measure.py` take the box folders from the layout function of the branch (or from `.codescout` config), not from a hard-coded path; one test builds a box under the new layout and expects a delivery. Do it in the merge of that branch.

## Closed

Merged in `b871a93d5` (fix `03cb4e1a2`). `src/librarian/lifecycle/anchored.rs` takes its folders from `collection_addresses` (`docs/boxes/<box>/<collection>/`), and its tests (`a_live_entry_anchored_at_the_file_is_found`, `a_symbol_anchor_matches_its_file`) build entries under the new layout and expect a delivery. `s2_live_measure.py` reads `docs/boxes/*/*/` (Task 13 fix).
