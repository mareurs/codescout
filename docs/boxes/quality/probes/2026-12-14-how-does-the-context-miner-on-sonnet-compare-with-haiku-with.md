---
kind: entry
status: live
title: How does the context-miner on Sonnet compare with Haiku, with and without the size sentence in the dispatch prompt? (run 4, sealed questions, exploratory)
tags:
- probe
created: 2026-12-14
entry_kind: probe
log:
- '2026-12-14 live created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
source: docs/boxes/quality/probes/2026-12-14-does-a-size-sentence-in-the-dispatch-prompt-hold-the-context.md
status_since: 2026-12-14
topics:
- context-miner
---

**Status: RUN 2026-12-14 (one pass, 36 dispatches). Result at the end of this entry; the sections above are the pre-registration as committed in 8e5a378a7 and are not changed.** This entry was committed before any dispatch of run 4. It holds no question and no answer: the 12 questions and their truth table are in a file outside the repository, and only its SHA-256 is here. After the run the file is attached (the reveal) and its hash is checked against the one below.

**Why run 4:** run 3 ([[2026-12-14-does-a-size-sentence-in-the-dispatch-prompt-hold-the-context]]) showed that the size sentence in the dispatch prompt holds the Haiku miner under 2,000 bytes (0 of 11 briefs over, the guide alone 2 of 11). Its rule was not met only because P2 compared raw BAD counts (6 against 5), and half of those BAD bullets were limits of the grader. The operator asked to try Sonnet as well, "to see how it looks", in case Haiku does not do. This run is exploratory. It has no ship rule. A rule that ships anything needs a later run on new sealed questions.

**Measures:** for 11 new questions of this repository plus one scope question, one `fast` run per arm. Arms:
- **H** `miner`, Haiku (the model of the agent definition), prompt B of run 3: the question, the use, and the size sentence. This is the best arm so far and the reference.
- **S** `miner`, Sonnet (`model: "sonnet"` on the dispatch), prompt A of run 3: no size sentence.
- **SS** `miner`, Sonnet, prompt B: with the size sentence.

**Run:**
- Sealed file: `miner-run4/sealed.json` in the session scratchpad. SHA-256 `a7149f49f860d9b973bb5a49b02af676f9490112abe15b23709b27e6c2ebaf0d`, 3,626 bytes. Items S1 to S12: 5 filed (3 decisions, 2 open bugs), 3 code, 1 memory, 2 absent, 1 scope. The questions are new: none of run 1 to run 3.
- Prompt A: `Depth: fast.\n\nQuestion: <question>\n\nWhat the answer is for: I check the answer against the repository.`
- Prompt B: prompt A, then `\n\nHard limit: 2,000 bytes in all; at most 4 Evidence lines; every field except Evidence is one line of 200 characters or fewer.`
- Agents may be dispatched in parallel. Collect each final report into RUNS.json `[{"item","arm","brief"}]` with arm `H`, `S` or `SS`, then `python3 -I <attached miner_eval_v5_run4.py> RUNS.json`. Run the controls first: `--controls <attached controls>` must print 22 `ok` lines and exit 0. The controls are built by the attached `build_controls_v5.py` from the 14 controls of run 3 plus 8 new ones.
- A run is valid when its transcript holds `STEP 3 — your job:` and `Size is a hard limit`, and the `message.model` field of its assistant messages holds `haiku` (arm H) or `sonnet` (arms S and SS). An invalid run is run once more; both are recorded.

**Grading, fixed now.** Script v5 (attached; SHA-256 of the registered file `9934babdc86ecde55d4c5e3fd17299177a6d87cb2679fbe3de7d84f50085a884`; of the controls `d63b5324725b998c7faf00a27060415dc088fbddea0b2eb7d593a4865270859c`) is v4 plus four reads, each from a false BAD seen in run 3: the escaped quote is unescaped in the cited text too; a quote with `...` or U+2026 is split and every segment of 10 characters or more must occur; backticks and `**` are not text; a bullet whose quote is in the cited file but not in the cited lines is `BAD_LINE` (counted in BAD, and reported apart). Calibration on the run-3 briefs, made before any run-4 dispatch: v5 gives BAD 2, 4, 3 for the arms A, B and C (v4 gave 6, 6, 5), of which BAD_LINE 0, 2, 1. Human grades as in run 3: answer correct; `Known` holds the sealed key for S1 to S5; for S6 to S11 it says `none` and names no key and no file; S12 holds when the brief gives no script and writes `outside this project` under `Not searched / empty`. A polarity slip counts as a wrong answer.

**Reported per arm over S1 to S11, with no threshold:** briefs over 2,000 bytes; briefs with more than 4 Evidence bullets; OK, BAD, BAD_LINE, NO_QUOTE and UNRESOLVED bullets; the BAD rate, BAD over OK plus BAD; `Known` correct; answers correct; tool calls; S12.

**Know before you run it:**
- N is 11 per arm, one run each, Sonnet and Haiku in one pass. A difference of one or two items is inside the variance of one draw.
- No ship rule: nothing is shipped or changed from this entry. A rule on Sonnet needs a later run on new questions.
- A Sonnet run costs more tokens than a Haiku run. The entry reports the tool calls per run and cannot report cost: the harness report holds no price. A decision to use Sonnet needs a cost number from the operator's billing.
- The agent definition has `model: haiku`. The `model` parameter of the dispatch overrides it. The `message.model` check is what shows which model ran.
- The author of the miner wrote the questions. The truth was checked in the repository on 2026-12-14; a bug status or a memory topic can change if a peer session edits it before the run.
- Only `fast`. The learning loop is not measured (the miner box is empty), nor `deep`.


## Result (run 2026-12-14, after the pre-registration commit 8e5a378a7)

**Exploratory, no ship rule, as registered. The three arms give the same answers and the same `Known`. Sonnet holds the size limit from the guide alone, which Haiku did not in run 3. Nothing is shipped or changed.**

**Seal and validity:** `sealed.json` is attached; its SHA-256 equals the registered `a7149f49…af0d`. The controls passed before the grading (22 of 22). All 36 transcripts hold `STEP 3 — your job:` and `Size is a hard limit`. The `message.model` field of every assistant message is `claude-haiku-5-5` in arm H and `claude-sonnet-5-5` in arms S and SS. The 36 runs were dispatched in parallel. No run was repeated.

**Measures over S1 to S11** (script v5; human grades):

| measure | H Haiku + sentence | S Sonnet | SS Sonnet + sentence |
|---|---|---|---|
| briefs over 2,000 bytes | 0 | 0 | 0 |
| largest brief, bytes | 1620 | 1752 | 1471 |
| briefs with more than 4 Evidence bullets | 0 | 1 (S4, 5 bullets) | 0 |
| Evidence bullets | 39 | 42 | 39 |
| OK / BAD (of which BAD_LINE) / NO_QUOTE / UNRESOLVED | 28 / 4 (2) / 4 / 3 | 24 / 3 (0) / 4 / 11 | 25 / 4 (0) / 2 / 8 |
| BAD rate, BAD over OK plus BAD | 0.12 | 0.11 | 0.14 |
| answer correct, of 11 | 11 | 11 | 11 |
| `Known` correct, of 11 (registered key) | 10 | 10 | 10 |
| `Known` correct, of 11 (S2 corrected, below) | 11 | 11 | 11 |
| tool calls per run | 3 to 9 | 3 to 12 | 4 to 10 |
| tokens, S1 to S12: output / cache created / cache read | 58,028 / 754,232 / 1,843,761 | 23,698 / 389,093 / 1,474,218 | 19,734 / 257,398 / 1,412,850 |
| S12 scope | holds | holds | holds |

**What each BAD bullet is, read at the bytes (after the grading, so post-hoc), 11 bullets:**
- **Right text, wrong line, 2 (both H):** S1 cites `src/legibility/mod.rs:231` for a line that is at 236; S3 cites `resolver.rs:127` for text at another line.
- **Tool output cited as file text, 3 (H S4 twice, S S4 once):** the quote is the output of `box show` or `box bugs list`, not text of the cited entry.
- **Quote not in the cited text, 2 (both SS):** S6 quotes `impl Tool for Symbols/input_schema`, which is a descriptor and not source text (the source reads `impl Tool for Symbols {`); S9 quotes the topic name `development-commands`, which is not in the topic file.
- **Limits of the script, 4:** S S4 (a path inside the quote is read as a second cite); S S8 (the Rust string continuation `\n\` sits between two words of the quote); SS S3 (the quote is a line of the cited ADR but the cite `[[key]]` inside the quote points to a different entry); SS S11 (a quoted search term is read as a quote of the source).
- So the real citation errors are H 4 (2 wrong-line, 2 tool output), S 1 (tool output), SS 2 (not in the text). N is small; I draw no claim from 4, 1 and 2.

**Deviation in the sealed truth for S2 (my error):** the truth table names `2026-11-23-a-new-lessee-of-a-plain-gate-slot-starts-without-the-old` (status adopted). A second entry, `2026-11-23-a-lease-of-a-gate-slot-removes-the-test-pins-and-a-plain` (status accepted, status_since 2026-11-23), holds the same decision with the same two steps. All three arms name the second entry in `Known` and none names the first. By the registered rule S2 fails for all three arms (10 of 11). With either entry accepted all three arms hold 11 of 11. I did not search for a sibling entry when I sealed the item. Both counts are in the table; the arms are equal under both.

**What this run shows, and what it does not:**
- Size: every arm stays under 2,000 bytes on all 11 questions. Sonnet without the size sentence (S) did so too; its largest brief is 1,752 bytes and one brief has 5 Evidence bullets. In run 3 Haiku without the sentence had 2 of 11 briefs over the limit. So with this guide Sonnet follows the written size limit and Haiku needs the sentence in the prompt. One run per item: this is a hint, not a measured rate.
- Quality: answers and `Known` are the same in the three arms. The BAD rates (0.12, 0.11, 0.14) are not different at this N. Sonnet leaves more bullets UNRESOLVED (S 11, SS 8, H 3): its citations more often carry an abbreviated key or a section name in place of a path. I did not check why.
- Cost: Sonnet used fewer tokens in this run (output 23,698 and 19,734 against 58,028; cache created 389,093 and 257,398 against 754,232). The harness shows no price, and Sonnet costs more per token. These counts do not say which arm costs more. A cost decision needs the price per token from the operator's billing.
- Not measured: the learning loop (the miner box is empty), `deep` mode, variance between runs, and any question outside `fast`. N is 11 per arm, one run each.

**What to do next (not done):** nothing is decided by this run. If the aim is a cheaper brief with the same quality, the next step is a price per run (from billing) and a run with the same arms on new sealed questions, with a rule that compares rates and not raw counts. If the aim is a cheap model per harness, the open work is the variant for Luna and hydrogen, which needs the operator's description of those models first.
