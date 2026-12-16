---
kind: entry
status: live
title: 'Baseline before the box map: 57/59 long interactive sessions call box, 6/20 of those whose operator never typed it'
created: 2026-12-16
entry_kind: measurement
log:
- '2026-12-16 live created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-16
---

**Probe:** [[2026-12-16-how-do-claude-code-sessions-see-and-use-codescout-box]]

**Window:** 2026-12-02 to 2026-12-16T18:56 UTC. The end is the release of `codescout-companion` 1.27.4, which adds the box map to the session-start block. One session is excluded: the one that ran this measure. This run is the baseline before the map.

**Build:** repository at `7e7a58147`; `codescout` release binary built that day from `ae73cdd29` (the index view lists all 8 boxes). Most of the window is older than that fix, and in that period the index view showed 4 of 8 boxes.

**Start block:** 72 of 73 interactive sessions have it. 0 of 73 have the box map.

| Share of sessions with at least one | Interactive, 20+ tool calls (n=59, median 308 calls) | Interactive, operator never typed "box" (n=20, median 3 calls) | Subagents (n=1452, median 13 calls) |
|---|---|---|---|
| box call | 57 (97%) | 6 (30%) | 813 (56%) |
| box call except scratch | 57 (97%) | 5 (25%) | 732 (50%) |
| opened the index | 46 (78%) | 4 (20%) | 40 (3%) |
| `box find` | 48 (81%) | 4 (20%) | 551 (38%) |
| read the index, a box or an entry | 56 (95%) | 4 (20%) | 526 (36%) |
| wrote to a box | 54 (92%) | 5 (25%) | 58 (4%) |
| `get_guide(box)` | 7 (12%) | 0 (0%) | 5 (0%) |
| addressed `quality` | 49 (83%) | 3 (15%) | 223 (15%) |
| addressed `codescout` | 37 (63%) | 3 (15%) | 114 (8%) |
| addressed `knowledge` | 35 (59%) | 1 (5%) | 250 (17%) |
| addressed `runtime` | 32 (54%) | 3 (15%) | 26 (2%) |
| addressed `context-engineering` | 16 (27%) | 0 (0%) | 68 (5%) |
| addressed `knowledge-log` | 11 (19%) | 2 (10%) | 1 (0%) |
| addressed `system` | 5 (8%) | 0 (0%) | 4 (0%) |
| addressed `measures` | 1 (2%) | 0 (0%) | 0 (0%) |

**Reading it:** long interactive sessions already use boxes, so the map can move their choice of box more than their use of boxes. The room is in short sessions and in `system`, `measures` and `knowledge-log`. Rerun after some two weeks of sessions with the map.
