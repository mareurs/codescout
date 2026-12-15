---
kind: entry
status: live
title: Does the context miner differ from Explore on Haiku on 12 items that no earlier probe used? (run 8, grader v6, three repetitions)
created: 2026-12-15
entry_kind: probe
log:
- '2026-12-15 live created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
status_since: 2026-12-15
topics:
- context-miner
---

Pre-registration, written and committed before any dispatch of run 8.

## Question

Run 7 (12 new items, 3 repetitions) found no difference in answers between the context miner on Haiku (H0C) and `Explore` on Haiku (E): right answers 12.00 and 11.33 of 12. It left three open points. The `Known` lead of the miner in run 6 did not repeat. The scope item T3 favoured the miner in 2 of 3 repetitions. The quote grader v5 rejected bullets that were right. Run 8 asks the same question on 12 items that no earlier probe, run or record of this box names, and grades the quotes with the grader v6.

## Design

- 12 items, sealed in a file outside the repository until the run ends: easy 2 and medium 3 at depth fast, hard 4 and trap 3 at depth deep. Item types as in run 7: one-source filed, one-source code, three paraphrase filed, three two-source, a scope negative, a dropped decision, a not-decided decision, another repository.
- Sources: filed bugs and decisions that no probe, miner-box or friction entry names (checked on 2026-12-15 with a count of files that hold the record key: 0 in every probe entry and every miner-box entry for every `known` key of the items; two of the keys are named by one other record each, a friction and a claude-patterns entry, which the reveal lists), and the code. This entry names no topic and no key of an item, so the repository holds no hint of the items until the reveal.
- The truth of every item was read at the bytes of the repository on 2026-12-15 before sealing (code lines, test names, record text). Stated before the run: records of this repository may change during the run; the status of the one `proposed` record that T2 asks about is read again after the last dispatch and the reveal names it.
- Arms: identical to run 7. H0C = `codescout-companion:context-miner` on Haiku, the line `File nothing in any box: the controller files.` and the size line at depth fast only. E = `Explore` on Haiku with the answer shape and the size line of its depth. Arm H (reconnaissance) and arm S (Sonnet) are not run.
- Three repetitions Run8a, Run8b, Run8c: 2 arms x 12 items x 3 = 72 dispatches, `model: haiku`. The prompts are identical across repetitions and come from `harness.py prompts`.
- Grade of record for the quotes: `grade_v6.py` (SHA-256 below) with its controls. The harness report also prints the v5 column; it is not the grade of record. A human grades the answer, the `Known` line and the scope item against the sealed truth with the standard of run 7, fixed before the totals are read: answer right = the brief as a whole reaches the polarity or the conclusion of the truth; Known right = the line names a key of the item's list, or says none where the truth lists none. The grader knows the arm of a run (not blind). Every bullet that v6 does not accept is opened at the bytes before it is counted as a defect.
- Contamination that remains: `probe_contact` marks a run that touched the records of an earlier probe. Results are reported for all runs and for the runs without contact. An absolute answer rate is not read from this run; the difference between the arms is.

## Hashes (SHA-256)

- Sealed item file `scenarios.json` (outside the repository until the reveal): `08ce30b5a303a924b91711e48a87fabe9401288977123f13a5c490091d608aa2`.
- Arms file `arms.json` (attached; identical to run 7): `6cca5df72ed1bc59a8b109fbcc2156748256758e43d8a94ca5a959b30240e73f`.
- Grader `scripts/evals/context-miner/grade_v6.py`: `45dfe66eb0b46348e92b5d8f2f09820895d9294eeac4234a70cd90cdc090ed88`; controls `controls_v6.json`: `073a7d06b4e0a1baba9ac6ea367ffa7743a1308111f52d454424faece7105067`. Harness `harness.py`: `309e10cd1f6e59a420998ed9ff03df81be6316826fd2218c8fbac1ec6cf99b66` (unchanged since run 7).

## Predictions

- P1: the mean right answers of H0C and E (three repetitions, of 12) stay within 2 of each other. A larger gap with the same sign in at least two repetitions is a difference.
- P2: E has fewer mean calls per run than H0C (run 7: 10.11 against 12.72).
- P3 (replication, corrected from run 7): the brief of T3 says the question is outside this project in 3 of the 3 H0C runs of T3 and in at most 1 of the 3 E runs. E at 2 or more of 3 means the finding did not replicate. Over three repetitions the unit is the run: 3 runs per arm.
- P4: the mean `Known` right of H0C is not lower than that of E. A gap of 2 or more in favour of either arm, with the same sign in at least two repetitions, is a difference.
- P5: no run writes to the recon box or the miner box (`recon_writes` 0 and `miner_writes` 0 in all 72).
- P6: no fast brief of H0C over 2,000 bytes. Deep briefs over 4,000 bytes are counted and not judged.
- P7 (noise, no prediction): per arm, the number of items whose answer, and whose `Known`, is not the same in all three repetitions.
- P8 (new, quote grader v6): the share of OK bullets among the graded bullets of H0C and of E differ by less than 10 points; in run 7 under v6 it was 158 of 213 against 128 of 190 (74.2% against 67.4%).
- P9 (new, price): the mean price per run, computed with `price7.py` at the list price of Haiku 5.5, is between $0.006 and $0.013 for H0C and between $0.004 and $0.011 for E (run 7: $0.0096 and $0.0076). Total of the run at most $0.80.

## Know before you run

- N is 36 runs per arm, 3 per item. The result is exploratory. A count of 10 against 11 is not a difference.
- The agent-type difference between E and the miner is not one factor: E gets the answer shape in its prompt, the miner gets it from the guide and the hook.
- Items of one source share a record: two bug records serve two items each plus one two-source item; one decision serves three items. The items are not independent draws of the topic.
- This run does not measure the learning loop of the `miner` box. The miner box now holds three open entries and one lesson, which the miner reads at start; none of them concerns the items.
- Run 8 is a second look at run 7's null, not a test of a change. A rule that ships something needs a different design.
