---
kind: entry
status: done
title: 'S2 of the repo-memories ADR, measured over 14 days live: rule (a) fails at 60.0% (68.5% on clean builds only) against 80%'
closed: 2026-12-30
created: 2026-12-08
entry_kind: measurement
log:
- '2026-12-08 open created codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
- '2026-12-30 open -> done codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
status_since: 2026-12-30
---

Measured 2026-12-08 with `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py <repo root>`, window 2026-11-24 to 2026-12-08 (14.2 days, over the 7 the ADR amendment of 2026-11-24 asks for). ADR: `2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a`, status `proposed`.

| | all rows | --clean-only |
|---|---|---|
| (a) (pair, entry) at an edit delivered on an earlier call; rule >= 80% | 93 of 155 = **60.0%** | 61 of 89 = **68.5%** |
| (b) bytes per pair; rule average <= 2 KB | 873 over all pairs; 2687 over pairs that got a delivery | 959; 2658 |
| (c) reach, no threshold | 241 of 742 pairs = 32.5% | 197 of 546 = 36.1% |
| (d) use, no threshold | 13 of 241 pairs = 5.4% | 5 of 197 = 2.5% |

Rule (a) fails in both variants. By the ADR, "If S2 fails its rule, delivery at the edit does not raise use, and S3 to S5 are dropped". Rule (b) depends on the denominator: it passes over all pairs and fails over pairs that got a delivery; the amendment does not say which. It does not change the result, because (a) already fails.

Limits: the denominators of (a) are small (155 and 89). 24582 of 61938 counted rows come from a dirty build in the first variant. 118 of 860 pairs (313 of 859 with --clean-only) have no row left. (d) is a floor: a native read of an entry file is not seen. The ADR is NOT ruled by this entry: the operator rules.

## Correction, 2026-12-08: rule (a) counts entries that did not exist at the read

The script judges a (pair, entry) combination by the anchors of the entry's file **today**. An entry created after the pair's last read of the file could not be delivered at that read, yet the script counts it as a miss. A copy of the script with a split of the unmet combinations (not committed; the original `s2_live_measure.py` is unchanged) gives:

| Unmet combinations | All rows | `--clean-only` |
|---|---|---|
| Total | 62 of 155 | 28 of 89 |
| A: the file was not touched before the edit | 23 | 12 |
| B: the file was touched before, nothing delivered | 39 | 16 |
| B, entry key dated after the last earlier touch (could not be delivered) | 25 | 8 |
| B, entry key dated the same day as the last touch (unclear) | 7 | 3 |
| B, entry key dated before the last touch (a real miss) | 7 | 5 |

Two causes that I tested and that do not explain B: the edit without a prior read (A is 37% to 43% of the unmet) and the cap of 3 lines per answer (33 of 39 B files have at most 3 entries anchored, median 2).

| Rate of (a) | All rows | `--clean-only` |
|---|---|---|
| As printed | 93 of 155 = 60.0% | 61 of 89 = 68.5% |
| Without the combinations that could not be delivered | 93 of 130 = 71.5% | 61 of 81 = 75.3% |
| Also without the unclear same-day ones and the A entries dated on or after the edit day | 93 of 111 = 83.8% | 61 of 74 = 82.4% |

Rule (a) still fails on the realistic correction (71.5% and 75.3% against 80%). Only the most favourable reading passes. Limits: the key date stands for the creation date, at day granularity; the 7 and 5 "real misses" may include entries whose anchors were added later, so they are an upper bound; the denominators are small. The ADR is not ruled. The next measurement should judge by the anchors that held at the time of the call, or leave out entries created after the read.

## Closed

Operator, 2026-12-30: the measurement stands as filed. Its ADR [[2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a]] is adopted since 2026-12-25, and [[2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit]] carries the question on.
