---
kind: entry
status: live
title: 'Recon-friction replay, stage 1: hit@5 9/30 by chunk rank and 11/30 by file rank; the lexical baseline voided the win rule'
created: 2026-12-14
entry_kind: measurement
log:
- '2026-12-14 live created codescout:b9aa3094-efaa-4b75-96cd-b870133c0f3f'
source: scripts/evals/recon-friction-replay/replay.py
status_since: 2026-12-14
topics:
- semantic-search
- recon
---

**Probe:** [[2026-12-14-does-the-wrong-claim-of-a-recon-friction-bring-its]] (pre-registered at `ded5fdc6d`, labels sha256 `39bf59b378135a10f9fc6774da6d01d11c62545dafeefbac40649b9c7b771917`; the attached `labels.json` has the same hash).

**Run:** 2026-12-14, three runs of `replay.py` at `b98a0d7c4` (after the fixes of a whole-branch review; three earlier runs at `570d03b2e` gave the same 9 hits), searched checkout `/home/marius/work/claude/codescout` at head `95095eb41`, build `172492316`, limit 10, docs off. Index state not recorded (the index of this checkout lagged HEAD earlier the same day).

**Result:** 33 labels: 30 scored, 3 dropped (the truth file no longer exists: `refresh.rs`, `schema.sql`, `old-catalog-schema.sql`). All three runs gave the same hits and 0 wins.

| Rank rule | Hit@5 (of 30) | Wilson 95% |
|---|---|---|
| chunk rank (the registered rule) | 9 | [0.17, 0.48] |
| file rank (repeated files skipped) | 11 | [0.22, 0.54] |

Within 10 chunks a truth file appears in 13 of 30 cases by either rule; in 17 it does not appear at all. A query returns 2 to 9 distinct files among its 10 chunks, so the chunk rank of the registered rule understates the file rank. `replay_run1.json` (attached, the first run) keeps no result paths; the later runs do.

**Self-naming (corrected).** The registered `self_named` matched the stem of a truth file as a substring. 11 of the 12 labels it flagged matched a generic one-word stem (`update`, `write`, `call`, `new`, `doctor`, `server`, `index`, `readme`, `guide`, `project`), one even inside another word; the 12th (`schema.sql`) names its file and was dropped. An earlier version of this entry split the hits on that flag (7/11 against 2/19) and read it as hits coming from queries that name the file. That reading was wrong. With the corrected rule (a whole-word basename, or a compound stem such as `ast_chunker`) no scored query names its truth file, so 9/30 (11/30 by file) is the hit rate of queries that do not name it.

**The registered win rule is void.** A win needs a hit whose truth file is not among the lexical hits. The lexical baseline unions the `git grep` hits of every word of 6 or more letters of the query. For each of the 30 scored cases that set holds 708 to 8,742 of the 9,752 tracked files (median 5,748.5) and a truth file is in it every time, so no win could occur. The rule failed by construction, not by finding. The stage 2 gate (at least 5 wins excluding self-wins) is not met and cannot be met with this baseline. By the registered rule the work stops here. Any other baseline (for example files ranked by the number of distinct query tokens they hold) is a rule written after seeing the data and is exploratory.

**What this shows and does not show:** With today's index, a plan's wrong claim put as a query brought a contradicting file into the top 5 in about 3 of 10 cases, and none of the queries named the file. It does not show that semantic search would not have helped an agent: the claim is one sentence written by a labeler, an agent might phrase it differently, and the index is not the one of the time. Two labels cite a plan document as the truth file.

**Not done:** the struggle count of the spec (grep and read calls before the correction). All 33 labelled sessions have a transcript on disk, but the plan defines no rule for the window of the count.

**Labeler check:** the four labeler transcripts hold no `search_by_description` or grep call; one used `symbols` with a path only.

**Review:** an Opus subagent reviewed the whole branch and found the self-naming defect, a labels guard that ignored the searched checkout, ranks that counted chunks without keeping paths, and eight behaviours that the tests did not pin (each now killed by a test, checked on a mutated copy). One number of the first version of this entry was also wrong: the median above.
