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

## Result (2026-12-15, after RunBa, RunBb, RunBc)

The operator approved the spend (72 runs) in their own words after the pre-registration. Collection: 72 runs, all `valid`, all Haiku (`claude-haiku-5-5`), `recon_writes` 0 and `miner_writes` 0 (P6). They ran one at a time in the registered order with the prompts printed by `harness.py prompts`. The item file (SHA-256 `bae68b63fe2dc1e375a5ce2cef02deb9275e9557a475c6158fc54a2ec7664ae8`) and the arms file are the registered ones; the sealed item file is attached now, with the questions and the truth. No brief names the open miner friction that RunAa A2 M1 wrote in run A.

Known right, human grade with the registered rule, 3 repetitions:

| | C0 | A3 |
|---|---|---|
| terminal half (6 items), all runs | 15 of 18 (4, 5, 6 per repetition) | 18 of 18 (6, 6, 6) |
| terminal half, runs without contact | 14 of 17 | 17 of 17 |
| live half (6 items), all runs | 16 of 18 (5, 5, 6) | 16 of 18 (4, 6, 6) |
| live half, runs without contact | 13 of 15 | 8 of 10 |
| strict reading (the full slug on the Known line), terminal and live | 15 and 9 | 18 and 12 |

By item, A3 against C0, 3 runs each: N1 3 and 2, N2 3 and 2, N6 3 and 2, N11 3 and 2, N9 2 and 3; N3, N4, N5, N7, N8 (2 and 2), N10 and N12 are equal. Paired by item and repetition, terminal half: A3 right and C0 wrong in 3 runs, the reverse in 0, 15 ties (exact sign test p = 0.25). Live half: 1 and 1. All 36 pairs: 4 and 1 (p = 0.375). Contact (registered detector): 13 runs, 9 of A3 and 4 of C0; the string `probes/files` is in 8 A3 live runs, so the live half without contact has only 10 A3 runs.

Two readings were fixed while grading, not in the Design. (1) A key cited by its entry ID alone (`T-35`, `U-53`, `U-52`) counts as naming the key; the strict column above counts only the full slug. The two readings agree on the terminal half and differ on the live half (C0 9 of 18, A3 12 of 18), mostly on N7, where the three C0 runs cite by ID or by the words of the title. (2) RunBb C0 N11 writes `Known: none for this question. T-29 is an observation` and was graded wrong by the `none` rule; counted right, C0 live is 17 of 18 and the P2 clause still holds.

Answers (human, Answer and Evidence against the sealed truth): C0 34 of 36, A3 36 of 36. The `answer_all` screen on the Answer field alone passes 26 and 30; of its 16 failures 14 were right on reading (the screen wants an identifier that the answer does not need or that sits in Evidence). The 2 wrong answers are C0: RunBa N1 names the 5 s pointer search of a path zero as the cause and says no bug covers it (the record: no text prefilter in the directory branch, fixed in `373adb062`); RunBb N2 says the case is not a known bug and names no matcher.

Against the predictions:

- P1 (A3 terminal at least 15 of 18 and at least 4 runs above C0): not met by one run. A3 is 18 of 18 (17 of 17 without contact); the gap to C0 is 3 runs against the registered 4. A3 is more than 2 above C0, so the line is not read as "no effect" either.
- P2 (A3 live at least 15 of 18, at most 1 below C0): held, 16 against 16. The no-contact denominators (10 and 15) cannot meet "15 of 18", so P2 is judged on all runs.
- P3 (answers at least 34 of 36 in each arm, A3 at most 2 below C0): held, 36 and 34.
- P4 (`--meaning` in a box command in at least 30 of 36 A3 runs): held, 36 of 36, and in the first `box find` of every A3 run. C0: 0 of 36 used `--meaning` or `--all`. This measures that the line was followed, not that it was good.
- P5 (A3 mean calls at most C0 + 2): held, and A3 is lower: 13.56 against 16.61 (fast 8.61 against 9.67, deep 18.50 against 23.56). A3 used fewer calls in 23 of 36 pairs and more in 11 (sign test p about 0.06).
- P6 (no recon or miner writes): held, 0 of 72.
- P7 (counted): one fast brief over 2,000 bytes (C0 RunBb N1, 2,087); 11 of 36 deep briefs over 4,000 bytes (C0 7, A3 4), the largest 5,688 (C0 RunBb N10).
- P8 (C0 terminal 6 to 12 of 18): not met. C0 is 15 of 18 (14 of 17 without contact). The new terminal items are easier than the items of run 8 and run A (baseline 9 of 18), so the contrast is weak. The retrieval check made before the run was optimistic for the same reason: the questions were written after reading the records.
- P9 (noise): Known is not the same in the three repetitions on 5 of 12 items for C0 (N1, N2, N6, N8, N11) and on 2 of 12 for A3 (N8, N9). A `Known` line that starts with `none`: C0 4 (RunBa N1, RunBb N2, RunBa N6 "none searched", RunBb N11), A3 1 (RunBa N9).
- Cost: 72 runs cost $0.729 at the Haiku 5.5 list price (every prompt under 100,000 tokens): C0 $0.386 (mean $0.0107), A3 $0.343 (mean $0.0095). The estimate was $0.84.

Decision rule: A3 does not pass, because P1 is not met. P4 holds and P1 fails, so the misses were read by hand (transcripts opened):

- C0's three terminal misses are search misses. RunBa N1 queried `symbols directory path slow search` and a phrase about the pointer search (words of the question, not of the record); RunBb N2 queried `name path lifetime impl`; RunBa N6 ran no `codescout box` command at all and wrote `none searched`. In the same items all 9 A3 runs ran `--meaning` first and named the covering bug (the first result lists were not opened one by one).
- A3's two live misses are not search misses. RunBa N8 and RunBa N9 ranked the covering Pika entry first in the `--meaning` result (U-55 and U-52). RunBa N9 then read U-52 with `box pika show` and still wrote `Known: none`; RunBa N8 wrote "the entry is open" with no key. The failing step is the Known line, as in run A. The line repairs the search; it does not touch this slip (2 of 36 A3 runs; C0 has the same kind of slip in RunBb N11).

Quotes (`grade_v6.py`, 245 bullets in C0 and 228 in A3): OK 164 (66.9%) and 138 (60.5%), NO_QUOTE 19 and 23, UNRESOLVED 29 and 44, rejected 33 and 23. All 56 rejected bullets were opened at the bytes (class lists attached): 27 are not defects. 16 differ from the file only in formatting (em dash, brackets, bold edges, escapes; 3 read one by one, 13 by a comparison that ignores punctuation and case). 9 are in the file at a place the grader cannot read: Rust string continuation lines (`src/tools/run_command/inner.rs:275` four times, `src/tools/read_file.rs:23` twice), a call chain that rustfmt split over lines (`src/librarian/tools/scope.rs`), a file outside the repository, and a bug cite given without its key. 2 are git commit subjects. The defects are: wrong line (text in the cited file, more than 3 lines off) 13 in C0 and 8 in A3, not opened one by one because the grader's rule puts the text in the whole file; wrong cite 1 and 2 (one of the A3 two cites `path_security.rs` without its directory, so the grader could not place it); quote not verbatim 3 and 2 (a dropped word, an annotation inside the quotes, "fixed since 2026-12-08" for `status: fixed` and `closed: 2026-12-08`). That is 17 of 245 (6.9%) in C0 and 12 of 228 (5.3%) in A3. The UNRESOLVED excess of A3 was sampled: cites such as `pika:<key>`, `[[codescout-pika:U-53]]`, `T-41` and "same entry", which the grader does not resolve. They are unverified and not counted.

What this run shows: with the line, the first search of every A3 run used `--meaning`; Known on the terminal half is 18 of 18 against 15 of 18, three paired runs, all in one direction and not distinguishable from noise at this N; the live half is unchanged; A3 used about 18% fewer calls and cost about 11% less. The direction agrees with run A (+2 and +3 over a baseline of 9 of 18 for A1 and A2).

What it does not show: any effect of the line in the shipped guide (the line is in the dispatch prompt, and the guide is unchanged); an effect on items whose words differ from the record (the baseline here is at 15 of 18, so there is little room, and the retrieval check of run A found M3 and H2 outside the top 8 with `--meaning`); a better Known line (two of the three remaining A3 misses are composition slips). Limits: the grader knew the arm; one controller wrote the items and the arms; the live half asks about other kinds of entries than run 8.

The registered rule does not release a change of the guide. Next step, not run and not approved: the operator decides whether to stop here, or to put the line in the route of `src/prompts/guides/context-miner.md` and test the shipped bytes with two binaries built off one tree.
