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

**Status: PRE-REGISTERED 2026-12-14, NOT RUN.** This entry is committed before any dispatch of run 4. It holds no question and no answer: the 12 questions and their truth table are in a file outside the repository, and only its SHA-256 is here. After the run the file is attached (the reveal) and its hash is checked against the one below.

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
