---
kind: entry
status: settled
title: 'PV-65: The Langfuse arm sampled 64 requests from 63,574, and requests are not independent'
closed: 2026-11-25
created: 2026-11-25
entry_kind: hazard
log:
- '2026-11-25 settled created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** PV-65
**Type:** hazard
**Status:** settled
**Priority:** high
**Title:** The Langfuse arm sampled 64 requests from 63,574 — and requests are not independent
**Detail:** Three compounding sampling defects, found in round 15 when the corpus owner said 64 sessions seemed far too few. (1) SIZE. Langfuse holds 63,574 `name='llm'` observations spanning 444 distinct sessions (2026-06-19 to 2026-07-22). Round 2 sampled 64 observations = 0.1%. (2) PSEUDO-REPLICATION. Those 64 observations map to only 34 distinct sessions. The top band's 13 observations came from 6 sessions and its 11 screenshot-bearing ones from 4. Observations from one session are NESTED PREFIXES of each other, so the same content was counted repeatedly and treated as independent: the sampled screenshots summed to 70 image instances but only ~25 distinct images. The dedup in `pick_ids` was `if L in seen_len` — distinct BYTE LENGTH, which dedups nothing at session grain because different turns of one session have different lengths. (3) EQUAL-N WEIGHTING. 14 targeted per band regardless of band population, so a 567-member band was pooled at the same weight as a 17,003-member one — a 22x over-weight by count and ~3.5x by bytes (band byte shares are S 4.88%, M 11.82%, L 29.88%, XL 47.70%, XXL 5.72%). Every POOLED figure in rounds 8-14 inherits this. FIX APPLIED: re-drew the corpus at session grain — one observation per session, the longest, which is the full conversation at its final turn. 444 sessions, 0.21GB, no sampling, no double-counting, no pseudo-replication. All rounds 8-14 Langfuse figures are superseded by [[2026-11-25-pv-66-full-population-re-run-what-actually-changed-and-what:PV-66]].
**Evidence:** [[2026-11-25-pv-66-full-population-re-run-what-actually-changed-and-what:PV-66]]; [[2026-11-25-pv-67-m1-is-undefined-for-70-of-the-corpus-and:PV-67]]; round15_fetch.py; round15.py; round15_trigger.py; round15.json; round15_trigger.json
**Gated on:** -

#### PV-65 — The Langfuse arm sampled 64 requests from 63,574, and requests are not independent
`hazard` · **settled**
