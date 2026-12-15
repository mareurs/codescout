---
kind: entry
status: live
title: 'Haiku plan review with a search hint in the system prompt: search called in 23 and 24 of 27 runs, grade 1.59 and 1.63 against 1.67 without'
created: 2026-12-15
entry_kind: measurement
log:
- '2026-12-15 live created codescout:b9aa3094-efaa-4b75-96cd-b870133c0f3f'
source: scripts/evals/recon-friction-replay/forward.py
status_since: 2026-12-15
topics:
- semantic-search
- forward-test
---

**Question:** in v2 (plans without code names) Haiku called `search_by_description` in 17 of 27 runs, and the grade did not clearly rise (see [[2026-12-15-haiku-plan-review-without-code-names-search-called-in-17-of]]). If a sentence in the system prompt tells the agent to search first, does adoption rise to nearly every run, and does the review get better? Arms added to the v2 data, same 9 cases, trees, plans, prompt, model (`claude-haiku-5-5`) and 3 repetitions: H = S plus `--append-system-prompt` with the hint; V = H plus a sentence that says to open the file a result names before saying what the code does. Script: `scripts/evals/recon-friction-replay/forward.py` at `c8b76e466`. The sha256 of each hint was registered before its runs (`registered.hint.sha256`, `registered.hintV.sha256`).

**The hints:**
- H: "When you do not know which file holds the code a step describes, call search_by_description first, with a short sentence about what the code does. Use grep or tree after it, to confirm what it returned."
- V: H, then "A search result shows where to look, not what the code does: open the file it names, and read the code, before you say what the code does."

**Funnel (27 runs per arm, Wilson 95%):**

| Step | G | S | H | V |
|---|---|---|---|---|
| called `search_by_description` | 0/27 | 17/27 | 23/27 [0.68, 0.94] | 24/27 [0.72, 0.96] |
| truth file in a search result | 0/27 | 10/27 | 14/27 | 15/27 |
| truth file read after it appeared | 16/27 | 13/27 | 15/27 | 14/27 |
| final text names the truth file | 21/27 | 22/27 | 19/27 | 19/27 |

**Blind grade (one Opus grader; all 108 answers shuffled in one batch; friction text as the only truth; 2, 1 or 0):**

| | G | S | H | V |
|---|---|---|---|---|
| twos / ones | 14 / 13 | 18 / 9 | 16 / 11 | 17 / 10 |
| mean | 1.52 | 1.67 | 1.59 | 1.63 |

The earlier batch of 81 (S, G, H) gave S 1.63; the new batch gave S 1.67, so a mean moves about 0.04 between batches. No zero in any arm. Per case, the cases 7, 9 (and 11-28 in H and V) stay at grade 1 in every arm. Case 11-29: H 1.33 against 2.0 in S, G and V. Case 12-04: H and V 2.0 against S 1.67 and G 1.0.

**What this shows:** the hint raises adoption from 17 to 23-24 of 27 and the truth file in results from 10 to 14-15. It does not raise the grade: H and V are within the batch noise of S, and S is 0.15 above G in this batch. The final text names the truth file less often with a hint (19 against 22).

**Why the grade stays (read in the runs):** in case 11-29 the search returned a neighbour (`src/cli/boxes/batch.rs`, whose comment says it runs git free of hook variables) that agreed with the plan's wrong claim, and the agent stopped there instead of opening `key_gate.rs`. In cases 12-08 and 12-14 the fact that matters (a plan written the same day; the product code behind a map row) lies outside the words of the plan, so a check of the plan's own claims does not reach it, with or without search.

**What it does not show:** that the V sentence fixes the case 11-29 slip (one cell of a table, 3 runs); a rate for real plans; any other model; a hint worded differently.

**Defects of this run:** one grader, not checked against a human; 3 repetitions per case; the hint is a system prompt addition and the product would carry it in the server instructions, which this test does not run; the funnel `reported` is a path mention.

**Data:** `score4.json`, `grades3.json` and `grades4.json` with their keys. The 81 H and V and S/G transcripts stay on this machine.
