---
kind: entry
status: open
title: 'Rule on the repo-memories ADR 7 days after the first clean restart: run s2_live_measure.py and read its two numbers'
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-11-24
---

**What is open.** The ADR `2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a` is `proposed`, and S2 decides it. S2 is built (commits `e469a3cd1`, `9d0fd2b61`, `5d471e3cb`, `a3fe99e40`) but not live until `./scripts/rb.sh` and `/mcp`. Day 0 is the restart of the first clean binary. If S2 fails its rule, S3 to S5 are dropped.

**Where it came from.** The S2 amendment of 2026-11-24 in the ADR replaced the old pass rule, which could not fail.

**What would close it.** At least 7 days after day 0, run `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py <repo root>` (the recipe is the `debug` entry `2026-11-24-measure-what-the-anchored-entries-engine-delivers-by-session`). S2 passes when (a) at least 80% of the (pair, entry) combinations at an edit were delivered before the first edit, and (b) the average is at most 2 KB per pair. Reach (c) and use (d) are reported with no threshold. Then set the ADR status (`accepted` or `rejected`), and fix the decision text that still says once per session. The script prints how many rows it left out; a window under 7 days gives no ruling.
