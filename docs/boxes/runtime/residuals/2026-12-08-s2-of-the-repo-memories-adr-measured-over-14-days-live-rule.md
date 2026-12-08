---
kind: entry
status: open
title: 'S2 of the repo-memories ADR, measured over 14 days live: rule (a) fails at 60.0% (68.5% on clean builds only) against 80%'
created: 2026-12-08
entry_kind: measurement
log:
- '2026-12-08 open created codescout:75ee41c9-b84a-45d5-a2bd-58ade40328ea'
status_since: 2026-12-08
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
