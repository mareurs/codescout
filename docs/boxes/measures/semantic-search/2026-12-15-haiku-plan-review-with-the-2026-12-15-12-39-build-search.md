---
kind: entry
status: live
title: 'Haiku plan review with the 2026-12-15 12:39 build: search called in 11 and 12 of 27 runs against 17, grade 1.63 and 1.70 against 1.59'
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

**Question:** the code changed between the v2 runs and today. Does the same plan review (arm S, no hint) give another result with the binary built on 2026-12-15 12:39 (`sha256 666401137f69…`, from HEAD `780777477`; `registered.binN.txt`, `registered.binR.txt`)? Arm N is a first run of it; arm R repeats N on the same binary to measure the noise of one binary. Same 9 cases, trees, indexes (not rebuilt), plans, prompt, model (`claude-haiku-5-5`) and 3 repetitions as [[2026-12-15-haiku-plan-review-without-code-names-search-called-in-17-of]]. 54 runs, 0.76 USD.

**Funnel (27 runs per arm, Wilson 95%):**

| Step | S (v2) | N | R |
|---|---|---|---|
| called `search_by_description` | 17/27 [0.44, 0.78] | 11/27 [0.25, 0.59] | 12/27 [0.28, 0.63] |
| truth file in a search result | 10/27 | 6/27 | 9/27 |
| truth file read after it appeared | 13/27 | 14/27 | 13/27 |
| final text names the truth file | 22/27 | 18/27 | 21/27 |
| search calls | 42 | 23 | 35 |

**Blind grade (one Opus grader; S, N and R shuffled in one batch of 81; friction text as the only truth):** S 1.59, N 1.63, R 1.70, no zero. In an earlier batch of 54 (S and N) the means were 1.67 and 1.67. One arm's mean moved by about 0.08 between batches, and N and R, the same binary, differ by 0.07. Cases 12-08 and 12-14 stay at about 1.0 in every arm.

**What this shows:** the grade of the review does not depend on the binary, inside the noise of the grader and of repetition. Adoption fell from 17 to 11 and 12 of 27 and the two repeats agree with each other, but S is one series made on another day with a build that no longer exists; pooling N and R (23/54) against S gives z about 1.7 (p about 0.09). The share of documents in the search results is alike (S 56 %, R 52 %, N 62 % of the listed paths).

**What it does not show:** the cause of the fall in adoption. The S binary cannot be recovered (the release binary was overwritten at 12:39); all six arms saw the same 14 codescout tools, so the tool list is not the cause. The two commits that touched the search tool in the window, `cb3e447c3` (drops the `include_memories` parameter) and `0687c9efb` (one line in the long description), do not change the result list. No commit that changes the result list was found.

**Power (formula of [[2026-12-05-run-to-run-variance-a-harness-comparison-needs-about-39-to]]: 16 sd² / gap² runs per arm):** the grade has sd about 0.48 and adoption about 0.5, so 27 runs per arm see a gap of about 0.37 in grade and 0.38 in adoption, and 81 runs per arm see about 0.21. Every grade difference of the series (S against G 0.15, hints 0.04 to 0.08, binary 0.04) is below that. A series of this size answers "is there a large effect", not "is there a small one".

**Defects:** one grader, not checked against a human; the S arm is older than N and R by hours and by build; the indexes are those of the old build.

**Data:** `score_nr.json`, `grades_n.json` and `grading_key_n.json` (batch of 54), `grades_nr.json` and `grading_key_nr.json` (batch of 81), `registered.binN.txt`, `registered.binR.txt`.
