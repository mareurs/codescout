---
kind: entry
status: open
title: 'context-miner Known line: a scope line and a contract line did not close the misses; the queries miss on words'
created: 2026-12-15
entry_kind: audit
log:
- '2026-12-15 open created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
status_since: 2026-12-15
---

**Symptom:** In run 8 the Known line of the context miner (H0C, Haiku) was right in 9 of 18 runs on six items whose covering record is a closed bug, and in 11 of 12 on four items whose record is a live decision. 7 of the 9 misses wrote `none` and said in the same line that they had not searched bugs. Probe: [[2026-12-15-does-the-context-miner-differ-from-explore-on-haiku-on-12]] (Result); follow-up probe [[2026-12-15-does-a-closed-entry-search-or-a-stated-known-contract-raise]].

**Prompt under audit:** the guide `src/prompts/guides/context-miner.md` (route step 1: `codescout box find "<words>"`, Known field), served through the hook to `codescout-companion:context-miner`.

**Read-as-stranger gap:** "Known: keys of filed bugs or decisions that already cover the question | none" has a cheap legal exit (`none`) that means both "searched, nothing" and "did not search". `box find` takes every word of the query and searches live entries only unless `--all` is added; the guide says neither. A stranger copies the identifiers of the code and the verbs of the question into the query.

**Decoration to cut:** none found.

**Contract missing:** the Known value has no form for "not searched". The query has no rule on whose words it uses (the record's, not the code's or the question's).

**Placement defects:** the Known search is not a step of the route; it happens by accident while the answer is searched.

**Eval status:** present (6 items, 3 repetitions, 2 arms, human grade against a sealed truth, baseline 18 runs from run 8). The 6 items were used to find the defect, so they are dev items; no held-out score exists.

**Recommended next move:** test one more line in the route: `box find --meaning "<the question>" --all` (semantic, closed entries included), on new sealed items, 6 terminal and 6 live, with the baseline run on the same items.

**Prediction:** Known right on the terminal half rises from about 50% to at least 78% without a loss on the live half and without a loss of answers. Falsified if the terminal half stays at 12 of 18 or fewer.

**Confidence:** low to medium. The `--meaning` query found the covering bug in 2 of 3 questions checked by hand, not in a run.

**Outcome:** Two lines already tested, on dev items (run A, 36 runs, 2026-12-15). A1 = `box find ... --all` line, followed in 17 of 18 runs: Known 11 of 18 (baseline 9 of 18), prediction of at least 14 not met, failed. A2 = Known contract line (`none (searched: ...)` or `not searched`): bare `none` gone (0 of 18), Known 12 of 18, recall not moved, partial. The misses came from query words that did not match the record (`start_line` against "start line", "activate" against "start"), checked with `box find` at the bytes. Held for the third line. Third line tested on new sealed items (run B, 72 runs, 2026-12-15, `$0.73`): A3 = the `--meaning \"<the question>\" --all` route line in the dispatch prompt, followed in 36 of 36 runs. Known on the terminal half 18 of 18 against 15 of 18 for the baseline on the same items (3 paired runs, registered gate 4, not met; the baseline was high, so little room); live half 16 of 18 for both; answers 36 and 34 of 36; A3 used about 18% fewer calls. The misses of the baseline were search misses that the line repaired; the two misses of A3 were composition slips (entry found and read, Known not naming it). Not passed under the registered rule. The line is not in the shipped guide. See `quality/probes` `2026-12-15-does-a-meaning-route-line-raise-the-miner-s-known-on-new`.
