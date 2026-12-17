---
kind: entry
status: live
title: 'Baseline of the hot view pick by name: sessions touched 0 to 5% of the entries it showed'
created: 2026-12-17
entry_kind: measurement
log:
- '2026-12-17 live created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Probe:** [[2026-12-17-what-do-sessions-do-with-the-entries-the-session-start-hot]]

**Window:** 2026-12-02 to 2026-12-17 (UTC). 67 interactive sessions with 3 or more tool calls; 66 of them got a hot view. The view was the alphabetical pick of the first 8 collections that declare `hot_cap`, 3 entries each, within 3,000 bytes. This run is the baseline before the pick by rank.

| Collection (as named when shown) | Sessions that got a view | Sessions that touched the collection | Shown entries touched (strict) |
|---|---|---|---|
| `codescout/hygiene` | 44 | 0 | 0 of 132 |
| `codescout/pika` | 44 | 2 (5%) | 2 (1.5%) |
| `codescout/prompt-hamsa` | 27 | 6 (22%) | 4 (4.9%) |
| `codescout/miner` | 16 | 1 (6%) | 1 (2.1%) |
| `carbon-migration/carbon-migration` (old layout) | 15 | 5 (33%) | 13 (33%) |
| `harnesses/harnesses` (old layout) | 11 | 2 (18%) | 2 (6.1%) |
| `knowledge/adr` | 7 | 1 (14%) | 3 (14.3%) |

**Touched by sessions and never shown by a view** (sessions that touched it): `quality/bugs` 40, `quality/frictions` 30, `runtime/residuals` 26, `runtime/runtime` 20, `knowledge/horizon` 19, `quality/probes` 18, `codescout/recon` 17, `context-engineering/claude-patterns` 14, `knowledge/laws` 12.

**Reading it:** the pick showed collections that sessions rarely touch, and the shown entries were almost never touched. The one view with real use, 33% of its entries, was an active migration: entries about work in flight. Rows with the old layout come from sessions before the box layout moved; they are kept as measured.

**Next run:** after two weeks of sessions with the rank pick (`runtime` first, then `quality`; no `codescout/*`, `knowledge/horizon`, `quality/bugs`). Compare the share of shown entries touched, and read the instrument's blind spot in the probe first.
