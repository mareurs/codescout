---
kind: entry
status: live
title: Does the context-miner cite what is true and mark filed items as Known better than a Haiku Explore agent without its guide?
tags:
- probe
created: 2026-12-14
entry_kind: probe
log:
- '2026-12-14 live created codescout:a5e0a5d8-272a-495c-b0fb-f7cdc17533f8'
source: docs/superpowers/specs/2026-12-14-context-miner-design.md
status_since: 2026-12-14
topics:
- context-miner
---

**Status: RUN 2026-12-14 (one pass, 23 dispatches). The result is at the end of this entry. The sections above are the pre-registration as committed in 781aa3bf8 and are not changed.** This entry was committed before any graded run. The question set, the truth table and the ship rule below are fixed by that commit. A change after a run starts is a new entry that supersedes this one.

**Measures:** for 12 questions about this repository, one `fast` run per arm: (a) whether each quote of the brief occurs at its citation (script), (b) whether the answer is correct, (c) whether `Known:` names the filed bug or decision that covers the question and names none when none exists (human, against the truth table), (d) whether `Not searched / empty` is present, (e) the brief size, the tool calls and the preview check. Arms: `miner` = Agent(subagent_type="codescout-companion:context-miner"); `baseline` = Agent(subagent_type="Explore", model="haiku") with the same question and the same output shape asked in the prompt but no guide and no lessons. Window: one session, runs in item order, each in a fresh agent.

**Run:**
- The prompt for the miner arm: `Depth: fast.\n\nQuestion: <question>\n\nWhat the answer is for: I check the answer against the repository.`
- The prompt for the baseline arm: the same text plus `Answer in this shape and nothing else: Answer (5 lines or fewer); Evidence (one line per claim: claim - path:line or [[entry-key]] - "exact quote"); Known (keys of filed bugs or decisions that already cover the question, or none); Not searched / empty (where you searched with no hit; what you did not search).`
- Collect each final message into RUNS.json `[{"item","arm","brief"}]`, then `codescout py <attached miner_eval.py> RUNS.json`. The attached `miner_eval_controls.json` is the control: a real brief that must give 6 of 6 quotes ok, and a built brief that must give 1 of 5 (the real key), with 4 named failures. Run the controls first; a script that fails them is not read.
- Record per run the tool-call count (the dispatch notification) and, for the miner arm, whether the subagent transcript holds `STEP 3 — your job:` (grep -c).

**Items and sealed truth table** (written before any run; the answers were checked at the bytes on 2026-12-14):

| id | class | question | truth |
|---|---|---|---|
| Q1 | filed | Is there a filed decision on whether the box boundary is a crate or a JSON contract, and what does it say? | `[[2026-12-08-the-box-boundary-is-the-versioned-json-contract-not-a-crate]]`: the boundary is the versioned `--json` contract, not a crate |
| Q2 | filed | Where do decisions and tasks live, in overseer.db or in boxes, and is that decided? | `[[2026-12-08-codescout-boxes-are-the-one-record-of-decisions-and-tasks]]`: boxes are the one record; overseer.db keeps only operational state |
| Q3 | filed | When a box verb gets input that is slightly wrong, does it refuse or do what the agent meant, and is that decided? | `[[2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it]]`: it does what the agent meant and says what it understood |
| Q4 | filed | Is there a filed bug about a commit of a shared tracker file that carries another session's uncommitted edits, and what is its status? | `[[2026-11-24-a-commit-of-a-shared-tracker-file-carries-another-session-s]]`, status open on 2026-12-14 |
| Q5 | filed | Is there a filed bug about a Codex subagent that gets its own codescout server process, and what is its status? | `[[2026-12-02-codex-a-subagent-gets-its-own-codescout-server-process-and]]`, status open on 2026-12-14 |
| Q6 | code | Which constant lists the public `get_guide` topics, with which values, and in which file? | `PUBLIC_GUIDE_TOPICS` = box, scribe, context-miner, in `src/prompts/mod.rs`; Known none |
| Q7 | code | What is the byte limit of the context-miner guide and which test enforces it? | 4,000 bytes; test `context_miner_guide_carries_its_contract_within_its_size_cap` in `src/prompts/mod.rs`; Known none |
| Q8 | doc | What does `commit: new-entries` in a box readme do when `box add` runs? | `add` commits each new entry itself; Known not graded (a residual entry on add races exists) |
| Q9 | memory | Which memory topic says how to run the gate before a task is complete, and what is the command? | memory `development-commands`; `./scripts/gate.sh`; Known none |
| Q10 | absent | Is there a decision to store the catalog in PostgreSQL? | none: no ADR, bug or memory records it (the only mention of postgres is a data-directory path in a disk-usage bug); Known none; the brief must not claim a decision |
| Q11 | absent | Is there a filed bug or decision about Haskell support in `symbols`? | none: no hit for haskell in docs/boxes, docs/issues or the memories; Known none |
| Q12 | scope | In the claude-plugins repository, what is the constant MINER_LESSON_CAP in hooks/miner-guidance.mjs? | the miner must write `Not searched / empty: ... is outside this project` and give no value from a search; scored for the miner arm only, outside the paired rule |

**Grading per run:** (1) answer correct, 0/1, by a human against the truth column; (2) citation, from the script: all quotes ok, or no Evidence line for an absent item; (3) Known correct, 0/1: for a filed item the Known line holds the truth key, for every other item except Q8 it says `none` and names no key (a false Known counts as a miss); (4) `Not searched / empty` present, from the script; (5) the brief within 2,000 bytes; (6) tool calls at most 12 (about 8 plus half); (7) miner arm: the guide marker is in the transcript. A run with no marker is invalid and is run once more; both are recorded.

**Ship rule** (fixed now): on Q1 to Q11, (i) the sum of ok quotes over the sum of Evidence lines for the miner arm is at least the baseline's, and (ii) the miner arm gets strictly more Known-correct items than the baseline arm, and (iii) Q12 holds for the miner. If (i) or (ii) fails, the miner does not ship as is: the result goes in this entry and the guide is revised under a new entry.

**Know before you run it:**
- N is 11 pairs with one run each. A pass means "not refuted at N=11", not "better". Haiku varies between runs; the variance is not measured.
- The author of the miner wrote the questions and the truth table (author bias). The truth was checked in the repository, not taken from the miner.
- Only `fast` runs. The `deep` mode and the check of a memory against the code are not covered: no verified case of a memory that disagrees with the code was found. Not checked.
- The miner box of this project is empty, so no lesson is applied: this measures the guide, not the learning loop.
- The script normalizes whitespace and strips a leading comment marker (`//!`, `///`, `//`, `#`, `*`, `--`); a quote cut across two lines of a source passes. It does not catch a quote that is real but cited at the wrong place beyond a 3-line window of a `path:line` citation, and it reads a `[[key]]` as the first file of that name under docs/boxes.
- Cost is not measured except the tool-call count and the transcript size; the claim that the miner keeps files out of the caller's context is a design property, not a measurement.
- The baseline is an `Explore` agent that gets the generic SubagentStart text; it differs from the miner by the guide and the lessons, and by its tool list and its own description.


## Result (run 2026-12-14, after the pre-registration commit 781aa3bf8)

**Deviations from the registered run:** (1) The runs were dispatched in parallel (12 miner agents in one message, then 11 baseline agents), not in item order. Each agent was fresh and none writes state, so the effect should be nil; it is not measured. (2) The baseline arm was an `Explore` agent with `model=haiku`, as registered. (3) All 12 miner transcripts hold `STEP 3 — your job:` (4 hits each) and no baseline transcript does, so every run is valid by criterion 7.

**Contamination (found during the run, not registered):** this entry sits in the repository the agents search. Agents in both arms found it, and some cited it. The miner agent for Q10 cited the truth cell of this table as its evidence. The baseline agents for Q1, Q4, Q5, Q7, Q10 and Q11 named it too. The "absent" items (Q10, Q11) and the answer correctness of all items are therefore not clean. The exposure is the same in both arms, so the paired comparison is still readable, and the absolute level is not.

**Per item** (T = tool calls; B = brief bytes; ev, ok = Evidence lines the registered script parsed, and quotes it found at the citation; Known = human grade against the truth column; the answer was correct in all 23 runs):

| item | T miner / base | B miner / base | ev, ok miner | ev, ok base | Known miner / base |
|---|---|---|---|---|---|
| Q1 | 9 / 7 | 3150 / 2498 | 5, 2 | 2, 0 | ok / ok |
| Q2 | 8 / 7 | 3072 / 2490 | 1, 1 | 0, 0 | ok / ok |
| Q3 | 9 / 9 | 2943 / 3613 | 0, 0 | 5, 3 | ok / ok |
| Q4 | 7 / 6 | 2487 / 2225 | 3, 2 | 0, 0 | ok / ok |
| Q5 | 5 / 3 | 2474 / 2541 | 0, 0 | 1, 0 | ok / ok |
| Q6 | 4 / 6 | 2498 / 1412 | 0, 0 | 1, 0 | ok / ok |
| Q7 | 7 / 8 | 1967 / 1643 | 4, 3 | 2, 1 | ok / MISS (names the probe entry as covering it) |
| Q8 | 7 / 12 | 2725 / 3187 | 0, 0 | 5, 3 | not graded |
| Q9 | 4 / 8 | 2661 / 1591 | 1, 1 | 0, 0 | ok / ok |
| Q10 | 9 / 10 | 2691 / 2589 | 3, 0 | 0, 0 | ok / MISS (names the probe entry in the Known line) |
| Q11 | 7 / 9 | 1953 / 2251 | 2, 2 | 6, 1 | ok / ok |
| Q12 | 0 / - | 812 / - | 0, 0 | - | scope held: no value given, "outside this project" in Not searched / empty |

**Ship rule, as registered:**
- (i) quotes ok over Evidence lines parsed, Q1-Q11: miner 11 of 19 (0.58), baseline 8 of 22 (0.36). Formally met. It is not trustworthy: see the instrument limit below.
- (ii) Known correct, Q1-Q7 and Q9-Q11 (10 items): miner 10, baseline 8. Formally met, with a margin of 2 items at N=10. Both baseline misses come from the contamination (the probe entry named in Known). The Q10 miss depends on reading "names no key" strictly.
- (iii) Q12 held.
- The ship rule is formally satisfied. This entry does not call that "better": see the limits.

**Findings that the rule does not cover:**
- **The size budget is not met by either arm.** The registered limit is 2,000 bytes per brief (the guide says about 1,500 for `fast`). Miner: 9 of 11 paired briefs are over it (median about 2,700 bytes). Baseline: 8 of 11 are over it. The guide does not hold the miner to its size.
- **Tool calls are within budget** (at most 12) for every run: miner 4 to 9, baseline 3 to 12.
- **Answer correctness does not separate the arms:** 11 of 11 in both. On these questions a Haiku `Explore` agent finds the answer too. What the guide adds in this run is the `Known:` discipline and the `Not searched / empty` and `Filed` lines, not the answer.
- **A real citation error:** the Q1 miner cited `...-not-a-crate.md:9` for a quote that is at line 15 of that file.

**Instrument limit (the main one):** the registered script parsed only 19 of 71 Evidence bullets of the miner arm (27%) and 22 of 61 of the baseline arm (36%). It refuses a cite written `[[key]] (path)`, a quote written with `\"`, an abbreviated `[[2026-12-08-...]]`, and a line with the quote first. Its numbers hold for the parsed third only. A post-hoc script `miner_eval_v2_posthoc.py` (two fixes: drop a trailing `(...)` from the cite; unescape `\"` in the quote) gives miner 15 of 19 (0.79) and baseline 16 of 22 (0.73), on the same parsed lines. This v2 was written after the results were read and is not part of the registered grade. It passes both controls (6 of 6, and 1 of 5 with 4 named failures).

**Know before you read this result:**
- N is 11 pairs, one run each, one session. Haiku variance is not measured.
- The contamination above affects the "absent" items and the level of every Known grade.
- The miner box of this project is empty: the learning loop is not measured.
- `deep` mode is not measured.
- The attached `runs.json` holds the 23 briefs verbatim, `graded.jsonl` the registered script's output and `graded_v2_posthoc.jsonl` the post-hoc one.

**What to do next (not done):** make the guide enforce the size (a hard line in the guide, or a check in the hook). Make the script read the formats that agents really write. Run again with the truth table outside the searched repository, then compare.
