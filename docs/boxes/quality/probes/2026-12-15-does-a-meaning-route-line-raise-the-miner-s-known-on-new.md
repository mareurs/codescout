---
kind: entry
status: live
title: Does a --meaning route line raise the miner's Known on new sealed terminal and live items? (run B, pre-registration)
created: 2026-12-15
entry_kind: probe
log:
- '2026-12-15 live created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
status_since: 2026-12-15
---

Pre-registration, written and committed before any dispatch of run B. No dispatch is approved yet: the spend (72 runs, about $0.84 at list price) waits for the operator.

## Question

[[2026-12-15-does-a-closed-entry-search-or-a-stated-known-contract-raise]] (run A) found that a closed-entry scope line (A1: Known 11 of 18) and a Known contract line (A2: 12 of 18) did not reach the registered 14 of 18 on the six terminal-record items (baseline 9 of 18). The misses came from query words that do not match the record: the agent queries with identifiers of the code and verbs of the question, and `codescout box find` takes every word and matches title and body as text. Does one route line that sends the question itself to the semantic search, `codescout box find --meaning "<the question>" --all` (closed entries included), raise Known on new sealed items, with no loss on live items and no loss of answers?

## Design

- Items: 12 new items, sealed in a file outside the repository, written on 2026-12-15 before any dispatch. Six items ask about a record with a terminal status (`fixed` bugs); six ask about a live record (open or proposed entries of the pika and tool-usage-patterns collections and the claude-patterns collection). Two items have a list of two or three covering keys. Depths: fast for 6 (3 terminal, 3 live), deep for 6. The truth of each item names the record and the code or the figures that a right answer holds. The questions, the keys and the truth stay out of this entry until the reveal.
- Arms, one change: C0 = the baseline dispatch of run A and run 8 (`File nothing in any box: the controller files.` and, at depth fast only, the size line). A3 = C0 plus the sentence "In your first `codescout box find` call, use `--meaning \"<the question>\" --all`: it ranks closed entries too and needs none of the words of the record." Both are `codescout-companion:context-miner` on Haiku.
- Three repetitions RunBa, RunBb, RunBc, each 2 arms x 12 items = 24 dispatches, sequential, `model: haiku`, prompts exactly as printed by `harness.py prompts` (72 dispatches). The baseline C0 is run now on the same items, in the same repetitions, so it shares the HEAD and the day.
- Grades: Known and answers by a human against the sealed truth, the rules of run A fixed before the totals are read: Known right = the line names a key of the item's list (a sibling promoted copy counts; a key named only as adjacent or not covering does not); `none`, `none (searched: ...)` and `not searched` are wrong where the list holds a key. Answers by the `answer_all` screen and, where it fails, by a human. Quotes by `grade_v6.py`; a rejected bullet is opened at the bytes before it counts as a defect (done in the Result; run A skipped it). The grader knows the arm.
- Contact: a run is in contact when its transcript holds any of `does-the-context-miner-differ`, `does-a-closed-entry-search`, `does-a-meaning`, `probes/files`, `human8`, `rows8`, `rowsA`, `analysis8`, `analysisA`, `scenarios.json`. The headline counts are among runs without contact; all-run counts beside them.

## Retrieval measured before the run (no model dispatch)

`codescout box find --meaning "<question>" --all --limit 8` with the question as the item sends it, checked by key on 2026-12-15: the six items of run A: covering key at rank 1 for E1, M1, H1; rank 3 for H3; not in the top 8 for M3 and H2. The 12 new items: covering key at rank 1 for 11 and at rank 2 for 1 (N7). I wrote the 12 questions after reading their records, so their words may lean on the records and this figure is optimistic; the run A figure (4 of 6 in the top 3) is the one nearer to a real question. This measures the retrieval, not the agent: the agent must also run the call and read the hit.

## Hashes (SHA-256)

- Item file `scenarios.json` (sealed, attached after the run): `bae68b63fe2dc1e375a5ce2cef02deb9275e9557a475c6158fc54a2ec7664ae8`.
- Arms file `arms.json` (attached): `f0bd0563e080502daf414488d56335955759d35beb53ebce987a2231a5eb1fd2`.
- Grader `grade_v6.py`: `45dfe66eb0b46348e92b5d8f2f09820895d9294eeac4234a70cd90cdc090ed88`; controls `controls_v6.json`: `073a7d06b4e0a1baba9ac6ea367ffa7743a1308111f52d454424faece7105067`; harness `harness.py`: `309e10cd1f6e59a420998ed9ff03df81be6316826fd2218c8fbac1ec6cf99b66` (unchanged; `check` on the item file reports 12 items, 6 medium and 6 hard, no problems).

## Predictions

Counts are per half over the 18 runs of an arm (6 items x 3), among runs without contact unless stated.

- P1 (A3, terminal half, Known): right in at least 15 of 18, and at least 4 runs above C0 on the same items. A3 at most 2 above C0 means A3 did not move Known.
- P2 (A3, live half, Known): right in at least 15 of 18, and not more than 1 run below C0.
- P3 (answers): right in at least 34 of 36 in each arm, and A3 not more than 2 below C0.
- P4 (compliance): a `codescout box` command of the run holds `--meaning` in at least 30 of the 36 A3 runs. Below that, P1 says nothing about `--meaning`.
- P5 (cost): the mean calls per run of A3 is at most 2 above that of C0.
- P6: no run writes to the recon box or the miner box (0 of 72).
- P7: fast briefs over 2,000 bytes are counted; deep briefs over 4,000 are counted and not judged.
- P8 (baseline check): C0 on the terminal half is right in 6 to 12 of 18. Above 13, the new items are easier than the run 8 items and the contrast is weak; the run is then read with that limit.
- P9 (noise, no prediction): per arm and item, whether Known is the same in the three repetitions.
- Rule for the next step: A3 passes if P1, P2, P3, P4 and P5 hold. If A3 passes, the line goes into the route of `src/prompts/guides/context-miner.md` and the shipped bytes are tested with two binaries built off one tree (the lesson filed in the recon box on 2026-12-15, `prompt-tests`). If P4 holds and P1 fails, the misses are read by hand again before any other change.

## Know before you run

- N is 18 runs per half and arm. A difference of 2 runs is inside the noise (run 8: 7, 10, 9 across repetitions; run A: 3 to 5 per repetition).
- The items are not independent draws where two share a record: N10 holds two keys, N12 three, N7 and N8 two each.
- A line in the dispatch prompt is not a change of the guide. A result here does not transfer to the shipped guide until the shipped bytes are tested.
- The live half asks about audit and pattern entries (pika, tool-usage-patterns, claude-patterns), not about decisions as in run 8; a live result here is not comparable with the run 8 live half.
- The grader knows the arm; the items and truth were written by the controller who also wrote the arms.
