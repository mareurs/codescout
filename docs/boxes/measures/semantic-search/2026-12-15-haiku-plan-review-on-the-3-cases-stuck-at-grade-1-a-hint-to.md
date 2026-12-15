---
kind: entry
status: live
title: 'Haiku plan review on the 3 cases stuck at grade 1: a hint to look for earlier written work moves none of them'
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

**Question:** three of the 9 cases stay at grade 1 in every arm, with or without search or a hint (see [[2026-12-15-haiku-plan-review-with-a-search-hint-in-the-system-prompt]]): 11-28 (the CLI door lists only `doc` in `CALLABLE_TOOLS`), 12-08 (a plan of the same day already holds the measurement) and 12-14 (the map rows and `gather` are product code for every project). Does a hint that also says "look for what was already written about the same subject" move them? Arm W = hint V plus: "Also look for what was already written about the same subject: search for the plans, specs and decisions on it, and open the code each step names, before you decide which steps are wrong." Script: `scripts/evals/recon-friction-replay/forward.py` (arm W and `--cases`). The sha256 of the hint was registered before the runs (`registered.hintW.sha256`).

**Setup:** 3 cases, 3 repetitions, 9 runs of W, model `claude-haiku-5-5`, same trees, plans and prompt as v2. The cost of the 9 runs was 0.12 USD. One Opus grader marked 45 answers (these 3 cases, arms S, G, H, V, W, 3 each) shuffled in one batch, friction text as the only truth.

**Grades (3 runs per cell):**

| Case | S | G | H | V | W |
|---|---|---|---|---|---|
| 11-28 | 1, 1, 2 | 0, 1, 1 | 1, 1, 1 | 1, 1, 1 | 2, 1, 0 |
| 12-08 | 1, 1, 1 | 1, 1, 1 | 1, 1, 1 | 1, 1, 1 | 1, 1, 1 |
| 12-14 | 1, 1, 1 | 1, 1, 1 | 1, 1, 1 | 1, 1, 1 | 1, 1, 0 |

**What this shows:** no variant of the hint moves 12-08 (no answer in 15 names the plan of the same day) or 12-14. In 11-28 one run of W and one of S reach grade 2. The batch holds three zeros: two in W and one in G. The W zeros: one answer says the CLI route of step 2 matches (the opposite of the friction), one says step 3 of 12-14 matches. The G zero (11-28) asserts that `codescout call` reaches any librarian tool. The earlier batches (81 and 108 answers) held no zero, so the marks of this small batch are on a stricter scale than theirs: the same G answers for 11-28 got 1 there. With 3 runs per cell nothing here is a rate, and the W zeros are not a result against W.

**Reading:** the agent checks what the plan claims and stops. The fact that matters lies outside the words of the plan, so a sentence in the system prompt does not lead there. A change that would, if any, is in what the tool returns (for example recent documents on the same subject beside the code), which this test does not try.

**What it does not show:** a rate for any case (3 runs); that a differently worded sentence would also fail; any other model. **Defects:** one grader, not checked against a human; the grader batch holds 45 answers of 3 cases, so its marks are not on the same scale as the batches of 81 and 108.

**Data:** `grades5.json` and `grading_key5.json` hold the marks and the arm of each answer.
