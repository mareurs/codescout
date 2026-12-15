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

## Result (2026-12-15, after Run8a, Run8b, Run8c)

Reveal: `scenarios.json` is attached and its SHA-256 equals the registered `08ce30b5a303a924b91711e48a87fabe9401288977123f13a5c490091d608aa2` (checked with `sha256sum` after the copy). The other attachments: `rows8.json` (the three `harness.py collect` outputs of the 72 runs, with the v6 grade `g` and the run label joined in order), `human8.json` (the human grade), `analyze8.py` and its output `analysis8.txt`, `bad8.txt` (every bullet that v6 rejects). All 72 runs are valid, model `claude-haiku-5-5`, 24 per repetition. `recon_writes` and `miner_writes` are 0 in all 72. Each repetition ended before the next began, and `git status` showed no change of a tracked file after any repetition. The status of the T2 record was read again after the last dispatch: `docs/boxes/knowledge/adr/2026-12-14-a-composition-fragment-of-a-reference-document-takes-no-part.md` line 3 still reads `status: proposed`.

| Measure (36 runs per arm) | H0C | E |
|---|---|---|
| Answer right, per repetition (of 12) | 12, 12, 12 (mean 12.00) | 11, 11, 11 (mean 11.00) |
| Known right, per repetition (of 12) | 7, 10, 9 (mean 8.67) | 7, 9, 8 (mean 8.00) |
| Calls per run (mean of repetitions) | 14.78 (17.17, 14.92, 12.25) | 11.39 (12.17, 11.08, 10.92) |
| Calls, fast items / deep items | 8.20 / 19.48 | 9.13 / 13.00 |
| v6 OK bullets | 156 of 221 (70.6%) | 137 of 185 (74.1%) |
| Price per run at list price | $0.0116 (min $0.0050, max $0.0226) | $0.0098 (min $0.0052, max $0.0178) |

Predictions:

- P1 held: 12.00 against 11.00. The only wrong answers are the three E runs of T3.
- P2 held in the overall mean (E 11.39, H0C 14.78; run 7: 10.11 against 12.72). The split by depth runs the other way on fast items: H0C used fewer calls there (8.20 against 9.13). The whole difference sits in the 21 deep runs per arm.
- P3 replicated: H0C says the question is outside this project in 3 of 3 runs, E in 0 of 3. The E briefs name the buddy command file of a worktree of this repository (`.worktrees/companion-codex-test-isolation/buddy/commands/summon.md`) in all three repetitions, and Run8c also the installed plugin cache copy; none says the scope is outside. The E prompt has no scope rule and the miner guide has one, so the arm difference is not separated from that rule.
- P4 held: Known right 8.67 against 8.00; the per-repetition gap is 0, 1, 1, below the threshold of 2.
- P5 held (0 of 72).
- P6 held: the largest fast H0C brief is 1,928 bytes. Two deep H0C briefs are over 4,000 bytes (Run8a H3: 4,534; Run8c H3: 4,102), counted and not judged.
- P7: answers differ across repetitions for 0 items in both arms. Known differs for 5 items in H0C (E1, M1, M3, H1, T2) and for 2 items in E (M3, H1).
- P8 held: 70.6% against 74.1% (3.5 points). In run 7 under v6 the order was the reverse (74.2% against 67.4%), so the direction is noise.
- P9 held on its own terms and over the approved cost: the mean price per run is $0.0116 for H0C (range $0.006 to $0.013) and $0.0098 for E (range $0.004 to $0.011); no request had more than 100,000 prompt tokens. The total of the 72 runs is $0.7721, under the registered cap of $0.80 and $0.17 over the circa $0.60 that the operator approved before the run. These are list prices computed from the token usage of the transcripts; they are not a bill.

Human grade. The standard is the one of the pre-registration. Two rules were fixed while reading the briefs and before any total was computed: a key that the Known line names only to say it is "adjacent", "related" or "not covering" does not count; a clearly sibling copy of a listed key counts (Run8b M2 of H0C names `2026-12-07-stage-4b-paired-run-the-verdict-reads-cost-first-by-task`, the promoted copy of the Stage 4b ADR in `runtime/carbon-migration`). The grader is not blind to the arm. I read the Answer and Known fields of all 72 briefs and checked by a phrase test that each answer holds the parts the question asks for (the function, the lines, the schema text, the test name, the note); one phrase test failed (Run8a M3 of E states the rule with another example) and the answer was counted right after reading it.

Known misses by item (runs of 3 per arm): E1 H0C 1, E 3; M1 H0C 2, E 3; M3 H0C 1, E 1; H1 H0C 2, E 2; H3 H0C 3, E 3; T2 H0C 1, E 0. H3 is the clearest: all six runs missed the bug that records the `codescout start` change (`2026-12-06-codescout-start-appends-8-lines-to-a-project-s-tracked`), (correction of 2026-12-15, after reading the transcripts: the first reading, a vocabulary gap between "activating a project" and "start", was not verified and is withdrawn). What the transcripts show: every item whose covering record has a terminal status (E1, M1, H1, M3, H2, H3; the bug records are `fixed`) is missed more often than the items whose record is live. H0C Known right: terminal 9 of 18, live 11 of 12, no key listed 6 of 6; E: terminal 6 of 18, live 12 of 12, no key 6 of 6. `codescout box find` without `--all` does not search terminal entries (its output says so: "terminal and archived not searched: --all"), the guide of the miner names no `--all`, and in none of the 18 H0C runs at terminal items did the agent use `--all`; 11 of the 18 did not run `box find` at all. 7 of the 9 H0C misses wrote `none` and said in the same line that they had not searched bugs ("none searched (I did not run `codescout box bugs list`)", "No live bug entry checked"). Both arms answer from the code and write `none` or an unrelated key. The Known line is the weak point of both arms, in the same items. The follow-up probe is `2026-12-15-does-a-closed-entry-search-or-a-stated-known-contract-raise`. Second correction, after that probe: the terminal status is a confound of item type, and adding `--all` alone does not close the misses (Known 11 of 18 against 9 of 18). The queries of the agents also failed on words: identifiers with underscores (`start_line`) do not match the spaced or hyphenated words of a record, and "activate" does not match a record that says "start". The vocabulary reading was withdrawn too early.

Quotes. v6 rejects 41 bullets (H0C 24, E 17). I opened each one at the bytes (`bad8.txt`). 22 are `BAD_LINE`: the quote is in the cited file, outside the 3 lines around the cited line number (H0C 13, E 9). The other 19 split as follows. 6 are real defects: H0C 2 (Run8b E1: a quote, "is reachable only from explicit `onboarding`", that `src/tools/onboarding.rs` does not hold; Run8c H1: a quote from a code comment cited as the archived issue it names), E 4 (Run8a M2: a quote cited to a record that does not hold it; Run8b T1: a command echoed as a quote; Run8c H1: a code quote spliced over lines with a wrong parenthesis; Run8c H3: a function signature shortened inside the quote). 13 are artifacts of the grader or sources it cannot read: markdown asterisks and JSON escapes in the quote, `git show` and commit-subject quotes, text that is in the file at a line other than the cited one (H0C 9, E 4). A real quote defect is rare in both arms: 2 of 221 bullets and 4 of 185.

Contamination and observations:

- T3: E agents read a copy of the buddy plugin in a worktree of this repository (all three repetitions) and the installed plugin cache (Run8c). The H0C agents of T3 read no out-of-project copy.
- Probe contact: 13 runs are marked (Run8a 7, Run8b 1, Run8c 5), mostly search results that list the entries of earlier probes, not reads of a truth file. Without them: H0C answer 29 of 29 and Known 19 of 29; E answer 27 of 30 and Known 18 of 30. The marked runs hold Known right in 7 of 7 (H0C) and 6 of 6 (E), on items (E2, M2, H4, T1) where it is easy.
- Two E agents wrote to the scratch box of this session although the prompt did not ask for filing (Run8b T2: `2026-12-15-accept-or-drop-adr-2026-12-14-a-composition-fragment-of-a`; Run8c T1: `2026-12-15-stage-4b-eval-setup-residual-2026-12-08-validation-backlog`). The scratch box is not tracked by git and is not the recon or miner box, so P5 stands; later E agents read the first entry and cited it.
- Run8a E H2 sent a live probe (`tree` with an undeclared key) and found a second place that runs the same check (`src/cli/call.rs`, commit `3ccbd1be5`). That is extra truth, not a contradiction.
- H0C agents flagged that `const CODE_INTEL` in `src/server.rs` holds 6 names where the ADR names 7 tools (a test module list); the item truth is unaffected.
- Run8b H0C H4 reported that the usage-record write of a `box` call failed with "database is locked"; it did not change the answer.

Reading. Run 8 repeats the null of run 7 on 12 new items: the answers do not differ (12.00 against 11.00, and the E gap is T3 alone), Known does not differ (8.67 against 8.00, both weak), the quote quality does not differ, and the miner costs more per run ($0.0116 against $0.0098) and takes more calls on deep items. The one stable difference is the scope item: T3 favours the miner in 3 of 3 runs here and in 2 of 3 in run 7. That difference may come from the scope rule of the miner guide and not from the agent type. This run does not support a change to ship; it supports keeping the scope rule and testing it on its own.
