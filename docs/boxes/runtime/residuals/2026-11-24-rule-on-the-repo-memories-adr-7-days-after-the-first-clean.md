---
kind: entry
status: superseded
title: 'Rule on the repo-memories ADR 7 days after the first clean restart: run s2_live_measure.py and read its two numbers'
closed: 2026-12-28
created: 2026-11-24
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-24 open created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
- '2026-12-28 open -> superseded codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
source: docs/superpowers/plans/2026-11-24-s2-anchored-entries-at-the-call.md; final review of S2, commits e469a3cd1..9ea95191b
status_since: 2026-12-28
---

**What is open.** The ADR `2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a` is `proposed`, and S2 decides it. S2 is built (commits `e469a3cd1`, `9d0fd2b61`, `5d471e3cb`, `a3fe99e40`) and delivers on any binary that has the engine: each Claude session runs its own server and binary, and a session in a linked worktree reads that worktree's own box files. Day 0 is the first counted delivery (2026-11-24; the script prints the window and says UNDER 7 days until it is long enough). `s2_live_measure.py` counts dirty builds (the shared checkout always holds a peer's uncommitted files; leaving them out counted 8 deliveries in 0.7 days) and judges each row against the entries of its own root; `--clean-only` gives the strict view. A rebuild does not split the window. First look, 0.7 days: 10 deliveries, 2 of 8 pairs reached, (a) 1 of 5 combinations: too thin to read. If S2 fails its rule, S3 to S5 are dropped.

**Where it came from.** The S2 amendment of 2026-11-24 in the ADR replaced the old pass rule, which could not fail.

**What would close it.** At least 7 days after day 0, run `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py <repo root>` (the recipe is the `debug` entry `2026-11-24-measure-what-the-anchored-entries-engine-delivers-by-session`). S2 passes when (a) at least 80% of the (pair, entry) combinations at an edit were delivered before the first edit, and (b) the average is at most 2 KB per pair. Reach (c) and use (d) are reported with no threshold. Then set the ADR status (`accepted` or `rejected`), and fix the decision text that still says once per session. The script prints how many rows it left out; a window under 7 days gives no ruling.

**Update 2026-12-08.** The pass rule is replaced; the text above describes the rule of 2026-11-24. The new rule is the amendment of 2026-12-08 in the ADR: the lift in use, (e) of `s2_live_measure.py`, at least +15 points, at least 150 combinations in each group, over 14 days from 2026-12-08 16:00 UTC. Run `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py <repo root> --since '2026-12-08 16:00'`. The earliest ruling is 2026-12-22 16:00 UTC. The ADR `revisit_by` is 2026-12-23. The measurement of the first window is in [[2026-12-08-s2-of-the-repo-memories-adr-measured-over-14-days-live-rule]].

## Now

2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a was superseded on 2026-12-21. The memory architecture is now accepted in [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]], and the S2 experiment ruling moved to [[2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit]] (earliest ruling 2026-12-22 16:00 UTC, revisit_by 2027-01-15).

## Closed

The ruling moved to [[2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit]], which returns on 2027-01-15 by its own `revisit_by`; the `## Now` of this entry says so.
