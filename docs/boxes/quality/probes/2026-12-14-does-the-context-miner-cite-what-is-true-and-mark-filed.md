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

**Status: PRE-REGISTERED 2026-12-14, NOT RUN.** This entry is committed before any graded run. The question set, the truth table and the ship rule below are fixed by that commit. A change after a run starts is a new entry that supersedes this one.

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
