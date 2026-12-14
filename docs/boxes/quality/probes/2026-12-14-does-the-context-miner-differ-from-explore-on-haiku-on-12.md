---
kind: entry
status: live
title: Does the context miner differ from Explore on Haiku on 12 items that no earlier probe used? (run 7, three repetitions)
tags:
- probe
created: 2026-12-14
entry_kind: probe
log:
- '2026-12-14 live created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
source: docs/boxes/quality/probes/2026-12-14-does-the-context-miner-differ-from-explore-on-haiku-when.md
status_since: 2026-12-14
topics:
- context-miner
---

Pre-registration, written and committed before any dispatch of run 7.

## Question

Run 6 (12 reused items, 3 repetitions) found no difference in answers between the context miner on Haiku (with or without the reconnaissance line) and `Explore` on Haiku (right answers 11.67, 11.33 and 10.00 of 12), and two hints: the miner kept the `Known` discipline and the scope rule better than `Explore`, and the reconnaissance line added calls and tokens and no answers. The items of run 6 were reused from runs 1 to 5, so their records sit in the repository that the miner searches. Run 7 asks the same question on 12 items that no earlier probe used.

## Design

- 12 new items, sealed in a file outside the repository until the run ends: easy 2 and medium 3 at depth fast, hard 4 and trap 3 at depth deep. Item types: one-source filed and code, paraphrase filed, two-source, a scope negative, a dropped decision, a not-decided decision, another repository.
- Source of the items: the accepted ADRs and the code. I chose topics whose decision records no earlier probe names (checked with a count of probe files that hold the record key: 0 for the anchors, inline-gate, class-fit, Stage 4b and gate-namespace records). Not clean, stated before the run: the two slot records of T1 (named in 3 and 2 probe files) and `src/tools/tree.rs` of E2 (named in 1 probe file).
- The truth of every item was verified at the bytes of the repository on 2026-12-14 before sealing (code lines, script text, ADR text). One item rests on a stale citation: the ADR of H2 cites `output.rs:1769`, which is now `};`, and the comparison is at `output.rs:1778`.
- Arms: H0C = context-miner on Haiku with the line `File nothing in any box: the controller files.` and the size line at depth fast only; E = `Explore` on Haiku with the answer shape and the size line of its depth. The reconnaissance arm (H) is not run: the description of the agent no longer asks the caller to send it (claude-plugins `1f1a26c7`). Arm S (Sonnet) is not run.
- Three repetitions Run7a, Run7b, Run7c: 2 arms x 12 items x 3 = 72 dispatches. The prompts are identical across repetitions and come from `scripts/evals/context-miner/harness.py prompts`. Dispatch with `model: haiku`.
- Grade: the mechanical quote grader v5 (`grade.py`, SHA-256 below) on every Evidence bullet; a human grades the answer, the `Known` line and the scope item against the sealed truth with one standard, fixed before the totals are read: answer right = the brief as a whole reaches the polarity or the conclusion of the truth; Known right = the line names a key from the item's list, or says none where the truth lists none. The grader knows the arm of a run (not blind). Quote defects are opened at the bytes before they are counted as defects.
- Contamination that remains: `probe_contact` marks a run that touched the records of an earlier probe, including the files of run 6. Every result is reported for all runs and for the runs without contact. An absolute answer rate is not read from this run; the difference between the arms is.

## Hashes (SHA-256)

- Sealed item file `scenarios.json` (outside the repository until the reveal): `0048fb5325142c18acac5e02cbef94f1bbb2327f3677a33a7170c84fab0e6b38`.
- Arms file `arms.json` (attached): `6cca5df72ed1bc59a8b109fbcc2156748256758e43d8a94ca5a959b30240e73f`.
- Grader `scripts/evals/context-miner/grade.py`: `9934babdc86ecde55d4c5e3fd17299177a6d87cb2679fbe3de7d84f50085a884`. Harness `harness.py`: `309e10cd1f6e59a420998ed9ff03df81be6316826fd2218c8fbac1ec6cf99b66`.

## Predictions

- P1: the mean right answers of H0C and E (three repetitions, of 12) stay within 2 of each other. A larger gap with the same sign in at least two repetitions is a difference.
- P2: E has fewer mean calls per run than H0C (run 6: 13.0 against 15.6).
- P3 (replication of a finding that run 6 found after the fact): the brief says the question is outside this project in at least 8 of the 9 H0C runs of T3 and in at most 3 of the 9 E runs. E at 6 or more of 9 means the finding did not replicate.
- P4 (replication of a hint): the mean `Known` right of H0C is not lower than that of E. A gap of 2 or more in favour of either arm, with the same sign in at least two repetitions, is a difference.
- P5: no run writes to the recon box or the miner box (`recon_writes` 0 and `miner_writes` 0 in all 72).
- P6: no fast brief of H0C over 2,000 bytes. Deep briefs over 4,000 bytes are counted and not judged.
- P7 (noise, no prediction): per arm, the number of items whose answer, and whose `Known`, is not the same in all three repetitions.

## Know before you run

- N is 36 runs per arm, 3 per item. The result is exploratory. A count of 10 against 11 is not a difference.
- The agent-type difference between E and the miner is not one factor: E gets the answer shape in its prompt, the miner gets it from the guide and the hook.
- No price is available. Tokens are summed as the harness counts them and include cache reads.
- The items of one source share a record (the anchors ADR in E1 and H1, the class-fit ADR in M2 and H4, the namespace ADR in H3 and T2, the inline-gate ADR in M1 and H2): the items are not independent draws of the topic.
- This run does not measure the learning loop of the `miner` box.
