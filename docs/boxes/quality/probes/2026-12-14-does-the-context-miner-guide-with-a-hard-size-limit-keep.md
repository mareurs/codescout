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

**Status: PRE-REGISTERED 2026-12-14, NOT RUN.** This entry is committed before any dispatch of run 2. It holds no question and no answer: the 12 questions and their truth table are sealed in a file outside the repository, and only its SHA-256 is here. After the run, the file is attached to this entry (the reveal) and its hash is checked against the one below.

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
