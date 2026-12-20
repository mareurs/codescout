---
kind: entry
status: done
title: 'Ruling needed before 2026-12-22 16:00 UTC: the denominator of S2 rule (b) of the repo-memories ADR (all pairs, or pairs that got a delivery)'
closed: 2026-12-20
created: 2026-12-20
entry_kind: question
log:
- '2026-12-20 open created codescout:f15b9203-02f0-428e-ac81-156fa0824b45'
- '2026-12-20 open -> done codescout:f15b9203-02f0-428e-ac81-156fa0824b45'
source: review terminal, 2026-12-20, split from 2026-12-15-ruling-needed-repo-memories-adr-s2-rule-a-fails-at-60-0-68-5
status_since: 2026-12-20
topics:
- repo-memories
---

**Question for the operator:** S2 rule (b) of the ADR [[2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a]] says the delivered bytes average at most 2 KB per pair. Over which pairs does the average run?

**Why now:** the ADR's paragraph of 2026-12-08 says the operator rules on the denominator before the S2 window closes. The window runs at least 14 days from 2026-12-08 16:00 UTC, so the earliest ruling is 2026-12-22 16:00 UTC. A denominator chosen after the window's data is read loses the guarantee that the rule was fixed in advance.

**Answers and what each costs (first measurement, 2026-12-08):**

- **All pairs of the window.** The first measurement gave 873 B: under the 2 KB limit. Cost: pairs that never edit an anchored file dilute the average, so (b) says little about the load on a pair that does get deliveries.
- **Only the pairs that got a delivery.** The first measurement gave 2687 B: over the limit. Cost: (b) would fail on today's numbers unless delivery gets smaller, and S2 fails with it.

**Recipe:** `python3 -I docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py <repo root> --since '2026-12-08 16:00'` (from the ADR). Not re-run for this entry.

## Closed

Operator decision, 2026-12-20 (review terminal), made blind: rule (b) averages over the pairs that got a delivery; the limit stays 2048 B. Recorded in the ADR 2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a (paragraph of 2026-12-20, later the same day), with the blind run's other lines. Decision filed in the overseer repository: overseer/design "S2 rule (b) of the repo-memories ADR averages over the pairs that got a delivery; ruled blind".
