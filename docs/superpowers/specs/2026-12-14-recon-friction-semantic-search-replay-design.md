---
kind: spec
status: draft
title: Replay the plan drifts of the recon box through semantic search
created: 2026-12-14
---

# Replay the plan drifts of the recon box through semantic search

## Intent

An agent that has too little context falls back on grep. The reconnaissance skill records the cases where a plan said one thing and the code another (`friction` entries of `codescout/recon`). We want to know, case by case, whether `search_by_description` would have shown the agent the contradicting file, and whether the agent struggled with grep before it found it. The answer decides whether to push semantic search harder into the first minutes of a task.

## Data (verified 2026-12-14)

- `docs/boxes/codescout/recon/` holds 83 entries: 61 `friction`, 16 `win`, 4 `lesson`, 1 unreadable.
- 37 of the 61 frictions cite at least one code path in backticks. The cited paths mix the file the plan was about and the file that contradicted it, so a person or a labeler must tell them apart.
- Each entry's `log:` names the session that wrote it (`codescout:<session-uuid>`). That session's transcript may be on disk; not yet checked.

## Goals

- Stage 1: for the frictions with a cited path, measure whether the plan's claim, used as a query, brings the contradicting file into the top 5 of `search_by_description`, and compare with a lexical baseline.
- Stage 2: repeat on about 10 cases at the git sha before the correction, with an index built at that sha.
- Stage 3 (only if stages 1 and 2 show a signal): give Haiku agents the wrong plan, with and without semantic search, and read their transcripts.
- Keep every stage as a re-runnable probe in `measures/semantic-search`, so a later run can be compared.

## Non-goals

- No change to codescout tools or prompts. This is measurement only.
- No claim about all tasks. The frictions are a biased sample: they are the plans that failed.

## Anti-goals

- A result that only shows semantic search finds files named in the query. A friction whose truth file name appears in the plan text is a self-win and is reported apart.
- A labeler that sees search results before it writes the truth file. That would fit the labels to the tool.

## Constraints

- Labels (query and truth files) are fixed before the first search and are never edited after a result. They are stored outside the repository until pre-registered, then attached with their SHA-256, as in `scripts/evals/context-miner/`.
- Stage 1 uses today's index. It can point at files that did not exist at the time; the report counts such cases (truth file absent from the checkout) and drops them from the rate.
- One run per case. Rates carry a Wilson 95% interval, and a difference between arms is a hint, not a rate.
- Work happens in the linked worktree `.worktrees/measures-box`. Nothing is pushed.

## Approaches

1. **Replay with today's index.** Cheap, fast, runs on all cases. Biased by index drift.
2. **Replay at the sha.** A checkout and an index at the commit before the correction. Exact, but an index takes minutes to an hour, so only for about 10 cases.
3. **Forward test with Haiku agents.** Shows cause, not only possibility. Costs the most.

Chosen: all three in order, 1 then 2 then 3, with a stop after each if the signal is absent. Reason: stage 1 picks the candidates cheaply and stage 2 corrects its bias before any agent is paid for.

## Stage 1 design

1. **Label.** For each friction with a cited path, a labeler that cannot run searches reads the entry and writes: `query` (the plan's wrong claim in one sentence, with no truth file name unless the plan itself named it), `truth` (the files that contradicted the plan), `self_named` (true when a truth file name occurs in the query). Output: `labels.json`, SHA-256 registered before step 2.
2. **Search.** Run `search_by_description` (limit 10, no docs) with the existing `run.py` of the probe, extended to take this label file. Record the rank of the first truth file.
3. **Lexical baseline.** Take the identifiers of the query (backticked words, and words of 6 or more letters), run `grep` for each over the same checkout, and record whether a truth file is among the files hit. A win = truth in top 5 of semantic and not in the lexical hits.
4. **Struggle.** Where the transcript of the writing session exists, count the grep and read calls between the first mention of the claim and the correction. Report it as context, not as a rate.
5. **Report.** Per case: query, truth, rank, lexical result, struggle count. Overall: hit@5, wins and self-wins counted both ways, Wilson interval, cases dropped and why. File one `measurement` entry that names the probe, the sha of HEAD and the build.

## What is left to the builder

- The labeler: a fresh subagent per batch, briefed to write labels only and given no search tool.
- The exact rule for the lexical baseline tokens.
- How to find a transcript from a session id.
- Stage 2 and 3 get their own design after stage 1 reports.
