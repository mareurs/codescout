---
kind: entry
status: live
title: 'Haiku plan review on the 3 cases where S and G differed, new runs: S 1.63 against G 1.74, no difference detected'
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

**Question:** in the v2 series (see [[2026-12-15-haiku-plan-review-without-code-names-search-called-in-17-of]]) two cases showed S above G (11-28: 1.33 against 1.00; 12-04: 1.67 against 1.00) and 11-26 a smaller gap. Those cases were picked after the fact. Does the gap stay on new runs?

**Pre-registration (written before the runs; `prereg_sg.md`, sha256 `c37f39e9becf59da75212e0d15da6be4f7a780f20d552a5fc40cf398b8825dc0` in `registered.prereg_sg.sha256`):** cases 11-28, 12-04 and 11-26; arms S and G; repetitions 4 to 12 only (9 per case and arm, 27 per arm; repetitions 1 to 3 chose the cases and are not used); the build of `registered.binN.txt` (`sha256 666401137f69…`); one blind Opus grader, one shuffled batch of 54. Rule: S is above G if the mean grade of S minus that of G is at least 0.37 (the gap 27 runs per arm can see at sd 0.48) and G is not above S in 2 of the 3 cases; below that, no difference was detected.

**Result:** S 1.63 (18 twos, 8 ones, 1 zero), G 1.74 (20 twos, 7 ones, 0 zero). Difference S minus G: -0.11. The first condition of the rule fails, so no difference was detected. G is above S in 2 of the 3 cases (11-26: 1.89 against 2.00; 12-04: 1.67 against 1.89) and equal in 11-28 (1.33 against 1.33). The one zero is an S answer in 12-04, repetition 10 ("step 3 left unchecked, read only lines 1-60").

**Funnel (27 runs per arm):**

| Step | S | G |
|---|---|---|
| called `search_by_description` | 20/27 | 0/27 |
| truth file in a search result | 13/27 | 0/27 |
| truth file read after it appeared | 16/27 | 18/27 |
| final text names the truth file | 23/27 | 22/27 |

**What this shows:** the gaps of the first series on these cases were not there on new runs. On 11-28 G went from 1.00 to 1.33 and on 12-04 from 1.00 to 1.89, which is regression to the mean after picking the cases for their gap. S searched in 20 of 27 runs, more than in any earlier series, and the truth file was in a result in 13; the agents without search read the truth file as often (18 against 16) with `tree` and `grep`.

**What it does not show:** a rate for real plans; that search does not help anywhere (9 plans written by a model, one model, one grader, three cases here); the effect of search on cases where tree and grep cannot reach the file.

**Defects:** the cases were chosen from the earlier data; one grader, not checked against a human; the build is not the one of the first series.

**Data:** `grades_sg.json`, `grading_key_sg.json`, `prereg_sg.md`, `registered.prereg_sg.sha256`.
