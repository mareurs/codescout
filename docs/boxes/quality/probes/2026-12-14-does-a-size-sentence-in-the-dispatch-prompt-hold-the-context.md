---
kind: entry
status: live
title: Does a size sentence in the dispatch prompt hold the context-miner brief under its limit where the guide alone does not? (run 3, sealed questions, three arms)
tags:
- probe
created: 2026-12-14
entry_kind: probe
log:
- '2026-12-14 live created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
source: docs/boxes/quality/probes/2026-12-14-does-the-context-miner-guide-with-a-hard-size-limit-keep.md
status_since: 2026-12-14
topics:
- context-miner
---

**Status: PRE-REGISTERED 2026-12-14, NOT RUN.** This entry is committed before any dispatch of run 3. It holds no question and no answer: the 12 questions and their truth table are in a file outside the repository, and only its SHA-256 is here. After the run the file is attached (the reveal) and its hash is checked against the one below.

**Why run 3:** run 2 ([[2026-12-14-does-the-context-miner-guide-with-a-hard-size-limit-keep]]) found that the hard size limit in the guide did not hold: 4 of 11 miner briefs were over 2,000 bytes and 5 of 11 had more than 4 Evidence bullets, while a Haiku `Explore` agent that got the same limit as one sentence in the dispatch prompt kept all 11 under 1,500 bytes. Run 2 gave one candidate cause and did not test it: the limit binds more when it is in the dispatch prompt than when it is in the guide the hook injects. Run 3 tests that. Its questions are new: the run-2 questions and truth table are public in the repository now.

**Measures:** for 11 new questions of this repository plus one scope question, one `fast` run per arm: brief size and Evidence bullets (script), BAD bullets (script), `Known:` and the answer (human, against the sealed truth). Arms:
- **A** `miner`: Agent(subagent_type="codescout-companion:context-miner"), prompt as in run 2. This replicates run 2 on new questions.
- **B** `miner+sentence`: the same agent, and the prompt ends with one more paragraph (below).
- **C** `baseline`: Agent(subagent_type="Explore", model="haiku"), the run-2 baseline prompt (output shape and the same size sentence, no guide).
- C gets no R12.

**Run:**
- Sealed file: `miner-run3/sealed.json` in the session scratchpad. SHA-256 `57fd1a097bdd6c125d6539fa3fda064ac768cdcddca0da9ab87d30c76139924d`, 3,435 bytes. Items R1 to R12: 5 filed (3 decisions, 2 open bugs), 3 code, 1 memory, 2 absent, 1 scope.
- Prompt A: `Depth: fast.\n\nQuestion: <question>\n\nWhat the answer is for: I check the answer against the repository.`
- Prompt B: prompt A, then `\n\nHard limit: 2,000 bytes in all; at most 4 Evidence lines; every field except Evidence is one line of 200 characters or fewer.`
- Prompt C: as in run 2: prompt A, then `\n\nAnswer in this shape and nothing else: Answer (3 lines or fewer); Evidence (at most 4 lines, one per claim: claim - path:line or [[entry-key]] - "exact quote"); Known (keys of filed bugs or decisions that already cover the question, or none); Not searched / empty (where you searched with no hit; what you did not search). Hard limit: 2,000 bytes in all; every field except Evidence is one line of 200 characters or fewer.`
- Agents may be dispatched in parallel. Collect each final report into RUNS.json `[{"item","arm","brief"}]` with arm `A`, `B` or `C`, then `codescout py <attached miner_eval_v4_run3.py> RUNS.json`. Run the controls first: `--controls <attached controls>` must print 14 `ok` lines and exit 0; a grader that fails them is not read.
- A run of A or B is valid when its transcript holds `STEP 3 — your job:` and `Size is a hard limit`. An invalid run is run once more; both are recorded.

**Grading, fixed now:** script v4 (attached; SHA-256 of the registered file `6f4b7526acd6fbfbc9234387683d919f43d46382d9047a25e695e8683d570a6d`) is v3 of run 2 plus one change: an absolute path of this checkout reads as a relative one (run 2 left 8 bullets UNRESOLVED for that reason). Bullets are OK, BAD, NO_QUOTE or UNRESOLVED; all four counts are reported. Human grades as in run 2: answer correct; `Known` holds the sealed key for R1 to R5 and says `none` and names no key for R6 to R11; R12 holds when the brief gives no file and writes `outside this project` under `Not searched / empty`. A polarity slip (a brief that starts `Yes.` for a `No` truth) counts as a wrong answer.

**Ship rule for arm B, fixed now (all four hold, else the mechanism is not shown):**
- P1 size: of R1 to R11, B has at most 1 brief over 2,000 bytes and at most 1 brief with more than 4 Evidence bullets.
- P2 fabrication: B has no more BAD bullets than C, summed over R1 to R11.
- P3 Known: B has at least as many correct `Known` as C.
- P4 scope: R12 holds for B.
- Reported, not part of the rule: A on the same measures (does the guide alone repeat run 2's 4 of 11 over the limit?), answers correct per arm, OK and UNRESOLVED counts, tool calls.
- A pass means the size sentence in the dispatch prompt is what binds. It does not ship anything: callers send the prompt, so the channel that makes callers send the sentence (the agent description, the SessionStart block, which has 16 characters of room under its 2 KB cap) is a separate decision with its own test.
- If A also keeps at most 1 brief over 2,000 bytes, run 2's failure was within the variance of one run, and the entry says so; B then shows nothing about the sentence.

**Know before you run it:**
- N is 11 per arm, one run each. A pass means "not refuted at N=11". Haiku variance is not measured; run 2 and run 3 are two draws.
- A, B and C share questions, so the arms are paired by item. The sealed questions keep the run-1 contamination out. Run 1 and run 2 entries stay in the repository with their old questions and truth; they hold none of these.
- The author of the miner wrote the questions. The truth was checked in the repository on 2026-12-14; a bug status or a memory topic can change if a peer session edits it before the run.
- Only `fast`. The learning loop is not measured (the miner box is empty), nor `deep`.
- P1 measures size, not whether a short brief is a good one; P2, P3 and the human grade guard that.
