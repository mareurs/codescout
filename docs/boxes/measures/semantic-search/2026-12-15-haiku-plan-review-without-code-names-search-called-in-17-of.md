---
kind: entry
status: live
title: 'Haiku plan review without code names: search called in 17 of 27 runs, grade 1.63 against 1.52'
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

**Question:** the v1 plans carried exact names, so grep reached the files as well as search did (see [[2026-12-15-haiku-plan-review-search-called-in-8-of-27-runs-no]]). With the names removed, does Haiku use `search_by_description` more, find the file with it, and review the plan better than without it? Design: `docs/superpowers/specs/2026-12-15-haiku-forward-test-v2-design.md` (three questions fixed before the run). Script: `scripts/evals/recon-friction-replay/forward.py` at `f70c89120`.

**Setup (2026-12-15):** the same 9 cases, trees, indexes, prompt, arms (S with search, G without), 3 repetitions and model (`claude-haiku-5-5`) as v1. Only the plan text differs: an Opus writer produced 6 steps of plain prose per case; a script found no code literal (backtick, quote, `snake_case`, `CamelCase`, `::`, `--flag`, file name, path) and no truth file name in any of the 9 plans at the first try. Plan and case hashes were registered before the run (`registered.sha256`). 54 runs, 0.77 USD, none missing, none with an error.

**Funnel (27 runs per arm, Wilson 95%), v1 beside v2:**

| Step | v1 S | v2 S | v1 G | v2 G |
|---|---|---|---|---|
| called `search_by_description` | 8/27 | 17/27 [0.44, 0.78] | 0/27 | 0/27 |
| truth file in a search result | 3/27 | 10/27 [0.22, 0.56] | | |
| truth file read after it appeared | 14/27 | 13/27 | 11/27 | 16/27 |
| final text names the truth file | 22/27 | 22/27 | 23/27 | 21/27 |

**Blind grade (one Opus grader, friction text as the only truth; 2, 1 or 0 as in v1):** v2 S: 17 twos, 10 ones, mean 1.63. v2 G: 14 twos, 13 ones, mean 1.52. No zero in either arm. v1 was 1.52 against 1.56. Per case, S against G: case 3 1.33 against 1.00, case 5 1.67 against 1.00, every other case equal; no case where G is above S. Cases 1, 4, 6 and 8 are at the top grade in both arms again; cases 7 and 9 are at grade 1 in both. In v2, S runs that searched (17) have mean 1.71 and those that did not (10) 1.50.

**The three questions of the design:**
1. Adoption rose from 8/27 to 17/27 when the plan had no names (the proxy series of v1, below, had 10/27).
2. The grade of S is 0.11 above G, from two cases (3 and 5); v1 had S 0.04 below G. The difference is small, three repetitions per case, one grader.
3. G's first navigation call was `tree` in 16 of 27 runs, `grep` in 4, and a memory, workspace or refused native call in the rest. Without names the agent first looks at the directory layout.

**What this shows:** removing the names changes how the agents behave: they call search twice as often and find the truth file through it three times as often. It does not yet show that the review is better with search: the grade difference rests on two cases and does not clear the noise of one grader and 3 repetitions.

**What it does not show:** a rate for real plans (a real friction may or may not carry names); that search is needed in cases 7 and 9, where both arms stay at grade 1 whatever the tool (the grader notes that no answer found the earlier plan that held the measurement in case 7, nor said the map rows are product behaviour in case 9); anything about other models.

**What the logs of the v1 series show (a second v1 series of the S arm, 27 runs through the proxy, 0.31 USD; sessions are in Langfuse):**
- The `thinking` text is empty in all 161 blocks (only the signature is kept), so the reasoning cannot be read.
- At the first call the only codescout tool with a loaded schema is `search_by_description`; grep, read_file, symbols and tree are deferred and need `ToolSearch`. 10 of 27 runs called search in their first turn.
- The 19 texts that agents wrote between calls say "starting with the names the plan relies on" and "the first grep was too broad"; none mentions search or the server instructions.
- Search results listed 53% documents (66 of 125 paths) and the truth file in 2 of 13 calls.

**Defects of this run, recorded here:** the funnel `reported` is a path mention and a weak proxy (v1 entry); the grader is one model, not checked against a human; case 7 has one truth file at its pinned sha instead of two.

**Data:** `score.json`, `grades.json`, `grading_key.json`. The 54 transcripts stay on this machine.
