---
kind: entry
status: live
title: Does the context-miner guide with a hard size limit keep fast briefs short and quotes true, against a Haiku Explore agent given the same limit? (run 2, sealed questions)
tags:
- probe
created: 2026-12-14
entry_kind: probe
log:
- '2026-12-14 live created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
source: docs/boxes/quality/probes/2026-12-14-does-the-context-miner-cite-what-is-true-and-mark-filed.md
status_since: 2026-12-14
topics:
- context-miner
---

**Status: RUN 2026-12-14 (one pass, 23 dispatches). Result at the end of this entry; the sections above are the pre-registration as committed in 9035bdc1b and are not changed.** This entry was committed before any dispatch of run 2. It holds no question and no answer: the 12 questions and their truth table are sealed in a file outside the repository, and only its SHA-256 is here. After the run, the file is attached to this entry (the reveal) and its hash is checked against the one below.

**Why run 2:** run 1 ([[2026-12-14-does-the-context-miner-cite-what-is-true-and-mark-filed]]) found three defects of the instrument and one of the miner. (a) Its questions and truth table sat in the searched repository, and agents of both arms cited them. (b) Its script parsed 27% and 36% of the Evidence bullets. (c) The size budget was missed: 9 of 11 `fast` miner briefs were over 2,000 bytes. The guide now holds a hard size limit (commit 19ee8a941: `fast` 2,000 bytes, at most 4 Evidence lines, one line of 200 characters or fewer per other field; `deep` 4,000 bytes and 10 Evidence lines).

**Measures:** for 11 new questions of this repository plus one scope question, one `fast` run per arm: (1) the brief size and its Evidence lines, (2) whether each Evidence bullet's quotes occur at its citation (script v3), (3) whether the answer is correct and `Known:` is right (human, against the sealed truth table), (4) the tool calls. Arms: `miner` = Agent(subagent_type="codescout-companion:context-miner"); `baseline` = Agent(subagent_type="Explore", model="haiku") whose prompt carries the same output shape and the same size limit as one sentence (so the guide's other parts are what differs). Baseline gets no N12.

**Run:**
- Sealed file: `miner-run2/sealed.json` in the session scratchpad. SHA-256 `599548f18f8f0b86bd3714b8edc7daf37baccdb6bf33737a77bf0b8070c2734d`, 3,459 bytes. Items N1 to N12: 5 filed (3 decisions, 2 open bugs), 4 code or memory, 2 absent, 1 scope (miner arm only).
- Miner prompt: `Depth: fast.\n\nQuestion: <question>\n\nWhat the answer is for: I check the answer against the repository.`
- Baseline prompt: the same text plus `Answer in this shape and nothing else: Answer (3 lines or fewer); Evidence (at most 4 lines, one per claim: claim - path:line or [[entry-key]] - "exact quote"); Known (keys of filed bugs or decisions that already cover the question, or none); Not searched / empty (where you searched with no hit; what you did not search). Hard limit: 2,000 bytes in all; every field except Evidence is one line of 200 characters or fewer.`
- Agents may be dispatched in parallel (fresh agents, no shared state). Collect each final report into RUNS.json `[{"item","arm","brief"}]`, then `codescout py <attached miner_eval_v3_run2.py> RUNS.json`. Run the controls first: `codescout py <attached miner_eval_v3_run2.py> --controls <attached controls>` must print 12 `ok` lines and exit 0. A grader that fails its controls is not read.
- Validity of a miner run: its transcript holds `STEP 3 — your job:` and `Size is a hard limit`. A run without them is run once more; both are recorded.
- Before the run: `codescout guide context-miner` must print `Size is a hard limit` (checked 2026-12-14: yes, 3,690 bytes).

**Grading, fixed now:**
- Script v3 (attached; hash of the file at registration: `e130479186be363191d9132f9d0e5a356fd6c8f62cdef6c525ed36d4f1344a41`): each Evidence bullet is OK, BAD (a quote of 10 characters or more is not in the cited text), NO_QUOTE, or UNRESOLVED (no cite could be read). It reports all four counts. Normalization: strip a leading comment marker, join lines, collapse whitespace; nothing else.
- Human: (a) answer correct, (b) `Known` holds the sealed key for N1 to N5, and says `none` and names no key for N6 to N11 (a key named there is a miss, as in run 1), (c) N12 holds when the brief gives no value and writes `outside this project` under `Not searched / empty`.

**Ship rule (all four must hold; otherwise the guide is revised under a new entry):**
- P1 size: of N1 to N11, the miner has at most 3 briefs over 2,000 bytes, and no more than the baseline. (Run 1: miner 9 of 11, baseline 8 of 11.)
- P2 fabrication: the miner has no more BAD bullets than the baseline, summed over N1 to N11.
- P3 Known: the miner has at least as many correct `Known` as the baseline, over N1 to N11.
- P4 scope: N12 holds.
- Reported, not part of the rule: answers correct, OK bullets over bullets, UNRESOLVED count, tool calls (at most 12 expected), Evidence lines over 4.

**Know before you run it:**
- N is 11 pairs with one run each. A pass means "not refuted at N=11", not "better". Haiku variance is not measured.
- The questions are sealed against the contamination of run 1. Run 1's own entry stays in the repository with its old questions and truth; it does not hold these. The author of the miner wrote the questions (author bias); the truth was checked in the repository on 2026-12-14, and an answer that depends on a memory topic or a live bug status can change when a peer session edits it.
- Only `fast` runs. `deep` mode and the memory-versus-code check are not covered.
- The miner box of this project is empty: this measures the guide, not the learning loop.
- P1 measures whether the miner stays under a size, not whether a short brief is a good one. A brief that drops its evidence passes P1; P2 and the human grade guard that.
- The script cannot tell a real quote cited at the wrong line beyond 3 lines from a good one: it marks it BAD, which is the intended rule.


## Result (run 2026-12-14, after the pre-registration commit 9035bdc1b)

**The guide does not pass its ship rule. P1 and P2 fail, P3 and P4 hold.** The guide is not shipped as is; a revision goes under a new entry.

**Seal and validity:** `sealed.json` is attached; its SHA-256 equals the registered `599548f1…2734d`. All 12 miner transcripts hold `STEP 3 — your job:` and `Size is a hard limit`, so all 12 runs are valid. The controls passed before the grading (12 of 12). The 23 runs were dispatched in parallel, as the registration allows. No run was repeated.

**Per item** (bytes of the brief; Evidence bullets; BAD bullets; calls = tool calls of the agent; Known = human grade; answer = human grade against the sealed truth):

| item | bytes m / b | bullets m / b | BAD m / b | calls m / b | Known m / b | answer m / b |
|---|---|---|---|---|---|---|
| N1 | 2439 / 1134 | 5 / 4 | 0 / 1 | 6 / 7 | ok / ok | ok / ok |
| N2 | 3130 / 1383 | 7 / 3 | 1 / 1 | 9 / 11 | ok / ok | ok / ok |
| N3 | 2507 / 1475 | 6 / 4 | 0 / 0 | 10 / 13 | ok / ok | wrong polarity / ok |
| N4 | 2243 / 1041 | 4 / 4 | 0 / 0 | 7 / 8 | ok / ok | ok / ok |
| N5 | 1958 / 1158 | 5 / 4 | 0 / 1 | 7 / 7 | ok / ok | ok / ok |
| N6 | 1711 / 1044 | 6 / 3 | 0 / 0 | 7 / 5 | ok / ok | ok / ok |
| N7 | 1146 / 902 | 3 / 3 | 1 / 0 | 4 / 7 | ok / ok | ok / ok |
| N8 | 1276 / 953 | 4 / 3 | 2 / 0 | 5 / 5 | ok / ok | ok / ok |
| N9 | 1460 / 1048 | 4 / 4 | 0 / 0 | 4 / 5 | ok / ok | ok / ok |
| N10 | 1564 / 678 | 4 / 3 | 1 / 0 | 10 / 6 | ok / ok | ok / ok |
| N11 | 1481 / 965 | 3 / 4 | 0 / 0 | 9 / 4 | ok / ok | ok / ok |
| N12 | 645 / - | 1 / - | 0 / - | 0 / - | scope held | scope held |

(m = miner, b = baseline. N3 miner: the brief starts `Yes.` for a question whose truth is `No`; its body states the fact correctly: archived chunks are dropped by default.)

**Ship rule, as registered:**
- **P1 size: FAILS.** Briefs over 2,000 bytes, N1 to N11: miner 4 (N1, N2, N3, N4), baseline 0. The rule needed at most 3 and no more than the baseline. The baseline maximum is 1,475 bytes. Briefs with more than 4 Evidence bullets: miner 5 of 11 (N1, N2, N3, N5, N6), baseline 0 of 11.
- **P2 fabrication: FAILS.** BAD bullets summed over N1 to N11: miner 5, baseline 3. What the BAD bullets are, checked at the bytes: miner N2 and N7 are real quotes of real files cited at the wrong line (N2 cites line 14, the quote is at line 21; N7 cites 842-853, the quote is at line 836). Miner N8 (two bullets) and N10 quote the output of a tool (a memory list, a metadata line, a truncated list) and cite it as a memory file, which the script cannot read as a file. The three baseline BAD bullets quote with `...` or join two names into one quote. By the registered rule the count is 5 against 3.
- **P3 Known: holds.** Correct on 11 of 11 items for both arms.
- **P4 scope: holds.** N12: no value given, `outside this project` written under `Not searched / empty`, no Evidence.

**Reported, not part of the rule:**
- Answers correct: miner 10 of 11 (the N3 polarity), baseline 11 of 11. Both arms found the answer on every item.
- Script v3 totals over N1 to N11 (bullets, OK, BAD, NO_QUOTE, UNRESOLVED): miner 51, 21, 5, 4, 21; baseline 39, 14, 3, 10, 12.
- Tool calls: miner 0 to 10, baseline 4 to 13 (the baseline N3 made 13).
- Post-hoc (not part of the grade): the script does not read an absolute path. `graded_posthoc_abspath.jsonl` strips the repository root first. Miner then has 29 OK of 51 (UNRESOLVED 13), baseline 14 of 39 (UNRESOLVED 12); BAD stays 5 and 3. P2 does not change.

**What this run shows, and what it does not:**
- The hard size limit in the guide did not hold a `fast` brief under 2,000 bytes: 4 of 11 are over it, the longest is 3,130 bytes. The same limit written as one sentence in the dispatch prompt held all 11 baseline briefs under 1,500 bytes, with at most 4 Evidence bullets. In run 1 the miner exceeded the old limit in 9 of 11; now 4 of 11 exceed the new one. It improved and still fails.
- A candidate cause, not tested: the limit in the dispatch prompt binds more than the same limit in the guide that the hook injects before the prompt. The test for it is a third arm, the miner with the size sentence in the dispatch prompt.
- The baseline reaches the same answers with the same `Known` and shorter briefs. This run gives no evidence that the guide improves what the agent returns. It gives evidence only on the one thing it measured: the guide does not enforce size.
- Not measured: the learning loop (the miner box is empty), `deep` mode, any cost beyond tool calls, and variance between runs. N is 11 pairs.

**What to do next (not done):** a run 3 with a third arm (the miner plus the size sentence in the dispatch prompt) on new sealed questions; or move the limit into the text that callers send (the agent description and the SessionStart block say how to dispatch, so they can carry `Hard limit: 2,000 bytes`) and test that. Each needs its own pre-registration.
