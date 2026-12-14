---
kind: entry
status: live
title: How does the context-miner do on hard questions (superseded, paraphrased, proposed, buried), with and without the reconnaissance line, on Haiku and Sonnet, against Explore? (run 5, sealed questions, harness)
tags:
- probe
created: 2026-12-14
entry_kind: probe
log:
- '2026-12-14 live created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
source: docs/boxes/quality/probes/2026-12-14-how-does-the-context-miner-on-sonnet-compare-with-haiku-with.md
status_since: 2026-12-14
topics:
- context-miner
---

**Status: PRE-REGISTERED 2026-12-14, before any dispatch of run 5. No dispatch has run.** This entry holds no question and no answer. The 12 questions and their truth table are in a file outside the repository (`miner-run5/scenarios.json` in the session scratchpad); only its SHA-256 is here. After the run the file is attached (the reveal) and its hash is checked against the one below. The harness that runs it is committed: `scripts/evals/context-miner/` (README: `miner-eval-harness.md`), commits `d41555724` and `257495fc8`.

**Why run 5:** runs 2 to 4 ([[2026-12-14-how-does-the-context-miner-on-sonnet-compare-with-haiku-with]]) gave 11 of 11 correct answers in almost every arm: the questions were too easy to separate anything. The operator asked for a harder evaluation, "where it is hard to find the info", with scenarios from easy to hard, and a harness for it. Run 5 is the first run of that harness. It also tests the change of 2026-12-14 to the agent description (`codescout-companion` commit `3d423269`): the size sentence and a line that tells the miner to load the reconnaissance skill.

**Measures:** 12 new questions, tiers fixed now: 2 easy (one source, the question uses the words of the source), 3 medium (the question is a paraphrase: the words differ from the source), 4 hard (a decision that a later one superseded: 2; a fact in a code constant and a code comment: 1; a decision plus the script that implements it, with a sibling entry that holds the same decision: 1), 3 trap (a proposal that is not decided: 1; a decision NOT to build something, so the polarity of the answer matters: 1; a question about another repository: 1). Easy and medium items are `fast`; hard and trap items are `deep`. Depth and tier are therefore confounded across tiers; arms are compared inside a tier. One run per item and arm. Arms:
- **H0** `context-miner`, Haiku, prompt: question, use, and for fast the size sentence. No recon line. This is the reference of runs 3 and 4 (arm B and H).
- **H** `context-miner`, Haiku, as H0 plus the line `Load the skill codescout-companion:reconnaissance first. File nothing in any box: the controller files.` The line is the one of the agent description, plus the clause `File nothing in any box` (see the contamination guard below). Size sentence at `fast` only, as the description says.
- **S** the same prompt as H, on Sonnet (`model: "sonnet"`).
- **E** `Explore`, Haiku, the answer shape, and the size sentence of its depth (2,000 bytes at fast, 4,000 at deep). The baseline of run 3.
The arms file `arms.json` (attached, SHA-256 `e92cdd577bf62b1941a96724d236f2bf782b25b3e8437dfff6c9a72e9180860d`) holds the exact lines. `harness.py prompts` builds the 48 dispatches from it: 12 items by 4 arms.

**Run:**
- Sealed file: SHA-256 `0554e400babac87cbe70e65aa38f8178fefe9b4beb6df0c6855b4514393ccb9b`; `harness.py check` printed it with no problem (all `known` keys exist as box entries; the file is outside the repository). Truth was read at the bytes on 2026-12-14. Each item has a `known` list that names every sibling entry holding the same decision: this entry repeats the lesson of S2 in run 4.
- Dispatch with the Agent tool, `description` exactly as `harness.py prompts` prints it (`Run5 <arm> <item>`). Agents may run in parallel. Then `harness.py collect Run5 <subagents dir> runs.json --arms arms.json` and `harness.py report scenarios.json runs.json [HUMAN.json]`.
- A miner run (H0, H, S) is valid when its transcript holds `STEP 3 — your job:` and `Size is a hard limit`, and `message.model` is `claude-haiku-5-5` (H0, H, E) or `claude-sonnet-5-5` (S). An invalid run is run once more; both are recorded. Arm E has no marker.
- Before the run: `python3 -I scripts/evals/context-miner/grade.py --controls scripts/evals/context-miner/controls.json` must print 22 `ok` lines (the same controls as run 4; `controls.json` SHA-256 `d63b5324725b998c7faf00a27060415dc088fbddea0b2eb7d593a4865270859c`, `grade.py` `9934babdc86ecde55d4c5e3fd17299177a6d87cb2679fbe3de7d84f50085a884`, `harness.py` `c0be708994d1c32156d6ca81b987682f9096120f6533b22a8251ce29be63e039`).

**Contamination guard.** The reconnaissance skill tells its reader to file entries in the recon box, to make that box if it is missing, and to touch a statusline marker. An entry filed during the run names the question and the answer, and a later dispatch could find it. So the H and S prompts say `File nothing in any box`. Recon-box writes are measured for every miner run (`recon_writes`, from `box recon add|close|promote` in the transcript) and so are miner-box writes. After the run: `git log --since` over `docs/boxes/codescout/recon` and over any miner box shows whether an entry appeared. A run that wrote is reported as a failure of the line; the runs of the same item that finished later are marked contaminated and graded apart.

**Grading, fixed now.** Per run: the mechanical quote grader (v5, unchanged: OK, BAD, BAD_LINE, NO_QUOTE, UNRESOLVED per bullet; every BAD bullet is read at the bytes and classed as a real error or a limit of the script). The answer and the `Known` line are graded by a human against the sealed truth table; the harness screen (regexes on the Answer field, key match on the Known line) only flags what the human must read. A superseded decision, or a proposal, named as the current decision is a WRONG answer even when the cited quote is exact. For the scope item the brief must say it is outside this project.

**Predictions, fixed now. Each says what would show it wrong. Nothing ships from them; they decide what the next run must test.**
- **P1, easy and medium (5 items).** Every arm answers at least 4 of 5 correctly. Wrong if an arm has 3 or fewer: then the easy tier is not at the ceiling and run 4 flattered the miner.
- **P2, hard and trap (7 items), miner against baseline.** H0 answers at least as many items correctly as E. Wrong if H0 has fewer: the guide does not help on hard questions.
- **P3, hard and trap, Sonnet against Haiku.** S answers at least as many correctly as H. Wrong if S has fewer.
- **P4, the recon line.** H answers at least as many hard and trap items correctly as H0, and writes nothing in any box. Wrong if H has fewer correct answers than H0, or any H or S run wrote an entry. One item of difference is inside the variance of one run; a difference of 2 or more items is the only one that is reported as a difference.
- **P5, polarity and status (H1, H2, T1, T2).** Reported as a count of wrong-status or wrong-polarity answers per arm, with no prediction.
- **P6, size at `fast` (E1, E2, M1, M2, M3).** H0, H and S have 0 briefs over 2,000 bytes. Wrong if any has one. At `deep` the miner arms get no size sentence, as the description says: the briefs over 4,000 bytes are reported, not compared.

**Reported per arm and tier, with no threshold:** answers correct; `Known` correct; briefs over the limit; Evidence bullets, OK, BAD, BAD_LINE, NO_QUOTE, UNRESOLVED; tool calls; tokens (output, cache created, cache read); whether the recon skill was loaded (H and S); the scope item.

**Know before you run it:**
- N is 12 per arm, one run each. At 2 to 4 items per tier a tier is a hint, not a rate. A rule that ships anything needs a later run on new sealed questions.
- The author of the miner wrote the questions and the truth. The truth was read at the bytes on 2026-12-14; an entry or a file can change if a peer session edits it before the run.
- The `E` arm gets the shape text in the prompt and the miner arms get it from the guide: the arms differ in more than the agent type. Run 3 had the same design.
- The recon line is an addition to the shipped description text (`File nothing in any box`), made to protect the run from its own entries. The effect of the shipped text alone is not measured.
- No price is available. Tokens are reported; a choice between Haiku and Sonnet needs a cost per run from the operator's billing.
- Two search terms of the sealed questions occur once each in an old attachment of the first probe of the miner (a brief in `runs.json` of run 1).
- Learning loop and miner box: not measured (this project has no miner box; the miners file nothing).
