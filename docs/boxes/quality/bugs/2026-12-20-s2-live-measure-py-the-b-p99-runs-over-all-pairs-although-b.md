---
kind: entry
status: open
title: 's2_live_measure.py: the (b) p99 runs over all pairs although (b) now averages over the pairs that got a delivery, and three lines still print the rule of 2026-11-24'
created: 2026-12-20
entry_kind: bug
log:
- '2026-12-20 open created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
related:
- knowledge/adr/2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a
severity: low
status_since: 2026-12-20
anchors:
- docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py sha256:7509beada43fa433cb9b2d7383c53e9ea703c40ec93aba9ce9717fb6c4db3052
---

**Summary.** The S2 recipe of the repo-memories ADR prints figures that no longer match the rule it measures. Who reads the script's output at the S2 ruling (earliest 2026-12-22 16:00 UTC, likely around 2027-01-10) can read a wrong tail figure or a dead threshold.

**Symptom.**

1. The `(b)` line prints `p99` over all pairs of the window, pairs with no delivery counted as 0. The operator ruled on 2026-12-20 (ADR paragraph of that day, `600c5c6fe`) that (b) averages over the pairs that got at least one delivery. The ADR then quotes "1727 B over the pairs that got a delivery … p99 11,576 B" side by side, two different denominators.
2. Three texts still state the pass rule of 2026-11-24, replaced on 2026-12-08 by (e) with `MIN_DAYS = 14`, `MIN_GROUP = 150`, `LIFT_POINTS = 15`:
   - docstring, line 69: "a window of at least 7 days, (a) >= 80%, (b) average <= 2 KB";
   - the `(a)` print, line 528: "rule >= 80%";
   - the window header, line 471: "UNDER 7 days: no ruling", so a window of 7 to 14 days shows no warning there while `(e)` prints NO RULING.

**Reproduction.** codescout HEAD `f3f887ec2` (experiments), file clean. Read `docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py` lines 69, 471, 528 and 548-553.

**Root cause.** Lines 549-553: `per = sorted(pair_bytes.get(p, 0) for p in pairs)`; the averages use `per` and `reached = [b for b in per if b]`, but the p99 and the max index `per`. With reach at 46.5% (450 of 968 pairs in the blind run), more than half of `per` is 0, so the printed p99 is about the 98th percentile of the reached pairs: lower than their p99. The other three lines were not updated by the amendment of 2026-12-08.

**Evidence.** ADR `2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a`, paragraph "2026-12-20, later the same day": "(c) 450 of 968 pairs (46.5%)"; "1727 B over the pairs that got a delivery (803 B over all pairs); p99 11,576 B, max 45,846 B".

**Fix.** Print the p99 over `reached` (keep the all-pairs one only if labelled as such); name in the `(b)` line which average the rule uses ("rule: average over the pairs that got one <= 2048"); drop "rule >= 80%" from the `(a)` line (it is reported, no threshold); use `MIN_DAYS` in the header; update the docstring to the rule of 2026-12-08 and the ruling of 2026-12-20. The max is the same either way.

**Tests added.** None; a research script with no test suite.

**Resume.** Fix before the S2 ruling is read, and re-read the ADR's quoted p99 against the corrected line.
