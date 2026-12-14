---
kind: entry
status: superseded
title: 'Recon-friction replay, stage 1: hit@5 9/30, 2/19 without self-naming; the lexical baseline voided the win rule'
closed: 2026-12-14
created: 2026-12-14
entry_kind: measurement
log:
- '2026-12-14 live created codescout:b9aa3094-efaa-4b75-96cd-b870133c0f3f'
- '2026-12-14 live -> superseded codescout:b9aa3094-efaa-4b75-96cd-b870133c0f3f'
source: scripts/evals/recon-friction-replay/replay.py
status_since: 2026-12-14
topics:
- semantic-search
- recon
---

**Probe:** [[2026-12-14-does-the-wrong-claim-of-a-recon-friction-bring-its]] (pre-registered at `ded5fdc6d`, labels sha256 `39bf59b378135a10f9fc6774da6d01d11c62545dafeefbac40649b9c7b771917`; the attached `labels.json` has the same hash).

**Run:** 2026-12-14, three runs, `replay.py` at `570d03b2e`, searched checkout `/home/marius/work/claude/codescout` at head `24fbaff82`, build `172492316`, limit 10, docs off. Index state not recorded (the index of this checkout lagged HEAD earlier the same day).

**Result (all three runs):** 33 labels: 30 scored, 3 dropped (the truth file no longer exists: `refresh.rs`, `schema.sql`, `old-catalog-schema.sql`). Hit@5 = **9/30**, Wilson 95% [0.17, 0.48]. Wins by the registered rule: **0**. Ranks of three cases moved by one place between runs; hits did not change.

**Split by self-naming (read at the rows):**

| Group | Scored | Hit@5 | Wilson 95% |
|---|---|---|---|
| query names a truth file or its stem (`self_named`) | 11 | 7 | [0.35, 0.85] |
| query does not name it | 19 | 2 | [0.03, 0.31] |

The 2 hits without self-naming sit at rank 3 and 2. 17 of the 21 misses are not in the top 10 at all; the rest sit at ranks 6 to 10.

**The registered win rule is void.** A win needs a hit whose truth file is not among the lexical hits. The lexical baseline takes every word of 6 or more letters of the query and unions the `git grep` hits: for each of the 30 scored cases that set holds 708 to 8,742 of the 9,752 tracked files (median 5,911), and a truth file is in it every time. So no win could occur. The rule failed by construction, not by finding; the stage 2 gate (at least 5 wins excluding self-wins) is not met, and it cannot be met with this baseline. By the registered rule the work stops here. Any other baseline (for example files ranked by the number of distinct query tokens they hold) is a rule written after seeing the data and is exploratory.

**What this does and does not show:** With today's index, a plan's wrong claim put as a query found a contradicting file in the top 5 in 2 of 19 cases when the query did not name the file. It does not show that semantic search would not have helped an agent: the claim is one sentence written by a labeler, an agent might phrase it differently, and the index is not the one of the time.

**Not done:** the struggle count of the spec (grep and read calls before the correction). All 33 labelled sessions have a transcript on disk, but the plan defines no rule for the window of the count.

**Labeler check:** the four labeler transcripts hold no `search_by_description` or grep call; one used `symbols` with a path only.

## Closed

Superseded by [[2026-12-14-recon-friction-replay-stage-1-hit-5-9-30-by-chunk-rank-and]]. This version read the self-naming split (7/11 against 2/19) as a finding, but the registered self_named flag matched generic one-word stems (11 of 12 labels); it also gave a wrong median (5,911 for 5,748.5) and ranks that counted chunks.
