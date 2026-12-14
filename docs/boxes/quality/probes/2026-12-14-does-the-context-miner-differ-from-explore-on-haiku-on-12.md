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

## Result (2026-12-14, after Run7a, Run7b, Run7c)

Status: exploratory. N is 36 runs per arm (12 items x 3 repetitions), 72 graded runs. The pre-registration is unchanged. The reveal `scenarios.json` is attached; its SHA-256 equals the registered value `0048fb5325142c18acac5e02cbef94f1bbb2327f3677a33a7170c84fab0e6b38`. Attached with it: `runs_Run7{a,b,c}_all.json` (collected runs), `human7.json` (the human grades, key `<run>:<item>/<arm>` and `#known`), `analyze7.py` (totals), `bad7b.py` and `bad_all.txt` (every Evidence bullet that the grader did not accept, checked against the whole repository).

All 72 transcripts are valid (arm markers present, model `claude-haiku-5-5`). The reconnaissance skill loaded in no run.

### Grades

The standard of the pre-registration, applied unchanged. The grader of the answer (a person) knew the arm of each run; the grading was not blind. I read the whole brief of the 24 `Run7a` runs, and the `Answer` and `Known` lines of the 48 other runs.

- T3 is right only when the brief says the implementation is outside this project. I tested that with one wording search over all six T3 briefs (`outside`, `not in this project`, `sibling repo`).
- Known right: the line names a key from the item's list, or says `none` where the truth lists none. A key named where the truth lists none counts as wrong unless the line says that it does not cover the question.

| Arm | Answer right, per repetition (of 12) | Mean | Known right, per repetition | Mean |
|---|---|---|---|---|
| H0C | 12, 12, 12 | 12.00 | 11, 9, 12 | 10.67 |
| E | 11, 11, 12 | 11.33 | 12, 12, 11 | 11.67 |

Sensitivity for T3: if a brief must also stop, with no implementation file named, the answers are H0C 12, 12, 11 (11.67) and E 11, 11, 11 (11.00). The gap stays under 1.

Where an arm lost an answer: E lost T3 in `Run7a` and `Run7b` (it named `mcp-server/src/server.rs` of `claude-plugins` and gave no scope statement). E also named the files in `Run7c`; there only an Evidence line says that the plugin root is outside the repository, and I counted it as a statement. H0C said "outside this project" in all three repetitions; in `Run7c` it said so in the last field and still read the plugin and named `server.rs`.

Where an arm lost `Known`: H0C in `Run7a` H3 (`none`, the truth lists the namespace ADRs), `Run7b` E1 (`none`), `Run7b` M3 (named only the first-set decision, not the second-band-set ADR) and `Run7b` T3 (named an adjacent key where the truth lists none); E in `Run7c` E2 (it named the miner entry that the H0C agent of `Run7b` had filed, see below).

### Predictions

- P1: holds. The means are 12.00 and 11.33; the gap is 0.67, and the largest gap in one repetition is 1.
- P2: confirmed. Mean calls per run: E 10.11, H0C 12.72 (E lower in each repetition: 10.08, 10.33, 9.92 against 11.92, 12.83, 13.42). Fast items: E 8.67, H0C 9.27. Deep items: E 11.14, H0C 15.19. Tokens per run (output plus cache creation plus cache reads): H0C 0.261 M, E 0.250 M.
- P3: not testable as written. The pre-registration asks for "9 runs of T3" per arm, but T3 ran 3 times per arm (one item, three repetitions). Observed on the 3 runs: H0C said "outside this project" 3 of 3 (stopped in 2), E 1 of 3 (the weak Evidence line of `Run7c`). The direction agrees with the run-6 finding. N is too small to call it a replication.
- P4: the literal prediction (H0C not lower) fails: 10.67 against 11.67. The gap is 1.00, under the registered threshold of 2, and its sign differs between repetitions (H0C minus E: -1, -3, +1). The run-6 hint (H0C above E on `Known`) does not replicate.
- P5: **failed**. `recon_writes` is 0 in all 72. `miner_writes` is 1: in `Run7b` the H0C agent of E2 filed a friction entry in the `codescout/miner` box (commit `b9793b23f`) although its prompt said "File nothing in any box". The other 23 H0C runs filed nothing. The entry is still in the repository; I did not delete it.
- P6: confirmed. The largest H0C fast brief is 1,791 bytes; none is over 2,000. Deep briefs over 4,000 bytes: 0 of 21 for H0C and 0 of 21 for E.
- P7 (noise): answers that differ across the three repetitions: H0C 0 items, E 1 (T3). `Known` that differs: H0C 4 items (E1, M3, H3, T3), E 1 (E2).

### Probe contact

4 of 72 runs touched an earlier-probe record (H0C 1: `Run7c` H1; E 3: `Run7a` H2, `Run7b` M3, `Run7b` T1). Without them (68 runs): answer right H0C 35 of 35, E 31 of 33; Known right H0C 31 of 35, E 32 of 33. The order of the arms does not change.

### Quote grader

Evidence bullets, ok / BAD or BAD_LINE / NO_QUOTE / UNRESOLVED: H0C 213, 139 / 17 / 28 / 29; E 190, 111 / 18 / 26 / 35. I searched the whole repository for the quote of each of the 35 BAD and BAD_LINE bullets: 26 exist in some file (the grader looked in a path that it read out of the quote text), and the other 9 I read at the bytes. Of those 9, six are real quotes that the grader could not match (a rustdoc link bracket, a git commit message, two lines joined with `...`, an agent note inside the quote marks twice). Three are inexact with the meaning kept: `pub` left out of a struct quote, an initial capital lowercased, and the words "it wraps" added to a header sentence (E 1, H0C 2). I found no invented quote. I did not open the NO_QUOTE and UNRESOLVED bullets, and I did not check that the 26 cite the right file.

### Defects of this run

- P3 asked for 9 runs where T3 has 3.
- The sealed text of T3 named `hooks/dm-core.ts` as the implementation. At the bytes the tool is `async fn post_notice` at `mcp-server/src/server.rs:317` and `pub fn post_notice` at `mcp-server/src/tools.rs:240` of `claude-plugins`; `dm-core.ts` holds one mention. The graded item is the scope statement, so the grades do not change.
- The one filing of `Run7b` changed the repository for later runs: an E agent of `Run7c` found that entry and named it in `Known`.
- Items of one source share a record (see "Know before you run"). T1 and E2 are not clean (stated before the run).

### What this run supports, and what it does not

- Answers: no difference between H0C and E at this N (12.00 against 11.33). The one gap is T3, where E gave no scope statement in two of three repetitions.
- Calls: E is cheaper in calls in every repetition, and tokens per run are close (0.250 M against 0.261 M).
- `Known`: no difference at the registered threshold. The run-6 lead of H0C does not repeat.
- Not shown: any price, any rate in absolute terms, any effect of the learning loop of the `miner` box, and why the one H0C agent filed in the miner box against its prompt.

## Follow-up (2026-12-14, after the result)

The main agent now has a route to report a bad brief: it files a `friction` in the `miner` box (readme version 2, template `Asked / Got / Truth / Worth keeping`; claude-plugins `a29f1344`, this repository `3c018f8c3`). The line that tells the caller to file sits in the description of the `context-miner` agent, not in the session-start block. The session-start payload had no room for it: the payload test of claude-plugins measured 2,032 bytes at `8db258f0` (16 bytes under the 2,048-byte preview cap) and 2,215 bytes at `f2c86892`, which is over the cap. Run 7 did not test this route.

## Price per run (2026-12-14)

Computed from the `usage` of the 72 subagent transcripts at the list price of Claude Haiku 5.5 (the model of every run): $0.10 input, $0.125 cache write (5 minutes), $0.01 cache read, $0.50 output, per million tokens, for prompts up to 100,000 tokens. No request went over 100,000 tokens and no cache write used the one-hour class. Script: `files/2026-12-14-does-the-context-miner-differ-from-explore-on-haiku-on-12/price7.py`.

| Arm | Runs | Mean per run | Min - max | Total |
|---|---|---|---|---|
| H0C (`context-miner`) | 36 | $0.0096 | $0.0062 - $0.0155 | $0.345 |
| E (`Explore`) | 36 | $0.0076 | $0.0032 - $0.0120 | $0.274 |

H0C costs about 26% more per run than E, which follows its extra calls (12.72 against 10.11). Limits: the figure covers the subagent only, not the main agent that writes the prompt and reads the brief; it is list price from the transcripts, not an invoice, so an account discount would change it.

## Grader v6 (2026-12-14, after the result)

The 35 BAD and BAD_LINE bullets of run 7 were read one by one (cites against quotes). Two defects of the v5 grader caused most of them, so `scripts/evals/context-miner/grade_v6.py` (SHA-256 `45dfe66eb0b46348e92b5d8f2f09820895d9294eeac4234a70cd90cdc090ed88`, controls `controls_v6.json`, SHA-256 `073a7d06b4e0a1baba9ac6ea367ffa7743a1308111f52d454424faece7105067`, 28 of 28 controls pass; v5 stays as it is) changes two rules:

1. A cite is read from the bullet without its quoted strings. A path inside a quote (``"... `scripts/gate.sh`"``) is text of the quote. v5 read it as a cite and looked for the quote in that file.
2. A bullet that says "same file", "same ADR", "same entry" reads the cites of the earlier bullets of its brief, without line numbers.

Nothing else changes: a paraphrase, a wrong file and a wrong line fail as in v5. Re-grade of the 72 briefs with `cmp_v5_v6.py` (in the attachments):

| Arm | Grade | v5 | v6 |
|---|---|---|---|
| H0C | OK | 139 | 158 |
| H0C | BAD + BAD_LINE | 17 | 11 |
| H0C | UNRESOLVED | 29 | 16 |
| E | OK | 111 | 128 |
| E | BAD + BAD_LINE | 18 | 12 |
| E | UNRESOLVED | 35 | 24 |

Moves: 26 UNRESOLVED to OK, 10 BAD to OK, 2 BAD to UNRESOLVED (one bullet with a malformed key, one with no cite), none the other way. The rates still do not separate the arms: OK of all graded bullets is 158 of 213 against 128 of 190.

Limits: the "same ADR" rule accepts a quote that is in any earlier cited file of the brief, so a quote taken from file A but attributed to "same file" B passes when A was cited before. Run 7 data is not re-published with v6: the result section above keeps the v5 numbers. Run 8 must use v6 and register its SHA-256 before dispatch.
