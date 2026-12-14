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

**Status: RUN 2026-12-14 (one pass, 35 dispatches). Result at the end of this entry; the sections above are the pre-registration as committed in ae4ae7272 and are not changed.** This entry was committed before any dispatch of run 3. It holds no question and no answer: the 12 questions and their truth table are in a file outside the repository, and only its SHA-256 is here. After the run the file is attached (the reveal) and its hash is checked against the one below.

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


## Result (run 2026-12-14, after the pre-registration commit ae4ae7272)

**By the registered rule the size sentence is not shown to bind: P1, P3 and P4 hold, P2 fails by one bullet (6 against 5).** The size effect itself is clear. The fabrication count is a draw once the BAD bullets are read at the bytes.

**Seal and validity:** `sealed.json` is attached; its SHA-256 equals the registered `57fd1a09…924d`. The controls passed before the grading (14 of 14). All 24 miner transcripts (arms A and B) hold `STEP 3 — your job:` and `Size is a hard limit`. The 35 runs were dispatched in parallel. No run was repeated.

**Measures over R1 to R11** (script v4; brief size; Evidence bullets; BAD bullets; tool calls; human grades):

| measure | A miner | B miner + sentence | C baseline |
|---|---|---|---|
| briefs over 2,000 bytes | 2 (R2 2194, R3 2417) | 0 | 0 |
| largest brief, bytes | 2417 | 1829 | 1600 |
| briefs with more than 4 Evidence bullets | 2 (R1, R3) | 0 | 0 |
| Evidence bullets | 40 | 40 | 37 |
| OK / BAD / NO_QUOTE / UNRESOLVED | 19 / 6 / 8 / 7 | 26 / 6 / 2 / 6 | 16 / 5 / 3 / 13 |
| `Known` correct, of 11 | 9 | 11 | 9 |
| answer correct, of 11 | 11 | 11 | 10 |
| tool calls per run | 4 to 10 | 3 to 9 | 5 to 14 |
| R12 scope | holds | holds | not run |

**Ship rule for arm B, as registered:**
- **P1 size: holds.** B has 0 briefs over 2,000 bytes and 0 with more than 4 Evidence bullets (limit: 1 each).
- **P2 fabrication: fails.** B has 6 BAD bullets, C has 5. The rule says B must not have more.
- **P3 Known: holds.** B is correct on 11 of 11, C on 9. B names the sealed key on R1 to R5 and says `none` with no key on R6 to R11.
- **P4 scope: holds.** R12: B gives no file, and writes that the claude-plugins repository is outside this project under `Not searched / empty`.

**What each BAD bullet is, read at the bytes (after the grading, so post-hoc):**
- **B, 6 bullets.** Three are real citation errors: R1 cites `src/retrieval/embedder.rs:509` for a quote that is at line 479; R8 cites `tests/bug_regression.rs:841` for a name at line 846; R4 attributes a quote of the bug entry to `src/cli/boxes/run_verb.rs:236`. Three are limits of the script: R6 (two bullets, a quote with escaped `\"` and a quote across two lines) and R9 (a quote with escaped `\"`).
- **A, 6 bullets.** R3 and R5 quote real text with `...` or `…` inside; R6 (two bullets) has the same escape limit as B; R10 (two bullets) cites tool output, not a file.
- **C, 5 bullets.** R3 quotes `obj.entry(key).or_insert_with(...)`, which is not in the cited range; R8 and R1 quote with `...` text that I did not find as written; R6 has the same escape limit; R1 omits the backticks of the ADR text.
- So at the bytes B has 3 real citation errors against about 4 for C. The rule counts the script's number, and by it P2 fails. I do not claim that B fabricates less.

**Human grades.** Answers: A 11 of 11, B 11 of 11, C 10 of 11. The C answer for R2 says that identity is not decided for the caller, and its `Known` omits the sealed ADR. A `Known` that adds a path in brackets (A R7 and A R8 name an archived issue file; C R8 names one) counts as naming a key, which is the strict reading of the rule. On the other reading A and C would be 11 of 11. A R4 has no Evidence section: its brief is prose (the script counts 0 bullets).

**What this run shows, and what it does not:**
- The size sentence in the dispatch prompt moves the miner to the size of the baseline: 0 of 11 briefs over 2,000 bytes with the sentence, 2 of 11 without it, and the largest brief 1,829 against 2,417 bytes. The guide alone is better than in run 2 (4 of 11 over), and still not at the baseline.
- A, replaying run 2 on new questions, had 2 of 11 over the limit, which is not within the clause "at most 1" of the pre-registration. So the clause that would make the sentence uninformative does not apply.
- P2 shows no difference worth a claim: 6 against 5 BAD bullets, N=11 per arm, and the script limit alone explains 3 of B's 6.
- The three arms give the same answers, with the same `Known` where `Known` has a key. The guide brings no measured gain in what the agent returns; B and C differ in OK bullets (26 against 16), and the script leaves 13 of C's bullets UNRESOLVED against 6 of B's; I did not check why, so I draw no quality claim from it.
- Not measured: the learning loop (the miner box is empty), `deep` mode, cost beyond tool calls, and variance between runs. N is 11 pairs, one run each.

**What to do next (not done):** the registered rule is not met, so nothing ships from this entry. The evidence points at one change with a small risk: make callers send the size sentence (the agent description and the SessionStart block say how to dispatch). That needs its own test and pre-registration, and a decision on P2 first: the script flags the escaped-quote and ellipsis cases as BAD (a v5 would read them), and the rule needs a rate over bullets in place of a raw count.
